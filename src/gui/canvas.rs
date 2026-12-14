use super::font::{CHAR_H, CHAR_W, draw_text_on_buf, text_width};
use crate::config::GuiOptions;

pub struct Palette {
    pub win_bg: u32,
    pub title_bg: u32,
    pub title_inactive: u32,
    pub win_hi: u32,
    pub win_hi2: u32,
    pub win_lo: u32,
    pub win_lo2: u32,
    pub outer_border: u32,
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
    pub bar_top: u32,
    pub bar_bot: u32,
    pub btn_hover_top: u32,
    pub btn_hover_bot: u32,
}

impl Palette {
    pub fn from_options(opts: &GuiOptions) -> Self {
        let wr = (opts.win_r as u32) * 8;
        let wg = (opts.win_g as u32) * 8;
        let wb = (opts.win_b as u32) * 8;

        let tr = (opts.title_r as u32) * 8;
        let tg = (opts.title_g as u32) * 8;
        let tb = (opts.title_b as u32) * 8;

        let rgb = |rr: u32, gg: u32, bb: u32| -> u32 {
            (rr.min(255) << 16) | (gg.min(255) << 8) | bb.min(255)
        };

        let win_bg = rgb(wr, wg, wb);
        let bar = rgb(wr + 8, wg + 8, wb + 12);
        let hov = rgb(wr + 36, wg + 40, wb + 48);

        Self {
            win_bg,
            title_bg: rgb(tr, tg, tb),
            title_inactive: rgb(tr / 2 + 12, tg / 2 + 12, tb / 2 + 24),
            win_hi: rgb(wr + 68, wg + 68, wb + 64),
            win_hi2: rgb(wr + 36, wg + 36, wb + 32),
            win_lo: rgb(wr / 2, wg / 2, wb / 2),
            win_lo2: rgb(wr / 4, wg / 4, wb / 3),
            outer_border: rgb(wr / 5, wg / 5, wb / 4),
            btn_bg: rgb(wr + 16, wg + 16, wb + 16),
            btn_hover: hov,
            btn_active: rgb(wr * 3 / 4, wg * 3 / 4, wb * 3 / 4),
            input_bg: rgb(wr / 5, wg / 5, wb / 4 + 8),
            list_bg: rgb(wr / 5, wg / 5, wb / 3 + 10),
            list_sel: rgb(tr + 16, tg + 28, tb),
            text: 0x00FF_FFFF,
            text_dim: 0x00B8_C0E8,
            text_accent: 0x00FF_F060,
            text_green: 0x0060_F860,
            text_red: 0x00FF_6868,
            bar_top: bar,
            bar_bot: bar,
            btn_hover_top: hov,
            btn_hover_bot: hov,
        }
    }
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
        let x0 = x.max(0) as usize;
        let y0 = y.max(0) as usize;
        let x1 = (x + w).min(self.w as i32).max(0) as usize;
        let y1 = (y + h).min(self.h as i32).max(0) as usize;
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        for py in y0..y1 {
            self.buf[py * self.w + x0..py * self.w + x1].fill(color);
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

    pub fn fill_vgrad(&mut self, x: i32, y: i32, w: i32, h: i32, top: u32, _bot: u32, alpha: u32) {
        if alpha >= 256 {
            self.fill_rect(x, y, w, h, top);
        } else {
            self.fill_rect_alpha(x, y, w, h, top, alpha);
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

    /// Authentic matte 16-bit beveled panel with classic 2px stepped highlight/shadow edges.
    pub fn panel_box(&mut self, x: i32, y: i32, w: i32, h: i32, raised: bool) {
        if self.transparent {
            self.fill_rect_alpha(x, y, w, h, self.pal.win_bg, 214);
        } else {
            self.fill_rect(x, y, w, h, self.pal.win_bg);
        }
        let (tl1, tl2, br1, br2) = if raised {
            (self.pal.win_hi, self.pal.win_hi2, self.pal.win_lo2, self.pal.win_lo)
        } else {
            (self.pal.win_lo2, self.pal.win_lo, self.pal.win_hi, self.pal.win_hi2)
        };
        // Outer 1px bevel
        self.hline(x, y, w, tl1);
        self.vline(x, y, h, tl1);
        self.hline(x, y + h - 1, w, br1);
        self.vline(x + w - 1, y, h, br1);
        // Inner 1px bevel
        if w > 3 && h > 3 {
            self.hline(x + 1, y + 1, w - 2, tl2);
            self.vline(x + 1, y + 1, h - 2, tl2);
            self.hline(x + 1, y + h - 2, w - 2, br2);
            self.vline(x + w - 2, y + 1, h - 2, br2);
        }
    }

    pub fn sunken_box(&mut self, x: i32, y: i32, w: i32, h: i32, fill: u32) {
        if self.transparent {
            self.fill_rect_alpha(x + 1, y + 1, w - 2, h - 2, fill, 232);
        } else {
            self.fill_rect(x + 1, y + 1, w - 2, h - 2, fill);
        }
        self.hline(x, y, w, self.pal.win_lo2);
        self.vline(x, y, h, self.pal.win_lo2);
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
        // Classic crisp translucent drop shadow offset (+6, +6)
        if self.shadow {
            self.fill_rect_alpha(x + 6, y + 6, w, h, 0x0000_0000, 118);
        }
        // Matte classic beveled body
        self.panel_box(x, y, w, h, true);

        // Classic solid Title bar using Title RGB (default 0, 10, 31)
        let title_col = if focused {
            self.pal.title_bg
        } else {
            self.pal.title_inactive
        };
        self.fill_rect(x + 2, y + 2, w - 4, 11, title_col);
        self.hline(x + 2, y + 13, w - 4, self.pal.win_lo2);

        let max_title_chars = ((w - 22) / CHAR_W).max(1) as usize;
        let text_col = if focused { self.pal.text } else { self.pal.text_dim };
        self.draw_text_clipped(x + 6, y + 4, max_title_chars, title, text_col);

        // Centered 9x9 [X] close button with classic 1px bevel (exact 1px margin around 5x5 X)
        let cx = x + w - 12;
        let cy = y + 3;
        self.fill_rect(cx, cy, 9, 9, self.pal.btn_bg);
        self.hline(cx, cy, 9, self.pal.win_hi);
        self.vline(cx, cy, 9, self.pal.win_hi);
        self.hline(cx, cy + 8, 9, self.pal.win_lo2);
        self.vline(cx + 8, cy, 9, self.pal.win_lo2);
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
                self.put_pixel(rx + 6 - i, ry + 1 + i, self.pal.win_lo2);
            }
            for i in 0..3 {
                self.put_pixel(rx + 5 - i, ry + 3 + i, self.pal.win_hi);
                self.put_pixel(rx + 6 - i, ry + 3 + i, self.pal.win_lo2);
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
        let bg = if pressed {
            self.pal.btn_active
        } else if hovered {
            self.pal.btn_hover
        } else {
            self.pal.btn_bg
        };
        self.fill_rect(x, y, w, h, bg);
        let tl = if pressed { self.pal.win_lo2 } else { self.pal.win_hi };
        let br = if pressed { self.pal.win_hi } else { self.pal.win_lo2 };
        self.hline(x, y, w, tl);
        self.vline(x, y, h, tl);
        self.hline(x, y + h - 1, w, br);
        self.vline(x + w - 1, y, h, br);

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
        self.sunken_box(x, y, 7, 7, self.pal.input_bg);
        if checked {
            // Classic crisp 3x3 solid white/yellow check square inside recessed box
            self.fill_rect(x + 2, y + 2, 3, 3, self.pal.text);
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
        let knob_x = (x + 1 + fill_w as i32 - 2).clamp(x, x + w - 4);
        self.fill_rect(knob_x, y - 1, 4, 9, self.pal.btn_bg);
        self.hline(knob_x, y - 1, 4, self.pal.win_hi);
        self.vline(knob_x, y - 1, 9, self.pal.win_hi);
        self.hline(knob_x, y + 7, 4, self.pal.win_lo2);
        self.vline(knob_x + 3, y - 1, 9, self.pal.win_lo2);
    }

    pub fn draw_progress_bar(&mut self, x: i32, y: i32, w: i32, h: i32, ratio: f32) {
        self.sunken_box(x, y, w, h, self.pal.input_bg);
        let fill_w = ((w - 2) as f32 * ratio.clamp(0.0, 1.0)) as i32;
        if fill_w > 0 {
            self.fill_rect(x + 1, y + 1, fill_w, h - 2, self.pal.text_green);
        }
    }

    pub const SCROLLBAR_W: i32 = 10;

    /// Draw a 10px-wide classic scrollbar with clickable ▲/▼ buttons and draggable thumb.
    /// Returns `Some(new_scroll)` if the user interacted with it.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_scrollbar(
        &mut self,
        x: i32,
        y: i32,
        h: i32,
        scroll: usize,
        visible: usize,
        total: usize,
        mx: i32,
        my: i32,
        mouse_clicked: bool,
        mouse_down: bool,
        interactive: bool,
    ) -> Option<usize> {
        let w = Self::SCROLLBAR_W;
        let btn_h = 9;
        let max_scroll = total.saturating_sub(visible);

        // Sunken track background
        self.fill_rect(x, y, w, h, self.pal.input_bg);
        self.vline(x, y, h, self.pal.win_lo2);

        let mut new_scroll: Option<usize> = None;

        if h >= btn_h * 2 + 4 {
            let up_hov = interactive && point_in(mx, my, x, y, w, btn_h);
            let dn_y = y + h - btn_h;
            let dn_hov = interactive && point_in(mx, my, x, dn_y, w, btn_h);

            // Up arrow button
            let up_bg = if up_hov { self.pal.btn_hover } else { self.pal.btn_bg };
            self.fill_rect(x + 1, y, w - 1, btn_h, up_bg);
            self.hline(x + 1, y, w - 1, self.pal.win_hi);
            self.vline(x + 1, y, btn_h, self.pal.win_hi);
            self.hline(x + 1, y + btn_h - 1, w - 1, self.pal.win_lo2);
            self.vline(x + w - 1, y, btn_h, self.pal.win_lo2);
            // Crisp ▲ glyph
            self.put_pixel(x + 5, y + 3, self.pal.text);
            self.hline(x + 4, y + 4, 3, self.pal.text);
            self.hline(x + 3, y + 5, 5, self.pal.text);

            // Down arrow button
            let dn_bg = if dn_hov { self.pal.btn_hover } else { self.pal.btn_bg };
            self.fill_rect(x + 1, dn_y, w - 1, btn_h, dn_bg);
            self.hline(x + 1, dn_y, w - 1, self.pal.win_hi);
            self.vline(x + 1, dn_y, btn_h, self.pal.win_hi);
            self.hline(x + 1, dn_y + btn_h - 1, w - 1, self.pal.win_lo2);
            self.vline(x + w - 1, dn_y, btn_h, self.pal.win_lo2);
            // Crisp ▼ glyph
            self.hline(x + 3, dn_y + 3, 5, self.pal.text);
            self.hline(x + 4, dn_y + 4, 3, self.pal.text);
            self.put_pixel(x + 5, dn_y + 5, self.pal.text);

            if up_hov && mouse_clicked && max_scroll > 0 {
                new_scroll = Some(scroll.saturating_sub(3));
            } else if dn_hov && mouse_clicked && max_scroll > 0 {
                new_scroll = Some((scroll + 3).min(max_scroll));
            }

            if max_scroll > 0 {
                let track_y = y + btn_h;
                let track_h = (h - btn_h * 2).max(1) as usize;
                let thumb_h = ((visible * track_h) / total).clamp(10, track_h);
                let movable = track_h.saturating_sub(thumb_h);

                if interactive
                    && mouse_down
                    && point_in(mx, my, x, track_y, w, track_h as i32)
                    && movable > 0
                {
                    let rel = (my - track_y - (thumb_h as i32 / 2)).clamp(0, movable as i32) as usize;
                    let mapped = (rel * max_scroll + movable / 2) / movable;
                    new_scroll = Some(mapped.min(max_scroll));
                }

                let cur_scroll = new_scroll.unwrap_or(scroll).min(max_scroll);
                let thumb_y = if movable == 0 {
                    0
                } else {
                    ((cur_scroll * movable) / max_scroll) as i32
                };
                let ty = track_y + thumb_y;
                let th = thumb_h as i32;
                let thumb_hov = interactive && point_in(mx, my, x + 1, ty, w - 1, th);
                let tbg = if thumb_hov || (interactive && mouse_down && point_in(mx, my, x, track_y, w, track_h as i32)) {
                    self.pal.btn_hover
                } else {
                    self.pal.btn_bg
                };
                self.fill_rect(x + 1, ty, w - 1, th, tbg);
                self.hline(x + 1, ty, w - 1, self.pal.win_hi);
                self.vline(x + 1, ty, th, self.pal.win_hi);
                self.hline(x + 1, ty + th - 1, w - 1, self.pal.win_lo2);
                self.vline(x + w - 1, ty, th, self.pal.win_lo2);
            }
        }

        new_scroll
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
