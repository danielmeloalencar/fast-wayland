//! Handler xdg-shell do Spike S1.
//! Adaptado de `smallvil` v0.7.0 (MIT) — ver `THIRD_PARTY_NOTICES.md`.
//! Movimentação por arrasto do cliente (`move_request`/`resize_request`) fica para M5-02;
//! neste spike o movimento é programático (`FwState::move_first_window`).

use smithay::{
    delegate_xdg_shell,
    desktop::{
        find_popup_root_surface, get_popup_toplevel_coords, PopupKind, PopupManager, Space, Window,
    },
    reexports::wayland_server::protocol::{wl_seat, wl_surface::WlSurface},
    utils::Serial,
    wayland::{
        compositor::with_states,
        shell::xdg::{
            PopupSurface, PositionerState, ToplevelSurface, XdgShellHandler, XdgShellState,
            XdgToplevelSurfaceData,
        },
    },
};

use crate::{state::SHELL_APP_ID, FwState};

impl XdgShellHandler for FwState {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell_state
    }

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        let app_id = with_states(surface.wl_surface(), |states| {
            states
                .data_map
                .get::<XdgToplevelSurfaceData>()
                .and_then(|data| data.lock().ok().and_then(|guard| guard.app_id.clone()))
        })
        .unwrap_or_default();
        // Clientes em cascata para o teste de oclusão com 3 janelas sobrepostas.
        let privileged = app_id == SHELL_APP_ID;
        let location = if privileged {
            (0, 0)
        } else {
            let index = i32::try_from(self.client_count).unwrap_or(0);
            self.client_count += 1;
            (200 + index * 40, 200 + index * 30)
        };
        let window = Window::new_wayland_window(surface);
        self.space.map_element(window.clone(), location, false);
        if privileged {
            self.shell_window = Some(window);
            tracing::info!("xdg_toplevel privilegiado (shell host): {app_id}");
        } else {
            tracing::info!("novo xdg_toplevel mapeado: {app_id} em {location:?}");
        }
    }

    fn new_popup(&mut self, surface: PopupSurface, _positioner: PositionerState) {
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
        surface.send_repositioned(token);
    }

    fn move_request(&mut self, _surface: ToplevelSurface, _seat: wl_seat::WlSeat, _serial: Serial) {
        tracing::debug!("move_request ignorado no Spike S1 (movimento é via código)");
    }

    fn resize_request(
        &mut self,
        _surface: ToplevelSurface,
        _seat: wl_seat::WlSeat,
        _serial: Serial,
        _edges: smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::ResizeEdge,
    ) {
        tracing::debug!("resize_request ignorado no Spike S1");
    }

    fn app_id_changed(&mut self, surface: ToplevelSurface) {
        let app_id = with_states(surface.wl_surface(), |states| {
            states
                .data_map
                .get::<XdgToplevelSurfaceData>()
                .and_then(|data| data.lock().ok().and_then(|guard| guard.app_id.clone()))
        })
        .unwrap_or_default();
        if app_id == SHELL_APP_ID {
            let found = self
                .space
                .elements()
                .find(|window| {
                    window
                        .toplevel()
                        .is_some_and(|toplevel| toplevel.wl_surface() == surface.wl_surface())
                })
                .cloned();
            if let Some(window) = found {
                self.space.map_element(window.clone(), (0, 0), false);
                self.space.raise_element(&window, false);
                self.shell_window = Some(window);
                tracing::info!("app_id_changed: shell host privilegiado detectado ({app_id})");
            }
        }
    }

    fn grab(&mut self, _surface: PopupSurface, _seat: wl_seat::WlSeat, _serial: Serial) {}
}

delegate_xdg_shell!(FwState);

/// Chamado em `WlSurface::commit`: envia o configure inicial e trata popups.
pub fn handle_commit(popups: &mut PopupManager, space: &Space<Window>, surface: &WlSurface) {
    if let Some(window) = space
        .elements()
        .find(|window| {
            window
                .toplevel()
                .is_some_and(|toplevel| toplevel.wl_surface() == surface)
        })
        .cloned()
    {
        let initial_configure_sent = with_states(surface, |states| {
            states
                .data_map
                .get::<XdgToplevelSurfaceData>()
                .is_some_and(|data| data.lock().is_ok_and(|guard| guard.initial_configure_sent))
        });
        if !initial_configure_sent {
            if let Some(toplevel) = window.toplevel() {
                toplevel.send_configure();
            }
        }
    }

    popups.commit(surface);
    if let Some(PopupKind::Xdg(popup)) = popups.find_popup(surface) {
        if !popup.is_initial_configure_sent() {
            if let Err(err) = popup.send_configure() {
                tracing::warn!("falha no configure inicial do popup: {err}");
            }
        }
    }
}

impl FwState {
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
    }
}
