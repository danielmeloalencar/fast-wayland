//! Handlers de clipboard, primary selection e drag-and-drop (M1-06).
//! O estado real das seleções fica no `SeatData` do Smithay; aqui apenas
//! observamos os pedidos e servimos os dados publicados pelo compositor.

use std::{fs::File, io::Write, os::unix::io::OwnedFd};

use smithay::{
    delegate_primary_selection,
    input::Seat,
    reexports::wayland_server::protocol::{
        wl_data_device_manager::DndAction, wl_data_source::WlDataSource,
    },
    wayland::selection::{
        data_device::{
            with_source_metadata, ClientDndGrabHandler, DataDeviceHandler, DataDeviceState,
            ServerDndGrabHandler,
        },
        primary_selection::{PrimarySelectionHandler, PrimarySelectionState},
        SelectionHandler, SelectionSource, SelectionTarget,
    },
};

use crate::FwState;

fn write_payload(fd: OwnedFd, payload: &str) {
    let mut file = File::from(fd);
    if let Err(err) = file
        .write_all(payload.as_bytes())
        .and_then(|()| file.flush())
    {
        tracing::warn!("falha ao escrever dados de seleção: {err}");
    }
}

impl SelectionHandler for FwState {
    type SelectionUserData = String;

    fn new_selection(
        &mut self,
        ty: SelectionTarget,
        source: Option<SelectionSource>,
        _seat: Seat<Self>,
    ) {
        if let Some(source) = source {
            tracing::info!(
                "seleção {:?} oferecida por cliente: {:?}",
                ty,
                source.mime_types()
            );
        } else {
            tracing::info!("seleção {:?} limpa", ty);
        }
    }

    fn send_selection(
        &mut self,
        ty: SelectionTarget,
        mime_type: String,
        fd: OwnedFd,
        _seat: Seat<Self>,
        user_data: &Self::SelectionUserData,
    ) {
        tracing::info!("servindo seleção {:?} ({mime_type}): {user_data:?}", ty);
        write_payload(fd, user_data);
    }
}

impl DataDeviceHandler for FwState {
    fn data_device_state(&self) -> &DataDeviceState {
        &self.data_device_state
    }
}

impl PrimarySelectionHandler for FwState {
    fn primary_selection_state(&self) -> &PrimarySelectionState {
        &self.primary_selection_state
    }
}

delegate_primary_selection!(FwState);

impl ClientDndGrabHandler for FwState {
    fn started(
        &mut self,
        source: Option<WlDataSource>,
        _icon: Option<smithay::reexports::wayland_server::protocol::wl_surface::WlSurface>,
        _seat: Seat<Self>,
    ) {
        let mimes = source.and_then(|source| {
            with_source_metadata(&source, |metadata| metadata.mime_types.clone()).ok()
        });
        tracing::info!("DnD de cliente iniciado: {mimes:?}");
    }

    fn dropped(
        &mut self,
        target: Option<smithay::reexports::wayland_server::protocol::wl_surface::WlSurface>,
        validated: bool,
        _seat: Seat<Self>,
    ) {
        tracing::info!(
            "DnD de cliente solto: alvo={} validado={validated}",
            target.is_some()
        );
    }
}

impl ServerDndGrabHandler for FwState {
    fn accept(&mut self, mime_type: Option<String>, _seat: Seat<Self>) {
        tracing::info!("DnD do compositor aceito: {mime_type:?}");
    }

    fn action(&mut self, action: DndAction, _seat: Seat<Self>) {
        tracing::info!("DnD do compositor: ação {action:?}");
    }

    fn dropped(&mut self, _seat: Seat<Self>) {
        tracing::info!("DnD do compositor solto");
    }

    fn cancelled(&mut self, _seat: Seat<Self>) {
        tracing::info!("DnD do compositor cancelado");
    }

    fn send(&mut self, mime_type: String, fd: OwnedFd, _seat: Seat<Self>) {
        tracing::info!("servindo DnD do compositor ({mime_type})");
        let payload = self.dnd_payload.clone();
        write_payload(fd, &payload);
    }

    fn finished(&mut self, _seat: Seat<Self>) {
        tracing::info!("DnD do compositor finalizado");
    }
}

impl FwState {
    /// Publica clipboard e primary fornecidos pelo próprio compositor.
    pub fn publish_test_selections(&mut self) {
        let mimes = vec![
            "text/plain;charset=utf-8".to_owned(),
            "UTF8_STRING".to_owned(),
        ];
        let dh = self.display_handle.clone();
        smithay::wayland::selection::data_device::set_data_device_selection(
            &dh,
            &self.seat,
            mimes.clone(),
            "fast-wayland clipboard".to_owned(),
        );
        smithay::wayland::selection::primary_selection::set_primary_selection(
            &dh,
            &self.seat,
            mimes,
            "fast-wayland primary".to_owned(),
        );
        tracing::info!("clipboard e primary publicados pelo compositor");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Read, os::unix::net::UnixStream};

    #[test]
    fn payload_is_written_to_the_offer_fd() {
        let (mut reader, writer) = UnixStream::pair().unwrap();
        write_payload(OwnedFd::from(writer), "payload de teste");
        let mut content = String::new();
        reader.read_to_string(&mut content).unwrap();
        assert_eq!(content, "payload de teste");
    }
}
