//! Delegates de protocolo do Spike S1.
//! Adaptado de `smallvil` v0.7.0 (MIT) — ver `THIRD_PARTY_NOTICES.md`.

mod compositor;
mod xdg_shell;

use smithay::{
    delegate_cursor_shape, delegate_data_device, delegate_output, delegate_pointer_constraints,
    delegate_relative_pointer, delegate_seat, delegate_xdg_activation,
    input::{
        pointer::{CursorImageStatus, PointerHandle},
        Seat, SeatHandler, SeatState,
    },
    reexports::wayland_server::{protocol::wl_surface::WlSurface, Resource},
    utils::{Logical, Point, SERIAL_COUNTER},
    wayland::{
        output::OutputHandler,
        pointer_constraints::{with_pointer_constraint, PointerConstraintsHandler},
        selection::data_device::{
            set_data_device_focus, ClientDndGrabHandler, DataDeviceHandler, DataDeviceState,
            ServerDndGrabHandler,
        },
        selection::SelectionHandler,
        tablet_manager::TabletSeatHandler,
        xdg_activation::{
            XdgActivationHandler, XdgActivationState, XdgActivationToken, XdgActivationTokenData,
        },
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

impl XdgActivationHandler for FwState {
    fn activation_state(&mut self) -> &mut XdgActivationState {
        &mut self.activation_state
    }

    fn request_activation(
        &mut self,
        token: XdgActivationToken,
        token_data: XdgActivationTokenData,
        surface: WlSurface,
    ) {
        let recent = token_data.timestamp.elapsed().as_secs() < 10;
        let serial_ok = match token_data.serial {
            Some((serial, _)) => self
                .last_input_serial
                .is_some_and(|last| serial.is_no_older_than(&last)),
            None => true,
        };
        if recent && serial_ok {
            let window = self
                .space
                .elements()
                .find(|window| {
                    window
                        .toplevel()
                        .is_some_and(|toplevel| toplevel.wl_surface() == &surface)
                })
                .cloned();
            if let Some(window) = window {
                tracing::info!(
                    "xdg-activation: ativando {:?} (token {:?})",
                    surface,
                    token.as_str()
                );
                self.focus_window(&window, SERIAL_COUNTER.next_serial());
            } else {
                tracing::warn!("xdg-activation: superfície desconhecida");
            }
        } else {
            tracing::warn!("xdg-activation recusado (token antigo ou serial inválido)");
        }
        // Token é de uso único.
        self.activation_state.remove_token(&token);
    }
}

delegate_xdg_activation!(FwState);

impl PointerConstraintsHandler for FwState {
    fn new_constraint(&mut self, surface: &WlSurface, pointer: &PointerHandle<Self>) {
        let focused = self
            .seat
            .get_keyboard()
            .and_then(|keyboard| keyboard.current_focus());
        with_pointer_constraint(surface, pointer, |constraint| {
            if let Some(constraint) = constraint {
                if focused.as_ref() == Some(surface) {
                    constraint.activate();
                    tracing::info!("pointer constraint ativada em {surface:?}");
                } else {
                    tracing::debug!("pointer constraint pendente até o foco");
                }
            }
        });
    }

    fn cursor_position_hint(
        &mut self,
        _surface: &WlSurface,
        _pointer: &PointerHandle<Self>,
        location: Point<f64, Logical>,
    ) {
        tracing::debug!("cursor position hint: {location:?}");
    }
}

delegate_pointer_constraints!(FwState);
delegate_relative_pointer!(FwState);
