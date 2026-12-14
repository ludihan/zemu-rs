use super::GuiState;
use crate::config::Config;
use crate::downloader::CoreDownloader;
use crate::gui::canvas::{Canvas, point_in};
use crate::gui::effects::BASE_GUI_W;
use crate::gui::types::{GuiAction, LoadMode, TopMenu, WindowKind};
use crate::libretro::LibretroCore;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

enum MenuItem {
    Entry(&'static str, i32),
    Sep,
}

impl GuiState {
    pub(super) fn dropdown_entry_count(&self, menu: TopMenu, cfg: &Config) -> usize {
        match menu {
            TopMenu::Quick => 1 + cfg.recent.len(),
            TopMenu::Game => 10,
            TopMenu::Config => 6,
            TopMenu::Cheat => 3,
            TopMenu::Netplay => 1,
            TopMenu::Misc => 5,
        }
    }

    pub(super) fn activate_dropdown_index(
        &mut self,
        menu: TopMenu,
        idx: usize,
        cfg: &Config,
        core: Option<&LibretroCore>,
        downloader: &CoreDownloader,
    ) {
        self.open_menu = None;
        if menu == TopMenu::Quick {
            if idx == 0 {
                self.pending_actions.push(GuiAction::ResumeGame);
            } else if let Some(entry) = cfg.recent.get(idx - 1) {
                self.pending_actions.push(GuiAction::LoadRecent(
                    PathBuf::from(&entry.core_path),
                    entry.rom_path.as_ref().map(PathBuf::from),
                ));
            }
            return;
        }
        let ids: &[i32] = match menu {
            TopMenu::Game => &[1, 2, 3, 4, 5, 46, 45, 6, 7, 8, 9],
            TopMenu::Config => &[10, 11, 12, 13, 14, 15],
            TopMenu::Cheat => &[20, 21, 22],
            TopMenu::Netplay => &[30],
            TopMenu::Misc => &[40, 41, 42, 43, 44],
            TopMenu::Quick => &[],
        };
        if let Some(&id) = ids.get(idx) {
            self.dispatch_menu_id(id, cfg, core, downloader);
        }
    }

    fn dispatch_menu_id(
        &mut self,
        id: i32,
        cfg: &Config,
        core: Option<&LibretroCore>,
        downloader: &CoreDownloader,
    ) {
        match id {
            1 => self.open_window(WindowKind::Load(LoadMode::Rom), cfg, core, downloader),
            2 => self.open_window(WindowKind::Load(LoadMode::Core), cfg, core, downloader),
            3 => self.open_window(WindowKind::CoreDownloader, cfg, core, downloader),
            4 => self.pending_actions.push(GuiAction::ResumeGame),
            5 => self.pending_actions.push(GuiAction::ResetGame),
            6 => self.pending_actions.push(GuiAction::SaveState(self.state_slot)),
            7 => self.pending_actions.push(GuiAction::LoadState(self.state_slot)),
            8 => self.open_window(WindowKind::PickState, cfg, core, downloader),
            9 => self.pending_actions.push(GuiAction::Quit),
            10 => self.open_window(WindowKind::ConfigInput, cfg, core, downloader),
            11 => self.open_window(WindowKind::ConfigVideo, cfg, core, downloader),
            12 => self.open_window(WindowKind::ConfigSound, cfg, core, downloader),
            13 => self.open_window(WindowKind::ConfigSpeed, cfg, core, downloader),
            14 => self.open_window(WindowKind::ConfigPaths, cfg, core, downloader),
            15 => self.open_window(WindowKind::ConfigOptions, cfg, core, downloader),
            20 => self.open_window(WindowKind::CheatAdd, cfg, core, downloader),
            21 => self.open_window(WindowKind::CheatBrowse, cfg, core, downloader),
            22 => self.open_window(WindowKind::CheatSearch, cfg, core, downloader),
            30 => self.open_window(WindowKind::Netplay, cfg, core, downloader),
            40 => self.open_window(WindowKind::CoreInfo, cfg, core, downloader),
            41 => self.open_window(WindowKind::CoreOptions, cfg, core, downloader),
            42 => self.open_window(WindowKind::MiscKeys, cfg, core, downloader),
            43 => self.open_window(WindowKind::GuiOpt, cfg, core, downloader),
            44 => self.open_window(WindowKind::About, cfg, core, downloader),
            45 => self.pending_actions.push(GuiAction::UnloadCore),
            46 => self.open_window(WindowKind::DiskControl, cfg, core, downloader),
            _ => {}
        }
    }


    pub(super) fn handle_and_draw_menubar(
        &mut self,
        c: &mut Canvas,
        cfg: &Config,
        core: &Option<LibretroCore>,
        downloader: &CoreDownloader,
    ) {
        let bar_w = self.gui_w as i32;
        if c.shadow {
            c.fill_rect_alpha(0, 14, bar_w, 4, 0x0000_0000, 92);
        }
        c.fill_vgrad(0, 0, bar_w, 14, c.pal.bar_top, c.pal.bar_bot, 256);
        c.hline(0, 0, bar_w, 0x0040_84FF);
        c.hline(0, 13, bar_w, 0x0000_0E50);

        // Keep the topbar items centered in the middle 256px band when in widescreen
        let ox = ((bar_w - BASE_GUI_W as i32) / 2).max(0);

        let items: [(TopMenu, &str, i32, i32); 6] = [
            (TopMenu::Quick, "↓", ox + 2, 11),
            (TopMenu::Game, "GAME", ox + 15, 31),
            (TopMenu::Config, "CONFIG", ox + 49, 43),
            (TopMenu::Cheat, "CHEAT", ox + 95, 37),
            (TopMenu::Netplay, "NETPLAY", ox + 135, 49),
            (TopMenu::Misc, "MISC", ox + 187, 31),
        ];

        let mut clicked_menu_bar = false;
        for (menu, label, x, w) in items {
            let hovered = point_in(self.mouse_x, self.mouse_y, x, 2, w, 10);
            let is_open = self.open_menu == Some(menu);
            c.draw_menu_button(x, 2, w, 10, label, hovered, is_open);

            if hovered && self.mouse_clicked {
                clicked_menu_bar = true;
                if self.open_menu == Some(menu) {
                    self.open_menu = None;
                } else {
                    self.open_menu = Some(menu);
                }
            } else if hovered && self.open_menu.is_some() {
                self.open_menu = Some(menu);
            }
        }

        // Right-side classic grey [□] (fullscreen toggle) and [X] (quit) buttons on the topbar
        let fx = ox + BASE_GUI_W as i32 - 24;
        let f_hov = point_in(self.mouse_x, self.mouse_y, fx, 2, 10, 10);
        c.draw_menu_button(fx, 2, 10, 10, "", f_hov, false);
        c.rect_outline(fx + 3, 5, 4, 4, c.pal.text);
        if f_hov && self.mouse_clicked {
            self.pending_actions.push(GuiAction::ToggleFullscreen);
        }

        let qx = ox + BASE_GUI_W as i32 - 12;
        let q_hov = point_in(self.mouse_x, self.mouse_y, qx, 2, 10, 10);
        c.draw_menu_button(qx, 2, 10, 10, "X", q_hov, false);
        if q_hov && self.mouse_clicked {
            self.pending_actions.push(GuiAction::Quit);
        }

        // Clock right beside the [X] button if enabled and there is room
        if cfg.gui.show_clock && bar_w > BASE_GUI_W as i32 + 44 {
            let secs = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let mins = (secs / 60) % 60;
            let hrs = (secs / 3600) % 24;
            let clock = format!("{:02}:{:02}", hrs, mins);
            c.draw_text(bar_w - 34, 4, &clock, c.pal.text);
        }

        // Draw open dropdown (classic grey panel + magenta selection highlight!)
        if let Some(menu) = self.open_menu {
            if menu == TopMenu::Quick {
                // Quick-load / Recent Games dropdown
                let dx = ox + 2;
                let dy = 14;
                let dw = 108;
                let row_count = 1 + cfg.recent.len();
                let dh = (row_count as i32) * 10 + if cfg.recent.is_empty() { 6 } else { 10 };
                c.draw_dropdown_panel(dx, dy, dw, dh);

                let mut clicked_item = false;
                let mut cy = dy + 3;
                let res_hov = point_in(self.mouse_x, self.mouse_y, dx + 2, cy, dw - 4, 10);
                if res_hov {
                    c.fill_rect(dx + 2, cy, dw - 4, 10, c.pal.list_sel);
                }
                c.draw_text(dx + 6, cy + 2, "RESUME [ESC]", c.pal.text);
                if res_hov && self.mouse_clicked {
                    clicked_item = true;
                    self.open_menu = None;
                    self.pending_actions.push(GuiAction::ResumeGame);
                }
                cy += 10;

                if !cfg.recent.is_empty() {
                    c.menu_divider(dx + 3, cy + 1, dw - 6);
                    cy += 4;
                    for entry in &cfg.recent {
                        let hov = point_in(self.mouse_x, self.mouse_y, dx + 2, cy, dw - 4, 10);
                        if hov {
                            c.fill_rect(dx + 2, cy, dw - 4, 10, c.pal.list_sel);
                        }
                        c.draw_text_clipped(dx + 6, cy + 2, 16, &entry.label, c.pal.text);
                        if hov && self.mouse_clicked {
                            clicked_item = true;
                            self.open_menu = None;
                            self.pending_actions.push(GuiAction::LoadRecent(
                                PathBuf::from(&entry.core_path),
                                entry.rom_path.as_ref().map(PathBuf::from),
                            ));
                        }
                        cy += 10;
                    }
                }
                if self.mouse_clicked && !clicked_menu_bar && !clicked_item {
                    self.open_menu = None;
                }
            } else {
            let (dx, entries): (i32, Vec<MenuItem>) = match menu {
                TopMenu::Game => (
                    ox + 15,
                    vec![
                        MenuItem::Entry("LOAD", 1),
                        MenuItem::Entry("LOAD CORE", 2),
                        MenuItem::Entry("GET CORES", 3),
                        MenuItem::Entry("RUN  [ESC]", 4),
                        MenuItem::Entry("RESET", 5),
                        MenuItem::Entry("DISC CTRL", 46),
                        MenuItem::Entry("UNLOAD CORE", 45),
                        MenuItem::Sep,
                        MenuItem::Entry("SAVE STATE", 6),
                        MenuItem::Entry("OPEN STATE", 7),
                        MenuItem::Entry("PICK STATE", 8),
                        MenuItem::Sep,
                        MenuItem::Entry("QUIT", 9),
                    ],
                ),
                TopMenu::Config => (
                    ox + 49,
                    vec![
                        MenuItem::Entry("INPUT", 10),
                        MenuItem::Sep,
                        MenuItem::Entry("VIDEO", 11),
                        MenuItem::Entry("SOUND", 12),
                        MenuItem::Entry("SPEED", 13),
                        MenuItem::Sep,
                        MenuItem::Entry("PATHS", 14),
                        MenuItem::Entry("OPTIONS", 15),
                    ],
                ),
                TopMenu::Cheat => (
                    ox + 95,
                    vec![
                        MenuItem::Entry("ADD CODE", 20),
                        MenuItem::Entry("BROWSE", 21),
                        MenuItem::Entry("SEARCH", 22),
                    ],
                ),
                TopMenu::Netplay => (ox + 135, vec![MenuItem::Entry("INTERNET", 30)]),
                TopMenu::Misc => (
                    (ox + 174).min(bar_w - 82),
                    vec![
                        MenuItem::Entry("CORE INFO", 40),
                        MenuItem::Entry("CORE OPT", 41),
                        MenuItem::Sep,
                        MenuItem::Entry("MISC KEYS", 42),
                        MenuItem::Entry("GUI OPT", 43),
                        MenuItem::Sep,
                        MenuItem::Entry("ABOUT", 44),
                    ],
                ),
                TopMenu::Quick => (ox + 2, vec![]),
            };

            if !entries.is_empty() {
                let dw = 78;
                let mut dh = 6;
                for it in &entries {
                    dh += match it {
                        MenuItem::Entry(_, _) => 10,
                        MenuItem::Sep => 4,
                    };
                }
                let dy = 14;
                c.draw_dropdown_panel(dx, dy, dw, dh);

                let mut clicked_item = false;
                let mut cy = dy + 3;
                let mut entry_idx = 0usize;
                for it in &entries {
                    match it {
                        MenuItem::Sep => {
                            c.menu_divider(dx + 3, cy + 1, dw - 6);
                            cy += 4;
                        }
                        MenuItem::Entry(label, id) => {
                            let hov = point_in(self.mouse_x, self.mouse_y, dx + 2, cy, dw - 4, 10);
                            if hov {
                                self.menu_kb_sel = entry_idx;
                            }
                            if hov || self.menu_kb_sel == entry_idx {
                                c.fill_rect(dx + 2, cy, dw - 4, 10, c.pal.list_sel);
                            }
                            c.draw_text(dx + 6, cy + 2, label, c.pal.text);

                            if hov && self.mouse_clicked {
                                clicked_item = true;
                                self.open_menu = None;
                                self.dispatch_menu_id(*id, cfg, core.as_ref(), downloader);
                            }
                            entry_idx += 1;
                            cy += 10;
                        }
                    }
                }

                if self.mouse_clicked && !clicked_menu_bar && !clicked_item {
                    self.open_menu = None;
                }
            }
            }
        }
    }

}
