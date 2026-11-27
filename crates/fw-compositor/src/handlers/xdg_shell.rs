//! Handler xdg-shell do compositor: toplevels, popups, estados e decoração SSD.
//! Adaptado de `smallvil` v0.7.0 (MIT) — ver `THIRD_PARTY_NOTICES.md`.
//! Move/resize interativos por arrasto do cliente ficam para M5-02; aqui o
//! movimento/redimensionamento é programático (autoridade Rust).

use smithay::{
    delegate_xdg_decoration, delegate_xdg_shell,
    desktop::{
        find_popup_root_surface, get_popup_toplevel_coords, PopupKeyboardGrab, PopupKind,
        PopupManager, PopupPointerGrab, Space, Window,
    },
    input::pointer::Focus,
    reexports::{
        wayland_protocols::xdg::{
            decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode,
            shell::server::xdg_toplevel::{ResizeEdge, State as ToplevelState},
        },
        wayland_server::protocol::{wl_output::WlOutput, wl_seat, wl_surface::WlSurface},
    },
    utils::{Logical, Serial},
    wayland::{
        compositor::with_states,
        shell::xdg::{
            decoration::XdgDecorationHandler, Configure, PopupSurface, PositionerState,
            ToplevelSurface, XdgShellHandler, XdgShellState, XdgToplevelSurfaceData,
        },
    },
};

use crate::{handlers, state::SHELL_APP_ID, FwState};

impl XdgShellHandler for FwState {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell_state
    }

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        self.needs_redraw = true;
        let app_id = Self::app_id(&surface);
        let privileged = app_id == SHELL_APP_ID;
        let location = if privileged {
            (0, 0)
        } else {
            let index = i32::try_from(self.client_count).unwrap_or(0);
            self.client_count += 1;
            (200 + index * 40, 200 + index * 30)
        };
        let window = Window::new_wayland_window(surface.clone());
        self.space.map_element(window.clone(), location, false);
        if privileged {
            self.shell_window = Some(window.clone());
            tracing::info!("xdg_toplevel privilegiado (shell host): {app_id}");
        } else {
            tracing::info!("novo xdg_toplevel mapeado: {app_id:?} em {location:?}");
        }
        self.apply_fractional_scale(surface.wl_surface());
        // Publica a janela no ext-foreign-toplevel-list (M1-08).
        let title = handlers::desktop_protocols::toplevel_title(&surface);
        handlers::desktop_protocols::announce_toplevel(self, surface.wl_surface(), &title, &app_id);
        // Pelo protocolo o configure inicial deve chegar ANTES do primeiro commit.
        surface.send_configure();
        if !privileged {
            // Nova janela sobe no z-order e recebe o foco (política de M1-05).
            self.focus_window(&window, smithay::utils::SERIAL_COUNTER.next_serial());
        }
    }

    fn new_popup(&mut self, surface: PopupSurface, _positioner: PositionerState) {
        self.needs_redraw = true;
        self.apply_fractional_scale(surface.wl_surface());
        self.unconstrain_popup(&surface);
        if let Err(err) = self.popups.track_popup(PopupKind::Xdg(surface)) {
            tracing::warn!("falha ao rastrear popup: {err}");
        }
    }

    fn reposition_request(
        &mut self,
        surface: PopupSurface,
        positioner: PositionerState,
        token: u32,
    ) {
        surface.with_pending_state(|state| {
            state.geometry = positioner.get_geometry();
            state.positioner = positioner;
        });
        self.unconstrain_popup(&surface);
        // `send_repositioned` já envia o configure — não chamar `send_configure` aqui.
        surface.send_repositioned(token);
    }

    fn move_request(&mut self, surface: ToplevelSurface, _seat: wl_seat::WlSeat, _serial: Serial) {
        // Apps CSD (ex.: GNOME Calculator) movem a janela arrastando o próprio
        // headerbar via xdg_toplevel.move — o mesmo grab do start_move (M5-02).
        let app_id = Self::app_id(&surface);
        if let Some(window) = self.window_for_toplevel(&surface) {
            let pointer = self
                .seat
                .get_pointer()
                .map(|pointer| pointer.current_location())
                .unwrap_or_default();
            self.begin_grab(window, None, pointer, true);
            tracing::info!("xdg move_request de {app_id:?} → grab iniciado");
        } else {
            tracing::warn!("xdg move_request de {app_id:?}: janela não encontrada no Space");
        }
    }

    fn resize_request(
        &mut self,
        _surface: ToplevelSurface,
        _seat: wl_seat::WlSeat,
        _serial: Serial,
        _edges: ResizeEdge,
    ) {
        tracing::debug!("resize_request ignorado (arrasto: M5-02)");
    }

    fn maximize_request(&mut self, surface: ToplevelSurface) {
        self.apply_maximized(&surface, true);
    }

    fn unmaximize_request(&mut self, surface: ToplevelSurface) {
        self.apply_maximized(&surface, false);
    }

    fn fullscreen_request(&mut self, surface: ToplevelSurface, output: Option<WlOutput>) {
        self.apply_fullscreen(&surface, true, output.is_some());
    }

    fn unfullscreen_request(&mut self, surface: ToplevelSurface) {
        self.apply_fullscreen(&surface, false, false);
    }

    fn minimize_request(&mut self, surface: ToplevelSurface) {
        if let Some(window) = self.window_for_toplevel(&surface) {
            if let Some(location) = self.space.element_location(&window) {
                self.space.unmap_elem(&window);
                self.minimized_windows.push((window, location));
                tracing::info!("xdg minimize: janela escondida do Space");
            }
        }
    }

    fn show_window_menu(
        &mut self,
        _surface: ToplevelSurface,
        _seat: wl_seat::WlSeat,
        _serial: Serial,
        location: smithay::utils::Point<i32, Logical>,
    ) {
        tracing::debug!("show_window_menu em {location:?} (M5-04)");
    }

    fn ack_configure(&mut self, surface: WlSurface, configure: Configure) {
        if let Configure::Toplevel(configure) = configure {
            if let Some((expected, serial)) = self.pending_xdg_resize.as_ref() {
                if *expected == surface && configure.serial == *serial {
                    self.pending_xdg_resize = None;
                    self.resize_acked_surface = Some(surface);
                    self.xdg_resize_acks += 1;
                    tracing::info!("xdg configure {:?} acked pelo cliente", configure.serial);
                }
            }
        }
    }

    fn app_id_changed(&mut self, surface: ToplevelSurface) {
        self.needs_redraw = true;
        let app_id = Self::app_id(&surface);
        tracing::info!("xdg app_id_changed: {app_id:?}");
        let title = handlers::desktop_protocols::toplevel_title(&surface);
        handlers::desktop_protocols::update_toplevel(self, surface.wl_surface(), &title, &app_id);
        if app_id == SHELL_APP_ID {
            let found = self.window_for_toplevel(&surface);
            if let Some(window) = found {
                self.space.map_element(window.clone(), (0, 0), false);
                self.space.raise_element(&window, false);
                self.shell_window = Some(window);
                tracing::info!("app_id_changed: shell host privilegiado detectado ({app_id})");
            }
        }
    }

    fn title_changed(&mut self, surface: ToplevelSurface) {
        self.needs_redraw = true;
        let title = with_states(surface.wl_surface(), |states| {
            states
                .data_map
                .get::<XdgToplevelSurfaceData>()
                .and_then(|data| data.lock().ok().and_then(|guard| guard.title.clone()))
        })
        .unwrap_or_default();
        tracing::debug!("xdg title_changed: {title:?}");
        let app_id = Self::app_id(&surface);
        handlers::desktop_protocols::update_toplevel(self, surface.wl_surface(), &title, &app_id);
    }

    fn grab(&mut self, surface: PopupSurface, _seat: wl_seat::WlSeat, serial: Serial) {
        let Ok(root) = find_popup_root_surface(&PopupKind::Xdg(surface.clone())) else {
            return;
        };
        match self
            .popups
            .grab_popup::<FwState>(root, PopupKind::Xdg(surface), &self.seat, serial)
        {
            Ok(grab) => {
                if let Some(keyboard) = self.seat.get_keyboard() {
                    keyboard.set_grab(self, PopupKeyboardGrab::new(&grab), serial);
                }
                if let Some(pointer) = self.seat.get_pointer() {
                    pointer.set_grab(self, PopupPointerGrab::new(&grab), serial, Focus::Keep);
                }
                tracing::info!("popup grab instalado (serial {serial:?})");
            }
            Err(err) => tracing::warn!("popup grab recusado: {err}"),
        }
    }

    fn popup_destroyed(&mut self, _surface: PopupSurface) {
        self.needs_redraw = true;
        self.popups.cleanup();
    }

    fn toplevel_destroyed(&mut self, surface: ToplevelSurface) {
        self.needs_redraw = true;
        if let Some(window) = self.window_for_toplevel(&surface) {
            self.space.unmap_elem(&window);
        }
        handlers::desktop_protocols::close_toplevel(self, surface.wl_surface());
        tracing::info!("xdg toplevel destruído");
    }
}

delegate_xdg_shell!(FwState);

impl XdgDecorationHandler for FwState {
    fn new_decoration(&mut self, toplevel: ToplevelSurface) {
        // O SDK desenha a moldura no DOM: oferece SSD por padrão.
        toplevel.with_pending_state(|state| state.decoration_mode = Some(Mode::ServerSide));
        toplevel.send_configure();
        tracing::info!("xdg-decoration: ServerSide oferecido");
    }

    fn request_mode(&mut self, toplevel: ToplevelSurface, mode: Mode) {
        tracing::info!("xdg-decoration: cliente pediu {mode:?}");
        toplevel.with_pending_state(|state| state.decoration_mode = Some(mode));
        toplevel.send_pending_configure();
    }

    fn unset_mode(&mut self, toplevel: ToplevelSurface) {
        toplevel.with_pending_state(|state| state.decoration_mode = None);
        toplevel.send_pending_configure();
    }
}

delegate_xdg_decoration!(FwState);

/// Chamado em `WlSurface::commit`: trata o configure de popups pendentes.
pub fn handle_commit(popups: &mut PopupManager, space: &Space<Window>, surface: &WlSurface) {
    popups.commit(surface);
    if let Some(PopupKind::Xdg(popup)) = popups.find_popup(surface) {
        if !popup.is_initial_configure_sent() {
            if let Err(err) = popup.send_configure() {
                tracing::warn!("falha no configure inicial do popup: {err}");
            }
        }
    }
    let _ = space; // mantido para compatibilidade com o chamador existente
}

impl FwState {
    /// Escala fracionária preferida do primeiro output (M1-02).
    fn apply_fractional_scale(&self, surface: &WlSurface) {
        let scale = self
            .space
            .outputs()
            .next()
            .map_or(1.0, |output| output.current_scale().fractional_scale());
        with_states(surface, |states| {
            handlers::render_protocols::set_preferred_scale(states, scale);
        });
    }

    fn app_id(surface: &ToplevelSurface) -> String {
        handlers::desktop_protocols::toplevel_app_id(surface)
    }

    fn window_for_toplevel(&self, surface: &ToplevelSurface) -> Option<Window> {
        self.space
            .elements()
            .find(|window| {
                window
                    .toplevel()
                    .is_some_and(|toplevel| toplevel.wl_surface() == surface.wl_surface())
            })
            .cloned()
    }

    pub(crate) fn apply_maximized(&mut self, surface: &ToplevelSurface, enabled: bool) {
        let size = self
            .space
            .outputs()
            .next()
            .and_then(|output| self.space.output_geometry(output))
            .map(|geometry| geometry.size);
        let window = self.window_for_toplevel(surface);
        let id = Self::surface_id(surface.wl_surface());
        let had_saved = self.saved_geometry.contains_key(&id);
        if enabled {
            if let Some(window) = &window {
                self.save_geometry(window);
                self.space.map_element(window.clone(), (0, 0), false);
            }
        } else if had_saved {
            if let Some(window) = &window {
                self.restore_geometry(window);
            }
        }
        surface.with_pending_state(|state| {
            if enabled {
                state.states.set(ToplevelState::Maximized);
                state.states.unset(ToplevelState::Fullscreen);
                state.size = size;
                state.bounds = size;
            } else {
                state.states.unset(ToplevelState::Maximized);
                if !had_saved {
                    state.size = None;
                    state.bounds = None;
                }
            }
        });
        surface.send_configure();
        tracing::info!("xdg maximize={enabled} (restaurado={had_saved})");
    }

    pub(crate) fn apply_fullscreen(
        &mut self,
        surface: &ToplevelSurface,
        enabled: bool,
        has_output: bool,
    ) {
        let size = self
            .space
            .outputs()
            .next()
            .and_then(|output| self.space.output_geometry(output))
            .map(|geometry| geometry.size);
        let window = self.window_for_toplevel(surface);
        let id = Self::surface_id(surface.wl_surface());
        let had_saved = self.saved_geometry.contains_key(&id);
        if enabled {
            if let Some(window) = &window {
                self.save_geometry(window);
            }
        } else if had_saved {
            if let Some(window) = &window {
                self.restore_geometry(window);
            }
        }
        surface.with_pending_state(|state| {
            if enabled {
                state.states.set(ToplevelState::Fullscreen);
                state.states.unset(ToplevelState::Maximized);
                state.size = size;
                if has_output {
                    // O output pedido é o primeiro por enquanto (multi-output em M1-02).
                    state.fullscreen_output = None;
                }
            } else {
                state.states.unset(ToplevelState::Fullscreen);
                if !had_saved {
                    state.size = None;
                }
                state.fullscreen_output = None;
            }
        });
        surface.send_configure();
        tracing::info!("xdg fullscreen={enabled} (restaurado={had_saved})");
    }

    fn unconstrain_popup(&self, popup: &PopupSurface) {
        let Ok(root) = find_popup_root_surface(&PopupKind::Xdg(popup.clone())) else {
            return;
        };
        let Some(window) = self.space.elements().find(|window| {
            window
                .toplevel()
                .is_some_and(|toplevel| toplevel.wl_surface() == &root)
        }) else {
            return;
        };
        let Some(output) = self.space.outputs().next() else {
            return;
        };
        let (Some(output_geo), Some(window_geo)) = (
            self.space.output_geometry(output),
            self.space.element_geometry(window),
        ) else {
            return;
        };

        let mut target = output_geo;
        target.loc -= get_popup_toplevel_coords(&PopupKind::Xdg(popup.clone()));
        target.loc -= window_geo.loc;
        popup.with_pending_state(|state| {
            state.geometry = state.positioner.get_unconstrained_geometry(target);
        });
        if let Err(err) = popup.send_pending_configure() {
            tracing::warn!("falha no configure do popup: {err}");
        }
    }
}
