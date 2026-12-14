use super::{GuiState, TextField};
use crate::config::{AspectRatio, Config, GuiEffect, VideoFilter};
use crate::downloader::{CoreDownloader, DownloadStatus, RemoteCore};
use crate::gui::canvas::{Canvas, point_in};
use crate::gui::types::{GuiAction, LoadMode, WindowKind};
use crate::input::{InputState, JoypadButton, RebindTarget, binding_for, short_key_label};
use crate::libretro::LibretroCore;
use std::path::{Path, PathBuf};

impl GuiState {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_load_window(
        &mut self,
        c: &mut Canvas,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        mode: LoadMode,
        interactive: bool,
        cfg: &Config,
        core: &Option<LibretroCore>,
        downloader: &CoreDownloader,
    ) {
        let core_label = core
            .as_ref()
            .map(|cr| format!("CORE: {}", cr.info.name.to_uppercase()))
            .unwrap_or_else(|| "CORE: NONE".into());
        let max_core_chars = ((w - 110) / 6).max(6) as usize;
        c.draw_text_clipped(x + 6, y + 19, max_core_chars, &core_label, c.pal.text_accent);

        let rom_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + w - 98, y + 17, 28, 11);
        let core_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + w - 68, y + 17, 32, 11);
        let get_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + w - 34, y + 17, 28, 11);

        c.draw_button(x + w - 98, y + 17, 28, 11, "ROM", rom_hov, mode == LoadMode::Rom);
        c.draw_button(x + w - 68, y + 17, 32, 11, "CORE", core_hov, mode == LoadMode::Core);
        c.draw_button(x + w - 34, y + 17, 28, 11, "GET", get_hov, false);

        if rom_hov && self.mouse_clicked && mode != LoadMode::Rom {
            self.open_window(WindowKind::Load(LoadMode::Rom), cfg, core.as_ref(), downloader);
            return;
        }
        if core_hov && self.mouse_clicked && mode != LoadMode::Core {
            self.open_window(WindowKind::Load(LoadMode::Core), cfg, core.as_ref(), downloader);
            return;
        }
        if get_hov && self.mouse_clicked {
            self.open_window(WindowKind::CoreDownloader, cfg, core.as_ref(), downloader);
            return;
        }

        let path_str = self.browser_dir.to_string_lossy().to_uppercase();
        let max_p = ((w - 14) / 6).max(1) as usize;
        let disp_path = if path_str.chars().count() > max_p {
            let skip = path_str.chars().count() - max_p;
            path_str.chars().skip(skip).collect::<String>()
        } else {
            path_str
        };
        c.draw_text_flat(x + 6, y + 31, &disp_path, c.pal.text_dim);

        // Two-pane lists adapt dynamically to resized window width & height
        let list_y = y + 40;
        let list_h = (h - 62).max(24);
        let inner_w = w - 12;
        let files_w = ((inner_w * 62) / 100).max(80);
        let dirs_x = x + 6 + files_w + 4;
        let dirs_w = (inner_w - files_w - 4).max(40);
        let row_h = 9;
        let visible_rows = ((list_h - 4) / row_h).max(1) as usize;

        c.sunken_box(x + 6, list_y, files_w, list_h, c.pal.list_bg);
        c.sunken_box(dirs_x, list_y, dirs_w, list_h, c.pal.list_bg);

        if interactive && self.scroll_delta != 0 {
            if point_in(self.mouse_x, self.mouse_y, x + 6, list_y, files_w, list_h) {
                let max_s = self.browser_files.len().saturating_sub(visible_rows);
                self.browser_file_scroll = (self.browser_file_scroll as i32 - self.scroll_delta)
                    .clamp(0, max_s as i32) as usize;
            } else if point_in(self.mouse_x, self.mouse_y, dirs_x, list_y, dirs_w, list_h) {
                let max_s = self.browser_dirs.len().saturating_sub(visible_rows);
                self.browser_dir_scroll = (self.browser_dir_scroll as i32 - self.scroll_delta)
                    .clamp(0, max_s as i32) as usize;
            }
        }

        let file_max_chars = ((files_w - 18) / 6).max(4) as usize;
        if self.browser_files.is_empty() {
            c.draw_text_flat(x + 11, list_y + 6, "(NO FILES)", c.pal.text_dim);
        } else {
            for row in 0..visible_rows {
                let idx = self.browser_file_scroll + row;
                if idx >= self.browser_files.len() {
                    break;
                }
                let ry = list_y + 2 + (row as i32) * row_h;
                let selected = idx == self.browser_file_sel;
                if selected {
                    c.fill_rect(x + 8, ry, files_w - 14, row_h, c.pal.list_sel);
                }
                let col = c.pal.text_green;
                c.draw_text_clipped_flat(x + 10, ry + 1, file_max_chars, &self.browser_files[idx], col);

                if interactive
                    && self.mouse_clicked
                    && point_in(self.mouse_x, self.mouse_y, x + 8, ry, files_w - 14, row_h)
                {
                    let was_same = self.browser_file_sel == idx;
                    self.browser_file_sel = idx;
                    if was_same && self.mouse_double_clicked {
                        let target = self.browser_dir.join(&self.browser_files[idx]);
                        self.trigger_load(mode, target);
                    }
                }
            }
        }
        if let Some(ns) = c.draw_scrollbar(
            x + 6 + files_w - Canvas::SCROLLBAR_W - 1,
            list_y + 1,
            list_h - 2,
            self.browser_file_scroll,
            visible_rows,
            self.browser_files.len(),
            self.mouse_x,
            self.mouse_y,
            self.mouse_clicked,
            self.mouse_down,
            interactive,
        ) {
            self.browser_file_scroll = ns;
        }

        let dir_max_chars = ((dirs_w - 18) / 6).max(4) as usize;
        for row in 0..visible_rows {
            let idx = self.browser_dir_scroll + row;
            if idx >= self.browser_dirs.len() {
                break;
            }
            let ry = list_y + 2 + (row as i32) * row_h;
            let hov = interactive
                && point_in(self.mouse_x, self.mouse_y, dirs_x + 2, ry, dirs_w - 14, row_h);
            if hov {
                c.fill_rect(dirs_x + 2, ry, dirs_w - 14, row_h, c.pal.list_sel);
            }
            let label = format!("[{}]", self.browser_dirs[idx]);
            c.draw_text_clipped_flat(
                dirs_x + 4,
                ry + 1,
                dir_max_chars,
                &label,
                c.pal.text_green,
            );

            if hov && self.mouse_clicked {
                let dname = self.browser_dirs[idx].clone();
                if dname == ".." {
                    if let Some(p) = self.browser_dir.parent() {
                        self.browser_dir = p.to_path_buf();
                    }
                } else {
                    self.browser_dir = self.browser_dir.join(dname);
                }
                self.refresh_browser(mode, core.as_ref());
                return;
            }
        }
        if let Some(ns) = c.draw_scrollbar(
            dirs_x + dirs_w - Canvas::SCROLLBAR_W - 1,
            list_y + 1,
            list_h - 2,
            self.browser_dir_scroll,
            visible_rows,
            self.browser_dirs.len(),
            self.mouse_x,
            self.mouse_y,
            self.mouse_clicked,
            self.mouse_down,
            interactive,
        ) {
            self.browser_dir_scroll = ns;
        }

        let btn_y = y + h - 18;
        let load_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 6, btn_y, 46, 12);
        c.draw_button(x + 6, btn_y, 46, 12, "LOAD", load_hov, false);
        if load_hov && self.mouse_clicked {
            if let Some(fname) = self.browser_files.get(self.browser_file_sel) {
                let target = self.browser_dir.join(fname);
                self.trigger_load(mode, target);
            }
        }

        let up_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 56, btn_y, 15, 12);
        let dn_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 73, btn_y, 15, 12);
        c.draw_button(x + 56, btn_y, 15, 12, "↑", up_hov, false);
        c.draw_button(x + 73, btn_y, 15, 12, "↓", dn_hov, false);
        if up_hov && self.mouse_clicked {
            self.browser_file_scroll = self.browser_file_scroll.saturating_sub(4);
        }
        if dn_hov && self.mouse_clicked {
            let max_s = self.browser_files.len().saturating_sub(visible_rows);
            self.browser_file_scroll = (self.browser_file_scroll + 4).min(max_s);
        }

        let count_txt = format!("{} ITEMS", self.browser_files.len());
        c.draw_text(x + 94, btn_y + 3, &count_txt, c.pal.text_dim);
    }

    pub(super) fn trigger_load(&mut self, mode: LoadMode, path: PathBuf) {
        match mode {
            LoadMode::Rom => {
                self.pending_actions.push(GuiAction::LoadRom(path));
                self.close_window_kind(WindowKind::Load(LoadMode::Rom));
            }
            LoadMode::Core => {
                self.pending_actions.push(GuiAction::LoadCore(path));
                self.close_window_kind(WindowKind::Load(LoadMode::Core));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_downloader_window(
        &mut self,
        c: &mut Canvas,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        interactive: bool,
        blink: bool,
        downloader: &CoreDownloader,
    ) {
        c.draw_text(x + 6, y + 20, "FIND:", c.pal.text);
        let inp_x = x + 38;
        let inp_w = (w - 92).max(40);
        let inp_hov = interactive && point_in(self.mouse_x, self.mouse_y, inp_x, y + 17, inp_w, 11);
        if inp_hov && self.mouse_clicked {
            self.focused_field = TextField::DownloaderFilter;
        }
        c.draw_text_input(
            inp_x,
            y + 17,
            inp_w,
            &self.dl_filter,
            self.focused_field == TextField::DownloaderFilter,
            blink,
        );

        let ref_x = x + w - 50;
        let ref_hov = interactive && point_in(self.mouse_x, self.mouse_y, ref_x, y + 17, 44, 11);
        c.draw_button(ref_x, y + 17, 44, 11, "FETCH", ref_hov, false);
        if ref_hov && self.mouse_clicked {
            downloader.fetch_index();
        }

        let all_cores = downloader.cores();
        let filter_up = self.dl_filter.to_uppercase();
        let filtered: Vec<RemoteCore> = all_cores
            .into_iter()
            .filter(|cr| filter_up.is_empty() || cr.display_name.contains(&filter_up))
            .collect();

        if self.dl_selected >= filtered.len() {
            self.dl_selected = filtered.len().saturating_sub(1);
        }

        let list_y = y + 31;
        let list_h = (h - 70).max(24);
        let row_h = 9;
        let visible_rows = ((list_h - 4) / row_h).max(1) as usize;
        c.sunken_box(x + 6, list_y, w - 12, list_h, c.pal.list_bg);

        if interactive
            && self.scroll_delta != 0
            && point_in(self.mouse_x, self.mouse_y, x + 6, list_y, w - 12, list_h)
        {
            let max_s = filtered.len().saturating_sub(visible_rows);
            self.dl_scroll =
                (self.dl_scroll as i32 - self.scroll_delta).clamp(0, max_s as i32) as usize;
        }

        let max_name_chars = ((w - 58) / 6).max(8) as usize;
        if filtered.is_empty() {
            let msg = match downloader.status() {
                DownloadStatus::FetchingIndex => "FETCHING CORES FROM BUILDBOT...",
                DownloadStatus::Error(_) => "ERROR - CLICK FETCH TO RETRY",
                _ => "NO MATCHING CORES",
            };
            c.draw_text_flat(x + 10, list_y + 6, msg, c.pal.text_dim);
        } else {
            for row in 0..visible_rows {
                let idx = self.dl_scroll + row;
                if idx >= filtered.len() {
                    break;
                }
                let cr = &filtered[idx];
                let ry = list_y + 2 + (row as i32) * row_h;
                let selected = idx == self.dl_selected;
                if selected {
                    c.fill_rect(x + 8, ry, w - 26, row_h, c.pal.list_sel);
                }
                let col = if selected { c.pal.text_accent } else { c.pal.text };
                c.draw_text_clipped_flat(x + 10, ry + 1, max_name_chars, &cr.display_name, col);
                if cr.installed {
                    c.draw_text_flat(x + w - 42, ry + 1, "[OK]", c.pal.text_green);
                }
                if interactive
                    && self.mouse_clicked
                    && point_in(self.mouse_x, self.mouse_y, x + 8, ry, w - 26, row_h)
                {
                    let was_same = self.dl_selected == idx;
                    self.dl_selected = idx;
                    if was_same && self.mouse_double_clicked && !downloader.is_busy() {
                        downloader.download_core(cr.clone());
                    }
                }
            }
        }
        if let Some(ns) = c.draw_scrollbar(
            x + w - 6 - Canvas::SCROLLBAR_W - 1,
            list_y + 1,
            list_h - 2,
            self.dl_scroll,
            visible_rows,
            filtered.len(),
            self.mouse_x,
            self.mouse_y,
            self.mouse_clicked,
            self.mouse_down,
            interactive,
        ) {
            self.dl_scroll = ns;
        }

        let st_y = list_y + list_h + 4;
        let max_st_chars = ((w - 14) / 6).max(12) as usize;
        match downloader.status() {
            DownloadStatus::Idle => {
                c.draw_text(x + 6, st_y, "READY - SELECT A CORE", c.pal.text_dim);
            }
            DownloadStatus::FetchingIndex => {
                c.draw_text(x + 6, st_y, "CONNECTING TO BUILDBOT...", c.pal.text_accent);
                let pulse = ((self.frame_count % 60) as f32) / 60.0;
                c.draw_progress_bar(x + 6, st_y + 8, w - 12, 7, pulse);
            }
            DownloadStatus::IndexReady => {
                let msg = format!("{} CORES AVAILABLE", filtered.len());
                c.draw_text(x + 6, st_y, &msg, c.pal.text_green);
            }
            DownloadStatus::Downloading {
                core_name,
                downloaded,
                total,
            } => {
                let kb = downloaded / 1024;
                let msg = if let Some(tot) = total {
                    let pct = ((downloaded * 100) / tot.max(1)).min(100);
                    format!("DL {} {}% ({}KB)", core_name, pct, kb)
                } else {
                    format!("DL {} ({}KB)", core_name, kb)
                };
                c.draw_text_clipped(x + 6, st_y, max_st_chars, &msg, c.pal.text_accent);
                let ratio = total
                    .map(|t| (downloaded as f32) / (t.max(1) as f32))
                    .unwrap_or(0.5);
                c.draw_progress_bar(x + 6, st_y + 8, w - 12, 7, ratio);
            }
            DownloadStatus::Extracting { core_name } => {
                c.draw_text_clipped(
                    x + 6,
                    st_y,
                    max_st_chars,
                    &format!("EXTRACTING {}...", core_name),
                    c.pal.text_accent,
                );
                c.draw_progress_bar(x + 6, st_y + 8, w - 12, 7, 1.0);
            }
            DownloadStatus::Completed { core_name, .. } => {
                c.draw_text_clipped(
                    x + 6,
                    st_y,
                    max_st_chars,
                    &format!("INSTALLED {}!", core_name),
                    c.pal.text_green,
                );
            }
            DownloadStatus::Error(err) => {
                c.draw_text_clipped(x + 6, st_y, max_st_chars, &err, c.pal.text_red);
            }
        }

        let btn_y = y + h - 18;
        let dl_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 6, btn_y, 60, 12);
        let ld_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 70, btn_y, 52, 12);
        let up_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + w - 46, btn_y, 15, 12);
        let dn_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + w - 29, btn_y, 15, 12);

        c.draw_button(x + 6, btn_y, 60, 12, "DOWNLOAD", dl_hov, false);
        c.draw_button(x + 70, btn_y, 52, 12, "LOAD", ld_hov, false);
        c.draw_button(x + w - 46, btn_y, 15, 12, "↑", up_hov, false);
        c.draw_button(x + w - 29, btn_y, 15, 12, "↓", dn_hov, false);

        if dl_hov && self.mouse_clicked && !downloader.is_busy() {
            if let Some(cr) = filtered.get(self.dl_selected) {
                downloader.download_core(cr.clone());
            }
        }
        if ld_hov && self.mouse_clicked {
            if let Some(cr) = filtered.get(self.dl_selected) {
                if cr.installed {
                    self.pending_actions
                        .push(GuiAction::LoadCore(Path::new(&cr.lib_name).to_path_buf()));
                } else {
                    self.pending_actions
                        .push(GuiAction::Osd("DOWNLOAD CORE FIRST!".into()));
                }
            }
        }
        if up_hov && self.mouse_clicked {
            self.dl_scroll = self.dl_scroll.saturating_sub(5);
        }
        if dn_hov && self.mouse_clicked {
            let max_s = filtered.len().saturating_sub(visible_rows);
            self.dl_scroll = (self.dl_scroll + 5).min(max_s);
        }
    }

    pub(super) fn draw_pick_state_window(
        &mut self,
        c: &mut Canvas,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        interactive: bool,
        core: &Option<LibretroCore>,
    ) {
        c.draw_text(x + 8, y + 17, "SELECT SAVE STATE SLOT:", c.pal.text);
        for slot in 0u8..10 {
            let col_idx = (slot % 5) as i32;
            let row_idx = (slot / 5) as i32;
            let bx = x + 8 + col_idx * 30;
            let by = y + 28 + row_idx * 18;
            let hov = interactive && point_in(self.mouse_x, self.mouse_y, bx, by, 26, 14);
            let exists = core.as_ref().is_some_and(|cr| cr.state_exists(slot));
            let label = if exists {
                format!("{}*", slot)
            } else {
                format!("{}", slot)
            };
            c.draw_button(bx, by, 26, 14, &label, hov, self.state_slot == slot);
            if hov && self.mouse_clicked {
                self.state_slot = slot;
                self.pending_actions.push(GuiAction::SelectState(slot));
            }
        }

        // Save state 48x42 thumbnail preview on the right
        let tx = x + 164;
        let ty = y + 26;
        c.sunken_box(tx, ty, 50, 44, c.pal.input_bg);
        if let Some(thumb) = core
            .as_ref()
            .and_then(|cr| cr.load_state_thumbnail(self.state_slot))
        {
            for py in 0..42 {
                for px in 0..48 {
                    c.put_pixel(tx + 1 + px as i32, ty + 1 + py as i32, thumb[py * 48 + px]);
                }
            }
        } else {
            c.draw_text_flat(tx + 10, ty + 19, "EMPTY", c.pal.text_dim);
        }

        c.divider(x + 8, y + h - 24, w - 16);
        let by = y + h - 19;
        let sv_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 8, by, 70, 13);
        let ld_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 84, by, 70, 13);
        c.draw_button(x + 8, by, 70, 13, "SAVE STATE", sv_hov, false);
        c.draw_button(x + 84, by, 70, 13, "LOAD STATE", ld_hov, false);
        if sv_hov && self.mouse_clicked {
            self.pending_actions.push(GuiAction::SaveState(self.state_slot));
        }
        if ld_hov && self.mouse_clicked {
            self.pending_actions.push(GuiAction::LoadState(self.state_slot));
        }
    }

    pub(super) fn draw_input_window(
        &mut self,
        c: &mut Canvas,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        interactive: bool,
        cfg: &mut Config,
        input: &mut InputState,
    ) {
        // Classic #1 / #2 / EXT tabs across top of INPUT window
        let tabs = [("#1", 0u8), ("#2", 1u8), ("EXT", 2u8)];
        for (i, (lbl, tid)) in tabs.iter().enumerate() {
            let tx = x + 6 + (i as i32) * 32;
            let ty = y + 14;
            let hov = interactive && point_in(self.mouse_x, self.mouse_y, tx, ty, 28, 11);
            c.draw_button(tx, ty, 28, 11, lbl, hov, self.input_tab == *tid);
            if hov && self.mouse_clicked {
                self.input_tab = *tid;
                input.rebinding = None;
            }
        }
        c.divider(x + 6, y + 27, w - 12);

        if self.input_tab == 2 {
            c.draw_text(x + 8, y + 32, "EXTRA BUTTONS (P1):", c.pal.text);
            for (i, btn) in JoypadButton::EXTRA_4.iter().enumerate() {
                let col = (i / 2) as i32;
                let row = (i % 2) as i32;
                let bx = x + 8 + col * 102;
                let by = y + 44 + row * 15;
                c.draw_text(bx, by + 3, btn.label(), c.pal.text);
                let target = RebindTarget {
                    port: 0,
                    button: *btn,
                };
                let key_label = if input.rebinding == Some(target) {
                    "---".into()
                } else {
                    short_key_label(binding_for(&cfg.keys, 0, *btn))
                };
                let kx = bx + 42;
                let hov = interactive && point_in(self.mouse_x, self.mouse_y, kx, by, 52, 11);
                c.fill_rect(kx, by, 52, 11, c.pal.input_bg);
                if hov {
                    c.rect_outline(kx, by, 52, 11, c.pal.list_sel);
                }
                c.draw_text_clipped_flat(kx + 4, by + 3, 7, &key_label, c.pal.text_green);
                if hov && self.mouse_clicked {
                    input.rebinding = Some(target);
                }
            }
            c.draw_text(x + 8, y + 80, "ANALOG L: P1 D-PAD", c.pal.text_dim);
            c.draw_text(x + 8, y + 90, "ANALOG R: NUMPAD 2/4/6/8", c.pal.text_dim);
            c.draw_text(x + 8, y + 100, "KB/MOUSE/GUN/TOUCH: AUTO", c.pal.text_green);
        } else {
            let port = self.input_tab;
            for (i, btn) in JoypadButton::STANDARD_12.iter().enumerate() {
                let col = (i / 6) as i32;
                let row = (i % 6) as i32;
                let bx = x + 8 + col * 102;
                let by = y + 32 + row * 15;
                c.draw_text(bx, by + 3, btn.label(), c.pal.text);
                let target = RebindTarget { port, button: *btn };
                let key_label = if input.rebinding == Some(target) {
                    "---".into()
                } else {
                    short_key_label(binding_for(&cfg.keys, port, *btn))
                };
                let kx = bx + 42;
                let hov = interactive && point_in(self.mouse_x, self.mouse_y, kx, by, 52, 11);
                c.fill_rect(kx, by, 52, 11, c.pal.input_bg);
                if hov {
                    c.rect_outline(kx, by, 52, 11, c.pal.list_sel);
                }
                c.draw_text_clipped_flat(kx + 4, by + 3, 7, &key_label, c.pal.text_green);
                if hov && self.mouse_clicked {
                    input.rebinding = Some(target);
                }
            }
        }

        c.divider(x + 8, y + h - 23, w - 16);
        let def_y = y + h - 18;
        let def_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 8, def_y, 64, 12);
        c.draw_button(x + 8, def_y, 64, 12, "DEFAULTS", def_hov, false);
        if def_hov && self.mouse_clicked {
            cfg.keys = Default::default();
            input.rebinding = None;
            self.pending_actions.push(GuiAction::SaveConfig);
        }

        // Classic deep-navy floating prompt modal when waiting for key capture
        if let Some(target) = input.rebinding {
            let pw = 148;
            let ph = 38;
            let px = x + (w - pw) / 2;
            let py = y + (h - ph) / 2;
            c.fill_rect(px, py, pw, ph, 0x0000_0048);
            c.rect_outline(px, py, pw, ph, c.pal.win_hi);
            c.draw_text_flat(
                px + 6,
                py + 6,
                &format!("ENTER KEY FOR P{} {}", target.port + 1, target.button.label()),
                c.pal.text,
            );
            c.draw_text_flat(px + 6, py + 16, "OR BUTTON TO USE", c.pal.text);
            c.draw_text_flat(px + 6, py + 26, "(ESC TO CANCEL)", c.pal.text_dim);
        }
    }

    pub(super) fn draw_video_window(
        &mut self,
        c: &mut Canvas,
        x: i32,
        y: i32,
        w: i32,
        _h: i32,
        interactive: bool,
        cfg: &mut Config,
    ) {
        c.draw_text(x + 8, y + 19, "WINDOW SCALE:", c.pal.text_dim);
        for (i, sc) in [1u32, 2, 3, 4].iter().enumerate() {
            let bx = x + 8 + (i as i32) * 32;
            let by = y + 28;
            let hov = interactive && point_in(self.mouse_x, self.mouse_y, bx, by, 28, 12);
            c.draw_button(bx, by, 28, 12, &format!("{}X", sc), hov, cfg.video.scale == *sc);
            if hov && self.mouse_clicked {
                cfg.video.scale = *sc;
                cfg.video.fullscreen = false;
                self.pending_actions.push(GuiAction::ApplyVideo);
            }
        }

        let fs_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 8, y + 45, 90, 9);
        c.draw_checkbox(x + 8, y + 45, cfg.video.fullscreen, "FULLSCREEN", fs_hov);
        if fs_hov && self.mouse_clicked {
            cfg.video.fullscreen = !cfg.video.fullscreen;
            self.pending_actions.push(GuiAction::ApplyVideo);
        }

        let fps_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 106, y + 45, 74, 9);
        c.draw_checkbox(x + 106, y + 45, cfg.video.show_fps, "SHOW FPS", fps_hov);
        if fps_hov && self.mouse_clicked {
            cfg.video.show_fps = !cfg.video.show_fps;
            self.pending_actions.push(GuiAction::SaveConfig);
        }

        c.divider(x + 8, y + 57, w - 16);
        c.draw_text(x + 8, y + 62, "ASPECT RATIO:", c.pal.text_dim);
        let aspects = [
            AspectRatio::FourThree,
            AspectRatio::EightSeven,
            AspectRatio::SixteenNine,
            AspectRatio::Stretch,
        ];
        for (i, ar) in aspects.iter().enumerate() {
            let bx = x + 8 + (i as i32) * 48;
            let by = y + 71;
            let hov = interactive && point_in(self.mouse_x, self.mouse_y, bx, by, 45, 12);
            c.draw_button(bx, by, 45, 12, ar.name(), hov, cfg.video.aspect_ratio == *ar);
            if hov && self.mouse_clicked {
                cfg.video.aspect_ratio = *ar;
                self.pending_actions.push(GuiAction::ApplyVideo);
            }
        }

        c.divider(x + 8, y + 87, w - 16);
        c.draw_text(x + 8, y + 92, "VIDEO FILTER:", c.pal.text_dim);
        let filters = [
            VideoFilter::None,
            VideoFilter::Scanlines25,
            VideoFilter::Scanlines50,
            VideoFilter::Scanlines100,
            VideoFilter::Interpolation,
            VideoFilter::Scale2x,
            VideoFilter::SuperEagle,
            VideoFilter::CrtPhosphor,
            VideoFilter::Greyscale,
        ];
        for (i, flt) in filters.iter().enumerate() {
            let col = (i / 5) as i32;
            let row = (i % 5) as i32;
            let bx = x + 8 + col * 100;
            let by = y + 102 + row * 12;
            let hov = interactive && point_in(self.mouse_x, self.mouse_y, bx, by, 96, 9);
            c.draw_checkbox(bx, by, cfg.video.filter == *flt, flt.name(), hov);
            if hov && self.mouse_clicked {
                cfg.video.filter = *flt;
                self.pending_actions.push(GuiAction::SaveConfig);
            }
        }
    }

    pub(super) fn draw_sound_window(
        &mut self,
        c: &mut Canvas,
        x: i32,
        y: i32,
        w: i32,
        _h: i32,
        interactive: bool,
        cfg: &mut Config,
    ) {
        let en_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 8, y + 20, 100, 9);
        c.draw_checkbox(x + 8, y + 20, cfg.sound.enabled, "ENABLE SOUND", en_hov);
        if en_hov && self.mouse_clicked {
            cfg.sound.enabled = !cfg.sound.enabled;
            self.pending_actions.push(GuiAction::ApplyAudio);
        }

        c.divider(x + 8, y + 33, w - 16);
        let vol_txt = format!("VOLUME: {}%", cfg.sound.volume);
        c.draw_text(x + 8, y + 39, &vol_txt, c.pal.text);
        let sx = x + 8;
        let sy = y + 50;
        let sw = w - 16;
        c.draw_slider(sx, sy, sw, cfg.sound.volume as u32, 100, c.pal.text_green);
        if interactive
            && self.mouse_down
            && point_in(self.mouse_x, self.mouse_y, sx - 2, sy - 2, sw + 4, 12)
        {
            let rel = ((self.mouse_x - sx).clamp(0, sw) * 100) / sw.max(1);
            cfg.sound.volume = rel as u8;
            self.pending_actions.push(GuiAction::ApplyAudio);
        }
    }

    pub(super) fn draw_speed_window(
        &mut self,
        c: &mut Canvas,
        x: i32,
        y: i32,
        w: i32,
        _h: i32,
        interactive: bool,
        cfg: &mut Config,
    ) {
        let th_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 8, y + 20, 130, 9);
        c.draw_checkbox(x + 8, y + 20, cfg.speed.throttle, "AUTO FRAME RATE", th_hov);
        if th_hov && self.mouse_clicked {
            cfg.speed.throttle = !cfg.speed.throttle;
            self.pending_actions.push(GuiAction::SaveConfig);
        }

        c.divider(x + 8, y + 33, w - 16);
        c.draw_text(x + 8, y + 39, "FAST FORWARD SPEED:", c.pal.text_dim);
        for (i, mult) in [2u32, 4, 8].iter().enumerate() {
            let bx = x + 8 + (i as i32) * 38;
            let by = y + 50;
            let hov = interactive && point_in(self.mouse_x, self.mouse_y, bx, by, 32, 12);
            c.draw_button(
                bx,
                by,
                32,
                12,
                &format!("{}X", mult),
                hov,
                cfg.speed.fast_forward_multiplier == *mult,
            );
            if hov && self.mouse_clicked {
                cfg.speed.fast_forward_multiplier = *mult;
                self.pending_actions.push(GuiAction::SaveConfig);
            }
        }
    }

    pub(super) fn draw_options_window(
        &mut self,
        c: &mut Canvas,
        x: i32,
        y: i32,
        _w: i32,
        _h: i32,
        interactive: bool,
        cfg: &mut Config,
    ) {
        let sram_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 8, y + 21, 130, 9);
        c.draw_checkbox(x + 8, y + 21, cfg.speed.auto_save_sram, "AUTO-SAVE SRAM", sram_hov);
        if sram_hov && self.mouse_clicked {
            cfg.speed.auto_save_sram = !cfg.speed.auto_save_sram;
            self.pending_actions.push(GuiAction::SaveConfig);
        }

        let pf_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 8, y + 36, 140, 9);
        c.draw_checkbox(
            x + 8,
            y + 36,
            cfg.speed.pause_on_focus_loss,
            "PAUSE UNFOCUSED",
            pf_hov,
        );
        if pf_hov && self.mouse_clicked {
            cfg.speed.pause_on_focus_loss = !cfg.speed.pause_on_focus_loss;
            self.pending_actions.push(GuiAction::SaveConfig);
        }

        let rw_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 8, y + 51, 140, 9);
        c.draw_checkbox(x + 8, y + 51, cfg.speed.rewind_enabled, "ENABLE REWIND", rw_hov);
        if rw_hov && self.mouse_clicked {
            cfg.speed.rewind_enabled = !cfg.speed.rewind_enabled;
            self.pending_actions.push(GuiAction::SaveConfig);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_paths_window(
        &mut self,
        c: &mut Canvas,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        interactive: bool,
        blink: bool,
        cfg: &mut Config,
    ) {
        let fields = [
            ("ROM DIR:", TextField::PathRom, cfg.paths.rom_dir.clone()),
            ("CORE DIR:", TextField::PathCore, cfg.paths.core_dir.clone()),
            ("SAVE DIR:", TextField::PathSave, cfg.paths.save_dir.clone()),
            ("SYS DIR:", TextField::PathSystem, cfg.paths.system_dir.clone()),
        ];

        for (i, (label, tf, val)) in fields.iter().enumerate() {
            let fy = y + 19 + (i as i32) * 23;
            c.draw_text(x + 8, fy, label, c.pal.text_dim);
            let iy = fy + 8;
            let iw = w - 16;
            if interactive
                && self.mouse_clicked
                && point_in(self.mouse_x, self.mouse_y, x + 8, iy, iw, 11)
            {
                self.focused_field = *tf;
            }
            c.draw_text_input(x + 8, iy, iw, val, self.focused_field == *tf, blink);
        }

        let btn_y = y + h - 18;
        let sv_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 8, btn_y, 64, 12);
        c.draw_button(x + 8, btn_y, 64, 12, "SAVE CFG", sv_hov, false);
        if sv_hov && self.mouse_clicked {
            cfg.ensure_dirs();
            self.pending_actions.push(GuiAction::SaveConfig);
            self.pending_actions.push(GuiAction::Osd("PATHS SAVED.".into()));
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_cheat_add_window(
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

    pub(super) fn draw_cheat_browse_window(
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
    pub(super) fn draw_cheat_search_window(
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
            if let (Some(val), Some(&(addr, _, _)), Some(cr)) = (
                parse_val(&self.search_val),
                self.search_matches.get(self.search_sel),
                core.as_ref(),
            ) {
                if cr.poke_system_ram(addr, val) {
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

    pub(super) fn draw_gui_opt_window(
        &mut self,
        c: &mut Canvas,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        interactive: bool,
        cfg: &mut Config,
    ) {
        c.draw_text(x + 8, y + 18, "BG EFFECT:", c.pal.text_dim);
        let effects = [
            GuiEffect::Snow,
            GuiEffect::Water,
            GuiEffect::Burn,
            GuiEffect::Smoke,
            GuiEffect::None,
        ];
        for (i, fx) in effects.iter().enumerate() {
            let bx = x + 8 + (i as i32) * 39;
            let by = y + 27;
            let hov = interactive && point_in(self.mouse_x, self.mouse_y, bx, by, 36, 11);
            c.draw_button(bx, by, 36, 11, fx.name(), hov, cfg.gui.effect == *fx);
            if hov && self.mouse_clicked {
                cfg.gui.effect = *fx;
                self.pending_actions.push(GuiAction::SaveConfig);
            }
        }

        let c1 = interactive && point_in(self.mouse_x, self.mouse_y, x + 8, y + 43, 76, 9);
        let c2 = interactive && point_in(self.mouse_x, self.mouse_y, x + 104, y + 43, 94, 9);
        let c3 = interactive && point_in(self.mouse_x, self.mouse_y, x + 8, y + 55, 92, 9);
        let c4 = interactive && point_in(self.mouse_x, self.mouse_y, x + 104, y + 55, 88, 9);

        c.draw_checkbox(x + 8, y + 43, cfg.gui.shadow, "SHADOW", c1);
        c.draw_checkbox(x + 104, y + 43, cfg.gui.transparent, "TRANSPARENT", c2);
        c.draw_checkbox(x + 8, y + 55, cfg.gui.custom_cursor, "PIXEL CURSOR", c3);
        c.draw_checkbox(x + 104, y + 55, cfg.gui.show_clock, "SHOW CLOCK", c4);

        if c1 && self.mouse_clicked {
            cfg.gui.shadow = !cfg.gui.shadow;
            self.pending_actions.push(GuiAction::SaveConfig);
        }
        if c2 && self.mouse_clicked {
            cfg.gui.transparent = !cfg.gui.transparent;
            self.pending_actions.push(GuiAction::SaveConfig);
        }
        if c3 && self.mouse_clicked {
            cfg.gui.custom_cursor = !cfg.gui.custom_cursor;
            self.pending_actions.push(GuiAction::SaveConfig);
        }
        if c4 && self.mouse_clicked {
            cfg.gui.show_clock = !cfg.gui.show_clock;
            self.pending_actions.push(GuiAction::SaveConfig);
        }

        c.divider(x + 8, y + 67, w - 16);
        // Classic WIN / TITLE / BACK color selector tabs
        let tabs = [("WIN", 0u8), ("TITLE", 1u8), ("BACK", 2u8)];
        for (i, (lbl, tab_id)) in tabs.iter().enumerate() {
            let bx = x + 8 + (i as i32) * 44;
            let by = y + 73;
            let hov = interactive && point_in(self.mouse_x, self.mouse_y, bx, by, 40, 11);
            c.draw_button(bx, by, 40, 11, lbl, hov, self.gui_color_tab == *tab_id);
            if hov && self.mouse_clicked {
                self.gui_color_tab = *tab_id;
            }
        }

        let (cur_r, cur_g, cur_b) = match self.gui_color_tab {
            1 => (cfg.gui.title_r, cfg.gui.title_g, cfg.gui.title_b),
            2 => (cfg.gui.bg_r, cfg.gui.bg_g, cfg.gui.bg_b),
            _ => (cfg.gui.win_r, cfg.gui.win_g, cfg.gui.win_b),
        };

        let sw = (w - 48).max(40);
        let sliders = [
            ("R", y + 90, cur_r, 0x00E8_3838),
            ("G", y + 104, cur_g, 0x0038_E848),
            ("B", y + 118, cur_b, 0x0040_78FF),
        ];
        for (idx, (lbl, sy, val, col)) in sliders.iter().enumerate() {
            c.draw_text(x + 8, *sy, lbl, c.pal.text);
            c.draw_slider(x + 18, *sy, sw, *val as u32, 31, *col);
            c.draw_text(x + 22 + sw, *sy, &format!("{:02}", val), c.pal.text_dim);
            if interactive
                && self.mouse_down
                && point_in(self.mouse_x, self.mouse_y, x + 16, *sy - 1, sw + 4, 9)
            {
                let v = (((self.mouse_x - (x + 18)).clamp(0, sw) * 31) / sw.max(1)) as u8;
                match (self.gui_color_tab, idx) {
                    (0, 0) => cfg.gui.win_r = v,
                    (0, 1) => cfg.gui.win_g = v,
                    (0, _) => cfg.gui.win_b = v,
                    (1, 0) => cfg.gui.title_r = v,
                    (1, 1) => cfg.gui.title_g = v,
                    (1, _) => cfg.gui.title_b = v,
                    (_, 0) => cfg.gui.bg_r = v,
                    (_, 1) => cfg.gui.bg_g = v,
                    (_, _) => cfg.gui.bg_b = v,
                }
            }
        }

        let rst_y = y + h - 18;
        let rst_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 8, rst_y, 60, 12);
        c.draw_button(x + 8, rst_y, 60, 12, "DEFAULTS", rst_hov, false);
        if rst_hov && self.mouse_clicked {
            cfg.gui = Default::default();
            self.pending_actions.push(GuiAction::SaveConfig);
        }
    }

    pub(super) fn draw_core_info_window(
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

    pub(super) fn draw_core_options_window(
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

    pub(super) fn draw_disk_control_window(
        &mut self,
        c: &mut Canvas,
        x: i32,
        y: i32,
        _w: i32,
        h: i32,
        interactive: bool,
        core: &Option<LibretroCore>,
    ) {
        let Some(cr) = core.as_ref() else {
            c.draw_text(x + 8, y + 20, "NO CORE LOADED.", c.pal.text_dim);
            return;
        };
        let dc = cr.disk_control();
        if !dc.is_supported() {
            c.draw_text(x + 8, y + 20, "CORE DOES NOT SUPPORT", c.pal.text_dim);
            c.draw_text(x + 8, y + 32, "MULTI-DISC SWAPPING.", c.pal.text_dim);
            return;
        }
        let ejected = dc.is_ejected();
        let idx = dc.image_index();
        let total = dc.num_images();

        c.draw_text(
            x + 8,
            y + 18,
            &format!("TRAY: {}", if ejected { "EJECTED" } else { "CLOSED" }),
            if ejected { c.pal.text_accent } else { c.pal.text_green },
        );
        c.draw_text(
            x + 8,
            y + 30,
            &format!("DISC: {} / {}", idx + 1, total.max(1)),
            c.pal.text,
        );

        let by = y + h - 20;
        let ej_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 8, by, 58, 12);
        let pr_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 70, by, 48, 12);
        let nx_hov = interactive && point_in(self.mouse_x, self.mouse_y, x + 122, by, 48, 12);
        c.draw_button(
            x + 8,
            by,
            58,
            12,
            if ejected { "INSERT" } else { "EJECT" },
            ej_hov,
            false,
        );
        c.draw_button(x + 70, by, 48, 12, "PREV", pr_hov, false);
        c.draw_button(x + 122, by, 48, 12, "NEXT", nx_hov, false);

        if ej_hov && self.mouse_clicked {
            let _ = dc.set_eject_state(!ejected);
            self.pending_actions.push(GuiAction::Osd(if !ejected {
                "DISC EJECTED.".into()
            } else {
                "DISC INSERTED.".into()
            }));
        }
        if pr_hov && self.mouse_clicked && total > 1 {
            let next = if idx == 0 { total - 1 } else { idx - 1 };
            let _ = dc.set_eject_state(true);
            let _ = dc.set_image_index(next);
            let _ = dc.set_eject_state(false);
            self.pending_actions
                .push(GuiAction::Osd(format!("DISC {} SELECTED.", next + 1)));
        }
        if nx_hov && self.mouse_clicked && total > 1 {
            let next = (idx + 1) % total;
            let _ = dc.set_eject_state(true);
            let _ = dc.set_image_index(next);
            let _ = dc.set_eject_state(false);
            self.pending_actions
                .push(GuiAction::Osd(format!("DISC {} SELECTED.", next + 1)));
        }
    }

    pub(super) fn draw_misc_keys_window(&self, c: &mut Canvas, x: i32, y: i32) {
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

    pub(super) fn draw_about_window(&self, c: &mut Canvas, x: i32, y: i32, w: i32) {
        c.draw_text(x + 8, y + 21, "ZEMU V0.1.0", c.pal.text_accent);
        c.divider(x + 8, y + 31, w - 16);
        c.draw_text(x + 8, y + 37, "RETRO 16-BIT LIBRETRO", c.pal.text);
        c.draw_text(x + 8, y + 48, "FRONTEND IN RUST+WINIT", c.pal.text);
        c.draw_text(x + 8, y + 61, "BUILT-IN CORE DOWNLOADER", c.pal.text_green);
        c.draw_text(x + 8, y + 73, "PRESS ESC TO TOGGLE GUI", c.pal.text_dim);
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_netplay_window(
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
