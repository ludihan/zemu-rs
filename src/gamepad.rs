//! Cross-platform physical gamepad support + force-feedback rumble powered by `gilrs` (zero unsafe).

use crate::input::JoypadButton;
use gilrs::ff::{BaseEffect, BaseEffectType, Effect, EffectBuilder, Replay, Ticks};
use gilrs::{Axis, Button, EventType, Gilrs};

const AXIS_DEADZONE: f32 = 0.25;

#[derive(Debug, Clone, Copy, Default)]
pub struct PadSnapshot {
    pub buttons: u16,
    pub analog_left: (i16, i16),
    pub analog_right: (i16, i16),
}

pub struct GamepadManager {
    gilrs: Option<Gilrs>,
    active_effects: [Option<Effect>; 2],
    mappings: [Vec<(Button, JoypadButton)>; 2],
}

fn default_button_map() -> Vec<(Button, JoypadButton)> {
    vec![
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
    ]
}

impl GamepadManager {
    pub fn new() -> Self {
        let gilrs = Gilrs::new().ok();
        Self {
            gilrs,
            active_effects: [None, None],
            mappings: [default_button_map(), default_button_map()],
        }
    }

    /// Rebind a physical gamepad button to a RetroPad button on the given port (0 or 1).
    pub fn rebind_button(&mut self, port: usize, phys: Button, target: JoypadButton) {
        if port >= 2 {
            return;
        }
        let map = &mut self.mappings[port];
        map.retain(|&(p, r)| r != target && p != phys);
        map.push((phys, target));
    }

    /// Poll for a freshly pressed physical gamepad button (used by `CONFIG -> INPUT` rebind modal).
    pub fn poll_pressed_button(&mut self) -> Option<Button> {
        let gilrs = self.gilrs.as_mut()?;
        while let Some(ev) = gilrs.next_event() {
            if let EventType::ButtonPressed(btn, _) = ev.event {
                return Some(btn);
            }
        }
        None
    }

    /// Apply libretro strong/weak rumble motors via `gilrs` force feedback.
    pub fn set_rumble(&mut self, port: usize, strong: u16, weak: u16) {
        if port >= 2 {
            return;
        }
        let Some(gilrs) = self.gilrs.as_mut() else {
            return;
        };
        let gp_id = gilrs
            .gamepads()
            .filter(|(_, gp)| gp.is_connected())
            .nth(port)
            .filter(|(_, gp)| gp.is_ff_supported())
            .map(|(id, _)| id);

        let Some(id) = gp_id else {
            return;
        };

        // Stop previous effect
        if let Some(prev) = self.active_effects[port].take() {
            let _ = prev.stop();
        }
        if strong == 0 && weak == 0 {
            return;
        }

        let duration = Ticks::from_ms(250);
        let mut builder = EffectBuilder::new();
        if strong > 0 {
            builder.add_effect(BaseEffect {
                kind: BaseEffectType::Strong { magnitude: strong },
                scheduling: Replay {
                    play_for: duration,
                    ..Default::default()
                },
                ..Default::default()
            });
        }
        if weak > 0 {
            builder.add_effect(BaseEffect {
                kind: BaseEffectType::Weak { magnitude: weak },
                scheduling: Replay {
                    play_for: duration,
                    ..Default::default()
                },
                ..Default::default()
            });
        }
        if let Ok(effect) = builder.gamepads(&[id]).finish(gilrs) {
            let _ = effect.play();
            self.active_effects[port] = Some(effect);
        }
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
            for &(gbtn, rbtn) in &self.mappings[port] {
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
