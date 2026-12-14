pub mod canvas;
mod dialogs;
mod menubar;
pub mod effects;
pub mod font;
pub mod types;

pub use types::{GuiAction, GuiWindow, LoadMode, TopMenu, WindowKind};

use crate::config::Config;
use crate::downloader::{CoreDownloader, RemoteCore, core_extension};
use crate::input::InputState;
use crate::libretro::LibretroCore;
use canvas::{Canvas, point_in};
use effects::{BASE_GUI_H, BASE_GUI_W, BackgroundEffects};
use std::fs;
use std::path::{Path, PathBuf};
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

}
