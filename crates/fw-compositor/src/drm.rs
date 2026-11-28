//! Backend DRM/KMS + udev com multi-output e hotplug (M1-02).
//! Desenha as superfícies dos clientes em cada conector conectado e recria/remove
//! outputs quando o udev notifica mudanças. `unsafe` fica isolado em `fw-drm-sys`.

use std::cell::RefCell;
use std::collections::HashSet;
use std::error::Error;
use std::rc::Rc;

use smithay::{
    backend::{
        allocator::{
            gbm::{GbmAllocator, GbmBufferFlags},
            Fourcc,
        },
        drm::{DrmDevice, DrmDeviceFd, DrmEvent, GbmBufferedSurface},
        egl::EGLDisplay,
        libinput::{LibinputInputBackend, LibinputSessionInterface},
        renderer::{damage::OutputDamageTracker, gles::GlesRenderer, Bind},
        session::{libseat::LibSeatSession, Event as SessionEvent, Session},
        udev::{all_gpus, primary_gpu, UdevBackend, UdevEvent},
    },
    output::{Mode as OutputMode, Output, PhysicalProperties, Scale, Subpixel},
    reexports::{
        calloop::{EventLoop, LoopHandle},
        drm::control::{
            connector, crtc, Device as DrmControlDevice, Mode as DrmMode, ModeTypeFlags,
        },
        input::Libinput,
        rustix::fs::OFlags,
        wayland_server::backend::GlobalId,
    },
    utils::{DeviceFd, Transform},
};

use crate::{
    cursor, handlers,
    outputs::{self, ConnectorInfo, LogicalOutput, OutputChange, ScaleConfig},
    wayland_source, CalloopData, FwState,
};

type Surface = GbmBufferedSurface<GbmAllocator<DrmDeviceFd>, ()>;

/// Um output DRM ativo: superfície de scanout, global Wayland e damage tracker.
struct OutputRuntime {
    key: String,
    output: Output,
    global: GlobalId,
    surface: Surface,
    tracker: OutputDamageTracker,
}

struct DrmRuntime {
    // Mantidos vivos para a ordem correta de drop (DRM master/VT).
    _display: EGLDisplay,
    drm: DrmDevice,
    renderer: GlesRenderer,
    allocator: GbmAllocator<DrmDeviceFd>,
    outputs: Vec<(crtc::Handle, OutputRuntime)>,
    /// Estado lógico usado pelo diff de hotplug (sem recursos reais).
    logical: Vec<LogicalOutput>,
    scales: ScaleConfig,
    libinput: Libinput,
    _session: LibSeatSession,
}

/// Dados de hardware necessários para (re)criar a superfície de um conector.
#[derive(Clone)]
struct ConnectorSetup {
    info: ConnectorInfo,
    connector: connector::Handle,
    crtc: crtc::Handle,
    mode: DrmMode,
}

/// Agenda um draw por output quando a cena mudou. `insert_idle` é `FnOnce`,
/// então o callback se reagenda; sem dano ele não faz nada (M1-10).
fn schedule_draw_idle(handle: &LoopHandle<'_, CalloopData>, runtime: Rc<RefCell<DrmRuntime>>) {
    let weak = handle.downgrade();
    handle.insert_idle(move |data: &mut CalloopData| {
        if data.state.needs_redraw {
            let crtcs: Vec<crtc::Handle> = runtime
                .borrow()
                .outputs
                .iter()
                .map(|(handle, _)| *handle)
                .collect();
            let mut rt = runtime.borrow_mut();
            for crtc in crtcs {
                if let Err(err) = draw_output(&mut rt, data, crtc) {
                    tracing::error!("draw DRM (idle) falhou: {err}");
                }
            }
            data.state.frame_rendered();
        }
        if let Some(handle) = weak.upgrade() {
            schedule_draw_idle(&handle, runtime);
        }
    });
}

/// Desenha o output cujo CRTC recebeu o `VBlank` e atende os clientes Wayland.
#[allow(clippy::too_many_lines)]
fn draw_output(
    runtime: &mut DrmRuntime,
    data: &mut CalloopData,
    crtc_handle: crtc::Handle,
) -> Result<(), Box<dyn Error>> {
    if !data.state.needs_redraw {
        data.state.frame_skipped();
        return Ok(());
    }
    // ADR-003: aplicar pendente (após ack) no mesmo commit em que o shell desenha.
    data.state.apply_pending_geometry();
    data.state.tick_proxy();
    let out = runtime
        .outputs
        .iter_mut()
        .find(|(handle, _)| *handle == crtc_handle)
        .map(|(_, out)| out)
        .ok_or("VBlank de CRTC sem output associado")?;

    let (mut dmabuf, age) = out.surface.next_buffer()?;
    let result = {
        let renderer = &mut runtime.renderer;
        let mut framebuffer = renderer.bind(&mut dmabuf)?;
        let pointer = data
            .state
            .seat
            .get_pointer()
            .map(|pointer| pointer.current_location())
            .unwrap_or_default();
        let geometry = data
            .state
            .space
            .output_geometry(&out.output)
            .unwrap_or_default();
        let scale = out.output.current_scale().fractional_scale();
        data.state.capture_drag_proxy(renderer);
        let mut elements = cursor::cursor_elements(
            renderer,
            &mut data.state.cursor_theme,
            &data.state.cursor_image,
            pointer,
            geometry,
            scale,
        );
        if let Some(proxy) = data.state.drag_proxy.as_ref() {
            if let Some(element) = proxy.render_element(geometry.loc, scale) {
                // Abaixo do cursor: o ponteiro continua visível na moldura.
                elements.insert(0, element);
            }
        }
        if data.state.is_locked {
            elements.extend(handlers::desktop_protocols::lock_surface_elements(
                renderer,
                &data.state,
                &out.output,
                scale,
            ));
        }
        // Com a sessão bloqueada, nenhuma janela de cliente é desenhada.
        let spaces: Vec<&smithay::desktop::Space<smithay::desktop::Window>> =
            if data.state.is_locked {
                Vec::new()
            } else {
                vec![&data.state.space]
            };
        let result = smithay::desktop::space::render_output::<
            _,
            cursor::CursorRenderElement<GlesRenderer>,
            _,
            _,
        >(
            &out.output,
            renderer,
            &mut framebuffer,
            1.0,
            usize::from(age),
            spaces,
            &elements,
            &mut out.tracker,
            [0.10, 0.16, 0.24, 1.0],
        )?;
        cursor::send_frames(
            &data.state.cursor_image,
            &out.output,
            data.state.start_time.elapsed(),
        );
        result
    };
    out.surface
        .queue_buffer(Some(result.sync.clone()), result.damage.cloned(), ())?;

    let mut surfaces = handlers::desktop_protocols::layer_surfaces(&out.output);
    surfaces.extend(handlers::desktop_protocols::lock_surfaces(
        &data.state,
        &out.output,
    ));
    surfaces.extend(data.state.space.elements().filter_map(|window| {
        window
            .toplevel()
            .map(|toplevel| toplevel.wl_surface().clone())
    }));
    handlers::render_protocols::present_frames(&out.output, surfaces, 0);

    handlers::desktop_protocols::send_layer_frames(&out.output, data.state.start_time.elapsed());
    handlers::desktop_protocols::send_lock_frames(
        &data.state,
        &out.output,
        data.state.start_time.elapsed(),
    );
    if !data.state.is_locked {
        let output_geometry = data.state.space.output_geometry(&out.output);
        for window in data.state.space.elements() {
            // Só notifica janelas que realmente aparecem neste output.
            if output_geometry.is_some_and(|geometry| {
                data.state
                    .space
                    .element_geometry(window)
                    .is_some_and(|window_geometry| window_geometry.overlaps(geometry))
            }) {
                window.send_frame(
                    &out.output,
                    data.state.start_time.elapsed(),
                    Some(std::time::Duration::ZERO),
                    |_, _| Some(out.output.clone()),
                );
            }
        }
    }
    data.state.space.refresh();
    data.state.popups.cleanup();
    data.display_handle.flush_clients()?;
    Ok(())
}

/// Consulta o DRM e devolve um setup por conector conectado com CRTC/modo escolhidos.
fn scan_connectors(runtime: &DrmRuntime) -> Vec<ConnectorSetup> {
    let handles = match runtime.drm.device_fd().resource_handles() {
        Ok(handles) => handles,
        Err(err) => {
            tracing::warn!("resource_handles falhou no re-scan: {err}");
            return Vec::new();
        }
    };
    let mut used_crtcs: HashSet<crtc::Handle> = HashSet::new();
    let mut setups = Vec::new();

    for &handle in handles.connectors() {
        let info = runtime
            .drm
            .device_fd()
            .get_connector(handle, true)
            .or_else(|_| runtime.drm.device_fd().get_connector(handle, false));
        let Ok(info) = info else { continue };
        if info.state() != connector::State::Connected {
            continue;
        }
        // Prefere o CRTC atual, depois os encoders possíveis e por fim qualquer
        // CRTC livre — nunca reutiliza um CRTC já associado a outro conector.
        let crtc_handle = info
            .current_encoder()
            .and_then(|encoder| runtime.drm.device_fd().get_encoder(encoder).ok())
            .and_then(|encoder| encoder.crtc())
            .into_iter()
            .chain(info.encoders().iter().filter_map(|encoder| {
                runtime
                    .drm
                    .device_fd()
                    .get_encoder(*encoder)
                    .ok()
                    .and_then(|encoder| encoder.crtc())
            }))
            .chain(handles.crtcs().iter().copied())
            .find(|candidate| !used_crtcs.contains(candidate));
        let Some(crtc_handle) = crtc_handle else {
            tracing::warn!("sem CRTC livre para {}", info);
            continue;
        };
        used_crtcs.insert(crtc_handle);

        let mode = match runtime.drm.device_fd().get_modes(handle) {
            Ok(modes) => modes
                .iter()
                .copied()
                .find(|mode| mode.mode_type().contains(ModeTypeFlags::PREFERRED))
                .or_else(|| modes.into_iter().next()),
            Err(err) => {
                tracing::warn!("get_modes falhou para {info}: {err}");
                None
            }
        };
        let Some(mode) = mode else { continue };
        let (width, height) = mode.size();
        let output_mode: OutputMode = mode.into();
        let size_mm = info.size().unwrap_or((0, 0));
        let info = ConnectorInfo {
            key: info.to_string(),
            width: i32::from(width),
            height: i32::from(height),
            refresh: output_mode.refresh,
            size_mm: (
                i32::try_from(size_mm.0).unwrap_or(0),
                i32::try_from(size_mm.1).unwrap_or(0),
            ),
        };
        setups.push(ConnectorSetup {
            info,
            connector: handle,
            crtc: crtc_handle,
            mode,
        });
    }
    setups
}

fn create_output(
    runtime: &mut DrmRuntime,
    data: &mut CalloopData,
    setup: &ConnectorSetup,
    target: &LogicalOutput,
) -> Result<(), Box<dyn Error>> {
    let output = Output::new(
        setup.info.key.clone(),
        PhysicalProperties {
            size: setup.info.size_mm.into(),
            subpixel: Subpixel::Unknown,
            make: "fast-wayland".into(),
            model: setup.info.key.clone(),
        },
    );
    let global = output.create_global::<FwState>(&data.display_handle);
    let mode = OutputMode {
        size: (setup.info.width, setup.info.height).into(),
        refresh: setup.info.refresh,
    };
    output.change_current_state(
        Some(mode),
        Some(Transform::Normal),
        Some(Scale::Fractional(target.scale)),
        Some(target.position),
    );
    output.set_preferred(mode);
    handlers::desktop_protocols::arrange_layers(&output);

    let drm_surface = runtime
        .drm
        .create_surface(setup.crtc, setup.mode, &[setup.connector])?;
    let formats = runtime
        .renderer
        .egl_context()
        .dmabuf_render_formats()
        .iter()
        .copied();
    let surface = GbmBufferedSurface::new(
        drm_surface,
        runtime.allocator.clone(),
        &[Fourcc::Argb8888, Fourcc::Xrgb8888],
        formats,
    )?;
    let tracker = OutputDamageTracker::from_output(&output);
    data.state.space.map_output(&output, target.position);
    runtime.outputs.push((
        setup.crtc,
        OutputRuntime {
            key: setup.info.key.clone(),
            output,
            global,
            surface,
            tracker,
        },
    ));
    tracing::info!(
        "output DRM {} criado: {}x{} @ {} mHz, escala {}, posição {:?}",
        setup.info.key,
        setup.info.width,
        setup.info.height,
        setup.info.refresh,
        target.scale,
        target.position
    );
    Ok(())
}

fn destroy_output(runtime: &mut DrmRuntime, data: &mut CalloopData, crtc_handle: crtc::Handle) {
    let Some(index) = runtime
        .outputs
        .iter()
        .position(|(handle, _)| *handle == crtc_handle)
    else {
        return;
    };
    let (_, out) = runtime.outputs.remove(index);
    data.state.space.unmap_output(&out.output);
    data.display_handle.remove_global::<FwState>(out.global);
    tracing::info!("output DRM {} removido (hotplug)", out.key);
}

/// Reconcilia os conectores atuais com o estado lógico; nunca faz panic em
/// falha de hardware — um output que não pode ser criado é tentado de novo
/// no próximo evento de hotplug.
fn rescan_outputs(runtime: &mut DrmRuntime, data: &mut CalloopData) {
    data.state.invalidate();
    let setups = scan_connectors(runtime);
    let connectors: Vec<ConnectorInfo> = setups.iter().map(|s| s.info.clone()).collect();
    let desired = outputs::desired_state(&connectors, &runtime.scales);
    let changes = outputs::reconcile(&runtime.logical, &desired);
    if changes.is_empty() {
        return;
    }
    tracing::info!(
        "hotplug DRM: {} mudança(s): {:?}",
        changes.len(),
        changes.iter().map(OutputChange::key).collect::<Vec<_>>()
    );

    let refresh: HashSet<String> = changes.iter().map(|c| c.key().to_owned()).collect();
    // Remove primeiro para liberar CRTCs antes de recriar as superfícies.
    let to_remove: Vec<crtc::Handle> = runtime
        .outputs
        .iter()
        .filter(|(_, out)| refresh.contains(&out.key))
        .map(|(handle, _)| *handle)
        .collect();
    for crtc_handle in to_remove {
        destroy_output(runtime, data, crtc_handle);
    }
    runtime.logical.retain(|out| !refresh.contains(&out.key));

    for setup in setups.iter().filter(|s| refresh.contains(&s.info.key)) {
        let Some(target) = desired.iter().find(|out| out.key == setup.info.key) else {
            continue;
        };
        match create_output(runtime, data, setup, target) {
            Ok(()) => runtime.logical.push(target.clone()),
            Err(err) => tracing::error!("falha ao criar output {}: {err}", setup.info.key),
        }
    }
}

/// Inicia o backend DRM. Chamado em vez de `winit::init_winit` com `--drm`.
// Sequência linear de inicialização (libseat → DRM → GBM → EGL → libinput → udev)
// mantida junta para facilitar a auditoria de segurança do TTY.
#[allow(clippy::too_many_lines)]
pub fn init_drm(
    event_loop: &mut EventLoop<CalloopData>,
    data: &mut CalloopData,
    scales: &ScaleConfig,
) -> Result<(), Box<dyn Error>> {
    let (mut session, notifier) = LibSeatSession::new()?;
    let seat = session.seat();
    let gpu = primary_gpu(&seat)?
        .or_else(|| {
            all_gpus(&seat)
                .ok()
                .and_then(|gpus| gpus.into_iter().next())
        })
        .ok_or("nenhuma GPU encontrada")?;
    tracing::info!("GPU DRM: {}", gpu.display());

    let fd = session.open(
        &gpu,
        OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK,
    )?;
    let drm_fd = DrmDeviceFd::new(DeviceFd::from(fd));
    let (drm, drm_notifier) = DrmDevice::new(drm_fd.clone(), true)?;
    let gbm = GbmAllocator::new(
        smithay::backend::allocator::gbm::GbmDevice::new(drm_fd.clone())?,
        GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT,
    );
    // SAFETY: isolado em fw-drm-sys; o GbmDevice vem de DrmDeviceFd com DRM master.
    let (egl_display, renderer) = fw_drm_sys::init_renderer(gbm.as_ref().clone())?;

    let mut libinput =
        Libinput::new_with_udev::<LibinputSessionInterface<LibSeatSession>>(session.clone().into());
    if libinput.udev_assign_seat(&seat).is_err() {
        return Err("udev_assign_seat falhou".into());
    }

    let runtime = Rc::new(RefCell::new(DrmRuntime {
        _display: egl_display,
        drm,
        renderer,
        allocator: gbm,
        outputs: Vec::new(),
        logical: Vec::new(),
        scales: scales.clone(),
        libinput: libinput.clone(),
        _session: session,
    }));

    // VBlank: desenha e submete o buffer do output correspondente ao CRTC.
    let vblank = Rc::clone(&runtime);
    event_loop
        .handle()
        .insert_source(drm_notifier, move |event, _, data: &mut CalloopData| {
            if let DrmEvent::VBlank(crtc_handle) = event {
                if let Err(err) = draw_output(&mut vblank.borrow_mut(), data, crtc_handle) {
                    tracing::error!("draw DRM falhou: {err}");
                }
            } else if let DrmEvent::Error(err) = event {
                tracing::error!("erro no DRM: {err}");
            }
        })?;

    // Eventos de sessão: suspender/retomar libinput e DRM na troca de VT.
    let session_rt = Rc::clone(&runtime);
    event_loop
        .handle()
        .insert_source(notifier, move |event, (), data: &mut CalloopData| {
            let mut rt = session_rt.borrow_mut();
            match event {
                SessionEvent::PauseSession => {
                    rt.libinput.suspend();
                    rt.drm.pause();
                }
                SessionEvent::ActivateSession => {
                    let _ = rt.libinput.resume();
                    let _ = rt.drm.activate(false);
                    data.state.invalidate();
                    let crtcs: Vec<crtc::Handle> = rt.outputs.iter().map(|(c, _)| *c).collect();
                    for crtc_handle in crtcs {
                        if let Err(err) = draw_output(&mut rt, data, crtc_handle) {
                            tracing::error!("redraw após activate falhou: {err}");
                        }
                    }
                }
            }
        })?;

    // Teclado/mouse via libinput → handlers existentes do `FwState`.
    event_loop.handle().insert_source(
        LibinputInputBackend::new(libinput),
        |event, (), data: &mut CalloopData| {
            data.state.process_input_event(event);
        },
    )?;

    // Hotplug: udev notifica novos GPUs/changes/remoções; re-scan de conectores.
    let udev = UdevBackend::new(&seat)?;
    let hotplug_rt = Rc::clone(&runtime);
    let primary_path = gpu.clone();
    event_loop
        .handle()
        .insert_source(udev, move |event, (), data: &mut CalloopData| {
            if let UdevEvent::Added { path, .. } = &event {
                if *path != primary_path {
                    tracing::warn!(
                        "GPU adicional ignorada (multi-GPU: M9-05): {}",
                        path.display()
                    );
                    return;
                }
            }
            rescan_outputs(&mut hotplug_rt.borrow_mut(), data);
        })?;

    // Clientes são despachados quando enviam requests; draws happen on demanda.
    wayland_source::install(&event_loop.handle(), &data.display)?;
    schedule_draw_idle(&event_loop.handle(), Rc::clone(&runtime));

    // Estado inicial: cria um output por conector conectado.
    rescan_outputs(&mut runtime.borrow_mut(), data);
    let crtcs: Vec<crtc::Handle> = runtime.borrow().outputs.iter().map(|(c, _)| *c).collect();
    for crtc_handle in crtcs {
        if let Err(err) = draw_output(&mut runtime.borrow_mut(), data, crtc_handle) {
            tracing::error!("draw inicial falhou: {err}");
        }
    }
    data.state.frame_rendered();
    tracing::info!(
        "backend DRM pronto ({} output(s)); Ctrl+Alt+Shift+Esc encerra, watchdog ativo",
        runtime.borrow().outputs.len()
    );
    Ok(())
}
