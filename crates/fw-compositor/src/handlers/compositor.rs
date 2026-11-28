//! Handler de compositor/shm do Spike S1.
//! Adaptado de `smallvil` v0.7.0 (MIT) — ver `THIRD_PARTY_NOTICES.md`.

use smithay::{
    backend::renderer::utils::on_commit_buffer_handler,
    delegate_compositor, delegate_shm,
    reexports::wayland_server::{
        protocol::{wl_buffer, wl_surface::WlSurface},
        Client,
    },
    wayland::{
        buffer::BufferHandler,
        compositor::{
            get_parent, is_sync_subsurface, with_states, BufferAssignment, CompositorClientState,
            CompositorHandler, CompositorState, SurfaceAttributes,
        },
        shm::{ShmHandler, ShmState},
    },
};

use super::{desktop_protocols, xdg_shell};
use crate::{state::ClientState, FwState};

impl CompositorHandler for FwState {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor_state
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        // INVARIANT: todo cliente é inserido com `ClientState::default()` em `FwState::new`.
        &client
            .get_data::<ClientState>()
            .expect("cliente sem ClientState (invariante violado)")
            .compositor_state
    }

    fn commit(&mut self, surface: &WlSurface) {
        // Um buffer commitado pode ter mudado a imagem de qualquer superfície.
        self.needs_redraw = true;
        // `on_commit_buffer_handler` consome o `NewBuffer` do estado atual;
        // capturá-lo antes permite distinguir pintura de commits que só mudam
        // input region/dimensionamento (M5-07).
        let has_new_buffer = with_states(surface, |states| {
            matches!(
                states
                    .cached_state
                    .get::<SurfaceAttributes>()
                    .current()
                    .buffer,
                Some(BufferAssignment::NewBuffer(_))
            )
        });
        on_commit_buffer_handler::<Self>(surface);
        let mut root = surface.clone();
        while let Some(parent) = get_parent(&root) {
            root = parent;
        }
        if self.is_shell_surface(&root) {
            self.note_shell_commit(has_new_buffer);
        }
        if !is_sync_subsurface(surface) {
            if let Some(window) = self
                .space
                .elements()
                .find(|window| window.toplevel().is_some_and(|t| t.wl_surface() == &root))
            {
                window.on_commit();
            }
        }
        xdg_shell::handle_commit(&mut self.popups, &self.space, surface);
        // Layer surfaces podem ter mudado de geometria (ex.: waybar reposicionou).
        for output in self.space.outputs() {
            desktop_protocols::arrange_layers(output);
        }
        desktop_protocols::cleanup_lock_surfaces(self);

        // O configure xdg foi acked; a geometria efetiva muda no commit do buffer.
        if self.resize_acked_surface.as_ref() == Some(surface) {
            self.resize_acked_surface = None;
            if let Some(window) = self.space.elements().find(|window| {
                window
                    .toplevel()
                    .is_some_and(|toplevel| toplevel.wl_surface() == surface)
            }) {
                let size = window.geometry().size;
                tracing::info!("xdg resize aplicado no commit: {}x{}", size.w, size.h);
            }
        }
    }
}

impl BufferHandler for FwState {
    fn buffer_destroyed(&mut self, _buffer: &wl_buffer::WlBuffer) {}
}

impl ShmHandler for FwState {
    fn shm_state(&self) -> &ShmState {
        &self.shm_state
    }
}

delegate_compositor!(FwState);
delegate_shm!(FwState);
