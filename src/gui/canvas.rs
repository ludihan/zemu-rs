use super::font::{CHAR_H, CHAR_W, draw_text_on_buf, text_width};
use crate::config::GuiOptions;

pub struct Palette {
    // Window body (vibrant royal blue #2020B8 by default)
    pub win_bg: u32,
    pub win_hi: u32,
    pub win_lo: u32,
    // Window title bar (cool metallic grey-blue gradient)
    pub title_top: u32,
    pub title_bot: u32,
    pub title_inactive: u32,
    // Top menu bar (vibrant royal blue gradient)
    pub bar_top: u32,
    pub bar_bot: u32,
    // Raised grey menu buttons & dropdown menus
    pub menu_bg: u32,
    pub menu_hi: u32,
    pub menu_lo: u32,
    // Raised cool grey-lavender dialog buttons & scrollbar controls
    pub btn_bg: u32,
    pub btn_hover: u32,
    pub btn_active: u32,
    pub btn_hi: u32,
    pub btn_lo: u32,
    // Checkboxes (raised light lavender-grey + bright red check)
    pub chk_bg: u32,
    pub chk_hi: u32,
    pub chk_lo: u32,
    pub chk_red: u32,
    // Pure jet-black list/input/key boxes + iconic magenta selection highlight
    pub input_bg: u32,
    pub list_bg: u32,
    pub list_sel: u32,
    // Text colors
    pub text: u32,
    pub text_dim: u32,
    pub text_accent: u32,
    pub text_green: u32,
    pub text_red: u32,
    pub text_dark: u32,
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

        Self {
            win_bg: rgb(wr, wg, wb),
            win_hi: rgb(wr + 64, wg + 64, wb + 68),
            win_lo: rgb(wr / 2, wg / 2, wb / 2),
            title_top: rgb(tr + 26, tg + 26, tb + 32),
            title_bot: rgb(tr.saturating_sub(24), tg.saturating_sub(24), tb.saturating_sub(20)),
            title_inactive: rgb(tr / 2 + 12, tg / 2 + 12, tb / 2 + 16),
            bar_top: 0x0008_4CE8,
            bar_bot: 0x0000_1C88,
            menu_bg: 0x0060_6060,
            menu_hi: 0x008C_8C8C,
            menu_lo: 0x0034_3434,
            btn_bg: 0x0074_748C,
            btn_hover: 0x0088_88A4,
            btn_active: 0x0054_546C,
            btn_hi: 0x00A4_A4C0,
            btn_lo: 0x0044_445C,
            chk_bg: 0x0094_94BC,
            chk_hi: 0x00C0_C0E8,
            chk_lo: 0x0058_5880,
            chk_red: 0x00E8_1818,
            input_bg: 0x0000_0000,
            list_bg: 0x0000_0000,
            list_sel: 0x00B4_0058,
            text: 0x00F4_F4FF,
            text_dim: 0x00B8_C0E0,
            text_accent: 0x00FF_E840,
            text_green: 0x0000_F000,
            text_red: 0x00FF_4848,
            text_dark: 0x0010_1018,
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

    pub fn menu_divider(&mut self, x: i32, y: i32, w: i32) {
        self.hline(x, y, w, self.pal.menu_lo);
        self.hline(x, y + 1, w, self.pal.menu_hi);
    }

    /// Classic raised grey button used on the blue top menu bar.
    pub fn draw_menu_button(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        label: &str,
        hovered: bool,
        active: bool,
    ) {
        let bg = if active {
            0x004C_4C4C
        } else if hovered {
            0x0074_7474
        } else {
            self.pal.menu_bg
        };
        self.fill_rect(x, y, w, h, bg);
        let tl = if active { self.pal.menu_lo } else { self.pal.menu_hi };
        let br = if active { self.pal.menu_hi } else { self.pal.menu_lo };
        self.hline(x, y, w, tl);
        self.vline(x, y, h, tl);
        self.hline(x, y + h - 1, w, br);
        self.vline(x + w - 1, y, h, br);

        let tw = text_width(label);
        let tx = x + (w - tw) / 2;
        let ty = y + (h - CHAR_H) / 2;
        self.draw_text(tx, ty, label, self.pal.text);
    }

    /// Classic neutral grey dropdown panel with crisp grey 3D bevel and drop shadow.
    pub fn draw_dropdown_panel(&mut self, x: i32, y: i32, w: i32, h: i32) {
        if self.shadow {
            self.fill_rect_alpha(x + 6, y + 6, w, h, 0x0000_0000, 110);
        }
        self.fill_rect(x, y, w, h, self.pal.menu_bg);
        self.hline(x, y, w, self.pal.menu_hi);
        self.vline(x, y, h, self.pal.menu_hi);
        self.hline(x, y + h - 1, w, self.pal.menu_lo);
        self.vline(x + w - 1, y, h, self.pal.menu_lo);
    }

    /// Classic royal-blue window body with 1px light/dark bevel.
    pub fn panel_box(&mut self, x: i32, y: i32, w: i32, h: i32, raised: bool) {
        if self.transparent {
            self.fill_rect_alpha(x, y, w, h, self.pal.win_bg, 212);
        } else {
            self.fill_rect(x, y, w, h, self.pal.win_bg);
        }
        let tl = if raised { self.pal.win_hi } else { self.pal.win_lo };
        let br = if raised { self.pal.win_lo } else { self.pal.win_hi };
        self.hline(x, y, w, tl);
        self.vline(x, y, h, tl);
        self.hline(x, y + h - 1, w, br);
        self.vline(x + w - 1, y, h, br);
    }

    pub fn sunken_box(&mut self, x: i32, y: i32, w: i32, h: i32, fill: u32) {
        self.fill_rect(x + 1, y + 1, w - 2, h - 2, fill);
        self.hline(x, y, w, self.pal.win_lo);
        self.vline(x, y, h, self.pal.win_lo);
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
            self.fill_rect_alpha(x + 6, y + 6, w, h, 0x0000_0000, 110);
        }

        // Royal-blue window body below the 10px title bar
        let body_y = y + 10;
        let body_h = (h - 10).max(4);
        if self.transparent {
            self.fill_rect_alpha(x, body_y, w, body_h, self.pal.win_bg, 214);
        } else {
            self.fill_rect(x, body_y, w, body_h, self.pal.win_bg);
        }
        // Subtle 1px blue bevel around the window body
        self.vline(x, body_y, body_h, self.pal.win_hi);
        self.hline(x, y + h - 1, w, self.pal.win_lo);
        self.vline(x + w - 1, body_y, body_h, self.pal.win_lo);

        // Flush 10px metallic grey-lavender title bar spanning full window width
        let (t_top, t_bot) = if focused {
            (self.pal.title_top, self.pal.title_bot)
        } else {
            (self.pal.title_inactive, self.pal.btn_lo)
        };
        self.fill_vgrad(x, y, w, 10, t_top, t_bot, 256);
        self.hline(x, y, w, self.pal.btn_hi);
        self.vline(x, y, 10, self.pal.btn_hi);
        self.hline(x, y + 9, w, self.pal.btn_lo);
        self.vline(x + w - 1, y, 10, self.pal.btn_lo);

        let max_title_chars = ((w - 18) / CHAR_W).max(1) as usize;
        let text_col = if focused { self.pal.text } else { self.pal.text_dim };
        self.draw_text_clipped(x + 3, y + 2, max_title_chars, title, text_col);

        // Flush top-right 11x10 raised grey-lavender [X] button matching title bar
        let cx = x + w - 11;
        let cy = y;
        self.fill_vgrad(cx + 1, cy + 1, 9, 8, self.pal.title_top, self.pal.title_bot, 256);
        self.hline(cx, cy, 11, self.pal.btn_hi);
        self.vline(cx, cy, 10, self.pal.btn_hi);
        self.hline(cx, cy + 9, 11, self.pal.btn_lo);
        self.vline(cx + 10, cy, 10, self.pal.btn_lo);
        // Crisp centered 5x5 dark X (3px margin left/right, 2px top, 3px bottom)
        for i in 0..5 {
            self.put_pixel(cx + 3 + i, cy + 2 + i, self.pal.text_dark);
            self.put_pixel(cx + 7 - i, cy + 2 + i, self.pal.text_dark);
        }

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
        let bg = if pressed {
            self.pal.btn_active
        } else if hovered {
            self.pal.btn_hover
        } else {
            self.pal.btn_bg
        };
        self.fill_rect(x, y, w, h, bg);
        let tl = if pressed { self.pal.btn_lo } else { self.pal.btn_hi };
        let br = if pressed { self.pal.btn_hi } else { self.pal.btn_lo };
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

    /// Classic raised lavender-grey checkbox with bold red checkmark when checked.
    pub fn draw_checkbox(&mut self, x: i32, y: i32, checked: bool, label: &str, hovered: bool) {
        self.fill_rect(x, y, 7, 7, self.pal.chk_bg);
        self.hline(x, y, 7, self.pal.chk_hi);
        self.vline(x, y, 7, self.pal.chk_hi);
        self.hline(x, y + 6, 7, self.pal.chk_lo);
        self.vline(x + 6, y, 7, self.pal.chk_lo);

        if checked {
            // Bold red V-checkmark rising slightly above the top-right edge
            let r = self.pal.chk_red;
            self.put_pixel(x + 1, y + 3, r);
            self.put_pixel(x + 2, y + 4, r);
            self.put_pixel(x + 2, y + 5, r);
            self.put_pixel(x + 3, y + 5, r);
            self.put_pixel(x + 3, y + 4, r);
            self.put_pixel(x + 4, y + 3, r);
            self.put_pixel(x + 4, y + 2, r);
            self.put_pixel(x + 5, y + 1, r);
            self.put_pixel(x + 6, y, r);
            self.put_pixel(x + 7, y - 1, r);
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
        self.hline(knob_x, y - 1, 4, self.pal.btn_hi);
        self.vline(knob_x, y - 1, 9, self.pal.btn_hi);
        self.hline(knob_x, y + 7, 4, self.pal.btn_lo);
        self.vline(knob_x + 3, y - 1, 9, self.pal.btn_lo);
    }

    pub fn draw_progress_bar(&mut self, x: i32, y: i32, w: i32, h: i32, ratio: f32) {
        self.sunken_box(x, y, w, h, self.pal.input_bg);
        let fill_w = ((w - 2) as f32 * ratio.clamp(0.0, 1.0)) as i32;
        if fill_w > 0 {
            self.fill_rect(x + 1, y + 1, fill_w, h - 2, self.pal.text_green);
        }
    }

    pub const SCROLLBAR_W: i32 = 10;

    /// Classic 10px grey scrollbar with raised ▲/▼ buttons (dark arrows) and draggable thumb.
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

        // Classic grey scrollbar track
        self.fill_rect(x, y, w, h, 0x0048_4854);
        self.vline(x, y, h, self.pal.menu_lo);

        let mut new_scroll: Option<usize> = None;

        if h >= btn_h * 2 + 4 {
            let up_hov = interactive && point_in(mx, my, x, y, w, btn_h);
            let dn_y = y + h - btn_h;
            let dn_hov = interactive && point_in(mx, my, x, dn_y, w, btn_h);

            let up_bg = if up_hov { self.pal.btn_hover } else { self.pal.btn_bg };
            self.fill_rect(x + 1, y, w - 1, btn_h, up_bg);
            self.hline(x + 1, y, w - 1, self.pal.btn_hi);
            self.vline(x + 1, y, btn_h, self.pal.btn_hi);
            self.hline(x + 1, y + btn_h - 1, w - 1, self.pal.btn_lo);
            self.vline(x + w - 1, y, btn_h, self.pal.btn_lo);
            self.put_pixel(x + 5, y + 3, self.pal.text_dark);
            self.hline(x + 4, y + 4, 3, self.pal.text_dark);
            self.hline(x + 3, y + 5, 5, self.pal.text_dark);

            let dn_bg = if dn_hov { self.pal.btn_hover } else { self.pal.btn_bg };
            self.fill_rect(x + 1, dn_y, w - 1, btn_h, dn_bg);
            self.hline(x + 1, dn_y, w - 1, self.pal.btn_hi);
            self.vline(x + 1, dn_y, btn_h, self.pal.btn_hi);
            self.hline(x + 1, dn_y + btn_h - 1, w - 1, self.pal.btn_lo);
            self.vline(x + w - 1, dn_y, btn_h, self.pal.btn_lo);
            self.hline(x + 3, dn_y + 3, 5, self.pal.text_dark);
            self.hline(x + 4, dn_y + 4, 3, self.pal.text_dark);
            self.put_pixel(x + 5, dn_y + 5, self.pal.text_dark);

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
                let tbg = if thumb_hov
                    || (interactive && mouse_down && point_in(mx, my, x, track_y, w, track_h as i32))
                {
                    self.pal.btn_hover
                } else {
                    self.pal.btn_bg
                };
                self.fill_rect(x + 1, ty, w - 1, th, tbg);
                self.hline(x + 1, ty, w - 1, self.pal.btn_hi);
                self.vline(x + 1, ty, th, self.pal.btn_hi);
                self.hline(x + 1, ty + th - 1, w - 1, self.pal.btn_lo);
                self.vline(x + w - 1, ty, th, self.pal.btn_lo);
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
        self.draw_text_flat(x + 4, y + 3, &display, self.pal.text_green);
        if focused && blink {
            let cx = x + 4 + (display.chars().count() as i32) * CHAR_W;
            if cx < x + w - 4 {
                self.fill_rect(cx, y + 2, 2, 7, self.pal.text_accent);
            }
        }
    }

    /// Exact classic fiery red-orange diagonal arrow cursor with distant translucent shadow.
    pub fn draw_cursor(&mut self, mx: i32, my: i32) {
        const CURSOR: [&str; 8] = [
            "RRRRR...",
            "ROOOR...",
            "ROYOR...",
            "ROOYOR..",
            "R..RYOR.",
            "....RYOR",
            ".....ROR",
            "......RR",
        ];
        if self.shadow {
            for (ry, row) in CURSOR.iter().enumerate() {
                for (rx, ch) in row.chars().enumerate() {
                    if ch != '.' {
                        self.blend_pixel(mx + rx as i32 + 5, my + ry as i32 + 5, 0x0000_0000, 96);
                    }
                }
            }
        }
        for (ry, row) in CURSOR.iter().enumerate() {
            for (rx, ch) in row.chars().enumerate() {
                let px = mx + rx as i32;
                let py = my + ry as i32;
                match ch {
                    'R' => self.put_pixel(px, py, 0x00E8_2410),
                    'O' => self.put_pixel(px, py, 0x00FF_6C18),
                    'Y' => self.put_pixel(px, py, 0x00FF_B830),
                    _ => {}
                }
            }
        }
    }
}

pub fn point_in(px: i32, py: i32, x: i32, y: i32, w: i32, h: i32) -> bool {
    px >= x && px < x + w && py >= y && py < y + h
}
