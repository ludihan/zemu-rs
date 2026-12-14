use super::font::{CHAR_H, CHAR_W, draw_text_on_buf, text_width};
use crate::config::GuiOptions;

pub struct Palette {
    pub win_top: u32,
    pub win_bot: u32,
    pub title_top: u32,
    pub title_bot: u32,
    pub title_inactive_top: u32,
    pub title_inactive_bot: u32,
    pub win_hi: u32,
    pub win_lo: u32,
    pub outer_border: u32,
    pub btn_top: u32,
    pub btn_bot: u32,
    pub btn_hover_top: u32,
    pub btn_hover_bot: u32,
    pub btn_active: u32,
    pub input_bg: u32,
    pub list_bg: u32,
    pub list_sel: u32,
    pub text: u32,
    pub text_dim: u32,
    pub text_accent: u32,
    pub text_green: u32,
    pub text_red: u32,
    pub bar_top: u32,
    pub bar_bot: u32,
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
            win_top: rgb(r + 14, g + 16, b + 28),
            win_bot: rgb(r * 3 / 4, g * 3 / 4, b * 4 / 5 + 8),
            title_top: rgb(r + 42, g + 50, b + 82),
            title_bot: rgb(r + 14, g + 18, b + 40),
            title_inactive_top: rgb(r + 18, g + 20, b + 36),
            title_inactive_bot: rgb(r + 4, g + 6, b + 18),
            win_hi: rgb(r + 92, g + 102, b + 132),
            win_lo: rgb(r / 3 + 4, g / 3 + 6, b / 2 + 12),
            outer_border: rgb(r / 6 + 4, g / 6 + 6, b / 5 + 14),
            btn_top: rgb(r + 32, g + 38, b + 60),
            btn_bot: rgb(r + 8, g + 12, b + 28),
            btn_hover_top: rgb(r + 56, g + 68, b + 104),
            btn_hover_bot: rgb(r + 26, g + 34, b + 64),
            btn_active: rgb(r / 2 + 8, g / 2 + 12, b / 2 + 24),
            input_bg: rgb(r / 4 + 4, g / 4 + 6, b / 3 + 12),
            list_bg: rgb(r / 3 + 6, g / 3 + 8, b / 2 + 16),
            list_sel: rgb(r + 56, g + 70, b + 112),
            text: 0x00F0_F4FF,
            text_dim: 0x00A4_B0D8,
            text_accent: 0x00FF_EC78,
            text_green: 0x007C_F496,
            text_red: 0x00FF_7C82,
            bar_top: rgb(r + 28, g + 34, b + 58),
            bar_bot: rgb(r + 6, g + 10, b + 26),
        }
    }
}

#[inline]
fn lerp_color(c0: u32, c1: u32, num: i32, den: i32) -> u32 {
    if den <= 1 {
        return c0;
    }
    let t = num.clamp(0, den) as u32;
    let d = den as u32;
    let inv = d - t;
    let r = ((((c0 >> 16) & 0xFF) * inv) + (((c1 >> 16) & 0xFF) * t)) / d;
    let g = ((((c0 >> 8) & 0xFF) * inv) + (((c1 >> 8) & 0xFF) * t)) / d;
    let b = (((c0 & 0xFF) * inv) + ((c1 & 0xFF) * t)) / d;
    (r << 16) | (g << 8) | b
}

pub struct Canvas<'a> {
    pub buf: &'a mut [u32],
    pub w: usize,
    pub h: usize,
    pub pal: Palette,
    pub transparent: bool,
    pub shadow: bool,
}

impl<'a> Canvas<'a> {
    pub fn new(buf: &'a mut [u32], w: usize, h: usize, opts: &GuiOptions) -> Self {
        Self {
            buf,
            w,
            h,
            pal: Palette::from_options(opts),
            transparent: opts.transparent,
            shadow: opts.shadow,
        }
    }

    #[inline]
    pub fn put_pixel(&mut self, x: i32, y: i32, color: u32) {
        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
            self.buf[y as usize * self.w + x as usize] = color;
        }
    }

    #[inline]
    pub fn blend_pixel(&mut self, x: i32, y: i32, color: u32, alpha_256: u32) {
        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
            let idx = y as usize * self.w + x as usize;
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
        let x1 = (x + w).min(self.w as i32);
        let y1 = (y + h).min(self.h as i32);
        for py in y0..y1 {
            let row = py as usize * self.w;
            for px in x0..x1 {
                self.buf[row + px as usize] = color;
            }
        }
    }

    pub fn fill_rect_alpha(&mut self, x: i32, y: i32, w: i32, h: i32, color: u32, alpha_256: u32) {
        let x0 = x.max(0) as usize;
        let y0 = y.max(0) as usize;
        let x1 = (x + w).min(self.w as i32).max(0) as usize;
        let y1 = (y + h).min(self.h as i32).max(0) as usize;
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let inv = 256 - alpha_256;
        let sr = ((color >> 16) & 0xFF) * alpha_256;
        let sg = ((color >> 8) & 0xFF) * alpha_256;
        let sb = (color & 0xFF) * alpha_256;
        for py in y0..y1 {
            let row = &mut self.buf[py * self.w + x0..py * self.w + x1];
            for px in row.iter_mut() {
                let dst = *px;
                let r = (sr + (((dst >> 16) & 0xFF) * inv)) >> 8;
                let g = (sg + (((dst >> 8) & 0xFF) * inv)) >> 8;
                let b = (sb + ((dst & 0xFF) * inv)) >> 8;
                *px = (r << 16) | (g << 8) | b;
            }
        }
    }

    pub fn fill_vgrad(&mut self, x: i32, y: i32, w: i32, h: i32, top: u32, bot: u32, alpha: u32) {
        if w <= 0 || h <= 0 {
            return;
        }
        let x0 = x.max(0) as usize;
        let x1 = (x + w).min(self.w as i32).max(0) as usize;
        if x0 >= x1 {
            return;
        }
        let den = (h - 1).max(1);
        let inv = 256u32.saturating_sub(alpha);
        for dy in 0..h {
            let py = y + dy;
            if py < 0 || py >= self.h as i32 {
                continue;
            }
            let col = lerp_color(top, bot, dy, den);
            let row = &mut self.buf[py as usize * self.w + x0..py as usize * self.w + x1];
            if alpha >= 256 {
                row.fill(col);
            } else {
                let sr = ((col >> 16) & 0xFF) * alpha;
                let sg = ((col >> 8) & 0xFF) * alpha;
                let sb = (col & 0xFF) * alpha;
                for px in row.iter_mut() {
                    let dst = *px;
                    let r = (sr + (((dst >> 16) & 0xFF) * inv)) >> 8;
                    let g = (sg + (((dst >> 8) & 0xFF) * inv)) >> 8;
                    let b = (sb + ((dst & 0xFF) * inv)) >> 8;
                    *px = (r << 16) | (g << 8) | b;
                }
            }
        }
    }

    pub fn hline(&mut self, x: i32, y: i32, w: i32, color: u32) {
        self.fill_rect(x, y, w, 1, color);
    }

    pub fn vline(&mut self, x: i32, y: i32, h: i32, color: u32) {
        self.fill_rect(x, y, 1, h, color);
    }

    pub fn rect_outline(&mut self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        self.hline(x, y, w, color);
        self.hline(x, y + h - 1, w, color);
        self.vline(x, y, h, color);
        self.vline(x + w - 1, y, h, color);
    }

    pub fn divider(&mut self, x: i32, y: i32, w: i32) {
        self.hline(x, y, w, self.pal.win_lo);
        self.hline(x, y + 1, w, self.pal.win_hi);
    }

    pub fn panel_box(&mut self, x: i32, y: i32, w: i32, h: i32, raised: bool) {
        let alpha = if self.transparent { 222 } else { 256 };
        self.fill_vgrad(x + 1, y + 1, w - 2, h - 2, self.pal.win_top, self.pal.win_bot, alpha);
        self.rect_outline(x, y, w, h, self.pal.outer_border);
        let tl = if raised { self.pal.win_hi } else { self.pal.win_lo };
        let br = if raised { self.pal.win_lo } else { self.pal.win_hi };
        self.hline(x + 1, y + 1, w - 2, tl);
        self.vline(x + 1, y + 1, h - 2, tl);
        self.hline(x + 1, y + h - 2, w - 2, br);
        self.vline(x + w - 2, y + 1, h - 2, br);
    }

    pub fn sunken_box(&mut self, x: i32, y: i32, w: i32, h: i32, fill: u32) {
        let alpha = if self.transparent { 236 } else { 256 };
        self.fill_rect_alpha(x + 1, y + 1, w - 2, h - 2, fill, alpha);
        self.hline(x, y, w, self.pal.outer_border);
        self.vline(x, y, h, self.pal.outer_border);
        self.hline(x + 1, y + 1, w - 2, self.pal.win_lo);
        self.vline(x + 1, y + 1, h - 2, self.pal.win_lo);
        self.hline(x, y + h - 1, w, self.pal.win_hi);
        self.vline(x + w - 1, y, h, self.pal.win_hi);
    }

    pub fn draw_text(&mut self, x: i32, y: i32, text: &str, color: u32) {
        draw_text_on_buf(self.buf, self.w, self.h, x, y, text, color, self.shadow);
    }

    pub fn draw_text_flat(&mut self, x: i32, y: i32, text: &str, color: u32) {
        draw_text_on_buf(self.buf, self.w, self.h, x, y, text, color, false);
    }

    pub fn draw_text_clipped(&mut self, x: i32, y: i32, max_chars: usize, text: &str, color: u32) {
        if text.chars().count() <= max_chars {
            self.draw_text(x, y, text, color);
        } else {
            let truncated: String = text.chars().take(max_chars).collect();
            self.draw_text(x, y, &truncated, color);
        }
    }

    pub fn draw_text_clipped_flat(
        &mut self,
        x: i32,
        y: i32,
        max_chars: usize,
        text: &str,
        color: u32,
    ) {
        if text.chars().count() <= max_chars {
            self.draw_text_flat(x, y, text, color);
        } else {
            let truncated: String = text.chars().take(max_chars).collect();
            self.draw_text_flat(x, y, &truncated, color);
        }
    }

    pub fn draw_window(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        title: &str,
        focused: bool,
        resizable: bool,
    ) {
        if self.shadow {
            self.fill_rect_alpha(x + 4, y + 4, w, h, 0x0000_0000, 96);
            self.fill_rect_alpha(x + 2, y + 2, w, h, 0x0000_0000, 64);
        }
        self.panel_box(x, y, w, h, true);

        let (t_top, t_bot) = if focused {
            (self.pal.title_top, self.pal.title_bot)
        } else {
            (self.pal.title_inactive_top, self.pal.title_inactive_bot)
        };
        self.fill_vgrad(x + 2, y + 2, w - 4, 11, t_top, t_bot, 246);
        self.hline(x + 2, y + 2, w - 4, self.pal.win_hi);
        self.hline(x + 1, y + 13, w - 2, self.pal.outer_border);
        self.hline(x + 2, y + 14, w - 4, self.pal.win_hi);

        let max_title_chars = ((w - 22) / CHAR_W).max(1) as usize;
        let title_col = if focused { self.pal.text } else { self.pal.text_dim };
        self.draw_text_clipped(x + 6, y + 4, max_title_chars, title, title_col);

        // Close button [X] (9x9 with exact 1px symmetric margin around a crisp 5x5 X)
        let cx = x + w - 12;
        let cy = y + 3;
        self.fill_vgrad(cx + 1, cy + 1, 7, 7, self.pal.btn_top, self.pal.btn_bot, 256);
        self.rect_outline(cx, cy, 9, 9, self.pal.outer_border);
        self.hline(cx + 1, cy + 1, 7, self.pal.win_hi);
        self.vline(cx + 1, cy + 1, 7, self.pal.win_hi);
        for i in 0..5 {
            self.put_pixel(cx + 2 + i, cy + 2 + i, self.pal.text);
            self.put_pixel(cx + 6 - i, cy + 2 + i, self.pal.text);
        }

        // Subtle diagonal resize grip in bottom-right corner
        if resizable {
            let rx = x + w - 8;
            let ry = y + h - 8;
            for i in 0..5 {
                self.put_pixel(rx + 5 - i, ry + 1 + i, self.pal.win_hi);
                self.put_pixel(rx + 6 - i, ry + 1 + i, self.pal.win_lo);
            }
            for i in 0..3 {
                self.put_pixel(rx + 5 - i, ry + 3 + i, self.pal.win_hi);
                self.put_pixel(rx + 6 - i, ry + 3 + i, self.pal.win_lo);
            }
        }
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
        if pressed {
            self.fill_rect(x + 1, y + 1, w - 2, h - 2, self.pal.btn_active);
        } else if hovered {
            self.fill_vgrad(
                x + 1,
                y + 1,
                w - 2,
                h - 2,
                self.pal.btn_hover_top,
                self.pal.btn_hover_bot,
                256,
            );
        } else {
            self.fill_vgrad(
                x + 1,
                y + 1,
                w - 2,
                h - 2,
                self.pal.btn_top,
                self.pal.btn_bot,
                256,
            );
        }
        self.rect_outline(x, y, w, h, self.pal.outer_border);
        let tl = if pressed { self.pal.win_lo } else { self.pal.win_hi };
        let br = if pressed { self.pal.win_hi } else { self.pal.win_lo };
        self.hline(x + 1, y + 1, w - 2, tl);
        self.vline(x + 1, y + 1, h - 2, tl);
        self.hline(x + 1, y + h - 2, w - 2, br);
        self.vline(x + w - 2, y + 1, h - 2, br);

        let tw = text_width(label);
        let tx = x + (w - tw) / 2 + if pressed { 1 } else { 0 };
        let ty = y + (h - CHAR_H) / 2 + if pressed { 1 } else { 0 };
        let col = if hovered || pressed {
            self.pal.text_accent
        } else {
            self.pal.text
        };
        self.draw_text(tx, ty, label, col);
    }

    pub fn draw_checkbox(&mut self, x: i32, y: i32, checked: bool, label: &str, hovered: bool) {
        self.sunken_box(x, y, 8, 8, self.pal.input_bg);
        if checked {
            self.draw_text_flat(x + 2, y + 1, "✓", self.pal.text_accent);
        }
        let col = if hovered { self.pal.text_accent } else { self.pal.text };
        self.draw_text(x + 11, y + 1, label, col);
    }

    pub fn draw_slider(&mut self, x: i32, y: i32, w: i32, value: u32, max: u32, bar_color: u32) {
        self.sunken_box(x, y, w, 7, self.pal.input_bg);
        let inner_w = (w - 4).max(1) as u32;
        let fill_w = if max == 0 {
            0
        } else {
            (value.min(max) * inner_w) / max
        };
        if fill_w > 0 {
            self.fill_rect(x + 2, y + 2, fill_w as i32, 3, bar_color);
        }
        let knob_x = (x + 1 + fill_w as i32 - 2).clamp(x, x + w - 5);
        self.fill_vgrad(knob_x + 1, y, 3, 7, self.pal.btn_hover_top, self.pal.btn_bot, 256);
        self.rect_outline(knob_x, y - 1, 5, 9, self.pal.outer_border);
        self.hline(knob_x + 1, y, 3, self.pal.win_hi);
    }

    pub fn draw_progress_bar(&mut self, x: i32, y: i32, w: i32, h: i32, ratio: f32) {
        self.sunken_box(x, y, w, h, self.pal.input_bg);
        let fill_w = ((w - 4) as f32 * ratio.clamp(0.0, 1.0)) as i32;
        if fill_w > 0 {
            self.fill_vgrad(
                x + 2,
                y + 2,
                fill_w,
                h - 4,
                self.pal.text_green,
                0x0034_984C,
                256,
            );
        }
    }

    pub fn draw_scrollbar(
        &mut self,
        x: i32,
        y: i32,
        h: i32,
        scroll: usize,
        visible: usize,
        total: usize,
    ) {
        self.fill_rect(x, y, 6, h, self.pal.input_bg);
        self.vline(x, y, h, self.pal.outer_border);
        if total <= visible || h <= 6 {
            return;
        }
        let track_h = (h - 2) as usize;
        let thumb_h = ((visible * track_h) / total).clamp(6, track_h);
        let max_scroll = total - visible;
        let thumb_y = ((scroll.min(max_scroll) * (track_h - thumb_h)) / max_scroll.max(1)) as i32;
        self.fill_vgrad(
            x + 1,
            y + 1 + thumb_y,
            4,
            thumb_h as i32,
            self.pal.btn_hover_top,
            self.pal.btn_bot,
            256,
        );
        self.hline(x + 1, y + 1 + thumb_y, 4, self.pal.win_hi);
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
        self.sunken_box(x, y, w, 11, self.pal.input_bg);
        if focused {
            self.rect_outline(x, y, w, 11, self.pal.text_accent);
        }
        let max_chars = ((w - 8) / CHAR_W).max(1) as usize;
        let display: String = if text.chars().count() > max_chars {
            text.chars()
                .skip(text.chars().count() - max_chars)
                .collect()
        } else {
            text.to_string()
        };
        self.draw_text_flat(x + 4, y + 3, &display, self.pal.text);
        if focused && blink {
            let cx = x + 4 + (display.chars().count() as i32) * CHAR_W;
            if cx < x + w - 4 {
                self.fill_rect(cx, y + 2, 2, 7, self.pal.text_accent);
            }
        }
    }

    /// Sleek 8x11 warm-shaded retro arrowhead pointer with smooth 2:1 tapered base.
    pub fn draw_cursor(&mut self, mx: i32, my: i32) {
        const CURSOR: [&str; 11] = [
            "X.......",
            "XX......",
            "XHX.....",
            "XHHX....",
            "XHMMX...",
            "XHMMDX..",
            "XHMMMDX.",
            "XHMMMDDX",
            "XHMMDXX.",
            "XHMXX...",
            "XX......",
        ];
        if self.shadow {
            for (ry, row) in CURSOR.iter().enumerate() {
                for (rx, ch) in row.chars().enumerate() {
                    if ch != '.' {
                        self.blend_pixel(mx + rx as i32 + 1, my + ry as i32 + 1, 0x0000_0000, 92);
                    }
                }
            }
        }
        for (ry, row) in CURSOR.iter().enumerate() {
            for (rx, ch) in row.chars().enumerate() {
                let px = mx + rx as i32;
                let py = my + ry as i32;
                match ch {
                    'X' => self.put_pixel(px, py, 0x0024_0C10),
                    'H' => self.put_pixel(px, py, 0x00FF_F4E0),
                    'M' => self.put_pixel(px, py, 0x00FF_A876),
                    'D' => self.put_pixel(px, py, 0x00E0_5848),
                    _ => {}
                }
            }
        }
    }
}

pub fn point_in(px: i32, py: i32, x: i32, y: i32, w: i32, h: i32) -> bool {
    px >= x && px < x + w && py >= y && py < y + h
}
