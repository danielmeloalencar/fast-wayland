//! Delegates de protocolo do Spike S1.
//! Adaptado de `smallvil` v0.7.0 (MIT) — ver `THIRD_PARTY_NOTICES.md`.

mod compositor;
mod xdg_shell;

use smithay::{
    delegate_cursor_shape, delegate_data_device, delegate_output, delegate_seat,
    input::{pointer::CursorImageStatus, Seat, SeatHandler, SeatState},
    reexports::wayland_server::{protocol::wl_surface::WlSurface, Resource},
    wayland::{
        output::OutputHandler,
        selection::data_device::{
            set_data_device_focus, ClientDndGrabHandler, DataDeviceHandler, DataDeviceState,
            ServerDndGrabHandler,
        },
        selection::SelectionHandler,
        tablet_manager::TabletSeatHandler,
    },
};

use crate::FwState;

impl SeatHandler for FwState {
    type KeyboardFocus = WlSurface;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;

    fn seat_state(&mut self) -> &mut SeatState<Self> {
        &mut self.seat_state
    }

    fn cursor_image(&mut self, _seat: &Seat<Self>, image: CursorImageStatus) {
        tracing::debug!("cursor do seat: {image:?}");
        self.cursor_image = image;
    }

    fn focus_changed(&mut self, seat: &Seat<Self>, focused: Option<&WlSurface>) {
        let dh = &self.display_handle;
        let client = focused.and_then(|surface| dh.get_client(surface.id()).ok());
        set_data_device_focus(dh, seat, client);
    }
}

delegate_seat!(FwState);

// Exigido pelo `Dispatch<WpCursorShapeDeviceV1, ...>` do Smithay.
impl TabletSeatHandler for FwState {}
delegate_cursor_shape!(FwState);

impl SelectionHandler for FwState {
    type SelectionUserData = ();
}

impl DataDeviceHandler for FwState {
    fn data_device_state(&self) -> &DataDeviceState {
        &self.data_device_state
    }
}

impl ClientDndGrabHandler for FwState {}
impl ServerDndGrabHandler for FwState {}

delegate_data_device!(FwState);

impl OutputHandler for FwState {}
delegate_output!(FwState);
