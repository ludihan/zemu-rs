use crate::config::Config;
use crate::downloader::{CoreDownloader, DownloadStatus, RemoteCore};
use crate::gui::canvas::{Canvas, point_in};
use crate::gui::types::{GuiAction, LoadMode, WindowKind};
use crate::gui::{GuiState, TextField};
use crate::libretro::LibretroCore;
use std::path::{Path, PathBuf};

impl GuiState {
    #[allow(clippy::too_many_arguments)]
    pub(in crate::gui) fn draw_load_window(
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

    pub(in crate::gui) fn trigger_load(&mut self, mode: LoadMode, path: PathBuf) {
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
    pub(in crate::gui) fn draw_downloader_window(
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

    pub(in crate::gui) fn draw_pick_state_window(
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

    pub(in crate::gui) fn draw_disk_control_window(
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

}
