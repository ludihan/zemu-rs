use crate::gui::canvas::{Canvas, point_in};
use crate::gui::types::GuiAction;
use crate::gui::{GuiState, TextField};
use crate::libretro::LibretroCore;

impl GuiState {
    #[allow(clippy::too_many_arguments)]
    pub(in crate::gui) fn draw_cheat_add_window(
        &mut self,
        c: &mut Canvas,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        interactive: bool,
        blink: bool,
        core: &mut Option<LibretroCore>,
    ) {
        c.draw_text(x + 8, y + 19, "ENTER CODE:", c.pal.text_dim);
        if interactive
            && self.mouse_clicked
            && point_in(self.mouse_x, self.mouse_y, x + 8, y + 27, w - 16, 11)
        {
            self.focused_field = TextField::CheatCode;
        }
        c.draw_text_input(
            x + 8,
            y + 27,
            w - 16,
            &self.cheat_code,
            self.focused_field == TextField::CheatCode,
            blink,
        );

        c.draw_text(x + 8, y + 42, "DESCRIPTION:", c.pal.text_dim);
        if interactive
            && self.mouse_clicked
            && point_in(self.mouse_x, self.mouse_y, x + 8, y + 50, w - 16, 11)
        {
            self.focused_field = TextField::CheatDesc;
        }
        c.draw_text_input(
            x + 8,
            y + 50,
            w - 16,
            &self.cheat_desc,
            self.focused_field == TextField::CheatDesc,
            blink,
        );

        let btn_y = y + h - 18;
        let add_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 8, btn_y, 48, 12);
        c.draw_button(x + 8, btn_y, 48, 12, "ADD", add_hov, false);
        if add_hov && self.mouse_clicked && !self.cheat_code.trim().is_empty() {
            if let Some(cr) = core.as_mut() {
                let code = self.cheat_code.trim().to_uppercase();
                let desc = if self.cheat_desc.trim().is_empty() {
                    code.clone()
                } else {
                    self.cheat_desc.trim().to_uppercase()
                };
                cr.add_cheat(code, desc);
                self.cheat_code.clear();
                self.cheat_desc.clear();
                self.pending_actions.push(GuiAction::Osd("CHEAT ADDED.".into()));
            } else {
                self.pending_actions.push(GuiAction::Osd("NO GAME LOADED!".into()));
            }
        }
    }

    pub(in crate::gui) fn draw_cheat_browse_window(
        &mut self,
        c: &mut Canvas,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        interactive: bool,
        core: &mut Option<LibretroCore>,
    ) {
        let list_y = y + 19;
        let list_h = (h - 42).max(20);
        c.sunken_box(x + 6, list_y, w - 12, list_h, c.pal.list_bg);

        let count = core.as_ref().map(|cr| cr.cheats.len()).unwrap_or(0);
        if count == 0 {
            c.draw_text_flat(x + 10, list_y + 6, "NO CHEATS LOADED", c.pal.text_dim);
        } else if let Some(cr) = core.as_mut() {
            let row_h = 9;
            let visible_rows = ((list_h - 4) / row_h).max(1) as usize;
            let max_chars = ((w - 22) / 6).max(8) as usize;
            for row in 0..visible_rows {
                let idx = self.cheat_scroll + row;
                if idx >= cr.cheats.len() {
                    break;
                }
                let ry = list_y + 2 + (row as i32) * row_h;
                let selected = idx == self.cheat_sel;
                if selected {
                    c.fill_rect(x + 8, ry, w - 16, row_h, c.pal.list_sel);
                }
                let ch = &cr.cheats[idx];
                let tag = if ch.enabled { "[ON] " } else { "[OFF]" };
                let line = format!("{} {}", tag, ch.description);
                c.draw_text_clipped_flat(
                    x + 10,
                    ry + 1,
                    max_chars,
                    &line,
                    if ch.enabled { c.pal.text_green } else { c.pal.text_dim },
                );
                if interactive
                    && self.mouse_clicked
                    && point_in(self.mouse_x, self.mouse_y, x + 8, ry, w - 16, row_h)
                {
                    self.cheat_sel = idx;
                }
            }

            let btn_y = y + h - 18;
            let tog_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 6, btn_y, 54, 12);
            let del_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 64, btn_y, 48, 12);
            c.draw_button(x + 6, btn_y, 54, 12, "TOGGLE", tog_hov, false);
            c.draw_button(x + 64, btn_y, 48, 12, "REMOVE", del_hov, false);
            if tog_hov && self.mouse_clicked {
                cr.toggle_cheat(self.cheat_sel);
            }
            if del_hov && self.mouse_clicked {
                cr.remove_cheat(self.cheat_sel);
                if self.cheat_sel > 0 && self.cheat_sel >= cr.cheats.len() {
                    self.cheat_sel -= 1;
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::gui) fn draw_cheat_search_window(
        &mut self,
        c: &mut Canvas,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        interactive: bool,
        blink: bool,
        core: &Option<LibretroCore>,
    ) {
        c.draw_text(x + 6, y + 17, "VAL:", c.pal.text);
        let inp_x = x + 32;
        let inp_w = 56;
        if interactive
            && self.mouse_clicked
            && point_in(self.mouse_x, self.mouse_y, inp_x, y + 14, inp_w, 11)
        {
            self.focused_field = TextField::CheatSearchVal;
        }
        c.draw_text_input(
            inp_x,
            y + 14,
            inp_w,
            &self.search_val,
            self.focused_field == TextField::CheatSearchVal,
            blink,
        );

        let rst_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 94, y + 14, 46, 11);
        let poke_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 144, y + 14, 44, 11);
        c.draw_button(x + 94, y + 14, 46, 11, "RESET", rst_hov, false);
        c.draw_button(x + 144, y + 14, 44, 11, "POKE", poke_hov, false);

        let parse_val = |s: &str| -> Option<u8> {
            let t = s.trim();
            if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
                u8::from_str_radix(hex, 16).ok()
            } else {
                t.parse::<u8>().ok()
            }
        };

        if rst_hov && self.mouse_clicked {
            if let Some(ram) = core.as_ref().and_then(|cr| cr.read_system_ram()) {
                self.search_matches = ram
                    .iter()
                    .enumerate()
                    .map(|(a, &v)| (a, v, v))
                    .collect();
                self.search_scroll = 0;
                self.search_sel = 0;
                self.pending_actions
                    .push(GuiAction::Osd(format!("RAM SNAPSHOT: {}B", ram.len())));
            } else {
                self.pending_actions
                    .push(GuiAction::Osd("NO SYSTEM RAM AVAILABLE.".into()));
            }
        }
        if poke_hov && self.mouse_clicked {
            if let (Some(val), Some(&(addr, _, cur)), Some(cr)) = (
                parse_val(&self.search_val),
                self.search_matches.get(self.search_sel),
                core.as_ref(),
            ) {
                if cr.poke_system_ram(addr, val) {
                    if let Some(entry) = self.search_matches.get_mut(self.search_sel) {
                        *entry = (addr, cur, val);
                    }
                    self.pending_actions
                        .push(GuiAction::Osd(format!("POKED {:06X} = {}", addr, val)));
                }
            }
        }

        // Filter buttons: EXACT / == / != / < / >
        let filters = [("EXACT", 0), ("==", 1), ("!=", 2), ("<", 3), (">", 4)];
        for (i, (lbl, fid)) in filters.iter().enumerate() {
            let bx = x + 6 + (i as i32) * 42;
            let by = y + 29;
            let hov = interactive && point_in(self.mouse_x, self.mouse_y, bx, by, 39, 11);
            c.draw_button(bx, by, 39, 11, lbl, hov, false);
            if hov && self.mouse_clicked {
                if let Some(ram) = core.as_ref().and_then(|cr| cr.read_system_ram()) {
                    if self.search_matches.is_empty() {
                        self.search_matches =
                            ram.iter().enumerate().map(|(a, &v)| (a, v, v)).collect();
                    }
                    let target_val = parse_val(&self.search_val);
                    if *fid == 0 && target_val.is_none() {
                        self.pending_actions
                            .push(GuiAction::Osd("ENTER VALUE (0-255 OR 0XFF)".into()));
                        continue;
                    }
                    self.search_matches.retain_mut(|(addr, prev, cur)| {
                        let Some(&now) = ram.get(*addr) else {
                            return false;
                        };
                        let keep = match *fid {
                            0 => target_val.is_some_and(|tv| now == tv),
                            1 => now == *cur,
                            2 => now != *cur,
                            3 => now < *cur,
                            _ => now > *cur,
                        };
                        *prev = *cur;
                        *cur = now;
                        keep
                    });
                    self.search_scroll = 0;
                    self.search_sel = 0;
                }
            }
        }

        // Matches list
        let list_y = y + 44;
        let list_h = (h - 62).max(20);
        let row_h = 9;
        let visible = ((list_h - 4) / row_h).max(1) as usize;
        c.sunken_box(x + 6, list_y, w - 12, list_h, c.pal.list_bg);

        if interactive
            && self.scroll_delta != 0
            && point_in(self.mouse_x, self.mouse_y, x + 6, list_y, w - 12, list_h)
        {
            let max_s = self.search_matches.len().saturating_sub(visible);
            self.search_scroll =
                (self.search_scroll as i32 - self.scroll_delta).clamp(0, max_s as i32) as usize;
        }

        if self.search_matches.is_empty() {
            c.draw_text_flat(x + 10, list_y + 6, "CLICK RESET TO SCAN RAM", c.pal.text_dim);
        } else {
            for row in 0..visible {
                let idx = self.search_scroll + row;
                if idx >= self.search_matches.len() {
                    break;
                }
                let (addr, prev, cur) = self.search_matches[idx];
                let ry = list_y + 2 + (row as i32) * row_h;
                if idx == self.search_sel {
                    c.fill_rect(x + 8, ry, w - 26, row_h, c.pal.list_sel);
                }
                let line = format!("{:06X}  {:03} -> {:03} (0X{:02X})", addr, prev, cur, cur);
                c.draw_text_clipped_flat(x + 10, ry + 1, 30, &line, c.pal.text_green);
                if interactive
                    && self.mouse_clicked
                    && point_in(self.mouse_x, self.mouse_y, x + 8, ry, w - 26, row_h)
                {
                    self.search_sel = idx;
                }
            }
        }
        if let Some(ns) = c.draw_scrollbar(
            x + w - 6 - Canvas::SCROLLBAR_W - 1,
            list_y + 1,
            list_h - 2,
            self.search_scroll,
            visible,
            self.search_matches.len(),
            self.mouse_x,
            self.mouse_y,
            self.mouse_clicked,
            self.mouse_down,
            interactive,
        ) {
            self.search_scroll = ns;
        }

        c.draw_text(
            x + 6,
            y + h - 13,
            &format!("{} MATCHES", self.search_matches.len()),
            c.pal.text_dim,
        );
    }

}
