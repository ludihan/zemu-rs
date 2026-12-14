mod events;
mod frame;

use crate::CliArgs;
use crate::audio::AudioOutput;
use crate::config::{AspectRatio, Config};
use crate::downloader::CoreDownloader;
use crate::gamepad::GamepadManager;
use crate::gpu::GpuRenderer;
use crate::gui::effects::{BASE_GUI_H, BASE_GUI_W};
use crate::gui::{GuiAction, GuiState};
use crate::input::InputState;
use crate::libretro::LibretroCore;
use crate::netplay::NetplaySession;
use crate::rewind::RewindBuffer;
use crate::video;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use winit::dpi::LogicalSize;
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::ModifiersState;
use winit::window::{Fullscreen, Window};

/// Compute dynamic pixel-art GUI resolution matching the OS window aspect ratio (supports widescreen).
fn compute_gui_resolution(win_w: u32, win_h: u32) -> (usize, usize) {
    if win_w == 0 || win_h == 0 {
        return (BASE_GUI_W, BASE_GUI_H);
    }
    let w = ((BASE_GUI_H as u64 * win_w as u64) / win_h as u64) as usize;
    (w.clamp(BASE_GUI_W, 640), BASE_GUI_H)
}

pub struct App {
    cli: CliArgs,
    cfg: Config,
    // `core` MUST be declared before `gpu` and `window` so Rust's drop order
    // always tears down the libretro core while the OpenGL context is still alive.
    core: Option<LibretroCore>,
    gpu: Option<GpuRenderer>,
    window: Option<Window>,
    audio: AudioOutput,
    input: InputState,
    gamepads: GamepadManager,
    gui: GuiState,
    downloader: CoreDownloader,
    rewind: RewindBuffer,
    netplay: NetplaySession,

    game_buf: Vec<u32>,
    game_w: u32,
    game_h: u32,
    gui_w: usize,
    gui_h: usize,
    gui_buf: Vec<u32>,
    backdrop_buf: Vec<u32>,

    osd_msg: Option<(String, Instant)>,
    modifiers: ModifiersState,
    focused: bool,
    fast_forward: bool,
    rewinding: bool,
    paused: bool,
    step_one_frame: bool,
    last_dl_completed: Option<PathBuf>,

    last_frame_time: Instant,
    fps_counter: u32,
    fps_timer: Instant,
    current_fps: f32,
}

impl App {
    pub fn new(cli: CliArgs) -> Self {
        let cfg = Config::load();
        let audio = AudioOutput::new(cfg.sound.enabled, cfg.sound.volume);
        let gui = GuiState::new(&cfg);
        let downloader = CoreDownloader::new(
            cfg.paths.buildbot_url.clone(),
            PathBuf::from(&cfg.paths.core_dir),
        );
        let app = Self {
            cli,
            cfg,
            window: None,
            gpu: None,
            core: None,
            audio,
            input: InputState::new(),
            gamepads: GamepadManager::new(),
            gui,
            downloader,
            rewind: RewindBuffer::new(),
            netplay: NetplaySession::new(),
            game_buf: vec![0; BASE_GUI_W * BASE_GUI_H],
            game_w: BASE_GUI_W as u32,
            game_h: BASE_GUI_H as u32,
            gui_w: BASE_GUI_W,
            gui_h: BASE_GUI_H,
            gui_buf: vec![0; BASE_GUI_W * BASE_GUI_H],
            backdrop_buf: vec![0; BASE_GUI_W * BASE_GUI_H],
            osd_msg: None,
            modifiers: ModifiersState::empty(),
            focused: true,
            fast_forward: false,
            rewinding: false,
            paused: false,
            step_one_frame: false,
            last_dl_completed: None,
            last_frame_time: Instant::now(),
            fps_counter: 0,
            fps_timer: Instant::now(),
            current_fps: 60.0,
        };

        app
    }

    fn init_startup_core(&mut self) {
        if let Some(cpath) = self.cli.core_path.clone() {
            self.load_core(&cpath);
        }
        if let Some(rpath) = self.cli.rom_path.clone() {
            self.load_rom(&rpath);
        }
    }

    fn init_hw_fbo_if_needed(&mut self) {
        let hw_req = self.core.as_ref().and_then(|c| c.hw_render_request());
        let Some(req) = hw_req else {
            return;
        };
        let (bw, bh) = self
            .core
            .as_ref()
            .map(|c| (c.info.base_width.max(640), c.info.base_height.max(480)))
            .unwrap_or((640, 480));
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.ensure_hw_fbo(bw, bh, req.depth, req.stencil);
            gpu.bind_hw_fbo();
            if let Some(cr) = self.core.as_ref() {
                cr.notify_hw_context_reset();
            }
        }
    }

    fn sync_gui_resolution(&mut self, win_w: u32, win_h: u32) {
        let (gw, gh) = compute_gui_resolution(win_w, win_h);
        if gw != self.gui_w || gh != self.gui_h {
            self.gui_w = gw;
            self.gui_h = gh;
            self.gui_buf.resize(gw * gh, 0);
            self.backdrop_buf.resize(gw * gh, 0);
            self.gui.set_dimensions(gw, gh);
        }
    }

    fn show_osd(&mut self, msg: impl Into<String>) {
        self.osd_msg = Some((msg.into().to_uppercase(), Instant::now() + Duration::from_secs(3)));
    }

    pub(super) fn release_core_keys(&mut self) {
        if let Some(cr) = self.core.as_ref() {
            if cr.has_keyboard_callback() {
                for code in self.input.pressed_keys() {
                    if let Some(retrok) = crate::input::keycode_to_retrok(code) {
                        cr.send_keyboard_event(false, retrok, 0, 0);
                    }
                }
            }
        }
        self.input.clear();
    }

    pub(super) fn sync_hw_game_buf(&mut self) {
        if let Some((hw_w, hw_h, bottom_left)) =
            self.core.as_ref().and_then(|c| c.last_frame_was_hw())
        {
            if let Some(gpu) = self.gpu.as_mut() {
                gpu.readback_hw_fbo(hw_w as usize, hw_h as usize, bottom_left, &mut self.game_buf);
                self.game_w = hw_w;
                self.game_h = hw_h;
            }
        }
    }

    pub(super) fn teardown_core(&mut self) {
        self.audio.clear();
        self.rewind.clear();
        self.netplay.disconnect();
        self.gamepads.set_rumble(0, 0, 0);
        self.gamepads.set_rumble(1, 0, 0);
        self.paused = false;
        self.fast_forward = false;
        self.rewinding = false;
        if let Some(cr) = self.core.as_ref() {
            cr.notify_hw_context_destroy();
        }
        self.core = None;
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.destroy_hw_fbo();
        }
        self.game_buf.fill(0);
    }

    fn load_core(&mut self, path: &Path) {
        let resolved = if path.is_absolute() || path.exists() {
            path.to_path_buf()
        } else {
            PathBuf::from(&self.cfg.paths.core_dir).join(path)
        };
        let sys_dir = PathBuf::from(&self.cfg.paths.system_dir);
        let save_dir = PathBuf::from(&self.cfg.paths.save_dir);
        self.teardown_core();

        match LibretroCore::load(&resolved, &sys_dir, &save_dir, self.cfg.speed.auto_save_sram) {
            Ok(mut cr) => {
                let name = cr.info.name.to_uppercase();
                let core_str = resolved.to_string_lossy().into_owned();
                self.cfg.paths.last_core = core_str.clone();
                let no_game = cr.supports_no_game();
                if no_game && self.cli.rom_path.is_none() {
                    if cr.load_no_game().is_ok() {
                        self.audio.set_input_sample_rate(cr.info.sample_rate);
                        self.cfg.push_recent(name.clone(), core_str, None);
                        self.cfg.save();
                        self.gui.visible = false;
                        self.gui.open_menu = None;
                        self.sync_cursor_visibility();
                        self.core = Some(cr);
                        self.init_hw_fbo_if_needed();
                        self.show_osd(format!("STARTED: {}", name));
                        return;
                    }
                }
                self.cfg.save();
                self.core = Some(cr);
                self.show_osd(format!("CORE LOADED: {}", name));
            }
            Err(err) => {
                self.show_osd(err);
            }
        }
    }

    fn load_rom(&mut self, path: &Path) {
        if self.core.is_none() {
            self.show_osd("LOAD A LIBRETRO CORE FIRST!");
            return;
        }
        self.audio.clear();
        self.rewind.clear();
        self.paused = false;
        let res = self.core.as_mut().unwrap().load_game(path);
        match res {
            Ok(()) => {
                let core_path_str = self
                    .core
                    .as_ref()
                    .map(|c| c.info.path.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if let Some(cr) = self.core.as_ref() {
                    self.audio.set_input_sample_rate(cr.info.sample_rate);
                }
                if let Some(parent) = path.parent() {
                    self.cfg.paths.rom_dir = parent.to_string_lossy().into_owned();
                }
                let fname = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_uppercase();
                self.cfg.push_recent(
                    fname.clone(),
                    core_path_str,
                    Some(path.to_string_lossy().into_owned()),
                );
                self.cfg.save();
                self.gui.visible = false;
                self.gui.open_menu = None;
                self.sync_cursor_visibility();
                self.init_hw_fbo_if_needed();
                self.show_osd(format!("LOADED: {}", fname));
            }
            Err(err) => {
                self.show_osd(err);
            }
        }
    }

    fn sync_cursor_visibility(&self) {
        if let Some(win) = &self.window {
            let hide = if self.gui.visible {
                self.cfg.gui.custom_cursor
            } else {
                true
            };
            win.set_cursor_visible(!hide);
        }
    }

    fn window_logical_size(&self) -> (u32, u32) {
        let scale = self.cfg.video.scale.clamp(1, 6);
        let base_h = BASE_GUI_H as u32;
        let base_w = match self.cfg.video.aspect_ratio {
            AspectRatio::SixteenNine => (base_h * 16) / 9,
            AspectRatio::FourThree => (base_h * 4) / 3,
            _ => BASE_GUI_W as u32,
        };
        (base_w * scale, base_h * scale)
    }

    fn apply_video_settings(&self) {
        if let Some(win) = &self.window {
            if self.cfg.video.fullscreen {
                win.set_fullscreen(Some(Fullscreen::Borderless(None)));
            } else {
                win.set_fullscreen(None);
                let (w, h) = self.window_logical_size();
                let _ = win.request_inner_size(LogicalSize::new(w, h));
            }
        }
    }

    fn take_screenshot(&mut self) {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let dir = PathBuf::from(&self.cfg.paths.save_dir);
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join(format!("zemu_{}.png", ts));
        if !self.gui.visible {
            if let Some((w, h, flip)) = self.core.as_ref().and_then(|c| c.last_frame_was_hw()) {
                if let Some(gpu) = self.gpu.as_mut() {
                    gpu.readback_hw_fbo(w as usize, h as usize, flip, &mut self.game_buf);
                    self.game_w = w;
                    self.game_h = h;
                }
            }
        }
        let (buf, w, h) = if self.gui.visible {
            (&self.gui_buf, self.gui_w, self.gui_h)
        } else {
            (&self.game_buf, self.game_w as usize, self.game_h as usize)
        };
        match video::save_screenshot_png(&path, buf, w, h) {
            Ok(()) => self.show_osd("SCREENSHOT SAVED."),
            Err(_) => self.show_osd("SCREENSHOT FAILED."),
        }
    }

    fn handle_gui_actions(&mut self, actions: Vec<GuiAction>, event_loop: &ActiveEventLoop) {
        for act in actions {
            match act {
                GuiAction::ResumeGame => {
                    let mut newly_started = false;
                    let started = if let Some(cr) = self.core.as_mut() {
                        if cr.game_loaded {
                            true
                        } else if cr.supports_no_game() {
                            match cr.load_no_game() {
                                Ok(()) => {
                                    self.audio.set_input_sample_rate(cr.info.sample_rate);
                                    newly_started = true;
                                    true
                                }
                                Err(e) => {
                                    self.show_osd(e);
                                    false
                                }
                            }
                        } else {
                            false
                        }
                    } else {
                        false
                    };
                    if started {
                        if newly_started {
                            self.init_hw_fbo_if_needed();
                        }
                        self.gui.visible = false;
                        self.gui.open_menu = None;
                        self.sync_cursor_visibility();
                    } else {
                        self.show_osd("NO GAME LOADED.");
                    }
                }
                GuiAction::LoadCore(p) => self.load_core(&p),
                GuiAction::LoadRom(p) => self.load_rom(&p),
                GuiAction::LoadRecent(core_p, rom_p) => {
                    self.load_core(&core_p);
                    if let Some(rp) = rom_p {
                        self.load_rom(&rp);
                    }
                }
                GuiAction::ResetGame => {
                    if let Some(cr) = self.core.as_mut() {
                        cr.reset();
                        self.show_osd("GAME RESET.");
                    }
                }
                GuiAction::UnloadCore => {
                    if self.core.is_some() {
                        self.teardown_core();
                        self.gui.visible = true;
                        self.sync_cursor_visibility();
                        self.show_osd("CORE UNLOADED.");
                    } else {
                        self.show_osd("NO CORE LOADED.");
                    }
                }
                GuiAction::SaveState(slot) => {
                    self.sync_hw_game_buf();
                    if let Some(cr) = self.core.as_ref() {
                        match cr.save_state(slot) {
                            Ok(()) => {
                                cr.save_state_thumbnail(
                                    slot,
                                    &self.game_buf,
                                    self.game_w as usize,
                                    self.game_h as usize,
                                );
                                self.show_osd(format!("STATE {} SAVED.", slot));
                            }
                            Err(e) => self.show_osd(e),
                        }
                    } else {
                        self.show_osd("NO GAME LOADED.");
                    }
                }
                GuiAction::LoadState(slot) => {
                    if let Some(cr) = self.core.as_ref() {
                        match cr.load_state(slot) {
                            Ok(()) => self.show_osd(format!("STATE {} LOADED.", slot)),
                            Err(e) => self.show_osd(e),
                        }
                    } else {
                        self.show_osd("NO GAME LOADED.");
                    }
                }
                GuiAction::SelectState(slot) => {
                    self.gui.state_slot = slot;
                    self.show_osd(format!("STATE SLOT {} SELECTED.", slot));
                }
                GuiAction::ApplyVideo => {
                    self.apply_video_settings();
                    self.cfg.save();
                }
                GuiAction::ToggleFullscreen => {
                    self.cfg.video.fullscreen = !self.cfg.video.fullscreen;
                    self.apply_video_settings();
                    self.cfg.save();
                }
                GuiAction::ApplyAudio => {
                    self.audio.set_settings(self.cfg.sound.enabled, self.cfg.sound.volume);
                    self.cfg.save();
                }
                GuiAction::SaveConfig => {
                    self.downloader.update_paths(
                        self.cfg.paths.buildbot_url.clone(),
                        PathBuf::from(&self.cfg.paths.core_dir),
                    );
                    self.sync_cursor_visibility();
                    self.cfg.save();
                }
                GuiAction::NetplayHost(port) => match self.netplay.host(port) {
                    Ok(msg) => self.show_osd(msg),
                    Err(e) => self.show_osd(e),
                },
                GuiAction::NetplayJoin(addr) => match self.netplay.join(&addr) {
                    Ok((msg, state)) => {
                        if let (Some(bytes), Some(cr)) = (state, self.core.as_mut()) {
                            if cr.game_loaded {
                                let _ = cr.unserialize_state_bytes(&bytes);
                            }
                        }
                        self.show_osd(msg);
                    }
                    Err(e) => self.show_osd(e),
                },
                GuiAction::NetplayDisconnect => {
                    self.netplay.disconnect();
                    self.show_osd("NETPLAY DISCONNECTED.");
                }
                GuiAction::Osd(msg) => self.show_osd(msg),
                GuiAction::Quit => {
                    self.cfg.save();
                    self.teardown_core();
                    event_loop.exit();
                }
            }
        }
    }
}
