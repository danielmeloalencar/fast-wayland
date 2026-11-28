//! Backend winit e loop de renderização do Spike S1.
//! Adaptado de `smallvil` v0.7.0 (MIT) — ver `THIRD_PARTY_NOTICES.md`.

use std::{cell::RefCell, rc::Rc, time::Duration};

use smithay::{
    backend::{
        renderer::{damage::OutputDamageTracker, gles::GlesRenderer},
        winit::{self, WinitEvent, WinitGraphicsBackend},
    },
    output::{Mode, Output, PhysicalProperties, Subpixel},
    reexports::calloop::{EventLoop, LoopHandle},
    utils::{Rectangle, Transform},
};

use crate::{cursor, handlers, outputs, wayland_source, CalloopData, FwState};

/// Agenda um callback ocioso recorrente que pede um frame ao winit apenas
/// quando a cena mudou. `insert_idle` é `FnOnce`, então ele se reagenda.
fn schedule_redraw_idle(
    handle: &LoopHandle<'_, CalloopData>,
    backend: Rc<RefCell<WinitGraphicsBackend<GlesRenderer>>>,
) {
    let weak = handle.downgrade();
    handle.insert_idle(move |data: &mut CalloopData| {
        if data.state.needs_redraw {
            backend.borrow().window().request_redraw();
        }
        if let Some(handle) = weak.upgrade() {
            schedule_redraw_idle(&handle, backend);
        }
    });
}

// Estrutura espelha `smallvil/src/winit.rs` (v0.7.0); manter o callback inteiro
// aqui evita espalhar a lógica de redraw do spike entre vários helpers.
#[allow(clippy::too_many_lines)]
pub fn init_winit(
    event_loop: &mut EventLoop<CalloopData>,
    data: &mut CalloopData,
    scales: &outputs::ScaleConfig,
) -> Result<(), Box<dyn std::error::Error>> {
    // Clientes são despachados quando enviam requests, não a cada redraw.
    let (backend, winit) = winit::init()?;
    let backend = Rc::new(RefCell::new(backend));
    wayland_source::install(&event_loop.handle(), &data.display)?;
    // Um commit marca `needs_redraw`; o idle callback pede o frame ao winit e
    // não faz nada quando a cena está parada (M1-10).
    schedule_redraw_idle(&event_loop.handle(), Rc::clone(&backend));

    let display_handle = &mut data.display_handle;
    let state = &mut data.state;

    let mode = Mode {
        size: backend.borrow().window_size(),
        refresh: 60_000,
    };
    // Backend winit tem uma única janela/output; a escala vem da config.
    let key = "winit-0";
    let scale = scales.scale_for(key);
    let output = Output::new(
        key.to_owned(),
        PhysicalProperties {
            size: (0, 0).into(),
            subpixel: Subpixel::Unknown,
            make: "fast-wayland".into(),
            model: "WinitSpike".into(),
        },
    );
    let _global = output.create_global::<FwState>(display_handle);
    output.change_current_state(
        Some(mode),
        Some(Transform::Flipped180),
        None,
        Some((0, 0).into()),
    );
    output.set_preferred(mode);
    outputs::apply_scale(&output, scale);
    state.space.map_output(&output, (0, 0));
    tracing::info!(
        "output winit {key}: {scale}×, {}x{}",
        mode.size.w,
        mode.size.h
    );

    let mut damage_tracker = OutputDamageTracker::from_output(&output);

    std::env::set_var("WAYLAND_DISPLAY", &state.socket_name);
    tracing::info!("socket Wayland: {:?}", state.socket_name);

    event_loop
        .handle()
        .insert_source(winit, move |event, (): &mut (), data| {
            let CalloopData {
                state,
                display_handle,
                display: _,
                ..
            } = data;
            match event {
                WinitEvent::Resized { size, .. } => {
                    output.change_current_state(
                        Some(Mode {
                            size,
                            refresh: 60_000,
                        }),
                        None,
                        None,
                        None,
                    );
                    handlers::desktop_protocols::arrange_layers(&output);
                    state.invalidate();
                }
                WinitEvent::Input(event) => state.process_input_event(event),
                WinitEvent::Redraw => {
                    if !state.needs_redraw {
                        // Sem dano: não renderiza, não apresenta e não pede outro frame.
                        state.frame_skipped();
                        state.space.refresh();
                        state.popups.cleanup();
                        if let Err(err) = display_handle.flush_clients() {
                            tracing::error!("flush_clients falhou: {err}");
                        }
                        return;
                    }
                    let mut backend = backend.borrow_mut();
                    // Plano do shell: desenhado por último, acima de todos os clientes.
                    if let Some(shell) = state.shell_window.clone() {
                        state.space.raise_element(&shell, false);
                    }
                    // ADR-003: aplicar no commit do plano do shell, nunca antes do ack.
                    state.apply_pending_geometry();
                    state.tick_proxy();
                    let size = backend.window_size();
                    let damage = Rectangle::from_size(size);
                    let pointer = state
                        .seat
                        .get_pointer()
                        .map(|pointer| pointer.current_location())
                        .unwrap_or_default();
                    let output_geometry = state.space.output_geometry(&output).unwrap_or_default();
                    let scale = output.current_scale().fractional_scale();

                    {
                        let bound = backend.bind();
                        match bound {
                            Ok((renderer, mut framebuffer)) => {
                                state.capture_drag_proxy(renderer);
                                // Com a sessão bloqueada, nenhuma janela de cliente é desenhada.
                                let spaces: Vec<
                                    &smithay::desktop::Space<smithay::desktop::Window>,
                                > = if state.is_locked {
                                    Vec::new()
                                } else {
                                    vec![&state.space]
                                };
                                let mut elements = cursor::cursor_elements(
                                    renderer,
                                    &mut state.cursor_theme,
                                    &state.cursor_image,
                                    pointer,
                                    output_geometry,
                                    scale,
                                );
                                if let Some(proxy) = state.drag_proxy.as_ref() {
                                    if let Some(element) =
                                        proxy.render_element(output_geometry.loc, scale)
                                    {
                                        // Abaixo do cursor: o ponteiro continua visível na moldura.
                                        elements.insert(0, element);
                                    }
                                }
                                if state.is_locked {
                                    elements.extend(
                                        handlers::desktop_protocols::lock_surface_elements(
                                            renderer, state, &output, scale,
                                        ),
                                    );
                                }
                                if let Err(err) = smithay::desktop::space::render_output::<
                                    _,
                                    cursor::CursorRenderElement<GlesRenderer>,
                                    _,
                                    _,
                                >(
                                    &output,
                                    renderer,
                                    &mut framebuffer,
                                    1.0,
                                    0,
                                    spaces,
                                    &elements,
                                    &mut damage_tracker,
                                    [0.1, 0.1, 0.1, 1.0],
                                ) {
                                    tracing::error!("render_output falhou: {err}");
                                }
                                cursor::send_frames(
                                    &state.cursor_image,
                                    &output,
                                    state.start_time.elapsed(),
                                );
                            }
                            Err(err) => tracing::error!("bind falhou: {err}"),
                        }
                    }
                    if let Err(err) = backend.submit(Some(&[damage])) {
                        tracing::error!("submit falhou: {err}");
                    }

                    let mut surfaces = handlers::desktop_protocols::layer_surfaces(&output);
                    surfaces.extend(handlers::desktop_protocols::lock_surfaces(state, &output));
                    surfaces.extend(state.space.elements().filter_map(|window| {
                        window
                            .toplevel()
                            .map(|toplevel| toplevel.wl_surface().clone())
                    }));
                    handlers::render_protocols::present_frames(&output, surfaces, 0);

                    handlers::desktop_protocols::send_layer_frames(
                        &output,
                        state.start_time.elapsed(),
                    );
                    handlers::desktop_protocols::send_lock_frames(
                        state,
                        &output,
                        state.start_time.elapsed(),
                    );
                    if !state.is_locked {
                        for window in state.space.elements() {
                            window.send_frame(
                                &output,
                                state.start_time.elapsed(),
                                Some(Duration::ZERO),
                                |_, _| Some(output.clone()),
                            );
                        }
                    }
                    state.frame_rendered();
                    state.space.refresh();
                    state.popups.cleanup();
                    if let Err(err) = display_handle.flush_clients() {
                        tracing::error!("flush_clients falhou: {err}");
                    }
                }
                WinitEvent::CloseRequested => state.loop_signal.stop(),
                WinitEvent::Focus(_) => {}
            }
        })?;

    Ok(())
}
