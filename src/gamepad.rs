//! Cross-platform physical gamepad support powered by `gilrs` (zero unsafe).

use crate::input::JoypadButton;
use gilrs::{Axis, Button, Gilrs};

const AXIS_DEADZONE: f32 = 0.25;

#[derive(Debug, Clone, Copy, Default)]
pub struct PadSnapshot {
    pub buttons: u16,
    pub analog_left: (i16, i16),
    pub analog_right: (i16, i16),
}

pub struct GamepadManager {
    gilrs: Option<Gilrs>,
}

impl GamepadManager {
    pub fn new() -> Self {
        let gilrs = Gilrs::new().ok();
        Self { gilrs }
    }

    pub fn snapshot(&mut self) -> [PadSnapshot; 2] {
        let mut out = [PadSnapshot::default(); 2];
        let Some(gilrs) = self.gilrs.as_mut() else {
            return out;
        };

        while gilrs.next_event().is_some() {}

        for (port, (_id, gp)) in gilrs
            .gamepads()
            .filter(|(_, gp)| gp.is_connected())
            .take(2)
            .enumerate()
        {
            let mut mask = 0u16;
            let checks = [
                (Button::South, JoypadButton::B),
                (Button::East, JoypadButton::A),
                (Button::West, JoypadButton::Y),
                (Button::North, JoypadButton::X),
                (Button::LeftTrigger, JoypadButton::L),
                (Button::RightTrigger, JoypadButton::R),
                (Button::LeftTrigger2, JoypadButton::L2),
                (Button::RightTrigger2, JoypadButton::R2),
                (Button::Select, JoypadButton::Select),
                (Button::Start, JoypadButton::Start),
                (Button::LeftThumb, JoypadButton::L3),
                (Button::RightThumb, JoypadButton::R3),
                (Button::DPadUp, JoypadButton::Up),
                (Button::DPadDown, JoypadButton::Down),
                (Button::DPadLeft, JoypadButton::Left),
                (Button::DPadRight, JoypadButton::Right),
            ];
            for (gbtn, rbtn) in checks {
                if gp.is_pressed(gbtn) {
                    mask |= rbtn.bit();
                }
            }

            let lx = gp.value(Axis::LeftStickX);
            let ly = -gp.value(Axis::LeftStickY);
            let rx = gp.value(Axis::RightStickX);
            let ry = -gp.value(Axis::RightStickY);

            if lx < -AXIS_DEADZONE {
                mask |= JoypadButton::Left.bit();
            } else if lx > AXIS_DEADZONE {
                mask |= JoypadButton::Right.bit();
            }
            if ly < -AXIS_DEADZONE {
                mask |= JoypadButton::Up.bit();
            } else if ly > AXIS_DEADZONE {
                mask |= JoypadButton::Down.bit();
            }

            let to_i16 = |v: f32| -> i16 {
                if v.abs() < AXIS_DEADZONE {
                    0
                } else {
                    (v.clamp(-1.0, 1.0) * 32767.0) as i16
                }
            };

            out[port] = PadSnapshot {
                buttons: mask,
                analog_left: (to_i16(lx), to_i16(ly)),
                analog_right: (to_i16(rx), to_i16(ry)),
            };
        }
        out
    }
}
