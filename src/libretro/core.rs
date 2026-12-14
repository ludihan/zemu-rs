use super::callbacks::{
    CallbackState, cb_audio_sample, cb_audio_sample_batch, cb_environment, cb_input_poll,
    cb_input_state, cb_state, cb_video_refresh,
};
pub use super::cheats::CheatEntry;
use super::cheats;
use super::ffi::{self, DiskControlApi, RawCoreApi};
use super::hw_render::HwRenderRequest;
pub use super::options::CoreOption;
use super::storage;
use super::sys::*;
use crate::input::CoreInputSnapshot;
use std::ffi::CString;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct CoreInfo {
    pub path: PathBuf,
    pub name: String,
    pub version: String,
    pub valid_extensions: Vec<String>,
    pub need_fullpath: bool,
    pub block_extract: bool,
    pub fps: f64,
    pub sample_rate: f64,
    pub base_width: u32,
    pub base_height: u32,
    pub aspect_ratio: f32,
}

pub struct LibretroCore {
    api: RawCoreApi,
    pub info: CoreInfo,
    pub game_loaded: bool,
    pub game_path: Option<PathBuf>,
    pub cheats: Vec<CheatEntry>,
    save_dir: PathBuf,
    auto_save_sram: bool,
}

impl LibretroCore {
    pub fn load(
        core_path: &Path,
        system_dir: &Path,
        save_dir: &Path,
        auto_save_sram: bool,
    ) -> Result<Self, String> {
        let mut api = RawCoreApi::open(core_path)?;

        let fallback_name = core_path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let sys_info = api.system_info(&fallback_name);

        let slug: String = sys_info
            .name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' })
            .collect();

        // Reset shared callback state
        if let Ok(mut st) = cb_state().lock() {
            *st = CallbackState::default();
            st.system_dir = CString::new(system_dir.to_string_lossy().as_ref())
                .unwrap_or_else(|_| CString::new(".").unwrap());
            st.save_dir = CString::new(save_dir.to_string_lossy().as_ref())
                .unwrap_or_else(|_| CString::new(".").unwrap());
            st.core_path = CString::new(core_path.to_string_lossy().as_ref())
                .unwrap_or_else(|_| CString::new("").unwrap());
            st.core_name_slug = slug;
        }

        api.set_callbacks_and_init(
            cb_environment,
            cb_video_refresh,
            cb_audio_sample,
            cb_audio_sample_batch,
            cb_input_poll,
            cb_input_state,
        );

        let info = CoreInfo {
            path: core_path.to_path_buf(),
            name: sys_info.name,
            version: sys_info.version,
            valid_extensions: sys_info.valid_extensions,
            need_fullpath: sys_info.need_fullpath,
            block_extract: sys_info.block_extract,
            fps: 60.0,
            sample_rate: 44100.0,
            base_width: 256,
            base_height: 224,
            aspect_ratio: 4.0 / 3.0,
        };

        Ok(Self {
            api,
            info,
            game_loaded: false,
            game_path: None,
            cheats: Vec::new(),
            save_dir: save_dir.to_path_buf(),
            auto_save_sram,
        })
    }

    fn apply_av_info(&mut self) {
        let av = self.api.system_av_info();
        self.info.fps = if av.timing.fps > 1.0 { av.timing.fps } else { 60.0 };
        self.info.sample_rate = if av.timing.sample_rate > 1000.0 {
            av.timing.sample_rate
        } else {
            44100.0
        };
        self.info.base_width = av.geometry.base_width.max(1);
        self.info.base_height = av.geometry.base_height.max(1);
        self.info.aspect_ratio = if av.geometry.aspect_ratio > 0.0 {
            av.geometry.aspect_ratio
        } else {
            self.info.base_width as f32 / self.info.base_height as f32
        };

        if let Ok(mut st) = cb_state().lock() {
            st.fps = self.info.fps;
            st.sample_rate = self.info.sample_rate;
            st.base_width = self.info.base_width;
            st.base_height = self.info.base_height;
            st.aspect_ratio = self.info.aspect_ratio;
            st.shutdown_requested = false;
        }
    }

    /// Return the HW render request if the core uses `RETRO_ENVIRONMENT_SET_HW_RENDER`.
    pub fn hw_render_request(&self) -> Option<HwRenderRequest> {
        cb_state().lock().ok().and_then(|st| st.hw_render)
    }

    pub fn notify_hw_context_reset(&self) {
        let cb = cb_state()
            .lock()
            .ok()
            .and_then(|st| st.hw_render.and_then(|h| h.context_reset));
        if let Some(f) = cb {
            // SAFETY: Registered by the active core; caller ensured OpenGL FBO is bound & current.
            unsafe { f() };
        }
    }

    pub fn notify_hw_context_destroy(&self) {
        // Take `context_destroy` atomically so it is guaranteed to execute at most once.
        let cb = cb_state().lock().ok().and_then(|mut st| {
            st.hw_render
                .as_mut()
                .and_then(|h| h.context_destroy.take())
        });
        if let Some(f) = cb {
            // SAFETY: Registered by the active core; called once before FBO teardown.
            unsafe { f() };
        }
    }

    pub fn last_frame_was_hw(&self) -> Option<(u32, u32, bool)> {
        let st = cb_state().lock().ok()?;
        if st.hw_frame_rendered {
            let bottom_left = st.hw_render.map(|h| h.bottom_left_origin).unwrap_or(true);
            Some((st.frame_width, st.frame_height, bottom_left))
        } else {
            None
        }
    }

    /// Extract the first matching ROM from a `.zip` archive when a core doesn't natively handle `.zip`.
    /// Extract the first matching ROM from a `.zip` archive when a core doesn't natively handle `.zip`.
    fn maybe_extract_zip(&self, rom_path: &Path) -> Result<Option<(PathBuf, Vec<u8>)>, String> {
        storage::maybe_extract_zip(
            rom_path,
            &self.save_dir,
            &self.info.valid_extensions,
            self.info.block_extract,
            self.info.need_fullpath,
        )
    }
    pub fn load_game(&mut self, rom_path: &Path) -> Result<(), String> {
        if self.game_loaded {
            self.unload_game();
        }

        let extracted = self.maybe_extract_zip(rom_path)?;
        let (effective_path, rom_bytes) = if let Some((ep, bytes)) = extracted {
            if self.info.need_fullpath {
                (ep, None)
            } else {
                (ep, Some(bytes))
            }
        } else if self.info.need_fullpath {
            (rom_path.to_path_buf(), None)
        } else {
            (
                rom_path.to_path_buf(),
                Some(fs::read(rom_path).map_err(|e| format!("READ ROM FAILED: {}", e))?),
            )
        };

        let path_cstr = CString::new(effective_path.to_string_lossy().as_ref())
            .map_err(|_| "INVALID ROM PATH".to_string())?;

        if !self.api.load_game(&path_cstr, rom_bytes.as_deref()) {
            return Err("CORE REJECTED ROM FILE".into());
        }

        self.apply_av_info();
        self.api.set_controller_port_device(0, RETRO_DEVICE_JOYPAD);
        self.game_loaded = true;
        self.game_path = Some(rom_path.to_path_buf());
        self.cheats.clear();
        self.load_sram();
        self.load_cheats_file();
        Ok(())
    }

    pub fn supports_no_game(&self) -> bool {
        cb_state()
            .lock()
            .map(|st| st.support_no_game)
            .unwrap_or(false)
    }

    pub fn load_no_game(&mut self) -> Result<(), String> {
        if self.game_loaded {
            self.unload_game();
        }
        if !self.api.load_no_game() {
            return Err("CORE REJECTED CONTENTLESS START".into());
        }
        self.apply_av_info();
        self.api.set_controller_port_device(0, RETRO_DEVICE_JOYPAD);
        self.game_loaded = true;
        self.game_path = None;
        self.cheats.clear();
        Ok(())
    }

    pub fn unload_game(&mut self) {
        if self.game_loaded {
            if self.auto_save_sram {
                self.save_sram();
            }
            self.notify_hw_context_destroy();
            if let Ok(mut st) = cb_state().lock() {
                st.hw_render = None;
                st.hw_frame_rendered = false;
                st.disk_control = DiskControlApi::default();
                st.keyboard_cb = None;
            }
            self.api.unload_game();
            self.game_loaded = false;
            self.game_path = None;
        }
    }

    pub fn reset(&mut self) {
        if self.game_loaded {
            self.api.reset();
        }
    }

    pub fn has_keyboard_callback(&self) -> bool {
        self.game_loaded
            && cb_state()
                .lock()
                .map(|st| st.keyboard_cb.is_some())
                .unwrap_or(false)
    }

    /// Forward a keyboard event to cores that registered `RETRO_ENVIRONMENT_SET_KEYBOARD_CALLBACK`.
    pub fn send_keyboard_event(&self, down: bool, retrok: u32, character: u32, modifiers: u16) {
        if !self.game_loaded {
            return;
        }
        let cb = cb_state().lock().ok().and_then(|st| st.keyboard_cb);
        ffi::invoke_keyboard_callback(cb, down, retrok, character, modifiers);
    }

    pub fn run_frame(
        &mut self,
        input: CoreInputSnapshot,
        fast_forward: bool,
    ) -> (Vec<i16>, Vec<String>) {
        if !self.game_loaded {
            return (Vec::new(), Vec::new());
        }
        if let Ok(mut st) = cb_state().lock() {
            st.input = input;
            st.fast_forwarding = fast_forward;
            st.audio_buf.clear();
            st.frame_updated = false;
        }
        self.api.run();

        if let Ok(mut st) = cb_state().lock() {
            self.info.fps = st.fps;
            self.info.sample_rate = st.sample_rate;
            self.info.base_width = st.base_width;
            self.info.base_height = st.base_height;
            self.info.aspect_ratio = st.aspect_ratio;
            let audio = std::mem::take(&mut st.audio_buf);
            let msgs = std::mem::take(&mut st.osd_messages);
            (audio, msgs)
        } else {
            (Vec::new(), Vec::new())
        }
    }

    pub fn copy_frame(&self, out: &mut Vec<u32>) -> (u32, u32) {
        if let Ok(st) = cb_state().lock() {
            out.clear();
            out.extend_from_slice(&st.frame_buf);
            (st.frame_width, st.frame_height)
        } else {
            (0, 0)
        }
    }

    pub fn take_rumble_update(&self) -> Option<[(u16, u16); 2]> {
        if let Ok(mut st) = cb_state().lock() {
            if st.rumble_dirty {
                st.rumble_dirty = false;
                return Some(st.rumble);
            }
        }
        None
    }

    pub fn disk_control(&self) -> DiskControlApi {
        cb_state()
            .lock()
            .map(|st| st.disk_control)
            .unwrap_or_default()
    }

    pub fn shutdown_requested(&self) -> bool {
        cb_state()
            .lock()
            .map(|st| st.shutdown_requested)
            .unwrap_or(false)
    }

    pub fn options(&self) -> Vec<CoreOption> {
        cb_state()
            .lock()
            .map(|st| st.options.clone())
            .unwrap_or_default()
    }

    pub fn cycle_option(&mut self, index: usize, delta: isize) {
        if let Ok(mut st) = cb_state().lock() {
            if let Some(opt) = st.options.get_mut(index) {
                if !opt.values.is_empty() {
                    let len = opt.values.len() as isize;
                    opt.selected = ((opt.selected as isize + delta).rem_euclid(len)) as usize;
                    let key = opt.key.clone();
                    let val = opt.values[opt.selected].clone();
                    if let Ok(cstr) = CString::new(val) {
                        if let Some(old) = st.option_cstrings.insert(key, cstr) {
                            st.retired_cstrings.push(old);
                        }
                    }
                    st.options_updated = true;
                    st.save_current_options();
                }
            }
        }
    }

    fn rom_stem(&self) -> Option<String> {
        self.game_path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().into_owned())
    }

    pub fn sram_path(&self) -> Option<PathBuf> {
        self.rom_stem()
            .map(|stem| self.save_dir.join(format!("{}.srm", stem)))
    }

    /// Save state extensions: .zst (slot 0), .zs1 .. .zs9
    pub fn state_path(&self, slot: u8) -> Option<PathBuf> {
        let ext = if slot == 0 {
            "zst".to_string()
        } else {
            format!("zs{}", slot.min(9))
        };
        self.rom_stem()
            .map(|stem| self.save_dir.join(format!("{}.{}", stem, ext)))
    }

    pub fn state_exists(&self, slot: u8) -> bool {
        self.state_path(slot).map(|p| p.exists()).unwrap_or(false)
    }

    pub fn read_system_ram(&self) -> Option<Vec<u8>> {
        if !self.game_loaded {
            return None;
        }
        self.api.read_system_ram()
    }

    pub fn poke_system_ram(&self, addr: usize, val: u8) -> bool {
        if !self.game_loaded {
            return false;
        }
        self.api.poke_system_ram(addr, val)
    }

    pub fn save_sram(&self) {
        if !self.game_loaded {
            return;
        }
        let Some(path) = self.sram_path() else {
            return;
        };
        if let Some(bytes) = self.api.read_sram() {
            let _ = fs::create_dir_all(&self.save_dir);
            let _ = fs::write(path, bytes);
        }
    }

    pub fn load_sram(&self) {
        if !self.game_loaded {
            return;
        }
        let Some(path) = self.sram_path() else {
            return;
        };
        if let Ok(bytes) = fs::read(path) {
            self.api.write_sram(&bytes);
        }
    }

    pub fn serialize_state_bytes(&self) -> Option<Vec<u8>> {
        if !self.game_loaded {
            return None;
        }
        self.api.serialize().ok()
    }

    pub fn unserialize_state_bytes(&self, data: &[u8]) -> bool {
        if !self.game_loaded {
            return false;
        }
        self.api.unserialize(data)
    }

    pub fn state_thumb_path(&self, slot: u8) -> Option<PathBuf> {
        self.state_path(slot)
            .map(|p| PathBuf::from(format!("{}.thumb", p.to_string_lossy())))
    }

    /// Save a tiny 48x42 RGB24 thumbnail alongside the save state slot.
    pub fn save_state_thumbnail(&self, slot: u8, frame: &[u32], w: usize, h: usize) {
        if let Some(path) = self.state_thumb_path(slot) {
            storage::save_thumbnail_rgb24(&path, frame, w, h);
        }
    }

    pub fn load_state_thumbnail(&self, slot: u8) -> Option<Vec<u32>> {
        let path = self.state_thumb_path(slot)?;
        storage::load_thumbnail_xrgb(&path)
    }
    pub fn save_state(&self, slot: u8) -> Result<(), String> {
        if !self.game_loaded {
            return Err("NO GAME LOADED".into());
        }
        let path = self.state_path(slot).ok_or("NO SAVE PATH")?;
        let buf = self.api.serialize()?;
        let _ = fs::create_dir_all(&self.save_dir);
        fs::write(path, &buf).map_err(|e| format!("WRITE FAILED: {}", e))?;
        Ok(())
    }

    pub fn load_state(&self, slot: u8) -> Result<(), String> {
        if !self.game_loaded {
            return Err("NO GAME LOADED".into());
        }
        let path = self.state_path(slot).ok_or("NO SAVE PATH")?;
        let buf = fs::read(path).map_err(|_| format!("STATE {} NOT FOUND", slot))?;
        if !self.api.unserialize(&buf) {
            return Err("UNSERIALIZE FAILED".into());
        }
        Ok(())
    }

    pub fn apply_cheats(&self) {
        if !self.game_loaded {
            return;
        }
        self.api.cheat_reset();
        for (idx, cheat) in self.cheats.iter().enumerate() {
            if let Ok(c_code) = CString::new(cheat.code.as_str()) {
                self.api.cheat_set(idx as u32, cheat.enabled, &c_code);
            }
        }
    }

    pub fn cheat_path(&self) -> Option<PathBuf> {
        self.rom_stem()
            .map(|stem| self.save_dir.join(format!("{}.cht", stem)))
    }

    pub fn save_cheats_file(&self) {
        if let Some(path) = self.cheat_path() {
            cheats::save_cheats_to_file(&path, &self.cheats);
        }
    }

    pub fn load_cheats_file(&mut self) {
        if let Some(path) = self.cheat_path() {
            if let Some(loaded) = cheats::load_cheats_from_file(&path) {
                self.cheats = loaded;
                self.apply_cheats();
            }
        }
    }
    pub fn add_cheat(&mut self, code: String, description: String) {
        self.cheats.push(CheatEntry {
            code,
            description,
            enabled: true,
        });
        self.apply_cheats();
        self.save_cheats_file();
    }

    pub fn toggle_cheat(&mut self, idx: usize) {
        if let Some(c) = self.cheats.get_mut(idx) {
            c.enabled = !c.enabled;
            self.apply_cheats();
            self.save_cheats_file();
        }
    }

    pub fn remove_cheat(&mut self, idx: usize) {
        if idx < self.cheats.len() {
            self.cheats.remove(idx);
            self.apply_cheats();
            self.save_cheats_file();
        }
    }
}

impl Drop for LibretroCore {
    fn drop(&mut self) {
        self.unload_game();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_installed_contentless_cores_boot_cleanly() {
        let home = std::env::var("HOME").unwrap_or_default();
        let cores_dir = PathBuf::from(&home).join(".config/zemu/cores");
        let sys_dir = PathBuf::from(&home).join(".config/zemu/system");
        let save_dir = PathBuf::from(&home).join(".config/zemu/saves");

        for name in ["2048_libretro.so", "dosbox_pure_libretro.so", "vice_x64_libretro.so"] {
            let path = cores_dir.join(name);
            if !path.exists() {
                continue;
            }
            let mut core = LibretroCore::load(&path, &sys_dir, &save_dir, false)
                .unwrap_or_else(|e| panic!("load {} failed: {}", name, e));
            assert!(core.supports_no_game(), "{} should support no-game", name);
            core.load_no_game()
                .unwrap_or_else(|e| panic!("load_no_game {} failed: {}", name, e));
            let mut fb = Vec::new();
            for _ in 0..3 {
                let _ = core.run_frame(CoreInputSnapshot::default(), false);
                let (w, h) = core.copy_frame(&mut fb);
                assert!(w > 0 && h > 0, "{} produced empty frame", name);
            }
            eprintln!("[ok] {} booted and ran 3 frames cleanly", name);
        }
    }
}
