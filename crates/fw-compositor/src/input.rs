//! Encaminhamento de input do winit para o seat do Spike S1.
//! Adaptado de `smallvil` v0.7.0 (MIT) — ver `THIRD_PARTY_NOTICES.md`.

use std::collections::HashSet;

use smithay::{
    backend::input::{
        AbsolutePositionEvent, Axis, AxisSource, ButtonState, Event, InputBackend, InputEvent,
        KeyState, KeyboardKeyEvent, PointerAxisEvent, PointerButtonEvent, PointerMotionEvent,
    },
    input::{
        keyboard::FilterResult,
        pointer::{AxisFrame, ButtonEvent, MotionEvent, RelativeMotionEvent},
    },
    utils::SERIAL_COUNTER,
};

use crate::{keybinds, FwState};

/// Keycodes do Smithay são evdev + 8 (ver `smithay::backend::input::Keycode`).
/// evdev `KEY_F2` = 60 → 68.
const KEY_MOVE: u32 = 68;

const KEY_ESC: u32 = 9;
const KEY_CTRL: [u32; 2] = [37, 105];
const KEY_ALT: [u32; 2] = [64, 108];
const KEY_SHIFT: [u32; 2] = [50, 62];

/// `Ctrl+Alt+Shift+Esc` — saída de emergência exigida antes de testar DRM/KMS.
fn is_emergency_combo(keys: &HashSet<u32>) -> bool {
    keys.contains(&KEY_ESC)
        && KEY_CTRL.iter().any(|key| keys.contains(key))
        && KEY_ALT.iter().any(|key| keys.contains(key))
        && KEY_SHIFT.iter().any(|key| keys.contains(key))
}

impl FwState {
    // Espelha o `process_input_event` do smallvil v0.7.0; manter as quatro
    // categorias de evento juntas facilita a comparação com a referência.
    #[allow(clippy::too_many_lines, clippy::cast_possible_truncation)]
    pub fn process_input_event<I: InputBackend>(&mut self, event: InputEvent<I>) {
        // Qualquer evento de input reinicia os timers de `ext-idle-notify` (M1-08).
        if !matches!(
            event,
            InputEvent::DeviceAdded { .. } | InputEvent::DeviceRemoved { .. }
        ) {
            self.notify_activity();
            // Movimento do cursor, foco e realimentação mudam a cena (M1-10).
            self.needs_redraw = true;
        }
        match event {
            InputEvent::Keyboard { event, .. } => {
                let serial = SERIAL_COUNTER.next_serial();
                self.last_input_serial = Some(serial);
                let time = Event::time_msec(&event);
                let raw_key = event.key_code();
                let key_code: u32 = raw_key.into();
                let state = event.state();
                let was_pressed = self.pressed_keys.contains(&key_code);

                if state == KeyState::Pressed {
                    self.pressed_keys.insert(key_code);
                } else {
                    self.pressed_keys.remove(&key_code);
                }

                if is_emergency_combo(&self.pressed_keys) {
                    tracing::warn!("atalho Ctrl+Alt+Shift+Esc: encerrando compositor");
                    self.loop_signal.stop();
                    return;
                }

                // Atalhos globais são interceptados ANTES do seat (M2-05):
                // funcionam com app focado e mesmo com o shell travado.
                if state == KeyState::Pressed && !was_pressed {
                    let modifiers = keybinds::Modifiers::from_pressed(&self.pressed_keys);
                    if self.handle_keybind(key_code, modifiers) {
                        return;
                    }
                }

                if let Some(keyboard) = self.seat.get_keyboard() {
                    keyboard.input::<(), _>(self, raw_key, state, serial, time, |_, _, _| {
                        FilterResult::Forward
                    });
                }
                // O compositor é a autoridade do movimento: F2 move a primeira janela.
                if key_code == KEY_MOVE && state == KeyState::Pressed {
                    self.move_first_window(40, 30);
                }
            }
            InputEvent::PointerMotionAbsolute { event, .. } => {
                let Some(output) = self.space.outputs().next() else {
                    return;
                };
                let Some(output_geo) = self.space.output_geometry(output) else {
                    return;
                };
                let pos = event.position_transformed(output_geo.size) + output_geo.loc.to_f64();
                let serial = SERIAL_COUNTER.next_serial();
                if let Some(pointer) = self.seat.get_pointer() {
                    let under = self.surface_under_with_holes(pos);
                    pointer.motion(
                        self,
                        under,
                        &MotionEvent {
                            location: pos,
                            serial,
                            time: event.time_msec(),
                        },
                    );
                    pointer.frame(self);
                    self.update_csd_drag(pos);
                    if self.grab.is_some() {
                        self.update_grab(pos);
                    }
                }
            }
            InputEvent::PointerButton { event, .. } => {
                let serial = SERIAL_COUNTER.next_serial();
                self.last_input_serial = Some(serial);
                let button = event.button_code();
                let button_state = event.state();

                if button_state == ButtonState::Released {
                    self.cancel_csd_drag();
                    if self.grab.is_some() {
                        self.end_grab();
                    }
                }
                if button_state == ButtonState::Pressed
                    && self.grab.is_none()
                    && self
                        .seat
                        .get_pointer()
                        .is_some_and(|pointer| !pointer.is_grabbed())
                {
                    let under = self.seat.get_pointer().and_then(|pointer| {
                        self.window_under_with_holes(pointer.current_location())
                    });
                    if let Some(window) = under {
                        // Apps CSD não pedem xdg_toplevel.move neste ambiente;
                        // armar o arrasto na faixa do headerbar dá o mesmo grabbed.
                        if button == 0x110 {
                            let location = self
                                .seat
                                .get_pointer()
                                .map(|pointer| pointer.current_location())
                                .unwrap_or_default();
                            self.arm_csd_drag(&window, location);
                        }
                        self.focus_window(&window, serial);
                    } else {
                        self.clear_focus(serial);
                    }
                }

                if let Some(pointer) = self.seat.get_pointer() {
                    pointer.button(
                        self,
                        &ButtonEvent {
                            button,
                            state: button_state,
                            serial,
                            time: event.time_msec(),
                        },
                    );
                    pointer.frame(self);
                }
            }
            InputEvent::PointerAxis { event, .. } => {
                let source = event.source();
                let horizontal_amount = event.amount(Axis::Horizontal).unwrap_or_else(|| {
                    event.amount_v120(Axis::Horizontal).unwrap_or(0.0) * 15.0 / 120.0
                });
                let vertical_amount = event.amount(Axis::Vertical).unwrap_or_else(|| {
                    event.amount_v120(Axis::Vertical).unwrap_or(0.0) * 15.0 / 120.0
                });
                let horizontal_discrete = event.amount_v120(Axis::Horizontal);
                let vertical_discrete = event.amount_v120(Axis::Vertical);

                let mut frame = AxisFrame::new(event.time_msec()).source(source);
                if horizontal_amount != 0.0 {
                    frame = frame.value(Axis::Horizontal, horizontal_amount);
                    if let Some(discrete) = horizontal_discrete {
                        frame = frame.v120(Axis::Horizontal, discrete as i32);
                    }
                }
                if vertical_amount != 0.0 {
                    frame = frame.value(Axis::Vertical, vertical_amount);
                    if let Some(discrete) = vertical_discrete {
                        frame = frame.v120(Axis::Vertical, discrete as i32);
                    }
                }
                if source == AxisSource::Finger {
                    if event.amount(Axis::Horizontal) == Some(0.0) {
                        frame = frame.stop(Axis::Horizontal);
                    }
                    if event.amount(Axis::Vertical) == Some(0.0) {
                        frame = frame.stop(Axis::Vertical);
                    }
                }
                if let Some(pointer) = self.seat.get_pointer() {
                    pointer.axis(self, frame);
                    pointer.frame(self);
                }
            }
            InputEvent::PointerMotion { event, .. } => {
                // Movimento relativo (libinput/DRM): o Smithay converte para o
                // espaço do cliente e entrega aos objects wp_relative_pointer.
                let Some(pointer) = self.seat.get_pointer() else {
                    return;
                };
                let motion = RelativeMotionEvent {
                    delta: event.delta(),
                    delta_unaccel: event.delta_unaccel(),
                    utime: event.time(),
                };
                let under = self.surface_under_with_holes(pointer.current_location());
                pointer.relative_motion(self, under, &motion);
                pointer.frame(self);
                let location = pointer.current_location();
                let moved = location + event.delta();
                self.update_csd_drag(moved);
                if self.grab.is_some() {
                    self.update_grab(moved);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emergency_combo_requires_all_modifiers() {
        let mut keys = HashSet::new();
        keys.insert(KEY_ESC);
        keys.insert(37); // KEY_LEFTCTRL + 8
        keys.insert(64); // KEY_LEFTALT + 8
        assert!(!is_emergency_combo(&keys)); // falta Shift
        keys.insert(50); // KEY_LEFTSHIFT + 8
        assert!(is_emergency_combo(&keys));
        keys.remove(&64);
        assert!(!is_emergency_combo(&keys)); // falta Alt
    }
}
