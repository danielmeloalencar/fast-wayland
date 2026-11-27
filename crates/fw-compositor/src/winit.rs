//! Backend winit e loop de renderização do Spike S1.
//! Adaptado de `smallvil` v0.7.0 (MIT) — ver `THIRD_PARTY_NOTICES.md`.

use std::time::Duration;

use smithay::{
    backend::{
        renderer::{damage::OutputDamageTracker, gles::GlesRenderer},
        winit::{self, WinitEvent},
    },
    output::{Mode, Output, PhysicalProperties, Subpixel},
    reexports::calloop::EventLoop,
    utils::{Rectangle, Transform},
};

use crate::{cursor, handlers, outputs, CalloopData, FwState};

// Estrutura espelha `smallvil/src/winit.rs` (v0.7.0); manter o callback inteiro
// aqui evita espalhar a lógica de redraw do spike entre vários helpers.
#[allow(clippy::too_many_lines)]
pub fn init_winit(
    event_loop: &mut EventLoop<CalloopData>,
    data: &mut CalloopData,
    scales: &outputs::ScaleConfig,
) -> Result<(), Box<dyn std::error::Error>> {
    let display_handle = &mut data.display_handle;
    let state = &mut data.state;

    let (mut backend, winit) = winit::init()?;

    let mode = Mode {
        size: backend.window_size(),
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
                display,
            } = data;
            if let Err(err) = display.dispatch_clients(&mut *state) {
                tracing::error!("dispatch_clients falhou: {err}");
            }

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
                }
                WinitEvent::Input(event) => state.process_input_event(event),
                WinitEvent::Redraw => {
                    // Plano do shell: desenhado por último, acima de todos os clientes.
                    if let Some(shell) = state.shell_window.clone() {
                        state.space.raise_element(&shell, false);
                    }
                    // ADR-003: aplicar no commit do plano do shell, nunca antes do ack.
                    state.apply_pending_geometry();
                    let size = backend.window_size();
                    let damage = Rectangle::from_size(size);
                    let pointer = state
                        .seat
                        .get_pointer()
                        .map(|pointer| pointer.current_location())
                        .unwrap_or_default();
                    let output_geometry = state.space.output_geometry(&output).unwrap_or_default();
                    let scale = output.current_scale().fractional_scale();
                    // Com a sessão bloqueada, nenhuma janela de cliente é desenhada.
                    let spaces: Vec<&smithay::desktop::Space<smithay::desktop::Window>> =
                        if state.is_locked {
                            Vec::new()
                        } else {
                            vec![&state.space]
                        };

                    {
                        let bound = backend.bind();
                        match bound {
                            Ok((renderer, mut framebuffer)) => {
                                let mut elements = cursor::cursor_elements(
                                    renderer,
                                    &mut state.cursor_theme,
                                    &state.cursor_image,
                                    pointer,
                                    output_geometry,
                                    scale,
                                );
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
                    state.space.refresh();
                    state.popups.cleanup();
                    if let Err(err) = display_handle.flush_clients() {
                        tracing::error!("flush_clients falhou: {err}");
                    }
                    backend.window().request_redraw();
                }
                WinitEvent::CloseRequested => state.loop_signal.stop(),
                WinitEvent::Focus(_) => {}
            }
        })?;

    Ok(())
}
