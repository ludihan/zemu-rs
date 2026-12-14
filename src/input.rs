use crate::config::KeyBindings;
use crate::gamepad::PadSnapshot;
use crate::libretro::sys::{RETROKMOD_ALT, RETROKMOD_CTRL, RETROKMOD_META, RETROKMOD_SHIFT};
use std::collections::HashSet;
use winit::keyboard::{KeyCode, ModifiersState};

/// RetroPad button IDs (matching libretro.h RETRO_DEVICE_ID_JOYPAD_0..15)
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
    L2 = 12,
    R2 = 13,
    L3 = 14,
    R3 = 15,
}

impl JoypadButton {
    pub const STANDARD_12: [JoypadButton; 12] = [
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

    pub const EXTRA_4: [JoypadButton; 4] = [
        JoypadButton::L2,
        JoypadButton::R2,
        JoypadButton::L3,
        JoypadButton::R3,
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
            JoypadButton::L2 => "L2",
            JoypadButton::R2 => "R2",
            JoypadButton::L3 => "L3",
            JoypadButton::R3 => "R3",
        }
    }

    pub fn bit(&self) -> u16 {
        1u16 << (*self as u32)
    }
}

/// Target button for interactive rebinding in CONFIG -> INPUT.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RebindTarget {
    pub port: u8, // 0 = P1, 1 = P2
    pub button: JoypadButton,
}

/// Complete per-frame input snapshot passed to the libretro core for all device types.
#[derive(Debug, Clone, Default)]
pub struct CoreInputSnapshot {
    /// 16-bit RetroPad masks for ports 0 and 1.
    pub joypad: [u16; 2],
    /// Left and right analog stick axes in `-32767..=32767` for port 0.
    pub analog_left: (i16, i16),
    pub analog_right: (i16, i16),
    /// Relative mouse delta since last frame.
    pub mouse_dx: i16,
    pub mouse_dy: i16,
    pub mouse_left: bool,
    pub mouse_right: bool,
    pub mouse_middle: bool,
    pub mouse_btn4: bool,
    pub mouse_btn5: bool,
    pub mouse_wheel_up: bool,
    pub mouse_wheel_down: bool,
    pub mouse_hwheel_up: bool,
    pub mouse_hwheel_down: bool,
    /// Viewport-normalized pointer / lightgun coordinates (`-32767..=32767`).
    pub pointer_x: i16,
    pub pointer_y: i16,
    pub pointer_in_viewport: bool,
    pub pointer_pressed: bool,
    /// Currently pressed `RETROK_*` keys for `RETRO_DEVICE_KEYBOARD`.
    pub retro_keys: HashSet<u32>,
}

pub struct InputState {
    pressed_keys: HashSet<KeyCode>,
    pub rebinding: Option<RebindTarget>,

    // Mouse / Pointer / Lightgun live state
    mouse_dx_accum: f64,
    mouse_dy_accum: f64,
    last_cursor_pos: Option<(f64, f64)>,
    mouse_left: bool,
    mouse_right: bool,
    mouse_middle: bool,
    mouse_btn4: bool,
    mouse_btn5: bool,
    wheel_up: bool,
    wheel_down: bool,
    hwheel_up: bool,
    hwheel_down: bool,
    pointer_x: i16,
    pointer_y: i16,
    pointer_in_viewport: bool,
}

impl InputState {
    pub fn new() -> Self {
        Self {
            pressed_keys: HashSet::new(),
            rebinding: None,
            mouse_dx_accum: 0.0,
            mouse_dy_accum: 0.0,
            last_cursor_pos: None,
            mouse_left: false,
            mouse_right: false,
            mouse_middle: false,
            mouse_btn4: false,
            mouse_btn5: false,
            wheel_up: false,
            wheel_down: false,
            hwheel_up: false,
            hwheel_down: false,
            pointer_x: 0,
            pointer_y: 0,
            pointer_in_viewport: false,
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
        self.mouse_dx_accum = 0.0;
        self.mouse_dy_accum = 0.0;
        self.last_cursor_pos = None;
        self.mouse_left = false;
        self.mouse_right = false;
        self.mouse_middle = false;
        self.mouse_btn4 = false;
        self.mouse_btn5 = false;
        self.wheel_up = false;
        self.wheel_down = false;
        self.hwheel_up = false;
        self.hwheel_down = false;
    }

    pub fn on_cursor_moved(
        &mut self,
        x: f64,
        y: f64,
        vp_x: usize,
        vp_y: usize,
        vp_w: usize,
        vp_h: usize,
    ) {
        if let Some((lx, ly)) = self.last_cursor_pos {
            self.mouse_dx_accum += x - lx;
            self.mouse_dy_accum += y - ly;
        }
        self.last_cursor_pos = Some((x, y));

        if vp_w > 0 && vp_h > 0 {
            let rx = x - vp_x as f64;
            let ry = y - vp_y as f64;
            let inside = rx >= 0.0 && rx < vp_w as f64 && ry >= 0.0 && ry < vp_h as f64;
            self.pointer_in_viewport = inside;
            let nx = ((rx / vp_w as f64) * 2.0 - 1.0).clamp(-1.0, 1.0);
            let ny = ((ry / vp_h as f64) * 2.0 - 1.0).clamp(-1.0, 1.0);
            self.pointer_x = (nx * 32767.0) as i16;
            self.pointer_y = (ny * 32767.0) as i16;
        } else {
            self.pointer_in_viewport = false;
        }
    }

    pub fn on_mouse_button(&mut self, button: winit::event::MouseButton, pressed: bool) {
        match button {
            winit::event::MouseButton::Left => self.mouse_left = pressed,
            winit::event::MouseButton::Right => self.mouse_right = pressed,
            winit::event::MouseButton::Middle => self.mouse_middle = pressed,
            winit::event::MouseButton::Back => self.mouse_btn4 = pressed,
            winit::event::MouseButton::Forward => self.mouse_btn5 = pressed,
            _ => {}
        }
    }

    pub fn on_mouse_wheel(&mut self, dx: f32, dy: f32) {
        if dy > 0.0 {
            self.wheel_up = true;
        } else if dy < 0.0 {
            self.wheel_down = true;
        }
        if dx > 0.0 {
            self.hwheel_up = true;
        } else if dx < 0.0 {
            self.hwheel_down = true;
        }
    }

    /// Build a full input snapshot for the current frame, merging keyboard/mouse and physical gamepads.
    pub fn take_frame_snapshot(
        &mut self,
        bindings: &KeyBindings,
        pads: [PadSnapshot; 2],
    ) -> CoreInputSnapshot {
        let p1 = self.joypad_mask_p1(bindings) | pads[0].buttons;
        let p2 = self.joypad_mask_p2(bindings) | pads[1].buttons;

        // Mirror P1 D-pad onto left analog stick, or use physical gamepad stick if deflected
        let mut lx: i16 = pads[0].analog_left.0;
        let mut ly: i16 = pads[0].analog_left.1;
        if lx == 0 {
            if (p1 & JoypadButton::Left.bit()) != 0 {
                lx = -32767;
            } else if (p1 & JoypadButton::Right.bit()) != 0 {
                lx = 32767;
            }
        }
        if ly == 0 {
            if (p1 & JoypadButton::Up.bit()) != 0 {
                ly = -32767;
            } else if (p1 & JoypadButton::Down.bit()) != 0 {
                ly = 32767;
            }
        }

        // Right analog stick from physical gamepad or Numpad 4/6/8/2
        let mut rx: i16 = pads[0].analog_right.0;
        let mut ry: i16 = pads[0].analog_right.1;
        if rx == 0 {
            if self.pressed_keys.contains(&KeyCode::Numpad4) {
                rx = -32767;
            } else if self.pressed_keys.contains(&KeyCode::Numpad6) {
                rx = 32767;
            }
        }
        if ry == 0 {
            if self.pressed_keys.contains(&KeyCode::Numpad8) {
                ry = -32767;
            } else if self.pressed_keys.contains(&KeyCode::Numpad2) {
                ry = 32767;
            }
        }

        let retro_keys: HashSet<u32> = self
            .pressed_keys
            .iter()
            .filter_map(|&k| keycode_to_retrok(k))
            .collect();

        let dx = self.mouse_dx_accum.round().clamp(-32767.0, 32767.0) as i16;
        let dy = self.mouse_dy_accum.round().clamp(-32767.0, 32767.0) as i16;
        self.mouse_dx_accum = 0.0;
        self.mouse_dy_accum = 0.0;

        let snap = CoreInputSnapshot {
            joypad: [p1, p2],
            analog_left: (lx, ly),
            analog_right: (rx, ry),
            mouse_dx: dx,
            mouse_dy: dy,
            mouse_left: self.mouse_left,
            mouse_right: self.mouse_right,
            mouse_middle: self.mouse_middle,
            mouse_btn4: self.mouse_btn4,
            mouse_btn5: self.mouse_btn5,
            mouse_wheel_up: self.wheel_up,
            mouse_wheel_down: self.wheel_down,
            mouse_hwheel_up: self.hwheel_up,
            mouse_hwheel_down: self.hwheel_down,
            pointer_x: self.pointer_x,
            pointer_y: self.pointer_y,
            pointer_in_viewport: self.pointer_in_viewport,
            pointer_pressed: self.mouse_left && self.pointer_in_viewport,
            retro_keys,
        };

        self.wheel_up = false;
        self.wheel_down = false;
        self.hwheel_up = false;
        self.hwheel_down = false;
        snap
    }

    fn joypad_mask_p1(&self, bindings: &KeyBindings) -> u16 {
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
            (JoypadButton::L2, &bindings.l2),
            (JoypadButton::R2, &bindings.r2),
            (JoypadButton::L3, &bindings.l3),
            (JoypadButton::R3, &bindings.r3),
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

    fn joypad_mask_p2(&self, bindings: &KeyBindings) -> u16 {
        let mut mask = 0u16;
        let checks = [
            (JoypadButton::Up, &bindings.p2_up),
            (JoypadButton::Down, &bindings.p2_down),
            (JoypadButton::Left, &bindings.p2_left),
            (JoypadButton::Right, &bindings.p2_right),
            (JoypadButton::A, &bindings.p2_a),
            (JoypadButton::B, &bindings.p2_b),
            (JoypadButton::X, &bindings.p2_x),
            (JoypadButton::Y, &bindings.p2_y),
            (JoypadButton::L, &bindings.p2_l),
            (JoypadButton::R, &bindings.p2_r),
            (JoypadButton::Start, &bindings.p2_start),
            (JoypadButton::Select, &bindings.p2_select),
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

    pub fn apply_rebind(
        &mut self,
        code: KeyCode,
        bindings: &mut KeyBindings,
    ) -> Option<RebindTarget> {
        let target = self.rebinding.take()?;
        let name = keycode_to_str(code);
        if target.port == 0 {
            match target.button {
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
                JoypadButton::L2 => bindings.l2 = name,
                JoypadButton::R2 => bindings.r2 = name,
                JoypadButton::L3 => bindings.l3 = name,
                JoypadButton::R3 => bindings.r3 = name,
                JoypadButton::Start => bindings.start = name,
                JoypadButton::Select => bindings.select = name,
            }
        } else {
            match target.button {
                JoypadButton::Up => bindings.p2_up = name,
                JoypadButton::Down => bindings.p2_down = name,
                JoypadButton::Left => bindings.p2_left = name,
                JoypadButton::Right => bindings.p2_right = name,
                JoypadButton::A => bindings.p2_a = name,
                JoypadButton::B => bindings.p2_b = name,
                JoypadButton::X => bindings.p2_x = name,
                JoypadButton::Y => bindings.p2_y = name,
                JoypadButton::L => bindings.p2_l = name,
                JoypadButton::R => bindings.p2_r = name,
                JoypadButton::Start => bindings.p2_start = name,
                JoypadButton::Select => bindings.p2_select = name,
                _ => {}
            }
        }
        Some(target)
    }
}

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
