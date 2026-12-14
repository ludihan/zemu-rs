use crate::config::KeyBindings;
use std::collections::HashSet;
use winit::keyboard::KeyCode;

/// RetroPad button IDs (matching libretro.h RETRO_DEVICE_ID_JOYPAD_*)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum JoypadButton {
    B = 0,
    Y = 1,
    Select = 2,
    Start = 3,
    Up = 4,
    Down = 5,
    Left = 6,
    Right = 7,
    A = 8,
    X = 9,
    L = 10,
    R = 11,
}

impl JoypadButton {
    pub const ALL: [JoypadButton; 12] = [
        JoypadButton::Up,
        JoypadButton::Down,
        JoypadButton::Left,
        JoypadButton::Right,
        JoypadButton::Start,
        JoypadButton::Select,
        JoypadButton::A,
        JoypadButton::B,
        JoypadButton::X,
        JoypadButton::Y,
        JoypadButton::L,
        JoypadButton::R,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            JoypadButton::Up => "UP",
            JoypadButton::Down => "DOWN",
            JoypadButton::Left => "LEFT",
            JoypadButton::Right => "RIGHT",
            JoypadButton::Start => "START",
            JoypadButton::Select => "SELECT",
            JoypadButton::A => "A",
            JoypadButton::B => "B",
            JoypadButton::X => "X",
            JoypadButton::Y => "Y",
            JoypadButton::L => "L",
            JoypadButton::R => "R",
        }
    }

    pub fn bit(&self) -> u16 {
        1u16 << (*self as u32)
    }
}

pub struct InputState {
    pressed_keys: HashSet<KeyCode>,
    pub rebinding: Option<JoypadButton>,
}

impl InputState {
    pub fn new() -> Self {
        Self {
            pressed_keys: HashSet::new(),
            rebinding: None,
        }
    }

    pub fn set_key(&mut self, code: KeyCode, pressed: bool) {
        if pressed {
            self.pressed_keys.insert(code);
        } else {
            self.pressed_keys.remove(&code);
        }
    }

    pub fn clear(&mut self) {
        self.pressed_keys.clear();
    }

    pub fn is_pressed(&self, code: KeyCode) -> bool {
        self.pressed_keys.contains(&code)
    }

    pub fn joypad_mask(&self, bindings: &KeyBindings) -> u16 {
        let mut mask = 0u16;
        let checks = [
            (JoypadButton::Up, &bindings.up),
            (JoypadButton::Down, &bindings.down),
            (JoypadButton::Left, &bindings.left),
            (JoypadButton::Right, &bindings.right),
            (JoypadButton::A, &bindings.a),
            (JoypadButton::B, &bindings.b),
            (JoypadButton::X, &bindings.x),
            (JoypadButton::Y, &bindings.y),
            (JoypadButton::L, &bindings.l),
            (JoypadButton::R, &bindings.r),
            (JoypadButton::Start, &bindings.start),
            (JoypadButton::Select, &bindings.select),
        ];
        for (btn, name) in checks {
            if let Some(code) = str_to_keycode(name) {
                if self.pressed_keys.contains(&code) {
                    mask |= btn.bit();
                }
            }
        }
        mask
    }

    pub fn apply_rebind(&mut self, code: KeyCode, bindings: &mut KeyBindings) -> Option<JoypadButton> {
        let btn = self.rebinding.take()?;
        let name = keycode_to_str(code);
        match btn {
            JoypadButton::Up => bindings.up = name,
            JoypadButton::Down => bindings.down = name,
            JoypadButton::Left => bindings.left = name,
            JoypadButton::Right => bindings.right = name,
            JoypadButton::A => bindings.a = name,
            JoypadButton::B => bindings.b = name,
            JoypadButton::X => bindings.x = name,
            JoypadButton::Y => bindings.y = name,
            JoypadButton::L => bindings.l = name,
            JoypadButton::R => bindings.r = name,
            JoypadButton::Start => bindings.start = name,
            JoypadButton::Select => bindings.select = name,
        }
        Some(btn)
    }
}

pub fn binding_for(bindings: &KeyBindings, btn: JoypadButton) -> &str {
    match btn {
        JoypadButton::Up => &bindings.up,
        JoypadButton::Down => &bindings.down,
        JoypadButton::Left => &bindings.left,
        JoypadButton::Right => &bindings.right,
        JoypadButton::A => &bindings.a,
        JoypadButton::B => &bindings.b,
        JoypadButton::X => &bindings.x,
        JoypadButton::Y => &bindings.y,
        JoypadButton::L => &bindings.l,
        JoypadButton::R => &bindings.r,
        JoypadButton::Start => &bindings.start,
        JoypadButton::Select => &bindings.select,
    }
}

pub fn short_key_label(name: &str) -> String {
    match name {
        "ArrowUp" => "UP".into(),
        "ArrowDown" => "DOWN".into(),
        "ArrowLeft" => "LEFT".into(),
        "ArrowRight" => "RIGHT".into(),
        "Enter" => "ENTER".into(),
        "ShiftRight" => "RSHIFT".into(),
        "ShiftLeft" => "LSHIFT".into(),
        "ControlLeft" => "LCTRL".into(),
        "ControlRight" => "RCTRL".into(),
        "AltLeft" => "LALT".into(),
        "AltRight" => "RALT".into(),
        "Space" => "SPACE".into(),
        "Backspace" => "BKSP".into(),
        "Tab" => "TAB".into(),
        other => {
            if let Some(rest) = other.strip_prefix("Key") {
                rest.to_uppercase()
            } else if let Some(rest) = other.strip_prefix("Digit") {
                rest.to_string()
            } else {
                other.to_uppercase()
            }
        }
    }
}

pub fn keycode_to_str(code: KeyCode) -> String {
    format!("{:?}", code)
}

pub fn str_to_keycode(name: &str) -> Option<KeyCode> {
    use KeyCode::*;
    Some(match name {
        "ArrowUp" => ArrowUp,
        "ArrowDown" => ArrowDown,
        "ArrowLeft" => ArrowLeft,
        "ArrowRight" => ArrowRight,
        "Enter" => Enter,
        "NumpadEnter" => NumpadEnter,
        "Space" => Space,
        "ShiftLeft" => ShiftLeft,
        "ShiftRight" => ShiftRight,
        "ControlLeft" => ControlLeft,
        "ControlRight" => ControlRight,
        "AltLeft" => AltLeft,
        "AltRight" => AltRight,
        "Backspace" => Backspace,
        "Tab" => Tab,
        "KeyA" => KeyA,
        "KeyB" => KeyB,
        "KeyC" => KeyC,
        "KeyD" => KeyD,
        "KeyE" => KeyE,
        "KeyF" => KeyF,
        "KeyG" => KeyG,
        "KeyH" => KeyH,
        "KeyI" => KeyI,
        "KeyJ" => KeyJ,
        "KeyK" => KeyK,
        "KeyL" => KeyL,
        "KeyM" => KeyM,
        "KeyN" => KeyN,
        "KeyO" => KeyO,
        "KeyP" => KeyP,
        "KeyQ" => KeyQ,
        "KeyR" => KeyR,
        "KeyS" => KeyS,
        "KeyT" => KeyT,
        "KeyU" => KeyU,
        "KeyV" => KeyV,
        "KeyW" => KeyW,
        "KeyX" => KeyX,
        "KeyY" => KeyY,
        "KeyZ" => KeyZ,
        "Digit0" => Digit0,
        "Digit1" => Digit1,
        "Digit2" => Digit2,
        "Digit3" => Digit3,
        "Digit4" => Digit4,
        "Digit5" => Digit5,
        "Digit6" => Digit6,
        "Digit7" => Digit7,
        "Digit8" => Digit8,
        "Digit9" => Digit9,
        "Comma" => Comma,
        "Period" => Period,
        "Slash" => Slash,
        "Semicolon" => Semicolon,
        "Quote" => Quote,
        "BracketLeft" => BracketLeft,
        "BracketRight" => BracketRight,
        "Minus" => Minus,
        "Equal" => Equal,
        "Backquote" => Backquote,
        "Numpad0" => Numpad0,
        "Numpad1" => Numpad1,
        "Numpad2" => Numpad2,
        "Numpad3" => Numpad3,
        "Numpad4" => Numpad4,
        "Numpad5" => Numpad5,
        "Numpad6" => Numpad6,
        "Numpad7" => Numpad7,
        "Numpad8" => Numpad8,
        "Numpad9" => Numpad9,
        _ => return None,
    })
}
