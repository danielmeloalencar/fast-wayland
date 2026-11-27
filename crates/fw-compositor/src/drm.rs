//! Backend DRM/KMS mínimo do Spike S5 (TTY real via libseat).
//! Desenha uma cor sólida e encaminha libinput para `FwState::process_input_event`.
//! `unsafe` fica isolado em `fw-drm-sys`.

use std::cell::RefCell;
use std::error::Error;
use std::rc::Rc;

use smithay::{
    backend::{
        allocator::{
            gbm::{GbmAllocator, GbmBufferFlags, GbmDevice},
            Fourcc,
        },
        drm::{DrmDevice, DrmDeviceFd, DrmEvent, GbmBufferedSurface},
        egl::EGLDisplay,
        libinput::{LibinputInputBackend, LibinputSessionInterface},
        renderer::{
            damage::OutputDamageTracker, element::surface::WaylandSurfaceRenderElement,
            gles::GlesRenderer, Bind,
        },
        session::{libseat::LibSeatSession, Event as SessionEvent, Session},
        udev::{all_gpus, primary_gpu},
    },
    reexports::{
        calloop::EventLoop,
        drm::control::{connector, Device as DrmControlDevice, ModeTypeFlags},
        input::Libinput,
        rustix::fs::OFlags,
    },
    utils::DeviceFd,
};

use crate::CalloopData;

type Surface = GbmBufferedSurface<GbmAllocator<DrmDeviceFd>, ()>;

struct DrmRuntime {
    // Mantidos vivos para a ordem correta de drop (DRM master/VT).
    _display: EGLDisplay,
    drm: DrmDevice,
    renderer: GlesRenderer,
    surface: Surface,
    tracker: OutputDamageTracker,
    libinput: Libinput,
    _session: LibSeatSession,
}

fn draw(runtime: &mut DrmRuntime) -> Result<(), Box<dyn Error>> {
    let (mut dmabuf, age) = runtime.surface.next_buffer()?;
    let result = {
        let mut framebuffer = runtime.renderer.bind(&mut dmabuf)?;
        runtime.tracker.render_output(
            &mut runtime.renderer,
            &mut framebuffer,
            usize::from(age),
            &[] as &[WaylandSurfaceRenderElement<GlesRenderer>],
            [0.10, 0.16, 0.24, 1.0],
        )?
    };
    runtime
        .surface
        .queue_buffer(Some(result.sync.clone()), result.damage.cloned(), ())?;
    Ok(())
}

/// Inicia o backend DRM. Chamado em vez de `winit::init_winit` com `--drm`.
// Sequência linear de inicialização (libseat → DRM → GBM → EGL → libinput)
// mantida junta para facilitar a auditoria de segurança do TTY.
#[allow(clippy::too_many_lines)]
pub fn init_drm(event_loop: &mut EventLoop<CalloopData>) -> Result<(), Box<dyn Error>> {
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
    let (mut drm, drm_notifier) = DrmDevice::new(drm_fd.clone(), true)?;

    let handles = drm.device_fd().resource_handles()?;
    let connector_handle = handles
        .connectors()
        .iter()
        .find_map(|handle| {
            drm.device_fd()
                .get_connector(*handle, false)
                .ok()
                .filter(|info| info.state() == connector::State::Connected)
                .map(|_| *handle)
        })
        .ok_or("nenhum conector conectado")?;
    let mode = drm
        .device_fd()
        .get_modes(connector_handle)?
        .into_iter()
        .find(|mode| mode.mode_type().contains(ModeTypeFlags::PREFERRED))
        .ok_or("modo preferido indisponível")?;
    let crtc = handles
        .encoders()
        .iter()
        .find_map(|encoder| {
            drm.device_fd()
                .get_encoder(*encoder)
                .ok()
                .and_then(|info| info.crtc())
        })
        .or_else(|| handles.crtcs().iter().copied().next())
        .ok_or("nenhum CRTC disponível")?;

    let gbm = GbmDevice::new(drm_fd.clone())?;
    // SAFETY: isolado em fw-drm-sys; gbm vem do DrmDeviceFd com DRM master.
    let (egl_display, renderer) = fw_drm_sys::init_renderer(gbm.clone())?;
    // Sem bind do wl_display neste spike: desenhamos apenas cor sólida.
    let allocator = GbmAllocator::new(gbm, GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT);
    let formats = renderer
        .egl_context()
        .dmabuf_render_formats()
        .iter()
        .copied();
    let drm_surface = drm.create_surface(crtc, mode, &[connector_handle])?;
    let surface = GbmBufferedSurface::new(
        drm_surface,
        allocator,
        &[Fourcc::Argb8888, Fourcc::Xrgb8888],
        formats,
    )?;
    let (width, height) = mode.size();
    let tracker = OutputDamageTracker::new(
        (i32::from(width), i32::from(height)),
        1.0,
        smithay::utils::Transform::Normal,
    );

    let mut libinput =
        Libinput::new_with_udev::<LibinputSessionInterface<LibSeatSession>>(session.clone().into());
    if libinput.udev_assign_seat(&seat).is_err() {
        return Err("udev_assign_seat falhou".into());
    }

    let runtime = Rc::new(RefCell::new(DrmRuntime {
        _display: egl_display,
        drm,
        renderer,
        surface,
        tracker,
        libinput: libinput.clone(),
        _session: session,
    }));

    // VBlank: desenha e submete o buffer.
    let vblank = Rc::clone(&runtime);
    event_loop
        .handle()
        .insert_source(drm_notifier, move |event, _, _data| {
            if let DrmEvent::VBlank(_) = event {
                if let Err(err) = draw(&mut vblank.borrow_mut()) {
                    tracing::error!("draw DRM falhou: {err}");
                }
            }
        })?;

    // Eventos de sessão: suspender/retomar libinput e DRM na troca de VT.
    let session_rt = Rc::clone(&runtime);
    event_loop
        .handle()
        .insert_source(notifier, move |event, (): &mut (), _data| {
            let mut rt = session_rt.borrow_mut();
            match event {
                SessionEvent::PauseSession => {
                    rt.libinput.suspend();
                    rt.drm.pause();
                }
                SessionEvent::ActivateSession => {
                    let _ = rt.libinput.resume();
                    let _ = rt.drm.activate(false);
                    if let Err(err) = draw(&mut rt) {
                        tracing::error!("redraw após activate falhou: {err}");
                    }
                }
            }
        })?;

    // Teclado/mouse via libinput → handlers existentes do `FwState`.
    event_loop.handle().insert_source(
        LibinputInputBackend::new(libinput),
        |event, (): &mut (), data| {
            data.state.process_input_event(event);
        },
    )?;

    if let Err(err) = draw(&mut runtime.borrow_mut()) {
        tracing::error!("draw inicial falhou: {err}");
    }
    tracing::info!("backend DRM pronto; Ctrl+Alt+Shift+Esc encerra, watchdog ativo");
    Ok(())
}
