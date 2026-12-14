use super::JoypadButton;
use crate::config::KeyBindings;
use crate::libretro::sys::*;
use winit::keyboard::{KeyCode, ModifiersState};

pub fn binding_for(bindings: &KeyBindings, port: u8, btn: JoypadButton) -> &str {
    if port == 0 {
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
            JoypadButton::L2 => &bindings.l2,
            JoypadButton::R2 => &bindings.r2,
            JoypadButton::L3 => &bindings.l3,
            JoypadButton::R3 => &bindings.r3,
            JoypadButton::Start => &bindings.start,
            JoypadButton::Select => &bindings.select,
        }
    } else {
        match btn {
            JoypadButton::Up => &bindings.p2_up,
            JoypadButton::Down => &bindings.p2_down,
            JoypadButton::Left => &bindings.p2_left,
            JoypadButton::Right => &bindings.p2_right,
            JoypadButton::A => &bindings.p2_a,
            JoypadButton::B => &bindings.p2_b,
            JoypadButton::X => &bindings.p2_x,
            JoypadButton::Y => &bindings.p2_y,
            JoypadButton::L => &bindings.p2_l,
            JoypadButton::R => &bindings.p2_r,
            JoypadButton::Start => &bindings.p2_start,
            JoypadButton::Select => &bindings.p2_select,
            _ => "",
        }
    }
}

pub fn modifiers_to_retro(m: ModifiersState) -> u16 {
    let mut out = 0u16;
    if m.shift_key() {
        out |= RETROKMOD_SHIFT;
    }
    if m.control_key() {
        out |= RETROKMOD_CTRL;
    }
    if m.alt_key() {
        out |= RETROKMOD_ALT;
    }
    if m.super_key() {
        out |= RETROKMOD_META;
    }
    out
}

/// Map `winit::keyboard::KeyCode` to libretro `RETROK_*` values (matching `libretro.h`).
pub fn keycode_to_retrok(code: KeyCode) -> Option<u32> {
    use KeyCode::*;
    Some(match code {
        Backspace => 8,
        Tab => 9,
        Enter => 13,
        Pause => 19,
        Escape => 27,
        Space => 32,
        Quote => 39,
        Comma => 44,
        Minus => 45,
        Period => 46,
        Slash => 47,
        Digit0 => 48,
        Digit1 => 49,
        Digit2 => 50,
        Digit3 => 51,
        Digit4 => 52,
        Digit5 => 53,
        Digit6 => 54,
        Digit7 => 55,
        Digit8 => 56,
        Digit9 => 57,
        Semicolon => 59,
        Equal => 61,
        BracketLeft => 91,
        Backslash => 92,
        BracketRight => 93,
        Backquote => 96,
        KeyA => 97,
        KeyB => 98,
        KeyC => 99,
        KeyD => 100,
        KeyE => 101,
        KeyF => 102,
        KeyG => 103,
        KeyH => 104,
        KeyI => 105,
        KeyJ => 106,
        KeyK => 107,
        KeyL => 108,
        KeyM => 109,
        KeyN => 110,
        KeyO => 111,
        KeyP => 112,
        KeyQ => 113,
        KeyR => 114,
        KeyS => 115,
        KeyT => 116,
        KeyU => 117,
        KeyV => 118,
        KeyW => 119,
        KeyX => 120,
        KeyY => 121,
        KeyZ => 122,
        Delete => 127,
        Numpad0 => 256,
        Numpad1 => 257,
        Numpad2 => 258,
        Numpad3 => 259,
        Numpad4 => 260,
        Numpad5 => 261,
        Numpad6 => 262,
        Numpad7 => 263,
        Numpad8 => 264,
        Numpad9 => 265,
        NumpadDecimal => 266,
        NumpadDivide => 267,
        NumpadMultiply => 268,
        NumpadSubtract => 269,
        NumpadAdd => 270,
        NumpadEnter => 271,
        NumpadEqual => 272,
        ArrowUp => 273,
        ArrowDown => 274,
        ArrowRight => 275,
        ArrowLeft => 276,
        Insert => 277,
        Home => 278,
        End => 279,
        PageUp => 280,
        PageDown => 281,
        F1 => 282,
        F2 => 283,
        F3 => 284,
        F4 => 285,
        F5 => 286,
        F6 => 287,
        F7 => 288,
        F8 => 289,
        F9 => 290,
        F10 => 291,
        F11 => 292,
        F12 => 293,
        NumLock => 300,
        CapsLock => 301,
        ScrollLock => 302,
        ShiftRight => 303,
        ShiftLeft => 304,
        ControlRight => 305,
        ControlLeft => 306,
        AltRight => 307,
        AltLeft => 308,
        SuperRight => 309,
        SuperLeft => 310,
        PrintScreen => 316,
        _ => return None,
    })
}

pub fn short_key_label(name: &str) -> String {
    match name {
        "ArrowUp" => "UP".into(),
        "ArrowDown" => "DOWN".into(),
        "ArrowLeft" => "LEFT".into(),
        "ArrowRight" => "RIGHT".into(),
        "Enter" => "RET".into(),
        "NumpadEnter" => "KPENT".into(),
        "ShiftRight" => "RSH".into(),
        "ShiftLeft" => "LSH".into(),
        "ControlLeft" => "LCT".into(),
        "ControlRight" => "RCT".into(),
        "AltLeft" => "LALT".into(),
        "AltRight" => "RALT".into(),
        "Space" => "SPC".into(),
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
