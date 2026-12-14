#[forbid(unsafe_code)]
mod audio;
#[forbid(unsafe_code)]
mod config;
#[forbid(unsafe_code)]
mod downloader;
#[forbid(unsafe_code)]
mod gamepad;
mod gpu;
#[forbid(unsafe_code)]
mod gui;
#[forbid(unsafe_code)]
mod input;
mod libretro;
#[forbid(unsafe_code)]
mod netplay;
#[forbid(unsafe_code)]
mod rewind;
#[forbid(unsafe_code)]
mod video;

use audio::AudioOutput;
use clap::Parser;
use config::{AspectRatio, Config};
use downloader::{CoreDownloader, DownloadStatus};
use gamepad::GamepadManager;
use gpu::GpuRenderer;
use gui::effects::{BASE_GUI_H, BASE_GUI_W};
use gui::{GuiAction, GuiState, WindowKind};
use input::{InputState, keycode_to_retrok, modifiers_to_retro};
use libretro::LibretroCore;
use netplay::NetplaySession;
use rewind::RewindBuffer;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, KeyCode, ModifiersState, NamedKey, PhysicalKey};
use winit::window::{Fullscreen, Window, WindowId};

#[derive(Parser, Debug)]
#[command(name = "zemu", version, about = "Retro 16-bit styled Libretro Frontend")]
struct CliArgs {
    /// Path to a libretro core shared library (.so / .dll / .dylib)
    #[arg(short = 'L', long = "core")]
    core_path: Option<PathBuf>,

    /// Optional ROM / content file to load
    rom_path: Option<PathBuf>,
}

/// Compute dynamic pixel-art GUI resolution matching the OS window aspect ratio (supports widescreen).
fn compute_gui_resolution(win_w: u32, win_h: u32) -> (usize, usize) {
    if win_w == 0 || win_h == 0 {
        return (BASE_GUI_W, BASE_GUI_H);
    }
    let w = ((BASE_GUI_H as u64 * win_w as u64) / win_h as u64) as usize;
    (w.clamp(BASE_GUI_W, 640), BASE_GUI_H)
}

struct App {
    cli: CliArgs,
    cfg: Config,
    window: Option<Window>,
    gpu: Option<GpuRenderer>,

    core: Option<LibretroCore>,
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
    fn new(cli: CliArgs) -> Self {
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
        let initial_core = self.cli.core_path.clone().or_else(|| {
            if !self.cfg.paths.last_core.is_empty() {
                let p = PathBuf::from(&self.cfg.paths.last_core);
                if p.exists() {
                    return Some(p);
                }
            }
            None
        });
        if let Some(cpath) = initial_core {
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

    fn load_core(&mut self, path: &Path) {
        let resolved = if path.is_absolute() || path.exists() {
            path.to_path_buf()
        } else {
            PathBuf::from(&self.cfg.paths.core_dir).join(path)
        };
        let sys_dir = PathBuf::from(&self.cfg.paths.system_dir);
        let save_dir = PathBuf::from(&self.cfg.paths.save_dir);
        self.audio.clear();
        self.rewind.clear();
        self.paused = false;
        self.core = None;
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.destroy_hw_fbo();
        }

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
                    let started = if let Some(cr) = self.core.as_mut() {
                        if cr.game_loaded {
                            true
                        } else if cr.supports_no_game() {
                            match cr.load_no_game() {
                                Ok(()) => {
                                    self.audio.set_input_sample_rate(cr.info.sample_rate);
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
                        self.audio.clear();
                        self.core = None;
                        if let Some(gpu) = self.gpu.as_mut() {
                            gpu.destroy_hw_fbo();
                        }
                        self.game_buf.fill(0);
                        self.gui.visible = true;
                        self.sync_cursor_visibility();
                        self.show_osd("CORE UNLOADED.");
                    } else {
                        self.show_osd("NO CORE LOADED.");
                    }
                }
                GuiAction::SaveState(slot) => {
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
                    if let Some(cr) = self.core.as_mut() {
                        cr.unload_game();
                    }
                    event_loop.exit();
                }
            }
        }
    }

    fn step_and_render(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(win) = self.window.as_ref() {
            let sz = win.inner_size();
            self.sync_gui_resolution(sz.width, sz.height);
        }

        if let DownloadStatus::Completed { core_name, path } = self.downloader.status() {
            if self.last_dl_completed.as_ref() != Some(&path) {
                self.last_dl_completed = Some(path.clone());
                self.show_osd(format!("DOWNLOADED CORE: {}", core_name));
            }
        }

        // Poll incoming netplay peer when hosting
        if self.netplay.is_active() && !self.netplay.is_connected() {
            let init_state = self
                .core
                .as_ref()
                .filter(|c| c.game_loaded)
                .and_then(|c| c.serialize_state_bytes());
            if let Some(msg) = self.netplay.poll_incoming(init_state.as_deref()) {
                self.show_osd(msg);
            }
        }
        self.gui.netplay_status = self.netplay.status_label();
        self.gui.netplay_active = self.netplay.is_active();

        let game_active = !self.gui.visible
            && self.core.as_ref().is_some_and(|c| c.game_loaded)
            && (self.focused || !self.cfg.speed.pause_on_focus_loss);

        if game_active && self.rewinding && self.cfg.speed.rewind_enabled {
            if let Some(state_bytes) = self.rewind.pop() {
                if let Some(cr) = self.core.as_mut() {
                    if cr.unserialize_state_bytes(&state_bytes) {
                        let snap = self
                            .input
                            .take_frame_snapshot(&self.cfg.keys, self.gamepads.snapshot());
                        let _ = cr.run_frame(snap, true);
                        let (w, h) = cr.copy_frame(&mut self.game_buf);
                        if w > 0 && h > 0 {
                            self.game_w = w;
                            self.game_h = h;
                        }
                    }
                }
            }
        } else if game_active && (!self.paused || self.step_one_frame) {
            self.step_one_frame = false;
            let netplay_live = self.netplay.is_connected();
            let steps = if self.fast_forward && !netplay_live {
                self.cfg.speed.fast_forward_multiplier.clamp(2, 8)
            } else {
                1
            };
            let mut snap = self
                .input
                .take_frame_snapshot(&self.cfg.keys, self.gamepads.snapshot());
            if netplay_live {
                match self.netplay.sync_inputs(snap.joypad[0]) {
                    Ok((p1, p2)) => {
                        snap.joypad[0] = p1;
                        snap.joypad[1] = p2;
                    }
                    Err(e) => self.show_osd(e),
                }
            }
            let mut last_msgs = Vec::new();
            if let Some(gpu) = self.gpu.as_ref() {
                gpu.bind_hw_fbo();
            }
            if let Some(cr) = self.core.as_mut() {
                for step in 0..steps {
                    let frame_inp = if step == 0 {
                        snap.clone()
                    } else {
                        let mut repeated = snap.clone();
                        repeated.mouse_dx = 0;
                        repeated.mouse_dy = 0;
                        repeated
                    };
                    let (audio_samples, msgs) = cr.run_frame(frame_inp, self.fast_forward);
                    if !self.fast_forward {
                        self.audio.push_samples(&audio_samples);
                    }
                    last_msgs.extend(msgs);
                }
                if self.cfg.speed.rewind_enabled && !self.fast_forward && self.rewind.should_capture() {
                    if let Some(bytes) = cr.serialize_state_bytes() {
                        self.rewind.push(bytes);
                    }
                }
                if let Some((hw_w, hw_h, _)) = cr.last_frame_was_hw() {
                    self.game_w = hw_w;
                    self.game_h = hw_h;
                } else {
                    let (w, h) = cr.copy_frame(&mut self.game_buf);
                    if w > 0 && h > 0 {
                        self.game_w = w;
                        self.game_h = h;
                    }
                }
                self.audio.set_input_sample_rate(cr.info.sample_rate);
                if let Some(rumble) = cr.take_rumble_update() {
                    for (port, &(strong, weak)) in rumble.iter().enumerate() {
                        self.gamepads.set_rumble(port, strong, weak);
                    }
                }
                if cr.shutdown_requested() {
                    cr.unload_game();
                    self.gui.visible = true;
                    self.sync_cursor_visibility();
                }
            }
            for m in last_msgs {
                self.show_osd(m);
            }
        }

        // Allow capturing a physical gamepad button when `CONFIG -> INPUT` is in rebind mode
        if self.gui.visible {
            if let Some(target) = self.input.rebinding {
                if let Some(btn) = self.gamepads.poll_pressed_button() {
                    self.gamepads
                        .rebind_button(target.port as usize, btn, target.button);
                    self.input.rebinding = None;
                    self.show_osd(format!(
                        "BOUND PAD P{} {}",
                        target.port + 1,
                        target.button.label()
                    ));
                }
            }
        }

        // Expire old OSD message
        if let Some((_, expiry)) = &self.osd_msg {
            if Instant::now() >= *expiry {
                self.osd_msg = None;
            }
        }

        self.fps_counter += 1;
        let fps_elapsed = self.fps_timer.elapsed();
        if fps_elapsed >= Duration::from_millis(500) {
            self.current_fps = (self.fps_counter as f32) / fps_elapsed.as_secs_f32();
            self.fps_counter = 0;
            self.fps_timer = Instant::now();
        }

        let gw_gui = self.gui_w;
        let gh_gui = self.gui_h;
        let actions = if self.gui.visible {
            let has_game = self.core.as_ref().is_some_and(|c| c.game_loaded);
            let backdrop = if has_game {
                video::resample_to(
                    &self.game_buf,
                    self.game_w as usize,
                    self.game_h as usize,
                    &mut self.backdrop_buf,
                    gw_gui,
                    gh_gui,
                );
                Some(self.backdrop_buf.as_slice())
            } else {
                None
            };
            self.gui.render_and_update(
                &mut self.gui_buf,
                gw_gui,
                gh_gui,
                backdrop,
                &mut self.cfg,
                &mut self.core,
                &mut self.input,
                &self.downloader,
            )
        } else {
            Vec::new()
        };

        if !actions.is_empty() {
            self.handle_gui_actions(actions, event_loop);
        }

        let osd_text = self.osd_msg.as_ref().map(|(s, _)| s.clone());
        let fps_opt = if self.cfg.video.show_fps && !self.gui.visible {
            Some(self.current_fps)
        } else {
            None
        };

        let Some(win) = self.window.as_ref() else {
            return;
        };
        let size = win.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        let Some(gpu) = self.gpu.as_mut() else {
            return;
        };
        gpu.resize(size.width, size.height);

        if self.gui.visible {
            if osd_text.is_some() {
                video::draw_osd(&mut self.gui_buf, gw_gui, gh_gui, osd_text.as_deref(), None);
            }
            let vp = video::compute_viewport(
                size.width as usize,
                size.height as usize,
                gw_gui,
                gh_gui,
                self.cfg.video.aspect_ratio,
                true,
            );
            gpu.present_xrgb(
                size.width as usize,
                size.height as usize,
                &self.gui_buf,
                gw_gui,
                gh_gui,
                vp,
                self.cfg.video.filter,
                false,
            );
        } else if let Some((hw_w, hw_h, bottom_left)) =
            self.core.as_ref().and_then(|c| c.last_frame_was_hw())
        {
            let vp = video::compute_viewport(
                size.width as usize,
                size.height as usize,
                hw_w as usize,
                hw_h as usize,
                self.cfg.video.aspect_ratio,
                false,
            );
            gpu.present_hw_fbo(
                size.width as usize,
                size.height as usize,
                hw_w as usize,
                hw_h as usize,
                vp,
                self.cfg.video.filter,
                bottom_left,
            );
        } else {
            let gw = self.game_w as usize;
            let gh = self.game_h as usize;
            let vp = video::compute_viewport(
                size.width as usize,
                size.height as usize,
                gw,
                gh,
                self.cfg.video.aspect_ratio,
                false,
            );
            if osd_text.is_some() || fps_opt.is_some() {
                let mut tmp = self.game_buf.clone();
                video::draw_osd(&mut tmp, gw, gh, osd_text.as_deref(), fps_opt);
                gpu.present_xrgb(
                    size.width as usize,
                    size.height as usize,
                    &tmp,
                    gw,
                    gh,
                    vp,
                    self.cfg.video.filter,
                    true,
                );
            } else {
                gpu.present_xrgb(
                    size.width as usize,
                    size.height as usize,
                    &self.game_buf,
                    gw,
                    gh,
                    vp,
                    self.cfg.video.filter,
                    true,
                );
            }
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let (w, h) = self.window_logical_size();
        let attrs = Window::default_attributes()
            .with_title("zemu")
            .with_inner_size(LogicalSize::new(w, h));
        let (gpu, win) =
            GpuRenderer::new(event_loop, attrs).expect("failed to initialize OpenGL renderer");

        self.window = Some(win);
        self.gpu = Some(gpu);
        self.apply_video_settings();
        self.sync_cursor_visibility();
        self.init_startup_core();
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => {
                self.cfg.save();
                if let Some(cr) = self.core.as_mut() {
                    cr.unload_game();
                }
                event_loop.exit();
            }
            WindowEvent::Resized(new_size) => {
                self.sync_gui_resolution(new_size.width, new_size.height);
            }
            WindowEvent::Focused(f) => {
                self.focused = f;
                if !f {
                    self.input.clear();
                    self.fast_forward = false;
                }
            }
            WindowEvent::ModifiersChanged(m) => {
                self.modifiers = m.state();
            }
            WindowEvent::CursorMoved { position, .. } => {
                if let Some(win) = &self.window {
                    let size = win.inner_size();
                    if self.gui.visible {
                        let vp = video::compute_viewport(
                            size.width as usize,
                            size.height as usize,
                            self.gui_w,
                            self.gui_h,
                            self.cfg.video.aspect_ratio,
                            true,
                        );
                        if vp.w > 0 && vp.h > 0 {
                            let gx = ((position.x as i32 - vp.x as i32) * self.gui_w as i32)
                                / vp.w as i32;
                            let gy = ((position.y as i32 - vp.y as i32) * self.gui_h as i32)
                                / vp.h as i32;
                            self.gui.on_mouse_move(gx, gy);
                        }
                    } else {
                        let vp = video::compute_viewport(
                            size.width as usize,
                            size.height as usize,
                            self.game_w as usize,
                            self.game_h as usize,
                            self.cfg.video.aspect_ratio,
                            false,
                        );
                        self.input.on_cursor_moved(
                            position.x,
                            position.y,
                            vp.x,
                            vp.y,
                            vp.w,
                            vp.h,
                        );
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let pressed = state == ElementState::Pressed;
                if self.gui.visible {
                    if button == MouseButton::Left {
                        self.gui.on_mouse_button(pressed);
                    }
                } else {
                    self.input.on_mouse_button(button, pressed);
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (dx, dy) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (x, y),
                    MouseScrollDelta::PixelDelta(p) => ((p.x / 16.0) as f32, (p.y / 16.0) as f32),
                };
                if self.gui.visible {
                    self.gui.on_scroll(dy.round() as i32);
                } else {
                    self.input.on_mouse_wheel(dx, dy);
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let pressed = event.state == ElementState::Pressed;
                let PhysicalKey::Code(code) = event.physical_key else {
                    return;
                };

                if pressed && self.gui.visible && self.input.rebinding.is_some() {
                    if code == KeyCode::Escape {
                        self.input.rebinding = None;
                    } else if let Some(target) = self.input.apply_rebind(code, &mut self.cfg.keys) {
                        self.cfg.save();
                        self.show_osd(format!("BOUND P{} {}", target.port + 1, target.button.label()));
                    }
                    return;
                }

                if pressed && self.gui.visible && self.input.rebinding.is_none() {
                    match code {
                        KeyCode::ArrowLeft if !self.gui.is_text_input_focused() => {
                            self.gui.on_nav_key(-1, 0, false, &self.cfg, self.core.as_ref(), &self.downloader);
                            return;
                        }
                        KeyCode::ArrowRight if !self.gui.is_text_input_focused() => {
                            self.gui.on_nav_key(1, 0, false, &self.cfg, self.core.as_ref(), &self.downloader);
                            return;
                        }
                        KeyCode::ArrowUp => {
                            self.gui.on_nav_key(0, -1, false, &self.cfg, self.core.as_ref(), &self.downloader);
                            return;
                        }
                        KeyCode::ArrowDown => {
                            self.gui.on_nav_key(0, 1, false, &self.cfg, self.core.as_ref(), &self.downloader);
                            return;
                        }
                        KeyCode::Enter if !self.modifiers.alt_key() => {
                            self.gui.on_nav_key(0, 0, true, &self.cfg, self.core.as_ref(), &self.downloader);
                            return;
                        }
                        _ => {}
                    }
                }

                if pressed && self.gui.visible && self.gui.is_text_input_focused() {
                    if code == KeyCode::Backspace {
                        self.gui.on_backspace(&mut self.cfg);
                        return;
                    }
                    if code == KeyCode::Escape {
                        self.gui.close_top_window();
                        return;
                    }
                    if let Key::Character(ref s) = event.logical_key {
                        for ch in s.chars() {
                            self.gui.on_text_char(ch, &mut self.cfg);
                        }
                        return;
                    }
                    if matches!(event.logical_key, Key::Named(NamedKey::Space)) {
                        self.gui.on_text_char(' ', &mut self.cfg);
                        return;
                    }
                }

                if pressed {
                    if code == KeyCode::Enter && self.modifiers.alt_key() {
                        self.cfg.video.fullscreen = !self.cfg.video.fullscreen;
                        self.apply_video_settings();
                        self.cfg.save();
                        return;
                    }
                    match code {
                        KeyCode::Escape => {
                            if self.gui.visible {
                                if self.gui.open_menu.is_some() {
                                    self.gui.open_menu = None;
                                } else if self.gui.has_open_windows() {
                                    self.gui.close_top_window();
                                } else if self.core.as_ref().is_some_and(|c| c.game_loaded) {
                                    self.gui.visible = false;
                                    self.sync_cursor_visibility();
                                }
                            } else {
                                self.gui.visible = true;
                                self.audio.clear();
                                self.sync_cursor_visibility();
                            }
                            return;
                        }
                        KeyCode::F2 => {
                            let slot = self.gui.state_slot;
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
                            }
                            return;
                        }
                        KeyCode::F3 => {
                            self.gui.visible = true;
                            self.gui.open_window(
                                WindowKind::PickState,
                                &self.cfg,
                                self.core.as_ref(),
                                &self.downloader,
                            );
                            self.sync_cursor_visibility();
                            return;
                        }
                        KeyCode::F4 => {
                            let slot = self.gui.state_slot;
                            if let Some(cr) = self.core.as_ref() {
                                match cr.load_state(slot) {
                                    Ok(()) => self.show_osd(format!("STATE {} LOADED.", slot)),
                                    Err(e) => self.show_osd(e),
                                }
                            }
                            return;
                        }
                        KeyCode::F7 => {
                            if !self.gui.visible {
                                self.paused = !self.paused;
                                self.show_osd(if self.paused { "PAUSED." } else { "RESUMED." });
                            }
                            return;
                        }
                        KeyCode::F8 => {
                            if !self.gui.visible {
                                self.paused = true;
                                self.step_one_frame = true;
                            }
                            return;
                        }
                        KeyCode::F12 => {
                            self.take_screenshot();
                            return;
                        }
                        _ => {}
                    }
                }

                if code == KeyCode::Tab {
                    self.fast_forward = pressed;
                    return;
                }
                if code == KeyCode::Backspace && !self.gui.visible && self.cfg.speed.rewind_enabled {
                    self.rewinding = pressed;
                    if pressed {
                        self.audio.clear();
                    }
                    return;
                }

                self.input.set_key(code, pressed);

                // Forward keyboard events to cores using RETRO_ENVIRONMENT_SET_KEYBOARD_CALLBACK
                if !self.gui.visible {
                    if let (Some(cr), Some(retrok)) = (self.core.as_ref(), keycode_to_retrok(code)) {
                        let ch_u32 = match &event.logical_key {
                            Key::Character(s) => s.chars().next().map(|c| c as u32).unwrap_or(0),
                            Key::Named(NamedKey::Space) => b' ' as u32,
                            Key::Named(NamedKey::Enter) => b'\r' as u32,
                            Key::Named(NamedKey::Backspace) => 8,
                            Key::Named(NamedKey::Tab) => 9,
                            _ => 0,
                        };
                        cr.send_keyboard_event(
                            pressed,
                            retrok,
                            ch_u32,
                            modifiers_to_retro(self.modifiers),
                        );
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                self.step_and_render(event_loop);
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let target_fps = if self.gui.visible {
            60.0
        } else {
            self.core
                .as_ref()
                .map(|c| c.info.fps)
                .unwrap_or(60.0)
                .clamp(24.0, 120.0)
        };
        let frame_dur = Duration::from_secs_f64(1.0 / target_fps);
        let now = Instant::now();

        if !self.cfg.speed.throttle || now.duration_since(self.last_frame_time) >= frame_dur {
            self.last_frame_time = now;
            if let Some(win) = &self.window {
                win.request_redraw();
            }
            event_loop.set_control_flow(ControlFlow::WaitUntil(now + frame_dur));
        } else {
            event_loop.set_control_flow(ControlFlow::WaitUntil(self.last_frame_time + frame_dur));
        }
    }
}

fn main() {
    let cli = CliArgs::parse();
    let event_loop = EventLoop::new().expect("failed to create event loop");
    let mut app = App::new(cli);
    event_loop.run_app(&mut app).expect("event loop error");
}
