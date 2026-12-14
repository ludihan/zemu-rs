use super::effects::{GUI_H, GUI_W};
use super::font::{CHAR_H, CHAR_W, draw_text_on_buf, text_width};
use crate::config::GuiOptions;

pub struct Palette {
    pub win_bg: u32,
    pub win_title: u32,
    pub win_hi: u32,
    pub win_lo: u32,
    pub win_border: u32,
    pub btn_bg: u32,
    pub btn_hover: u32,
    pub btn_active: u32,
    pub input_bg: u32,
    pub list_bg: u32,
    pub list_sel: u32,
    pub text: u32,
    pub text_dim: u32,
    pub text_accent: u32,
    pub text_green: u32,
    pub text_red: u32,
    pub bar_bg: u32,
}

impl Palette {
    pub fn from_options(opts: &GuiOptions) -> Self {
        let r = (opts.win_r as u32) * 8;
        let g = (opts.win_g as u32) * 8;
        let b = (opts.win_b as u32) * 8;
        let rgb = |rr: u32, gg: u32, bb: u32| -> u32 {
            (rr.min(255) << 16) | (gg.min(255) << 8) | bb.min(255)
        };
        Self {
            win_bg: rgb(r, g, b),
            win_title: rgb(r + 28, g + 34, b + 64),
            win_hi: rgb(r + 72, g + 78, b + 108),
            win_lo: rgb(r / 2, g / 2, b / 2),
            win_border: rgb(r / 3, g / 3, b / 3),
            btn_bg: rgb(r + 18, g + 22, b + 36),
            btn_hover: rgb(r + 42, g + 48, b + 72),
            btn_active: rgb(r / 2 + 12, g / 2 + 16, b / 2 + 28),
            input_bg: rgb(r / 3 + 4, g / 3 + 4, b / 3 + 12),
            list_bg: rgb(r / 2, g / 2, b / 2 + 10),
            list_sel: rgb(r + 58, g + 68, b + 100),
            text: 0x00EC_F0FF,
            text_dim: 0x00A0_A8C8,
            text_accent: 0x00FF_E868,
            text_green: 0x0078_F088,
            text_red: 0x00FF_7878,
            bar_bg: rgb(r + 16, g + 18, b + 32),
        }
    }
}

pub struct Canvas<'a> {
    pub buf: &'a mut [u32],
    pub pal: Palette,
    pub transparent: bool,
    pub shadow: bool,
}

impl<'a> Canvas<'a> {
    pub fn new(buf: &'a mut [u32], opts: &GuiOptions) -> Self {
        Self {
            buf,
            pal: Palette::from_options(opts),
            transparent: opts.transparent,
            shadow: opts.shadow,
        }
    }

    #[inline]
    pub fn put_pixel(&mut self, x: i32, y: i32, color: u32) {
        if x >= 0 && y >= 0 && (x as usize) < GUI_W && (y as usize) < GUI_H {
            self.buf[y as usize * GUI_W + x as usize] = color;
        }
    }

    #[inline]
    pub fn blend_pixel(&mut self, x: i32, y: i32, color: u32, alpha_256: u32) {
        if x >= 0 && y >= 0 && (x as usize) < GUI_W && (y as usize) < GUI_H {
            let idx = y as usize * GUI_W + x as usize;
            let dst = self.buf[idx];
            let inv = 256 - alpha_256;
            let r = ((((color >> 16) & 0xFF) * alpha_256) + (((dst >> 16) & 0xFF) * inv)) >> 8;
            let g = ((((color >> 8) & 0xFF) * alpha_256) + (((dst >> 8) & 0xFF) * inv)) >> 8;
            let b = (((color & 0xFF) * alpha_256) + ((dst & 0xFF) * inv)) >> 8;
            self.buf[idx] = (r << 16) | (g << 8) | b;
        }
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w).min(GUI_W as i32);
        let y1 = (y + h).min(GUI_H as i32);
        for py in y0..y1 {
            let row = py as usize * GUI_W;
            for px in x0..x1 {
                self.buf[row + px as usize] = color;
            }
        }
    }

    pub fn fill_rect_alpha(&mut self, x: i32, y: i32, w: i32, h: i32, color: u32, alpha_256: u32) {
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w).min(GUI_W as i32);
        let y1 = (y + h).min(GUI_H as i32);
        for py in y0..y1 {
            for px in x0..x1 {
                self.blend_pixel(px, py, color, alpha_256);
            }
        }
    }

    pub fn hline(&mut self, x: i32, y: i32, w: i32, color: u32) {
        self.fill_rect(x, y, w, 1, color);
    }

    pub fn vline(&mut self, x: i32, y: i32, h: i32, color: u32) {
        self.fill_rect(x, y, 1, h, color);
    }

    pub fn bevel_box(&mut self, x: i32, y: i32, w: i32, h: i32, fill: u32, raised: bool) {
        if self.transparent {
            self.fill_rect_alpha(x, y, w, h, fill, 212);
        } else {
            self.fill_rect(x, y, w, h, fill);
        }
        let tl = if raised { self.pal.win_hi } else { self.pal.win_lo };
        let br = if raised { self.pal.win_lo } else { self.pal.win_hi };
        self.hline(x, y, w, tl);
        self.vline(x, y, h, tl);
        self.hline(x, y + h - 1, w, br);
        self.vline(x + w - 1, y, h, br);
    }

    pub fn sunken_box(&mut self, x: i32, y: i32, w: i32, h: i32, fill: u32) {
        self.fill_rect(x, y, w, h, fill);
        self.hline(x, y, w, self.pal.win_border);
        self.vline(x, y, h, self.pal.win_border);
        self.hline(x, y + h - 1, w, self.pal.win_hi);
        self.vline(x + w - 1, y, h, self.pal.win_hi);
    }

    pub fn draw_text(&mut self, x: i32, y: i32, text: &str, color: u32) {
        draw_text_on_buf(self.buf, GUI_W, GUI_H, x, y, text, color, self.shadow);
    }

    pub fn draw_text_clipped(&mut self, x: i32, y: i32, max_chars: usize, text: &str, color: u32) {
        if text.chars().count() <= max_chars {
            self.draw_text(x, y, text, color);
        } else {
            let truncated: String = text.chars().take(max_chars).collect();
            self.draw_text(x, y, &truncated, color);
        }
    }

    pub fn draw_window(&mut self, x: i32, y: i32, w: i32, h: i32, title: &str) {
        // Drop shadow
        if self.shadow {
            self.fill_rect_alpha(x + 4, y + 4, w, h, 0x0000_0000, 128);
        }
        // Body
        self.bevel_box(x, y, w, h, self.pal.win_bg, true);
        // Title bar (11px high)
        self.fill_rect(x + 1, y + 1, w - 2, 10, self.pal.win_title);
        self.hline(x + 1, y + 11, w - 2, self.pal.win_lo);
        self.draw_text(x + 4, y + 3, title, self.pal.text);
        // Close button [X]
        let cx = x + w - 11;
        let cy = y + 2;
        self.bevel_box(cx, cy, 9, 8, self.pal.btn_bg, true);
        self.draw_text(cx + 2, cy + 2, "X", self.pal.text);
    }

    pub fn draw_button(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        label: &str,
        hovered: bool,
        pressed: bool,
    ) {
        let bg = if pressed {
            self.pal.btn_active
        } else if hovered {
            self.pal.btn_hover
        } else {
            self.pal.btn_bg
        };
        self.bevel_box(x, y, w, h, bg, !pressed);
        let tw = text_width(label);
        let tx = x + (w - tw) / 2 + if pressed { 1 } else { 0 };
        let ty = y + (h - CHAR_H) / 2 + if pressed { 1 } else { 0 };
        let col = if hovered { self.pal.text_accent } else { self.pal.text };
        self.draw_text(tx, ty, label, col);
    }

    pub fn draw_checkbox(&mut self, x: i32, y: i32, checked: bool, label: &str, hovered: bool) {
        self.sunken_box(x, y, 7, 7, self.pal.input_bg);
        if checked {
            self.fill_rect(x + 2, y + 2, 3, 3, self.pal.text_accent);
        }
        let col = if hovered { self.pal.text_accent } else { self.pal.text };
        self.draw_text(x + 10, y + 1, label, col);
    }

    pub fn draw_slider(&mut self, x: i32, y: i32, w: i32, value: u32, max: u32, bar_color: u32) {
        self.sunken_box(x, y, w, 7, self.pal.input_bg);
        let inner_w = (w - 2).max(1) as u32;
        let fill_w = if max == 0 {
            0
        } else {
            (value.min(max) * inner_w) / max
        };
        if fill_w > 0 {
            self.fill_rect(x + 1, y + 1, fill_w as i32, 5, bar_color);
        }
        let knob_x = x + 1 + fill_w as i32 - 2;
        self.bevel_box(knob_x.clamp(x, x + w - 4), y - 1, 4, 9, self.pal.btn_hover, true);
    }

    pub fn draw_progress_bar(&mut self, x: i32, y: i32, w: i32, h: i32, ratio: f32) {
        self.sunken_box(x, y, w, h, self.pal.input_bg);
        let fill_w = ((w - 2) as f32 * ratio.clamp(0.0, 1.0)) as i32;
        if fill_w > 0 {
            self.fill_rect(x + 1, y + 1, fill_w, h - 2, self.pal.text_green);
        }
    }

    pub fn draw_text_input(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        text: &str,
        focused: bool,
        blink: bool,
    ) {
        self.sunken_box(x, y, w, 10, self.pal.input_bg);
        let max_chars = ((w - 6) / CHAR_W).max(1) as usize;
        let display: String = if text.chars().count() > max_chars {
            text.chars()
                .skip(text.chars().count() - max_chars)
                .collect()
        } else {
            text.to_string()
        };
        self.draw_text(x + 3, y + 3, &display, self.pal.text);
        if focused && blink {
            let cx = x + 3 + (display.chars().count() as i32) * CHAR_W;
            if cx < x + w - 3 {
                self.fill_rect(cx, y + 2, 4, 6, self.pal.text_accent);
            }
        }
    }

    /// Classic pixel-art arrow mouse cursor with shadow.
    pub fn draw_cursor(&mut self, mx: i32, my: i32) {
        const CURSOR: [&str; 11] = [
            "X..........",
            "XX.........",
            "XOX........",
            "XOOX.......",
            "XOOOX......",
            "XOOOOX.....",
            "XOOOOOX....",
            "XOOXXXX....",
            "XOX.XOX....",
            "XX...XOX...",
            "X....XX....",
        ];
        for (ry, row) in CURSOR.iter().enumerate() {
            for (rx, ch) in row.chars().enumerate() {
                if ch == '.' {
                    continue;
                }
                let px = mx + rx as i32;
                let py = my + ry as i32;
                if self.shadow {
                    self.blend_pixel(px + 2, py + 2, 0x0000_0000, 128);
                }
            }
        }
        for (ry, row) in CURSOR.iter().enumerate() {
            for (rx, ch) in row.chars().enumerate() {
                let px = mx + rx as i32;
                let py = my + ry as i32;
                match ch {
                    'X' => self.put_pixel(px, py, 0x0010_1424),
                    'O' => self.put_pixel(px, py, 0x00F8_FAFF),
                    _ => {}
                }
            }
        }
    }
}

pub fn point_in(px: i32, py: i32, x: i32, y: i32, w: i32, h: i32) -> bool {
    px >= x && px < x + w && py >= y && py < y + h
}
