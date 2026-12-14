use super::ffi::{self, DiskControlApi, RawCoreApi, RawCoreOption};
use super::hw_render::{self, HwRenderRequest};
use super::sys::*;
use crate::config::default_data_dir;
use crate::input::CoreInputSnapshot;
use std::collections::{BTreeMap, HashMap};
use std::ffi::{CString, c_char, c_int, c_uint, c_void};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone)]
pub struct CoreOption {
    pub key: String,
    pub description: String,
    pub values: Vec<String>,
    pub selected: usize,
}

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

#[derive(Debug, Clone)]
pub struct CheatEntry {
    pub code: String,
    pub description: String,
    pub enabled: bool,
}

struct CallbackState {
    pixel_format: c_int,
    frame_buf: Vec<u32>,
    frame_width: u32,
    frame_height: u32,
    frame_updated: bool,
    audio_buf: Vec<i16>,
    input: CoreInputSnapshot,
    keyboard_cb: Option<retro_keyboard_event_t>,
    disk_control: DiskControlApi,
    hw_render: Option<HwRenderRequest>,
    hw_frame_rendered: bool,
    rumble: [(u16, u16); 2],
    rumble_dirty: bool,
    fast_forwarding: bool,
    system_dir: CString,
    save_dir: CString,
    core_path: CString,
    core_name_slug: String,
    options: Vec<CoreOption>,
    option_cstrings: HashMap<String, CString>,
    options_updated: bool,
    osd_messages: Vec<String>,
    shutdown_requested: bool,
    support_no_game: bool,
    fps: f64,
    sample_rate: f64,
    base_width: u32,
    base_height: u32,
    aspect_ratio: f32,
    rotation: u32,
}

impl Default for CallbackState {
    fn default() -> Self {
        Self {
            pixel_format: RETRO_PIXEL_FORMAT_0RGB1555,
            frame_buf: vec![0; 256 * 224],
            frame_width: 256,
            frame_height: 224,
            frame_updated: false,
            audio_buf: Vec::with_capacity(4096),
            input: CoreInputSnapshot::default(),
            keyboard_cb: None,
            disk_control: DiskControlApi::default(),
            hw_render: None,
            hw_frame_rendered: false,
            rumble: [(0, 0); 2],
            rumble_dirty: false,
            fast_forwarding: false,
            system_dir: CString::new(".").unwrap(),
            save_dir: CString::new(".").unwrap(),
            core_path: CString::new("").unwrap(),
            core_name_slug: String::new(),
            options: Vec::new(),
            option_cstrings: HashMap::new(),
            options_updated: false,
            osd_messages: Vec::new(),
            shutdown_requested: false,
            support_no_game: false,
            fps: 60.0,
            sample_rate: 44100.0,
            base_width: 256,
            base_height: 224,
            aspect_ratio: 4.0 / 3.0,
            rotation: 0,
        }
    }
}

impl CallbackState {
    fn core_options_path(slug: &str) -> PathBuf {
        default_data_dir()
            .join("core_options")
            .join(format!("{}.toml", slug))
    }

    fn load_saved_options(slug: &str) -> BTreeMap<String, String> {
        if slug.is_empty() {
            return BTreeMap::new();
        }
        fs::read_to_string(Self::core_options_path(slug))
            .ok()
            .and_then(|s| toml::from_str::<BTreeMap<String, String>>(&s).ok())
            .unwrap_or_default()
    }

    fn save_current_options(&self) {
        if self.core_name_slug.is_empty() || self.options.is_empty() {
            return;
        }
        let mut map = BTreeMap::new();
        for opt in &self.options {
            if let Some(val) = opt.values.get(opt.selected) {
                map.insert(opt.key.clone(), val.clone());
            }
        }
        let path = Self::core_options_path(&self.core_name_slug);
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(s) = toml::to_string_pretty(&map) {
            let _ = fs::write(path, s);
        }
    }

    fn install_options(&mut self, parsed: Vec<RawCoreOption>) {
        let saved = Self::load_saved_options(&self.core_name_slug);
        self.options.clear();
        self.option_cstrings.clear();
        for mut opt in parsed {
            if let Some(saved_val) = saved.get(&opt.key) {
                if let Some(pos) = opt.values.iter().position(|v| v == saved_val) {
                    opt.selected = pos;
                }
            }
            if let Some(val) = opt.values.get(opt.selected) {
                if let Ok(cstr) = CString::new(val.as_str()) {
                    self.option_cstrings.insert(opt.key.clone(), cstr);
                }
            }
            self.options.push(CoreOption {
                key: opt.key,
                description: opt.description,
                values: opt.values,
                selected: opt.selected,
            });
        }
        self.options_updated = true;
    }

    /// 100% safe slice-based pixel format decoder (no raw pointer arithmetic).
    fn decode_video_frame(&mut self, raw_bytes: &[u8], width: usize, height: usize, pitch: usize) {
        self.frame_width = width as u32;
        self.frame_height = height as u32;
        self.frame_buf.resize(width * height, 0);

        match self.pixel_format {
            RETRO_PIXEL_FORMAT_XRGB8888 => {
                let row_bytes = width * 4;
                for (y, src_row) in raw_bytes.chunks_exact(pitch).take(height).enumerate() {
                    if src_row.len() < row_bytes {
                        break;
                    }
                    let dst_row = &mut self.frame_buf[y * width..(y + 1) * width];
                    for (dst, px) in dst_row.iter_mut().zip(src_row[..row_bytes].chunks_exact(4)) {
                        let v = u32::from_ne_bytes([px[0], px[1], px[2], px[3]]);
                        *dst = v & 0x00FF_FFFF;
                    }
                }
            }
            RETRO_PIXEL_FORMAT_RGB565 => {
                let row_bytes = width * 2;
                for (y, src_row) in raw_bytes.chunks_exact(pitch).take(height).enumerate() {
                    if src_row.len() < row_bytes {
                        break;
                    }
                    let dst_row = &mut self.frame_buf[y * width..(y + 1) * width];
                    for (dst, px) in dst_row.iter_mut().zip(src_row[..row_bytes].chunks_exact(2)) {
                        let p = u16::from_ne_bytes([px[0], px[1]]);
                        let r = ((p >> 11) & 0x1F) as u32;
                        let g = ((p >> 5) & 0x3F) as u32;
                        let b = (p & 0x1F) as u32;
                        let r8 = (r << 3) | (r >> 2);
                        let g8 = (g << 2) | (g >> 4);
                        let b8 = (b << 3) | (b >> 2);
                        *dst = (r8 << 16) | (g8 << 8) | b8;
                    }
                }
            }
            _ => {
                let row_bytes = width * 2;
                for (y, src_row) in raw_bytes.chunks_exact(pitch).take(height).enumerate() {
                    if src_row.len() < row_bytes {
                        break;
                    }
                    let dst_row = &mut self.frame_buf[y * width..(y + 1) * width];
                    for (dst, px) in dst_row.iter_mut().zip(src_row[..row_bytes].chunks_exact(2)) {
                        let p = u16::from_ne_bytes([px[0], px[1]]);
                        let r = ((p >> 10) & 0x1F) as u32;
                        let g = ((p >> 5) & 0x1F) as u32;
                        let b = (p & 0x1F) as u32;
                        let r8 = (r << 3) | (r >> 2);
                        let g8 = (g << 3) | (g >> 2);
                        let b8 = (b << 3) | (b >> 2);
                        *dst = (r8 << 16) | (g8 << 8) | b8;
                    }
                }
            }
        }
        self.frame_updated = true;
    }
}

static CB_STATE: OnceLock<Mutex<CallbackState>> = OnceLock::new();

fn cb_state() -> &'static Mutex<CallbackState> {
    CB_STATE.get_or_init(|| Mutex::new(CallbackState::default()))
}

unsafe extern "C" fn cb_set_rumble_state(port: c_uint, effect: c_uint, strength: u16) -> bool {
    if port >= 2 {
        return false;
    }
    if let Ok(mut st) = cb_state().lock() {
        match effect {
            RETRO_RUMBLE_STRONG => st.rumble[port as usize].0 = strength,
            RETRO_RUMBLE_WEAK => st.rumble[port as usize].1 = strength,
            _ => return false,
        }
        st.rumble_dirty = true;
        return true;
    }
    false
}

unsafe extern "C" fn cb_environment(cmd: c_uint, data: *mut c_void) -> bool {
    let Ok(mut st) = cb_state().lock() else {
        return false;
    };

    // SAFETY: Each environment command dispatches to audited `ffi` helpers matching the libretro C ABI.
    unsafe {
        match cmd {
            RETRO_ENVIRONMENT_GET_CAN_DUPE => ffi::write_out(data, true),
            RETRO_ENVIRONMENT_GET_OVERSCAN => ffi::write_out(data, false),
            RETRO_ENVIRONMENT_SET_PIXEL_FORMAT => {
                if let Some(fmt) = ffi::read_in::<c_int>(data) {
                    if matches!(
                        fmt,
                        RETRO_PIXEL_FORMAT_0RGB1555
                            | RETRO_PIXEL_FORMAT_XRGB8888
                            | RETRO_PIXEL_FORMAT_RGB565
                    ) {
                        st.pixel_format = fmt;
                        return true;
                    }
                }
                false
            }
            RETRO_ENVIRONMENT_SET_ROTATION => {
                if let Some(rot) = ffi::read_in::<c_uint>(data) {
                    st.rotation = rot % 4;
                    return true;
                }
                false
            }
            RETRO_ENVIRONMENT_GET_SYSTEM_DIRECTORY
            | RETRO_ENVIRONMENT_GET_CORE_ASSETS_DIRECTORY => {
                ffi::write_out::<*const c_char>(data, st.system_dir.as_ptr())
            }
            RETRO_ENVIRONMENT_GET_SAVE_DIRECTORY => {
                ffi::write_out::<*const c_char>(data, st.save_dir.as_ptr())
            }
            RETRO_ENVIRONMENT_GET_LIBRETRO_PATH => {
                ffi::write_out::<*const c_char>(data, st.core_path.as_ptr())
            }
            RETRO_ENVIRONMENT_SET_HW_RENDER => {
                if !data.is_null() {
                    let cb = &mut *(data as *mut retro_hw_render_callback);
                    if let Some(req) = hw_render::accept_hw_render(cb) {
                        st.hw_render = Some(req);
                        return true;
                    }
                }
                st.osd_messages.push("UNSUPPORTED HW RENDER API".into());
                false
            }
            RETRO_ENVIRONMENT_GET_RUMBLE_INTERFACE => ffi::write_out(
                data,
                retro_rumble_interface {
                    set_rumble_state: Some(cb_set_rumble_state),
                },
            ),
            RETRO_ENVIRONMENT_GET_LOG_INTERFACE => {
                ffi::write_out(data, ffi::default_log_callback())
            }
            RETRO_ENVIRONMENT_GET_PERF_INTERFACE => {
                ffi::write_out(data, ffi::default_perf_callback())
            }
            RETRO_ENVIRONMENT_GET_INPUT_BITMASKS => true,
            RETRO_ENVIRONMENT_SET_SUPPORT_NO_GAME => {
                if let Some(val) = ffi::read_in::<bool>(data) {
                    st.support_no_game = val;
                    return true;
                }
                false
            }
            RETRO_ENVIRONMENT_SET_MESSAGE => {
                if let Some(msg) = ffi::read_in::<retro_message>(data) {
                    if let Some(s) = ffi::read_cstr(msg.msg) {
                        st.osd_messages.push(s.to_uppercase());
                    }
                    return true;
                }
                false
            }
            RETRO_ENVIRONMENT_SHUTDOWN => {
                st.shutdown_requested = true;
                true
            }
            RETRO_ENVIRONMENT_GET_FASTFORWARDING => ffi::write_out(data, st.fast_forwarding),
            RETRO_ENVIRONMENT_GET_AUDIO_VIDEO_ENABLE => ffi::write_out::<c_int>(data, 0b11),
            RETRO_ENVIRONMENT_GET_CORE_OPTIONS_VERSION => ffi::write_out::<c_uint>(data, 2),
            RETRO_ENVIRONMENT_SET_VARIABLES => {
                if let Some(opts) = ffi::parse_variables(data) {
                    st.install_options(opts);
                    return true;
                }
                false
            }
            RETRO_ENVIRONMENT_SET_CORE_OPTIONS => {
                if let Some(opts) = ffi::parse_core_options_v1(data) {
                    st.install_options(opts);
                    return true;
                }
                false
            }
            RETRO_ENVIRONMENT_SET_CORE_OPTIONS_INTL => {
                if let Some(opts) = ffi::parse_core_options_v1_intl(data) {
                    st.install_options(opts);
                    return true;
                }
                false
            }
            RETRO_ENVIRONMENT_SET_CORE_OPTIONS_V2 => {
                if let Some(opts) = ffi::parse_core_options_v2(data) {
                    st.install_options(opts);
                    return true;
                }
                false
            }
            RETRO_ENVIRONMENT_SET_CORE_OPTIONS_V2_INTL => {
                if let Some(opts) = ffi::parse_core_options_v2_intl(data) {
                    st.install_options(opts);
                    return true;
                }
                false
            }
            RETRO_ENVIRONMENT_GET_VARIABLE => ffi::handle_get_variable(data, |key| {
                st.option_cstrings.get(key).map(|c| c.as_ptr())
            }),
            RETRO_ENVIRONMENT_GET_VARIABLE_UPDATE => {
                let updated = st.options_updated;
                st.options_updated = false;
                ffi::write_out(data, updated)
            }
            RETRO_ENVIRONMENT_SET_GEOMETRY => {
                if let Some(g) = ffi::read_in::<retro_game_geometry>(data) {
                    if g.base_width > 0 && g.base_height > 0 {
                        st.base_width = g.base_width;
                        st.base_height = g.base_height;
                    }
                    if g.aspect_ratio > 0.0 {
                        st.aspect_ratio = g.aspect_ratio;
                    }
                    return true;
                }
                false
            }
            RETRO_ENVIRONMENT_SET_SYSTEM_AV_INFO => {
                if let Some(av) = ffi::read_in::<retro_system_av_info>(data) {
                    if av.timing.fps > 1.0 {
                        st.fps = av.timing.fps;
                    }
                    if av.timing.sample_rate > 1000.0 {
                        st.sample_rate = av.timing.sample_rate;
                    }
                    if av.geometry.base_width > 0 && av.geometry.base_height > 0 {
                        st.base_width = av.geometry.base_width;
                        st.base_height = av.geometry.base_height;
                    }
                    if av.geometry.aspect_ratio > 0.0 {
                        st.aspect_ratio = av.geometry.aspect_ratio;
                    }
                    return true;
                }
                false
            }
            RETRO_ENVIRONMENT_SET_KEYBOARD_CALLBACK => {
                if let Some(kb) = ffi::read_in::<retro_keyboard_callback>(data) {
                    st.keyboard_cb = kb.callback;
                    return true;
                }
                false
            }
            RETRO_ENVIRONMENT_SET_DISK_CONTROL_INTERFACE
            | RETRO_ENVIRONMENT_SET_DISK_CONTROL_EXT_INTERFACE => {
                if let Some(dc) = ffi::read_in::<retro_disk_control_callback>(data) {
                    st.disk_control = DiskControlApi::from_raw(dc);
                    return true;
                }
                false
            }
            RETRO_ENVIRONMENT_SET_PERFORMANCE_LEVEL
            | RETRO_ENVIRONMENT_SET_INPUT_DESCRIPTORS
            | RETRO_ENVIRONMENT_SET_CONTROLLER_INFO
            | RETRO_ENVIRONMENT_SET_CORE_OPTIONS_DISPLAY => true,
            RETRO_ENVIRONMENT_GET_LANGUAGE => ffi::write_out::<c_uint>(data, 0),
            _ => false,
        }
    }
}

unsafe extern "C" fn cb_video_refresh(
    data: *const c_void,
    width: c_uint,
    height: c_uint,
    pitch: usize,
) {
    if width == 0 || height == 0 {
        return;
    }
    // Hardware-rendered frame sentinel (`RETRO_HW_FRAME_BUFFER_VALID` = -1)
    if data as usize == usize::MAX {
        if let Ok(mut st) = cb_state().lock() {
            st.frame_width = width;
            st.frame_height = height;
            st.hw_frame_rendered = true;
            st.frame_updated = true;
        }
        return;
    }
    let Some(bytes) = (unsafe { ffi::video_bytes_slice(data, height as usize, pitch) }) else {
        return;
    };
    if let Ok(mut st) = cb_state().lock() {
        st.hw_frame_rendered = false;
        st.decode_video_frame(bytes, width as usize, height as usize, pitch);
    }
}

unsafe extern "C" fn cb_audio_sample(left: i16, right: i16) {
    if let Ok(mut st) = cb_state().lock() {
        st.audio_buf.push(left);
        st.audio_buf.push(right);
    }
}

unsafe extern "C" fn cb_audio_sample_batch(data: *const i16, frames: usize) -> usize {
    let Some(slice) = (unsafe { ffi::audio_batch_slice(data, frames) }) else {
        return 0;
    };
    if let Ok(mut st) = cb_state().lock() {
        st.audio_buf.extend_from_slice(slice);
    }
    frames
}

unsafe extern "C" fn cb_input_poll() {}

unsafe extern "C" fn cb_input_state(
    port: c_uint,
    device: c_uint,
    index: c_uint,
    id: c_uint,
) -> i16 {
    let Ok(st) = cb_state().lock() else {
        return 0;
    };
    let inp = &st.input;
    let dev = device & RETRO_DEVICE_MASK;

    match dev {
        RETRO_DEVICE_JOYPAD => {
            let Some(&mask) = inp.joypad.get(port as usize) else {
                return 0;
            };
            if id == RETRO_DEVICE_ID_JOYPAD_MASK {
                return mask as i16;
            }
            if id < 16 && (mask & (1u16 << id)) != 0 {
                1
            } else {
                0
            }
        }
        RETRO_DEVICE_ANALOG => {
            if port != 0 {
                return 0;
            }
            match index {
                RETRO_DEVICE_INDEX_ANALOG_LEFT => match id {
                    RETRO_DEVICE_ID_ANALOG_X => inp.analog_left.0,
                    RETRO_DEVICE_ID_ANALOG_Y => inp.analog_left.1,
                    _ => 0,
                },
                RETRO_DEVICE_INDEX_ANALOG_RIGHT => match id {
                    RETRO_DEVICE_ID_ANALOG_X => inp.analog_right.0,
                    RETRO_DEVICE_ID_ANALOG_Y => inp.analog_right.1,
                    _ => 0,
                },
                RETRO_DEVICE_INDEX_ANALOG_BUTTON => {
                    if id < 16 && (inp.joypad[0] & (1u16 << id)) != 0 {
                        0x7FFF
                    } else {
                        0
                    }
                }
                _ => 0,
            }
        }
        RETRO_DEVICE_MOUSE => {
            if port != 0 {
                return 0;
            }
            match id {
                RETRO_DEVICE_ID_MOUSE_X => inp.mouse_dx,
                RETRO_DEVICE_ID_MOUSE_Y => inp.mouse_dy,
                RETRO_DEVICE_ID_MOUSE_LEFT => i16::from(inp.mouse_left),
                RETRO_DEVICE_ID_MOUSE_RIGHT => i16::from(inp.mouse_right),
                RETRO_DEVICE_ID_MOUSE_MIDDLE => i16::from(inp.mouse_middle),
                RETRO_DEVICE_ID_MOUSE_WHEELUP => i16::from(inp.mouse_wheel_up),
                RETRO_DEVICE_ID_MOUSE_WHEELDOWN => i16::from(inp.mouse_wheel_down),
                RETRO_DEVICE_ID_MOUSE_HORIZ_WHEELUP => i16::from(inp.mouse_hwheel_up),
                RETRO_DEVICE_ID_MOUSE_HORIZ_WHEELDOWN => i16::from(inp.mouse_hwheel_down),
                RETRO_DEVICE_ID_MOUSE_BUTTON_4 => i16::from(inp.mouse_btn4),
                RETRO_DEVICE_ID_MOUSE_BUTTON_5 => i16::from(inp.mouse_btn5),
                _ => 0,
            }
        }
        RETRO_DEVICE_KEYBOARD => i16::from(inp.retro_keys.contains(&id)),
        RETRO_DEVICE_POINTER => {
            if port != 0 || index != 0 {
                return 0;
            }
            match id {
                RETRO_DEVICE_ID_POINTER_X => inp.pointer_x,
                RETRO_DEVICE_ID_POINTER_Y => inp.pointer_y,
                RETRO_DEVICE_ID_POINTER_PRESSED => i16::from(inp.pointer_pressed),
                RETRO_DEVICE_ID_POINTER_COUNT => i16::from(inp.pointer_pressed),
                _ => 0,
            }
        }
        RETRO_DEVICE_LIGHTGUN => {
            if port != 0 {
                return 0;
            }
            match id {
                RETRO_DEVICE_ID_LIGHTGUN_SCREEN_X => inp.pointer_x,
                RETRO_DEVICE_ID_LIGHTGUN_SCREEN_Y => inp.pointer_y,
                RETRO_DEVICE_ID_LIGHTGUN_IS_OFFSCREEN => i16::from(!inp.pointer_in_viewport),
                RETRO_DEVICE_ID_LIGHTGUN_TRIGGER => i16::from(inp.mouse_left),
                RETRO_DEVICE_ID_LIGHTGUN_RELOAD => i16::from(inp.mouse_right),
                RETRO_DEVICE_ID_LIGHTGUN_AUX_A => i16::from(inp.mouse_middle),
                RETRO_DEVICE_ID_LIGHTGUN_AUX_B => i16::from(inp.mouse_btn4),
                RETRO_DEVICE_ID_LIGHTGUN_START => i16::from((inp.joypad[0] & (1 << 3)) != 0),
                RETRO_DEVICE_ID_LIGHTGUN_SELECT => i16::from((inp.joypad[0] & (1 << 2)) != 0),
                _ => 0,
            }
        }
        _ => 0,
    }
}

/// Safe high-level Rust interface for a loaded libretro core.
/// All direct C ABI calls are encapsulated inside `RawCoreApi`.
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
        let cb = cb_state()
            .lock()
            .ok()
            .and_then(|st| st.hw_render.and_then(|h| h.context_destroy));
        if let Some(f) = cb {
            // SAFETY: Registered by the active core; called before FBO teardown.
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
    fn maybe_extract_zip(&self, rom_path: &Path) -> Result<Option<(PathBuf, Vec<u8>)>, String> {
        let is_zip = rom_path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("zip"));
        if !is_zip || self.info.block_extract || self.info.valid_extensions.iter().any(|e| e == "zip") {
            return Ok(None);
        }
        let file = fs::File::open(rom_path).map_err(|e| format!("OPEN ZIP FAILED: {}", e))?;
        let mut archive =
            zip::ZipArchive::new(file).map_err(|e| format!("INVALID ZIP ARCHIVE: {}", e))?;

        let mut chosen_idx: Option<usize> = None;
        for i in 0..archive.len() {
            if let Ok(entry) = archive.by_index(i) {
                if entry.is_dir() {
                    continue;
                }
                let name = entry.name().to_lowercase();
                let ext = Path::new(&name)
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("");
                if self.info.valid_extensions.is_empty()
                    || self.info.valid_extensions.iter().any(|v| v == ext)
                {
                    chosen_idx = Some(i);
                    break;
                }
                if chosen_idx.is_none() {
                    chosen_idx = Some(i);
                }
            }
        }
        let idx = chosen_idx.ok_or_else(|| "ZIP CONTAINS NO ROM".to_string())?;
        let mut entry = archive
            .by_index(idx)
            .map_err(|e| format!("ZIP ENTRY ERR: {}", e))?;
        let inner_name = Path::new(entry.name())
            .file_name()
            .map(|s| s.to_os_string())
            .unwrap_or_else(|| "rom.bin".into());
        let mut bytes = Vec::new();
        entry
            .read_to_end(&mut bytes)
            .map_err(|e| format!("ZIP EXTRACT ERR: {}", e))?;

        let extract_dir = self.save_dir.join(".extracted");
        let extracted_path = extract_dir.join(inner_name);
        if self.info.need_fullpath {
            let _ = fs::create_dir_all(&extract_dir);
            fs::write(&extracted_path, &bytes)
                .map_err(|e| format!("WRITE EXTRACTED ROM ERR: {}", e))?;
        }
        Ok(Some((extracted_path, bytes)))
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
                        st.option_cstrings.insert(key, cstr);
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
        if w == 0 || h == 0 || frame.len() < w * h {
            return;
        }
        let Some(path) = self.state_thumb_path(slot) else {
            return;
        };
        const TW: usize = 48;
        const TH: usize = 42;
        let mut rgb = Vec::with_capacity(TW * TH * 3);
        for ty in 0..TH {
            let sy = (ty * h) / TH;
            for tx in 0..TW {
                let sx = (tx * w) / TW;
                let p = frame[sy * w + sx];
                rgb.push(((p >> 16) & 0xFF) as u8);
                rgb.push(((p >> 8) & 0xFF) as u8);
                rgb.push((p & 0xFF) as u8);
            }
        }
        let _ = fs::create_dir_all(&self.save_dir);
        let _ = fs::write(path, &rgb);
    }

    pub fn load_state_thumbnail(&self, slot: u8) -> Option<Vec<u32>> {
        let path = self.state_thumb_path(slot)?;
        let bytes = fs::read(path).ok()?;
        if bytes.len() != 48 * 42 * 3 {
            return None;
        }
        let mut out = Vec::with_capacity(48 * 42);
        for px in bytes.chunks_exact(3) {
            out.push(((px[0] as u32) << 16) | ((px[1] as u32) << 8) | (px[2] as u32));
        }
        Some(out)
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
        let Some(path) = self.cheat_path() else {
            return;
        };
        let _ = fs::create_dir_all(&self.save_dir);
        let mut out = String::new();
        for c in &self.cheats {
            let flag = if c.enabled { "1" } else { "0" };
            out.push_str(&format!("{}|{}|{}\n", flag, c.code, c.description));
        }
        let _ = fs::write(path, out);
    }

    pub fn load_cheats_file(&mut self) {
        let Some(path) = self.cheat_path() else {
            return;
        };
        let Ok(contents) = fs::read_to_string(path) else {
            return;
        };
        self.cheats.clear();
        for line in contents.lines() {
            let mut parts = line.splitn(3, '|');
            if let (Some(flag), Some(code), Some(desc)) = (parts.next(), parts.next(), parts.next()) {
                self.cheats.push(CheatEntry {
                    code: code.to_string(),
                    description: desc.to_string(),
                    enabled: flag == "1",
                });
            }
        }
        self.apply_cheats();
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
