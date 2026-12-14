pub mod canvas;
pub mod effects;
pub mod font;
pub mod types;

pub use types::{GuiAction, GuiWindow, LoadMode, TopMenu, WindowKind};

use crate::config::{AspectRatio, Config, GuiEffect, VideoFilter};
use crate::downloader::{CoreDownloader, DownloadStatus, RemoteCore, core_extension};
use crate::input::{InputState, JoypadButton, RebindTarget, binding_for, short_key_label};
use crate::libretro::LibretroCore;
use canvas::{Canvas, point_in};
use effects::{BASE_GUI_H, BASE_GUI_W, BackgroundEffects};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use types::{window_default_size, window_min_size, window_title};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DragMode {
    None,
    Move { win_idx: usize, off_x: i32, off_y: i32 },
    Resize {
        win_idx: usize,
        start_mx: i32,
        start_my: i32,
        start_w: i32,
        start_h: i32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TextField {
    None,
    DownloaderFilter,
    CheatCode,
    CheatDesc,
    CheatSearchVal,
    PathRom,
    PathCore,
    PathSave,
    PathSystem,
    NetplayAddr,
    NetplayPort,
}

enum MenuItem {
    Entry(&'static str, i32),
    Sep,
}

pub struct GuiState {
    pub visible: bool,
    pub open_menu: Option<TopMenu>,
    menu_kb_sel: usize,
    pub windows: Vec<GuiWindow>,
    drag_mode: DragMode,

    pub gui_w: usize,
    pub gui_h: usize,

    pub mouse_x: i32,
    pub mouse_y: i32,
    pub mouse_down: bool,
    mouse_clicked: bool,
    mouse_double_clicked: bool,
    last_click_frame: u32,
    scroll_delta: i32,

    pub frame_count: u32,
    pub effects: BackgroundEffects,
    pub state_slot: u8,

    // File browser state
    browser_dir: PathBuf,
    browser_files: Vec<String>,
    browser_dirs: Vec<String>,
    browser_file_sel: usize,
    browser_file_scroll: usize,
    browser_dir_scroll: usize,

    // Core downloader UI state
    dl_filter: String,
    dl_scroll: usize,
    dl_selected: usize,

    // Cheats UI state
    cheat_code: String,
    cheat_desc: String,
    cheat_scroll: usize,
    cheat_sel: usize,

    // RAM Cheat Search state: (address, prev_val, cur_val)
    search_val: String,
    search_matches: Vec<(usize, u8, u8)>,
    search_scroll: usize,
    search_sel: usize,

    // Netplay UI state
    netplay_addr: String,
    netplay_port: String,
    pub netplay_status: String,
    pub netplay_active: bool,

    // Core options scroll
    core_opt_scroll: usize,

    // GUI OPT color slider tab (0=WIN, 1=TITLE, 2=BACK)
    gui_color_tab: u8,
    // CONFIG -> INPUT tab (0=#1 P1, 1=#2 P2, 2=EXT L2/R2/L3/R3)
    input_tab: u8,

    // Focused text field
    focused_field: TextField,

    // Pending actions queued during frame
    pending_actions: Vec<GuiAction>,
}

impl GuiState {
    pub fn new(cfg: &Config) -> Self {
        let start_dir = PathBuf::from(&cfg.paths.rom_dir);
        let browser_dir = if start_dir.is_dir() {
            start_dir
        } else {
            std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
        };
        Self {
            visible: true,
            open_menu: None,
            menu_kb_sel: 0,
            windows: Vec::new(),
            drag_mode: DragMode::None,
            gui_w: BASE_GUI_W,
            gui_h: BASE_GUI_H,
            mouse_x: (BASE_GUI_W / 2) as i32,
            mouse_y: (BASE_GUI_H / 2) as i32,
            mouse_down: false,
            mouse_clicked: false,
            mouse_double_clicked: false,
            last_click_frame: 0,
            scroll_delta: 0,
            frame_count: 0,
            effects: BackgroundEffects::new(),
            state_slot: 0,
            browser_dir,
            browser_files: Vec::new(),
            browser_dirs: Vec::new(),
            browser_file_sel: 0,
            browser_file_scroll: 0,
            browser_dir_scroll: 0,
            dl_filter: String::new(),
            dl_scroll: 0,
            dl_selected: 0,
            cheat_code: String::new(),
            cheat_desc: String::new(),
            cheat_scroll: 0,
            cheat_sel: 0,
            search_val: String::new(),
            search_matches: Vec::new(),
            search_scroll: 0,
            search_sel: 0,
            netplay_addr: "127.0.0.1:55435".into(),
            netplay_port: "55435".into(),
            netplay_status: "IDLE".into(),
            netplay_active: false,
            core_opt_scroll: 0,
            gui_color_tab: 0,
            input_tab: 0,
            focused_field: TextField::None,
            pending_actions: Vec::new(),
        }
    }

    pub fn set_dimensions(&mut self, w: usize, h: usize) {
        let w = w.max(BASE_GUI_W);
        let h = h.max(BASE_GUI_H);
        self.gui_w = w;
        self.gui_h = h;
        self.mouse_x = self.mouse_x.clamp(0, w as i32 - 1);
        self.mouse_y = self.mouse_y.clamp(0, h as i32 - 1);
        // Keep open windows inside bounds when desktop resizes
        for win in &mut self.windows {
            win.w = win.w.min(w as i32 - 4);
            win.h = win.h.min(h as i32 - 16);
            win.x = win.x.clamp(2, (w as i32 - win.w - 2).max(2));
            win.y = win.y.clamp(15, (h as i32 - win.h - 2).max(15));
        }
    }

    pub fn has_open_windows(&self) -> bool {
        !self.windows.is_empty()
    }

    pub fn close_top_window(&mut self) {
        self.windows.pop();
        self.drag_mode = DragMode::None;
        if self.windows.is_empty() {
            self.focused_field = TextField::None;
        }
    }

    pub fn on_mouse_move(&mut self, x: i32, y: i32) {
        self.mouse_x = x.clamp(0, self.gui_w as i32 - 1);
        self.mouse_y = y.clamp(0, self.gui_h as i32 - 1);
        self.effects.disturb_water(self.mouse_x, self.mouse_y);

        match self.drag_mode {
            DragMode::Move {
                win_idx,
                off_x,
                off_y,
            } => {
                if let Some(win) = self.windows.get_mut(win_idx) {
                    let max_x = (self.gui_w as i32 - 32).max(2);
                    let max_y = (self.gui_h as i32 - 20).max(15);
                    win.x = (self.mouse_x - off_x).clamp(2 - win.w + 32, max_x);
                    win.y = (self.mouse_y - off_y).clamp(15, max_y);
                }
            }
            DragMode::Resize {
                win_idx,
                start_mx,
                start_my,
                start_w,
                start_h,
            } => {
                if let Some(win) = self.windows.get_mut(win_idx) {
                    let (min_w, min_h) = window_min_size(win.kind);
                    let max_w = (self.gui_w as i32 - win.x - 2).max(min_w);
                    let max_h = (self.gui_h as i32 - win.y - 2).max(min_h);
                    let dx = self.mouse_x - start_mx;
                    let dy = self.mouse_y - start_my;
                    win.w = (start_w + dx).clamp(min_w, max_w);
                    win.h = (start_h + dy).clamp(min_h, max_h);
                }
            }
            DragMode::None => {}
        }
    }

    pub fn on_mouse_button(&mut self, pressed: bool) {
        if pressed && !self.mouse_down {
            self.mouse_clicked = true;
            if self.frame_count.saturating_sub(self.last_click_frame) < 20 {
                self.mouse_double_clicked = true;
            }
            self.last_click_frame = self.frame_count;
        }
        if !pressed {
            self.drag_mode = DragMode::None;
        }
        self.mouse_down = pressed;
    }

    /// Keyboard navigation (←/→ top menu bar, ↑/↓ dropdown or list, Enter to activate).
    pub fn on_nav_key(
        &mut self,
        dir_x: i32,
        dir_y: i32,
        activate: bool,
        cfg: &Config,
        core: Option<&LibretroCore>,
        downloader: &CoreDownloader,
    ) {
        const MENUS: [TopMenu; 6] = [
            TopMenu::Quick,
            TopMenu::Game,
            TopMenu::Config,
            TopMenu::Cheat,
            TopMenu::Netplay,
            TopMenu::Misc,
        ];

        // If a dropdown menu is open, ←/→ switches menus, ↑/↓ moves highlight, Enter activates
        if let Some(cur) = self.open_menu {
            if dir_x != 0 {
                let idx = MENUS.iter().position(|&m| m == cur).unwrap_or(0) as i32;
                let next = (idx + dir_x).rem_euclid(MENUS.len() as i32) as usize;
                self.open_menu = Some(MENUS[next]);
                self.menu_kb_sel = 0;
                return;
            }
            let count = self.dropdown_entry_count(cur, cfg);
            if count > 0 {
                if dir_y != 0 {
                    self.menu_kb_sel =
                        (self.menu_kb_sel as i32 + dir_y).rem_euclid(count as i32) as usize;
                }
                if activate {
                    self.activate_dropdown_index(cur, self.menu_kb_sel, cfg, core, downloader);
                }
            }
            return;
        }

        // Open GAME menu on ←/→ if no windows are open
        if dir_x != 0 && self.windows.is_empty() {
            self.open_menu = Some(TopMenu::Game);
            self.menu_kb_sel = 0;
            return;
        }

        let Some(top) = self.windows.last().copied() else {
            return;
        };
        match top.kind {
            WindowKind::Load(mode) => {
                let len = self.browser_files.len();
                if len == 0 {
                    return;
                }
                if dir_y != 0 {
                    self.browser_file_sel =
                        (self.browser_file_sel as i32 + dir_y).clamp(0, len as i32 - 1) as usize;
                    if self.browser_file_sel < self.browser_file_scroll {
                        self.browser_file_scroll = self.browser_file_sel;
                    } else if self.browser_file_sel >= self.browser_file_scroll + 10 {
                        self.browser_file_scroll = self.browser_file_sel.saturating_sub(9);
                    }
                }
                if activate {
                    if let Some(fname) = self.browser_files.get(self.browser_file_sel) {
                        let target = self.browser_dir.join(fname);
                        self.trigger_load(mode, target);
                    }
                }
            }
            WindowKind::CoreDownloader => {
                let filter_up = self.dl_filter.to_uppercase();
                let filtered: Vec<RemoteCore> = downloader
                    .cores()
                    .into_iter()
                    .filter(|cr| filter_up.is_empty() || cr.display_name.contains(&filter_up))
                    .collect();
                if filtered.is_empty() {
                    return;
                }
                if dir_y != 0 {
                    self.dl_selected = (self.dl_selected as i32 + dir_y)
                        .clamp(0, filtered.len() as i32 - 1) as usize;
                    if self.dl_selected < self.dl_scroll {
                        self.dl_scroll = self.dl_selected;
                    } else if self.dl_selected >= self.dl_scroll + 10 {
                        self.dl_scroll = self.dl_selected.saturating_sub(9);
                    }
                }
                if activate {
                    if let Some(cr) = filtered.get(self.dl_selected) {
                        if cr.installed {
                            self.pending_actions
                                .push(GuiAction::LoadCore(Path::new(&cr.lib_name).to_path_buf()));
                        } else if !downloader.is_busy() {
                            downloader.download_core(cr.clone());
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn dropdown_entry_count(&self, menu: TopMenu, cfg: &Config) -> usize {
        match menu {
            TopMenu::Quick => 1 + cfg.recent.len(),
            TopMenu::Game => 10,
            TopMenu::Config => 6,
            TopMenu::Cheat => 3,
            TopMenu::Netplay => 1,
            TopMenu::Misc => 5,
        }
    }

    fn activate_dropdown_index(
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

    pub fn on_scroll(&mut self, lines: i32) {
        self.scroll_delta += lines;
    }

    pub fn is_text_input_focused(&self) -> bool {
        self.focused_field != TextField::None
    }

    pub fn on_text_char(&mut self, ch: char, cfg: &mut Config) {
        if !self.visible || self.focused_field == TextField::None {
            return;
        }
        if ch.is_control() {
            return;
        }
        let target = match self.focused_field {
            TextField::DownloaderFilter => &mut self.dl_filter,
            TextField::CheatCode => &mut self.cheat_code,
            TextField::CheatDesc => &mut self.cheat_desc,
            TextField::CheatSearchVal => &mut self.search_val,
            TextField::PathRom => &mut cfg.paths.rom_dir,
            TextField::PathCore => &mut cfg.paths.core_dir,
            TextField::PathSave => &mut cfg.paths.save_dir,
            TextField::PathSystem => &mut cfg.paths.system_dir,
            TextField::NetplayAddr => &mut self.netplay_addr,
            TextField::NetplayPort => &mut self.netplay_port,
            TextField::None => return,
        };
        if target.len() < 120 {
            target.push(ch);
            if self.focused_field == TextField::DownloaderFilter {
                self.dl_scroll = 0;
                self.dl_selected = 0;
            }
        }
    }

    pub fn on_backspace(&mut self, cfg: &mut Config) {
        let target = match self.focused_field {
            TextField::DownloaderFilter => &mut self.dl_filter,
            TextField::CheatCode => &mut self.cheat_code,
            TextField::CheatDesc => &mut self.cheat_desc,
            TextField::CheatSearchVal => &mut self.search_val,
            TextField::PathRom => &mut cfg.paths.rom_dir,
            TextField::PathCore => &mut cfg.paths.core_dir,
            TextField::PathSave => &mut cfg.paths.save_dir,
            TextField::PathSystem => &mut cfg.paths.system_dir,
            TextField::NetplayAddr => &mut self.netplay_addr,
            TextField::NetplayPort => &mut self.netplay_port,
            TextField::None => return,
        };
        target.pop();
        if self.focused_field == TextField::DownloaderFilter {
            self.dl_scroll = 0;
            self.dl_selected = 0;
        }
    }

    pub fn open_window(
        &mut self,
        kind: WindowKind,
        cfg: &Config,
        core: Option<&LibretroCore>,
        downloader: &CoreDownloader,
    ) {
        self.open_menu = None;
        self.focused_field = TextField::None;

        // If a window of the same family is already open, bring it to front (and update Load mode if needed)
        let existing_idx = self.windows.iter().position(|w| {
            matches!(
                (w.kind, kind),
                (WindowKind::Load(_), WindowKind::Load(_))
            ) || w.kind == kind
        });

        if let Some(idx) = existing_idx {
            let mut win = self.windows.remove(idx);
            win.kind = kind;
            self.windows.push(win);
        } else {
            let (def_w, def_h) = window_default_size(kind);
            let w = def_w.min(self.gui_w as i32 - 6);
            let h = def_h.min(self.gui_h as i32 - 18);
            // Cascade new windows slightly when multiple are open
            let cascade = ((self.windows.len() as i32) % 5) * 10;
            let base_x = ((self.gui_w as i32 - w) / 2).max(2);
            let base_y = (15 + (self.gui_h as i32 - 15 - h) / 2).max(16);
            let x = (base_x + cascade).clamp(2, (self.gui_w as i32 - w - 2).max(2));
            let y = (base_y + cascade).clamp(15, (self.gui_h as i32 - h - 2).max(15));
            self.windows.push(GuiWindow { kind, x, y, w, h });
        }

        match kind {
            WindowKind::Load(mode) => {
                let target_dir = match mode {
                    LoadMode::Rom => PathBuf::from(&cfg.paths.rom_dir),
                    LoadMode::Core => PathBuf::from(&cfg.paths.core_dir),
                };
                if target_dir.is_dir() {
                    self.browser_dir = target_dir;
                }
                self.refresh_browser(mode, core);
            }
            WindowKind::CoreDownloader => {
                self.focused_field = TextField::DownloaderFilter;
                if downloader.cores().is_empty() && !downloader.is_busy() {
                    downloader.fetch_index();
                } else {
                    downloader.refresh_installed_flags();
                }
            }
            WindowKind::CheatAdd => {
                self.focused_field = TextField::CheatCode;
            }
            _ => {}
        }
    }

    fn close_window_kind(&mut self, kind: WindowKind) {
        self.windows.retain(|w| w.kind != kind);
        self.drag_mode = DragMode::None;
    }

    fn refresh_browser(&mut self, mode: LoadMode, core: Option<&LibretroCore>) {
        self.browser_files.clear();
        self.browser_dirs.clear();
        self.browser_file_sel = 0;
        self.browser_file_scroll = 0;
        self.browser_dir_scroll = 0;

        if self.browser_dir.parent().is_some() {
            self.browser_dirs.push("..".into());
        }

        let Ok(entries) = fs::read_dir(&self.browser_dir) else {
            return;
        };
        let core_ext = core_extension();
        let valid_exts: Vec<String> = core
            .map(|c| c.info.valid_extensions.clone())
            .unwrap_or_default();

        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            if path.is_dir() {
                self.browser_dirs.push(name);
            } else if path.is_file() {
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                let include = match mode {
                    LoadMode::Core => ext == core_ext,
                    LoadMode::Rom => {
                        if valid_exts.is_empty() {
                            matches!(
                                ext.as_str(),
                                "sfc"
                                    | "smc"
                                    | "fig"
                                    | "swc"
                                    | "zip"
                                    | "nes"
                                    | "gb"
                                    | "gbc"
                                    | "gba"
                                    | "md"
                                    | "gen"
                                    | "bin"
                                    | "sms"
                                    | "gg"
                                    | "pce"
                                    | "n64"
                                    | "z64"
                                    | "v64"
                                    | "nds"
                                    | "cue"
                                    | "chd"
                            )
                        } else {
                            valid_exts.iter().any(|v| v == &ext) || ext == "zip"
                        }
                    }
                };
                if include {
                    self.browser_files.push(name);
                }
            }
        }
        self.browser_files.sort_by_key(|s| s.to_lowercase());
        if self.browser_dirs.len() > 1 {
            let start = if self.browser_dirs[0] == ".." { 1 } else { 0 };
            self.browser_dirs[start..].sort_by_key(|s| s.to_lowercase());
        }
    }

    pub fn render_and_update(
        &mut self,
        buf: &mut [u32],
        w: usize,
        h: usize,
        game_backdrop: Option<&[u32]>,
        cfg: &mut Config,
        core: &mut Option<LibretroCore>,
        input: &mut InputState,
        downloader: &CoreDownloader,
    ) -> Vec<GuiAction> {
        self.set_dimensions(w, h);
        self.frame_count = self.frame_count.wrapping_add(1);
        self.pending_actions.clear();

        self.effects.render(buf, w, h, &cfg.gui, game_backdrop);
        let mut canvas = Canvas::new(buf, w, h, &cfg.gui);

        // Before rendering windows, handle click-to-focus z-order promotion (when no dropdown is open)
        let mouse_on_menubar = self.mouse_y < 14;
        if self.open_menu.is_none() && self.mouse_clicked && !mouse_on_menubar {
            if let Some(hit_idx) = self
                .windows
                .iter()
                .rposition(|win| point_in(self.mouse_x, self.mouse_y, win.x, win.y, win.w, win.h))
            {
                let last_idx = self.windows.len() - 1;
                if hit_idx != last_idx {
                    let promoted = self.windows.remove(hit_idx);
                    self.windows.push(promoted);
                    self.focused_field = TextField::None;
                }
            } else {
                self.focused_field = TextField::None;
            }
        }

        // Determine which window (if any) is currently top-most under the mouse cursor
        let hovered_win_idx = if self.open_menu.is_none() && !mouse_on_menubar {
            self.windows
                .iter()
                .rposition(|win| point_in(self.mouse_x, self.mouse_y, win.x, win.y, win.w, win.h))
        } else {
            None
        };

        // Draw all open windows back-to-front; only the top-most window (or hovered top-most) handles input
        let mut close_idx: Option<usize> = None;
        let win_count = self.windows.len();
        for idx in 0..win_count {
            let win = self.windows[idx];
            let is_focused = idx + 1 == win_count;
            let is_interactive = is_focused
                && self.open_menu.is_none()
                && !mouse_on_menubar
                && (hovered_win_idx == Some(idx) || self.drag_mode != DragMode::None);

            let close_requested = self.handle_and_draw_window(
                &mut canvas,
                idx,
                win,
                is_focused,
                is_interactive,
                cfg,
                core,
                input,
                downloader,
            );
            if close_requested {
                close_idx = Some(idx);
            }
        }

        if let Some(idx) = close_idx {
            if idx < self.windows.len() {
                self.windows.remove(idx);
                self.drag_mode = DragMode::None;
                self.focused_field = TextField::None;
                input.rebinding = None;
            }
        }

        // Top menu bar & dropdowns (always on top, centered in widescreen!)
        self.handle_and_draw_menubar(&mut canvas, cfg, core, downloader);

        // Custom pixel cursor
        if cfg.gui.custom_cursor {
            canvas.draw_cursor(self.mouse_x, self.mouse_y);
        }

        // Reset one-shot input flags
        self.mouse_clicked = false;
        self.mouse_double_clicked = false;
        self.scroll_delta = 0;

        std::mem::take(&mut self.pending_actions)
    }

    fn handle_and_draw_menubar(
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

    #[allow(clippy::too_many_arguments)]
    fn handle_and_draw_window(
        &mut self,
        c: &mut Canvas,
        win_idx: usize,
        win: GuiWindow,
        focused: bool,
        interactive: bool,
        cfg: &mut Config,
        core: &mut Option<LibretroCore>,
        input: &mut InputState,
        downloader: &CoreDownloader,
    ) -> bool {
        let x = win.x;
        let y = win.y;
        let w = win.w;
        let h = win.h;
        let title = window_title(win.kind);

        c.draw_window(x, y, w, h, title, focused, true);

        if interactive && self.mouse_clicked {
            // Flush top-right 11x10 close button [X]
            if point_in(self.mouse_x, self.mouse_y, x + w - 11, y, 11, 10) {
                return true;
            }
            // Bottom-right resize grip (10x10 corner hit area)
            if point_in(self.mouse_x, self.mouse_y, x + w - 10, y + h - 10, 10, 10) {
                self.drag_mode = DragMode::Resize {
                    win_idx,
                    start_mx: self.mouse_x,
                    start_my: self.mouse_y,
                    start_w: w,
                    start_h: h,
                };
                return false;
            }
            // Flush 10px title bar drag
            if point_in(self.mouse_x, self.mouse_y, x, y, w - 11, 10) {
                self.drag_mode = DragMode::Move {
                    win_idx,
                    off_x: self.mouse_x - x,
                    off_y: self.mouse_y - y,
                };
            }
        }

        let blink = (self.frame_count / 20) % 2 == 0;
        let body_interactive = interactive && self.drag_mode == DragMode::None;

        match win.kind {
            WindowKind::Load(mode) => {
                self.draw_load_window(c, x, y, w, h, mode, body_interactive, cfg, core, downloader);
            }
            WindowKind::CoreDownloader => {
                self.draw_downloader_window(c, x, y, w, h, body_interactive, blink, downloader);
            }
            WindowKind::PickState => {
                self.draw_pick_state_window(c, x, y, w, h, body_interactive, core);
            }
            WindowKind::ConfigInput => {
                self.draw_input_window(c, x, y, w, h, body_interactive, cfg, input);
            }
            WindowKind::ConfigVideo => {
                self.draw_video_window(c, x, y, w, h, body_interactive, cfg);
            }
            WindowKind::ConfigSound => {
                self.draw_sound_window(c, x, y, w, h, body_interactive, cfg);
            }
            WindowKind::ConfigSpeed => {
                self.draw_speed_window(c, x, y, w, h, body_interactive, cfg);
            }
            WindowKind::ConfigOptions => {
                self.draw_options_window(c, x, y, w, h, body_interactive, cfg);
            }
            WindowKind::ConfigPaths => {
                self.draw_paths_window(c, x, y, w, h, body_interactive, blink, cfg);
            }
            WindowKind::CheatAdd => {
                self.draw_cheat_add_window(c, x, y, w, h, body_interactive, blink, core);
            }
            WindowKind::CheatBrowse => {
                self.draw_cheat_browse_window(c, x, y, w, h, body_interactive, core);
            }
            WindowKind::CheatSearch => {
                self.draw_cheat_search_window(c, x, y, w, h, body_interactive, blink, core);
            }
            WindowKind::GuiOpt => {
                self.draw_gui_opt_window(c, x, y, w, h, body_interactive, cfg);
            }
            WindowKind::CoreInfo => {
                self.draw_core_info_window(c, x, y, w, h, core);
            }
            WindowKind::CoreOptions => {
                self.draw_core_options_window(c, x, y, w, h, body_interactive, core);
            }
            WindowKind::MiscKeys => {
                self.draw_misc_keys_window(c, x, y);
            }
            WindowKind::About => {
                self.draw_about_window(c, x, y, w);
            }
            WindowKind::DiskControl => {
                self.draw_disk_control_window(c, x, y, w, h, body_interactive, core);
            }
            WindowKind::Netplay => {
                self.draw_netplay_window(c, x, y, w, h, body_interactive, blink);
            }
        }
        false
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_load_window(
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

    fn trigger_load(&mut self, mode: LoadMode, path: PathBuf) {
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
    fn draw_downloader_window(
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

    fn draw_pick_state_window(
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

    fn draw_input_window(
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

    fn draw_video_window(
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

    fn draw_sound_window(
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

    fn draw_speed_window(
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

    fn draw_options_window(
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
    fn draw_paths_window(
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
    fn draw_cheat_add_window(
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

    fn draw_cheat_browse_window(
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
    fn draw_cheat_search_window(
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

    fn draw_gui_opt_window(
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

    fn draw_core_info_window(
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

    fn draw_core_options_window(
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

    fn draw_disk_control_window(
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

    fn draw_misc_keys_window(&self, c: &mut Canvas, x: i32, y: i32) {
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

    fn draw_about_window(&self, c: &mut Canvas, x: i32, y: i32, w: i32) {
        c.draw_text(x + 8, y + 21, "ZEMU V0.1.0", c.pal.text_accent);
        c.divider(x + 8, y + 31, w - 16);
        c.draw_text(x + 8, y + 37, "RETRO 16-BIT LIBRETRO", c.pal.text);
        c.draw_text(x + 8, y + 48, "FRONTEND IN RUST+WINIT", c.pal.text);
        c.draw_text(x + 8, y + 61, "BUILT-IN CORE DOWNLOADER", c.pal.text_green);
        c.draw_text(x + 8, y + 73, "PRESS ESC TO TOGGLE GUI", c.pal.text_dim);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_netplay_window(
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
