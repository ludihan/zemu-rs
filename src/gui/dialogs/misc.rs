use crate::gui::canvas::{Canvas, point_in};
use crate::gui::types::GuiAction;
use crate::gui::{GuiState, TextField};
use crate::libretro::LibretroCore;

impl GuiState {
    pub(in crate::gui) fn draw_core_info_window(
        &self,
        c: &mut Canvas,
        x: i32,
        y: i32,
        w: i32,
        _h: i32,
        core: &Option<LibretroCore>,
    ) {
        let max_c = ((w - 16) / 6).max(10) as usize;
        if let Some(cr) = core {
            let exts = cr.info.valid_extensions.join(" ").to_uppercase();
            c.draw_text_clipped(x + 8, y + 20, max_c, &format!("NAME: {}", cr.info.name), c.pal.text_accent);
            c.draw_text_clipped(x + 8, y + 31, max_c, &format!("VER:  {}", cr.info.version), c.pal.text);
            c.divider(x + 8, y + 41, w - 16);
            c.draw_text(
                x + 8,
                y + 46,
                &format!("RES:  {}X{}", cr.info.base_width, cr.info.base_height),
                c.pal.text,
            );
            c.draw_text(
                x + 8,
                y + 57,
                &format!("FPS:  {:.2}", cr.info.fps),
                c.pal.text,
            );
            c.draw_text(
                x + 8,
                y + 68,
                &format!("AUDIO:{:.0} HZ", cr.info.sample_rate),
                c.pal.text,
            );
            c.draw_text_clipped(x + 8, y + 79, max_c, &format!("EXTS: {}", exts), c.pal.text_dim);
        } else {
            c.draw_text(x + 8, y + 22, "NO LIBRETRO CORE LOADED.", c.pal.text_dim);
            c.draw_text(x + 8, y + 36, "USE GAME->LOAD CORE OR", c.pal.text);
            c.draw_text(x + 8, y + 47, "GAME->GET CORES.", c.pal.text);
        }
    }

    pub(in crate::gui) fn draw_core_options_window(
        &mut self,
        c: &mut Canvas,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        interactive: bool,
        core: &mut Option<LibretroCore>,
    ) {
        let Some(cr) = core.as_mut() else {
            c.draw_text(x + 8, y + 22, "NO CORE LOADED.", c.pal.text_dim);
            return;
        };
        let opts = cr.options();
        if opts.is_empty() {
            c.draw_text(x + 8, y + 22, "CORE HAS NO OPTIONS.", c.pal.text_dim);
            return;
        }

        let list_y = y + 19;
        let list_h = (h - 40).max(20);
        let row_h = 10;
        let visible_rows = ((list_h - 4) / row_h).max(1) as usize;
        c.sunken_box(x + 6, list_y, w - 12, list_h, c.pal.list_bg);

        if interactive
            && self.scroll_delta != 0
            && point_in(self.mouse_x, self.mouse_y, x + 6, list_y, w - 12, list_h)
        {
            let max_s = opts.len().saturating_sub(visible_rows);
            self.core_opt_scroll = (self.core_opt_scroll as i32 - self.scroll_delta)
                .clamp(0, max_s as i32) as usize;
        }

        let desc_chars = ((w - 102) / 6).max(8) as usize;
        for row in 0..visible_rows {
            let idx = self.core_opt_scroll + row;
            if idx >= opts.len() {
                break;
            }
            let opt = &opts[idx];
            let ry = list_y + 2 + (row as i32) * row_h;
            let hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 8, ry, w - 26, row_h);
            if hov {
                c.fill_rect(x + 8, ry, w - 26, row_h, c.pal.list_sel);
            }
            c.draw_text_clipped_flat(x + 10, ry + 2, desc_chars, &opt.description, c.pal.text);
            let val = opt.values.get(opt.selected).map(|s| s.as_str()).unwrap_or("");
            c.draw_text_clipped_flat(x + w - 86, ry + 2, 11, val, c.pal.text_accent);

            if hov && self.mouse_clicked {
                cr.cycle_option(idx, 1);
            }
        }
        if let Some(ns) = c.draw_scrollbar(
            x + w - 6 - Canvas::SCROLLBAR_W - 1,
            list_y + 1,
            list_h - 2,
            self.core_opt_scroll,
            visible_rows,
            opts.len(),
            self.mouse_x,
            self.mouse_y,
            self.mouse_clicked,
            self.mouse_down,
            interactive,
        ) {
            self.core_opt_scroll = ns;
        }

        let btn_y = y + h - 17;
        let up_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 6, btn_y, 16, 11);
        let dn_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 24, btn_y, 16, 11);
        c.draw_button(x + 6, btn_y, 16, 11, "↑", up_hov, false);
        c.draw_button(x + 24, btn_y, 16, 11, "↓", dn_hov, false);
        c.draw_text(x + 46, btn_y + 3, "CLICK ITEM TO CYCLE", c.pal.text_dim);
        if up_hov && self.mouse_clicked {
            self.core_opt_scroll = self.core_opt_scroll.saturating_sub(4);
        }
        if dn_hov && self.mouse_clicked {
            let max_s = opts.len().saturating_sub(visible_rows);
            self.core_opt_scroll = (self.core_opt_scroll + 4).min(max_s);
        }
    }

    pub(in crate::gui) fn draw_misc_keys_window(&self, c: &mut Canvas, x: i32, y: i32) {
        let lines = [
            "ESC       TOGGLE GUI",
            "F2        SAVE STATE",
            "F3        PICK STATE",
            "F4        LOAD STATE",
            "TAB       FAST FORWARD",
            "BKSP      REWIND (HOLD)",
            "F7        PAUSE TOGGLE",
            "F8        FRAME STEP",
            "F12       SCREENSHOT",
            "ALT+ENTER FULLSCREEN",
        ];
        for (i, line) in lines.iter().enumerate() {
            c.draw_text(x + 8, y + 18 + (i as i32) * 10, line, c.pal.text);
        }
    }

    pub(in crate::gui) fn draw_about_window(&self, c: &mut Canvas, x: i32, y: i32, w: i32) {
        c.draw_text(x + 8, y + 21, "ZEMU V0.1.0", c.pal.text_accent);
        c.divider(x + 8, y + 31, w - 16);
        c.draw_text(x + 8, y + 37, "RETRO 16-BIT LIBRETRO", c.pal.text);
        c.draw_text(x + 8, y + 48, "FRONTEND IN RUST+WINIT", c.pal.text);
        c.draw_text(x + 8, y + 61, "BUILT-IN CORE DOWNLOADER", c.pal.text_green);
        c.draw_text(x + 8, y + 73, "PRESS ESC TO TOGGLE GUI", c.pal.text_dim);
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::gui) fn draw_netplay_window(
        &mut self,
        c: &mut Canvas,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        interactive: bool,
        blink: bool,
    ) {
        let status_col = if self.netplay_active {
            c.pal.text_green
        } else {
            c.pal.text_dim
        };
        c.draw_text_clipped(
            x + 8,
            y + 18,
            ((w - 16) / 6).max(8) as usize,
            &format!("STATUS: {}", self.netplay_status),
            status_col,
        );
        c.divider(x + 8, y + 28, w - 16);

        // Host Port field
        c.draw_text(x + 8, y + 35, "PORT:", c.pal.text_dim);
        let port_x = x + 44;
        let port_w = 52;
        if interactive
            && self.mouse_clicked
            && point_in(self.mouse_x, self.mouse_y, port_x, y + 33, port_w, 11)
        {
            self.focused_field = TextField::NetplayPort;
        }
        c.draw_text_input(
            port_x,
            y + 33,
            port_w,
            &self.netplay_port,
            self.focused_field == TextField::NetplayPort,
            blink,
        );

        let host_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 102, y + 33, 46, 11);
        c.draw_button(x + 102, y + 33, 46, 11, "HOST", host_hov, false);
        if host_hov && self.mouse_clicked {
            let port = self.netplay_port.trim().parse::<u16>().unwrap_or(55435);
            self.pending_actions.push(GuiAction::NetplayHost(port));
        }

        // Join Addr field
        c.draw_text(x + 8, y + 51, "ADDR:", c.pal.text_dim);
        let addr_x = x + 44;
        let addr_w = (w - 104).max(60);
        if interactive
            && self.mouse_clicked
            && point_in(self.mouse_x, self.mouse_y, addr_x, y + 49, addr_w, 11)
        {
            self.focused_field = TextField::NetplayAddr;
        }
        c.draw_text_input(
            addr_x,
            y + 49,
            addr_w,
            &self.netplay_addr,
            self.focused_field == TextField::NetplayAddr,
            blink,
        );

        let join_x = addr_x + addr_w + 6;
        let join_hov = interactive && point_in(self.mouse_x, self.mouse_y, join_x, y + 49, 46, 11);
        c.draw_button(join_x, y + 49, 46, 11, "JOIN", join_hov, false);
        if join_hov && self.mouse_clicked {
            self.pending_actions
                .push(GuiAction::NetplayJoin(self.netplay_addr.clone()));
        }

        let disc_hov =
            interactive && point_in(self.mouse_x, self.mouse_y, x + 8, y + h - 22, 84, 12);
        c.draw_button(x + 8, y + h - 22, 84, 12, "DISCONNECT", disc_hov, false);
        if disc_hov && self.mouse_clicked {
            self.pending_actions.push(GuiAction::NetplayDisconnect);
        }

        c.draw_text(
            x + 98,
            y + h - 19,
            "HOST=P1 CLIENT=P2",
            c.pal.text_accent,
        );
    }
}
