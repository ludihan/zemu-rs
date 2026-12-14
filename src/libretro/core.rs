use super::sys::*;
use libloading::{Library, Symbol};
use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_int, c_uint, c_void};
use std::fs;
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
    joypad_mask: u16,
    fast_forwarding: bool,
    system_dir: CString,
    save_dir: CString,
    core_path: CString,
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
            joypad_mask: 0,
            fast_forwarding: false,
            system_dir: CString::new(".").unwrap(),
            save_dir: CString::new(".").unwrap(),
            core_path: CString::new("").unwrap(),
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

static CB_STATE: OnceLock<Mutex<CallbackState>> = OnceLock::new();

fn cb_state() -> &'static Mutex<CallbackState> {
    CB_STATE.get_or_init(|| Mutex::new(CallbackState::default()))
}

unsafe extern "C" fn cb_environment(cmd: c_uint, data: *mut c_void) -> bool {
    let Ok(mut st) = cb_state().lock() else {
        return false;
    };

    match cmd {
        RETRO_ENVIRONMENT_GET_CAN_DUPE => {
            if !data.is_null() {
                unsafe { *(data as *mut bool) = true };
                return true;
            }
            false
        }
        RETRO_ENVIRONMENT_GET_OVERSCAN => {
            if !data.is_null() {
                unsafe { *(data as *mut bool) = false };
                return true;
            }
            false
        }
        RETRO_ENVIRONMENT_SET_PIXEL_FORMAT => {
            if !data.is_null() {
                let fmt = unsafe { *(data as *const c_int) };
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
            if !data.is_null() {
                st.rotation = unsafe { *(data as *const c_uint) } % 4;
                return true;
            }
            false
        }
        RETRO_ENVIRONMENT_GET_SYSTEM_DIRECTORY | RETRO_ENVIRONMENT_GET_CORE_ASSETS_DIRECTORY => {
            if !data.is_null() {
                unsafe { *(data as *mut *const c_char) = st.system_dir.as_ptr() };
                return true;
            }
            false
        }
        RETRO_ENVIRONMENT_GET_SAVE_DIRECTORY => {
            if !data.is_null() {
                unsafe { *(data as *mut *const c_char) = st.save_dir.as_ptr() };
                return true;
            }
            false
        }
        RETRO_ENVIRONMENT_GET_LIBRETRO_PATH => {
            if !data.is_null() {
                unsafe { *(data as *mut *const c_char) = st.core_path.as_ptr() };
                return true;
            }
            false
        }
        RETRO_ENVIRONMENT_SET_HW_RENDER => {
            st.osd_messages
                .push("CORE REQUIRES OPENGL HW RENDER".into());
            false
        }
        RETRO_ENVIRONMENT_GET_LOG_INTERFACE => false,
        RETRO_ENVIRONMENT_GET_INPUT_BITMASKS => true,
        RETRO_ENVIRONMENT_SET_SUPPORT_NO_GAME => {
            if !data.is_null() {
                st.support_no_game = unsafe { *(data as *const bool) };
                return true;
            }
            false
        }
        RETRO_ENVIRONMENT_SET_MESSAGE => {
            if !data.is_null() {
                let msg = unsafe { &*(data as *const retro_message) };
                if !msg.msg.is_null() {
                    if let Ok(s) = unsafe { CStr::from_ptr(msg.msg) }.to_str() {
                        st.osd_messages.push(s.to_uppercase());
                    }
                }
                return true;
            }
            false
        }
        RETRO_ENVIRONMENT_SHUTDOWN => {
            st.shutdown_requested = true;
            true
        }
        RETRO_ENVIRONMENT_GET_FASTFORWARDING => {
            if !data.is_null() {
                unsafe { *(data as *mut bool) = st.fast_forwarding };
                return true;
            }
            false
        }
        RETRO_ENVIRONMENT_GET_AUDIO_VIDEO_ENABLE => {
            if !data.is_null() {
                // Bit 0: video, Bit 1: audio
                unsafe { *(data as *mut c_int) = 0b11 };
                return true;
            }
            false
        }
        RETRO_ENVIRONMENT_GET_CORE_OPTIONS_VERSION => {
            if !data.is_null() {
                unsafe { *(data as *mut c_uint) = 2 };
                return true;
            }
            false
        }
        RETRO_ENVIRONMENT_SET_VARIABLES => {
            if data.is_null() {
                return false;
            }
            st.options.clear();
            st.option_cstrings.clear();
            let mut ptr = data as *const retro_variable;
            unsafe {
                while !(*ptr).key.is_null() && !(*ptr).value.is_null() {
                    let key = CStr::from_ptr((*ptr).key).to_string_lossy().into_owned();
                    let raw_val = CStr::from_ptr((*ptr).value).to_string_lossy().into_owned();
                    if let Some((desc, opts_str)) = raw_val.split_once(';') {
                        let values: Vec<String> = opts_str
                            .trim()
                            .split('|')
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect();
                        if !values.is_empty() {
                            if let Ok(cstr) = CString::new(values[0].as_str()) {
                                st.option_cstrings.insert(key.clone(), cstr);
                            }
                            st.options.push(CoreOption {
                                key,
                                description: desc.trim().to_string(),
                                values,
                                selected: 0,
                            });
                        }
                    }
                    ptr = ptr.add(1);
                }
            }
            st.options_updated = true;
            true
        }
        RETRO_ENVIRONMENT_SET_CORE_OPTIONS => {
            if data.is_null() {
                return false;
            }
            st.options.clear();
            st.option_cstrings.clear();
            let mut ptr = data as *const retro_core_option_definition;
            unsafe {
                while !(*ptr).key.is_null() {
                    let key = CStr::from_ptr((*ptr).key).to_string_lossy().into_owned();
                    let desc = if !(*ptr).desc.is_null() {
                        CStr::from_ptr((*ptr).desc).to_string_lossy().into_owned()
                    } else {
                        key.clone()
                    };
                    let default_val = if !(*ptr).default_value.is_null() {
                        Some(
                            CStr::from_ptr((*ptr).default_value)
                                .to_string_lossy()
                                .into_owned(),
                        )
                    } else {
                        None
                    };
                    let mut values = Vec::new();
                    for v in &(*ptr).values {
                        if v.value.is_null() {
                            break;
                        }
                        values.push(CStr::from_ptr(v.value).to_string_lossy().into_owned());
                    }
                    if !values.is_empty() {
                        let selected = default_val
                            .as_deref()
                            .and_then(|d| values.iter().position(|v| v == d))
                            .unwrap_or(0);
                        if let Ok(cstr) = CString::new(values[selected].as_str()) {
                            st.option_cstrings.insert(key.clone(), cstr);
                        }
                        st.options.push(CoreOption {
                            key,
                            description: desc,
                            values,
                            selected,
                        });
                    }
                    ptr = ptr.add(1);
                }
            }
            st.options_updated = true;
            true
        }
        RETRO_ENVIRONMENT_SET_CORE_OPTIONS_V2 => {
            if data.is_null() {
                return false;
            }
            let v2 = unsafe { &*(data as *const retro_core_options_v2) };
            if v2.definitions.is_null() {
                return false;
            }
            st.options.clear();
            st.option_cstrings.clear();
            let mut ptr = v2.definitions;
            unsafe {
                while !(*ptr).key.is_null() {
                    let key = CStr::from_ptr((*ptr).key).to_string_lossy().into_owned();
                    let desc = if !(*ptr).desc.is_null() {
                        CStr::from_ptr((*ptr).desc).to_string_lossy().into_owned()
                    } else {
                        key.clone()
                    };
                    let default_val = if !(*ptr).default_value.is_null() {
                        Some(
                            CStr::from_ptr((*ptr).default_value)
                                .to_string_lossy()
                                .into_owned(),
                        )
                    } else {
                        None
                    };
                    let mut values = Vec::new();
                    for v in &(*ptr).values {
                        if v.value.is_null() {
                            break;
                        }
                        values.push(CStr::from_ptr(v.value).to_string_lossy().into_owned());
                    }
                    if !values.is_empty() {
                        let selected = default_val
                            .as_deref()
                            .and_then(|d| values.iter().position(|v| v == d))
                            .unwrap_or(0);
                        if let Ok(cstr) = CString::new(values[selected].as_str()) {
                            st.option_cstrings.insert(key.clone(), cstr);
                        }
                        st.options.push(CoreOption {
                            key,
                            description: desc,
                            values,
                            selected,
                        });
                    }
                    ptr = ptr.add(1);
                }
            }
            st.options_updated = true;
            true
        }
        RETRO_ENVIRONMENT_GET_VARIABLE => {
            if data.is_null() {
                return false;
            }
            let var = unsafe { &mut *(data as *mut retro_variable) };
            if var.key.is_null() {
                return false;
            }
            let key = unsafe { CStr::from_ptr(var.key) }.to_string_lossy();
            if let Some(cstr) = st.option_cstrings.get(key.as_ref()) {
                var.value = cstr.as_ptr();
                return true;
            }
            var.value = std::ptr::null();
            false
        }
        RETRO_ENVIRONMENT_GET_VARIABLE_UPDATE => {
            if !data.is_null() {
                unsafe { *(data as *mut bool) = st.options_updated };
                st.options_updated = false;
                return true;
            }
            false
        }
        RETRO_ENVIRONMENT_SET_GEOMETRY => {
            if !data.is_null() {
                let g = unsafe { &*(data as *const retro_game_geometry) };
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
            if !data.is_null() {
                let av = unsafe { &*(data as *const retro_system_av_info) };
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
        RETRO_ENVIRONMENT_SET_PERFORMANCE_LEVEL
        | RETRO_ENVIRONMENT_SET_INPUT_DESCRIPTORS
        | RETRO_ENVIRONMENT_SET_CONTROLLER_INFO
        | RETRO_ENVIRONMENT_SET_CORE_OPTIONS_DISPLAY => true,
        RETRO_ENVIRONMENT_GET_LANGUAGE => {
            if !data.is_null() {
                unsafe { *(data as *mut c_uint) = 0 }; // RETRO_LANGUAGE_ENGLISH
                return true;
            }
            false
        }
        _ => false,
    }
}

unsafe extern "C" fn cb_video_refresh(
    data: *const c_void,
    width: c_uint,
    height: c_uint,
    pitch: usize,
) {
    if data.is_null() || width == 0 || height == 0 {
        return;
    }
    let Ok(mut st) = cb_state().lock() else {
        return;
    };

    let w = width as usize;
    let h = height as usize;
    st.frame_width = width;
    st.frame_height = height;
    st.frame_buf.resize(w * h, 0);

    let src = data as *const u8;
    match st.pixel_format {
        RETRO_PIXEL_FORMAT_XRGB8888 => {
            for y in 0..h {
                let row_ptr = unsafe { src.add(y * pitch) as *const u32 };
                let dst_row = &mut st.frame_buf[y * w..(y + 1) * w];
                for x in 0..w {
                    dst_row[x] = unsafe { *row_ptr.add(x) } & 0x00FF_FFFF;
                }
            }
        }
        RETRO_PIXEL_FORMAT_RGB565 => {
            for y in 0..h {
                let row_ptr = unsafe { src.add(y * pitch) as *const u16 };
                let dst_row = &mut st.frame_buf[y * w..(y + 1) * w];
                for x in 0..w {
                    let p = unsafe { *row_ptr.add(x) };
                    let r = ((p >> 11) & 0x1F) as u32;
                    let g = ((p >> 5) & 0x3F) as u32;
                    let b = (p & 0x1F) as u32;
                    let r8 = (r << 3) | (r >> 2);
                    let g8 = (g << 2) | (g >> 4);
                    let b8 = (b << 3) | (b >> 2);
                    dst_row[x] = (r8 << 16) | (g8 << 8) | b8;
                }
            }
        }
        _ => {
            // RETRO_PIXEL_FORMAT_0RGB1555
            for y in 0..h {
                let row_ptr = unsafe { src.add(y * pitch) as *const u16 };
                let dst_row = &mut st.frame_buf[y * w..(y + 1) * w];
                for x in 0..w {
                    let p = unsafe { *row_ptr.add(x) };
                    let r = ((p >> 10) & 0x1F) as u32;
                    let g = ((p >> 5) & 0x1F) as u32;
                    let b = (p & 0x1F) as u32;
                    let r8 = (r << 3) | (r >> 2);
                    let g8 = (g << 3) | (g >> 2);
                    let b8 = (b << 3) | (b >> 2);
                    dst_row[x] = (r8 << 16) | (g8 << 8) | b8;
                }
            }
        }
    }
    st.frame_updated = true;
}

unsafe extern "C" fn cb_audio_sample(left: i16, right: i16) {
    if let Ok(mut st) = cb_state().lock() {
        st.audio_buf.push(left);
        st.audio_buf.push(right);
    }
}

unsafe extern "C" fn cb_audio_sample_batch(data: *const i16, frames: usize) -> usize {
    if data.is_null() || frames == 0 {
        return 0;
    }
    if let Ok(mut st) = cb_state().lock() {
        let slice = unsafe { std::slice::from_raw_parts(data, frames * 2) };
        st.audio_buf.extend_from_slice(slice);
    }
    frames
}

unsafe extern "C" fn cb_input_poll() {}

unsafe extern "C" fn cb_input_state(
    port: c_uint,
    device: c_uint,
    _index: c_uint,
    id: c_uint,
) -> i16 {
    if port != 0 {
        return 0;
    }
    if (device & RETRO_DEVICE_MASK) != RETRO_DEVICE_JOYPAD {
        return 0;
    }
    let Ok(st) = cb_state().lock() else {
        return 0;
    };
    if id == RETRO_DEVICE_ID_JOYPAD_MASK {
        return st.joypad_mask as i16;
    }
    if id < 16 && (st.joypad_mask & (1u16 << id)) != 0 {
        1
    } else {
        0
    }
}

#[allow(dead_code)]
pub struct LibretroCore {
    _lib: Library,
    retro_init: unsafe extern "C" fn(),
    retro_deinit: unsafe extern "C" fn(),
    retro_get_system_info: unsafe extern "C" fn(*mut retro_system_info),
    retro_get_system_av_info: unsafe extern "C" fn(*mut retro_system_av_info),
    retro_set_environment: unsafe extern "C" fn(retro_environment_t),
    retro_set_video_refresh: unsafe extern "C" fn(retro_video_refresh_t),
    retro_set_audio_sample: unsafe extern "C" fn(retro_audio_sample_t),
    retro_set_audio_sample_batch: unsafe extern "C" fn(retro_audio_sample_batch_t),
    retro_set_input_poll: unsafe extern "C" fn(retro_input_poll_t),
    retro_set_input_state: unsafe extern "C" fn(retro_input_state_t),
    retro_reset: unsafe extern "C" fn(),
    retro_run: unsafe extern "C" fn(),
    retro_serialize_size: unsafe extern "C" fn() -> usize,
    retro_serialize: unsafe extern "C" fn(*mut c_void, usize) -> bool,
    retro_unserialize: unsafe extern "C" fn(*const c_void, usize) -> bool,
    retro_cheat_reset: Option<unsafe extern "C" fn()>,
    retro_cheat_set: Option<unsafe extern "C" fn(c_uint, bool, *const c_char)>,
    retro_load_game: unsafe extern "C" fn(*const retro_game_info) -> bool,
    retro_unload_game: unsafe extern "C" fn(),
    retro_get_memory_data: unsafe extern "C" fn(c_uint) -> *mut c_void,
    retro_get_memory_size: unsafe extern "C" fn(c_uint) -> usize,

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
        let lib = unsafe { Library::new(core_path) }
            .map_err(|e| format!("FAILED TO LOAD CORE: {}", e))?;

        unsafe {
            let api_ver: Symbol<unsafe extern "C" fn() -> c_uint> = lib
                .get(b"retro_api_version\0")
                .map_err(|e| format!("MISSING retro_api_version: {}", e))?;
            let v = api_ver();
            if v != RETRO_API_VERSION {
                return Err(format!("UNSUPPORTED LIBRETRO API VERSION {}", v));
            }

            macro_rules! load_sym {
                ($name:literal, $ty:ty) => {{
                    let s: Symbol<$ty> = lib
                        .get($name)
                        .map_err(|e| format!("MISSING SYMBOL: {}", e))?;
                    *s
                }};
            }

            let retro_init = load_sym!(b"retro_init\0", unsafe extern "C" fn());
            let retro_deinit = load_sym!(b"retro_deinit\0", unsafe extern "C" fn());
            let retro_get_system_info =
                load_sym!(b"retro_get_system_info\0", unsafe extern "C" fn(*mut retro_system_info));
            let retro_get_system_av_info = load_sym!(
                b"retro_get_system_av_info\0",
                unsafe extern "C" fn(*mut retro_system_av_info)
            );
            let retro_set_environment = load_sym!(
                b"retro_set_environment\0",
                unsafe extern "C" fn(retro_environment_t)
            );
            let retro_set_video_refresh = load_sym!(
                b"retro_set_video_refresh\0",
                unsafe extern "C" fn(retro_video_refresh_t)
            );
            let retro_set_audio_sample = load_sym!(
                b"retro_set_audio_sample\0",
                unsafe extern "C" fn(retro_audio_sample_t)
            );
            let retro_set_audio_sample_batch = load_sym!(
                b"retro_set_audio_sample_batch\0",
                unsafe extern "C" fn(retro_audio_sample_batch_t)
            );
            let retro_set_input_poll = load_sym!(
                b"retro_set_input_poll\0",
                unsafe extern "C" fn(retro_input_poll_t)
            );
            let retro_set_input_state = load_sym!(
                b"retro_set_input_state\0",
                unsafe extern "C" fn(retro_input_state_t)
            );
            let retro_reset = load_sym!(b"retro_reset\0", unsafe extern "C" fn());
            let retro_run = load_sym!(b"retro_run\0", unsafe extern "C" fn());
            let retro_serialize_size =
                load_sym!(b"retro_serialize_size\0", unsafe extern "C" fn() -> usize);
            let retro_serialize = load_sym!(
                b"retro_serialize\0",
                unsafe extern "C" fn(*mut c_void, usize) -> bool
            );
            let retro_unserialize = load_sym!(
                b"retro_unserialize\0",
                unsafe extern "C" fn(*const c_void, usize) -> bool
            );
            let retro_cheat_reset = lib
                .get::<unsafe extern "C" fn()>(b"retro_cheat_reset\0")
                .ok()
                .map(|s| *s);
            let retro_cheat_set = lib
                .get::<unsafe extern "C" fn(c_uint, bool, *const c_char)>(b"retro_cheat_set\0")
                .ok()
                .map(|s| *s);
            let retro_load_game = load_sym!(
                b"retro_load_game\0",
                unsafe extern "C" fn(*const retro_game_info) -> bool
            );
            let retro_unload_game = load_sym!(b"retro_unload_game\0", unsafe extern "C" fn());
            let retro_get_memory_data = load_sym!(
                b"retro_get_memory_data\0",
                unsafe extern "C" fn(c_uint) -> *mut c_void
            );
            let retro_get_memory_size = load_sym!(
                b"retro_get_memory_size\0",
                unsafe extern "C" fn(c_uint) -> usize
            );

            // Reset callback state
            {
                let mut st = cb_state().lock().unwrap();
                *st = CallbackState::default();
                st.system_dir = CString::new(system_dir.to_string_lossy().as_ref())
                    .unwrap_or_else(|_| CString::new(".").unwrap());
                st.save_dir = CString::new(save_dir.to_string_lossy().as_ref())
                    .unwrap_or_else(|_| CString::new(".").unwrap());
                st.core_path = CString::new(core_path.to_string_lossy().as_ref())
                    .unwrap_or_else(|_| CString::new("").unwrap());
            }

            let mut sys_info = retro_system_info {
                library_name: std::ptr::null(),
                library_version: std::ptr::null(),
                valid_extensions: std::ptr::null(),
                need_fullpath: false,
                block_extract: false,
            };
            retro_get_system_info(&mut sys_info);

            let name = if !sys_info.library_name.is_null() {
                CStr::from_ptr(sys_info.library_name)
                    .to_string_lossy()
                    .into_owned()
            } else {
                core_path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            };
            let version = if !sys_info.library_version.is_null() {
                CStr::from_ptr(sys_info.library_version)
                    .to_string_lossy()
                    .into_owned()
            } else {
                "1.0".into()
            };
            let valid_extensions: Vec<String> = if !sys_info.valid_extensions.is_null() {
                CStr::from_ptr(sys_info.valid_extensions)
                    .to_string_lossy()
                    .split('|')
                    .map(|s| s.trim().to_lowercase())
                    .filter(|s| !s.is_empty())
                    .collect()
            } else {
                Vec::new()
            };

            retro_set_environment(cb_environment);
            retro_set_video_refresh(cb_video_refresh);
            retro_set_audio_sample(cb_audio_sample);
            retro_set_audio_sample_batch(cb_audio_sample_batch);
            retro_set_input_poll(cb_input_poll);
            retro_set_input_state(cb_input_state);
            retro_init();

            let info = CoreInfo {
                path: core_path.to_path_buf(),
                name,
                version,
                valid_extensions,
                need_fullpath: sys_info.need_fullpath,
                fps: 60.0,
                sample_rate: 44100.0,
                base_width: 256,
                base_height: 224,
                aspect_ratio: 4.0 / 3.0,
            };

            Ok(Self {
                _lib: lib,
                retro_init,
                retro_deinit,
                retro_get_system_info,
                retro_get_system_av_info,
                retro_set_environment,
                retro_set_video_refresh,
                retro_set_audio_sample,
                retro_set_audio_sample_batch,
                retro_set_input_poll,
                retro_set_input_state,
                retro_reset,
                retro_run,
                retro_serialize_size,
                retro_serialize,
                retro_unserialize,
                retro_cheat_reset,
                retro_cheat_set,
                retro_load_game,
                retro_unload_game,
                retro_get_memory_data,
                retro_get_memory_size,
                info,
                game_loaded: false,
                game_path: None,
                cheats: Vec::new(),
                save_dir: save_dir.to_path_buf(),
                auto_save_sram,
            })
        }
    }

    pub fn load_game(&mut self, rom_path: &Path) -> Result<(), String> {
        if self.game_loaded {
            self.unload_game();
        }
        let path_cstr = CString::new(rom_path.to_string_lossy().as_ref())
            .map_err(|_| "INVALID ROM PATH".to_string())?;

        let rom_bytes = if self.info.need_fullpath {
            Vec::new()
        } else {
            fs::read(rom_path).map_err(|e| format!("READ ROM FAILED: {}", e))?
        };

        let game_info = retro_game_info {
            path: path_cstr.as_ptr(),
            data: if self.info.need_fullpath {
                std::ptr::null()
            } else {
                rom_bytes.as_ptr() as *const c_void
            },
            size: rom_bytes.len(),
            meta: std::ptr::null(),
        };

        let ok = unsafe { (self.retro_load_game)(&game_info) };
        if !ok {
            return Err("CORE REJECTED ROM FILE".into());
        }

        let mut av_info = retro_system_av_info {
            geometry: retro_game_geometry {
                base_width: 256,
                base_height: 224,
                max_width: 512,
                max_height: 448,
                aspect_ratio: 4.0 / 3.0,
            },
            timing: retro_system_timing {
                fps: 60.0,
                sample_rate: 44100.0,
            },
        };
        unsafe { (self.retro_get_system_av_info)(&mut av_info) };

        self.info.fps = if av_info.timing.fps > 1.0 {
            av_info.timing.fps
        } else {
            60.0
        };
        self.info.sample_rate = if av_info.timing.sample_rate > 1000.0 {
            av_info.timing.sample_rate
        } else {
            44100.0
        };
        self.info.base_width = av_info.geometry.base_width.max(1);
        self.info.base_height = av_info.geometry.base_height.max(1);
        self.info.aspect_ratio = if av_info.geometry.aspect_ratio > 0.0 {
            av_info.geometry.aspect_ratio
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

        self.game_loaded = true;
        self.game_path = Some(rom_path.to_path_buf());
        self.cheats.clear();
        self.load_sram();
        Ok(())
    }

    pub fn supports_no_game(&self) -> bool {
        cb_state()
            .lock()
            .map(|st| st.support_no_game)
            .unwrap_or(false)
    }

    /// Start a contentless core (e.g. 2048, Mr.Boom, Gong) by passing NULL to `retro_load_game`.
    pub fn load_no_game(&mut self) -> Result<(), String> {
        if self.game_loaded {
            self.unload_game();
        }
        let ok = unsafe { (self.retro_load_game)(std::ptr::null()) };
        if !ok {
            return Err("CORE REJECTED CONTENTLESS START".into());
        }

        let mut av_info = retro_system_av_info {
            geometry: retro_game_geometry {
                base_width: 256,
                base_height: 224,
                max_width: 512,
                max_height: 448,
                aspect_ratio: 4.0 / 3.0,
            },
            timing: retro_system_timing {
                fps: 60.0,
                sample_rate: 44100.0,
            },
        };
        unsafe { (self.retro_get_system_av_info)(&mut av_info) };

        self.info.fps = if av_info.timing.fps > 1.0 {
            av_info.timing.fps
        } else {
            60.0
        };
        self.info.sample_rate = if av_info.timing.sample_rate > 1000.0 {
            av_info.timing.sample_rate
        } else {
            44100.0
        };
        self.info.base_width = av_info.geometry.base_width.max(1);
        self.info.base_height = av_info.geometry.base_height.max(1);
        self.info.aspect_ratio = if av_info.geometry.aspect_ratio > 0.0 {
            av_info.geometry.aspect_ratio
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
            unsafe { (self.retro_unload_game)() };
            self.game_loaded = false;
            self.game_path = None;
        }
    }

    pub fn reset(&mut self) {
        if self.game_loaded {
            unsafe { (self.retro_reset)() };
        }
    }

    pub fn run_frame(&mut self, joypad_mask: u16, fast_forward: bool) -> (Vec<i16>, Vec<String>) {
        if !self.game_loaded {
            return (Vec::new(), Vec::new());
        }
        if let Ok(mut st) = cb_state().lock() {
            st.joypad_mask = joypad_mask;
            st.fast_forwarding = fast_forward;
            st.audio_buf.clear();
            st.frame_updated = false;
        }
        unsafe { (self.retro_run)() };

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

    pub fn save_sram(&self) {
        if !self.game_loaded {
            return;
        }
        let Some(path) = self.sram_path() else {
            return;
        };
        let size = unsafe { (self.retro_get_memory_size)(RETRO_MEMORY_SAVE_RAM) };
        let ptr = unsafe { (self.retro_get_memory_data)(RETRO_MEMORY_SAVE_RAM) };
        if size == 0 || ptr.is_null() {
            return;
        }
        let _ = fs::create_dir_all(&self.save_dir);
        let bytes = unsafe { std::slice::from_raw_parts(ptr as *const u8, size) };
        let _ = fs::write(path, bytes);
    }

    pub fn load_sram(&self) {
        if !self.game_loaded {
            return;
        }
        let Some(path) = self.sram_path() else {
            return;
        };
        let Ok(bytes) = fs::read(path) else {
            return;
        };
        let size = unsafe { (self.retro_get_memory_size)(RETRO_MEMORY_SAVE_RAM) };
        let ptr = unsafe { (self.retro_get_memory_data)(RETRO_MEMORY_SAVE_RAM) };
        if size == 0 || ptr.is_null() {
            return;
        }
        let copy_len = size.min(bytes.len());
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr as *mut u8, copy_len);
        }
    }

    pub fn save_state(&self, slot: u8) -> Result<(), String> {
        if !self.game_loaded {
            return Err("NO GAME LOADED".into());
        }
        let path = self.state_path(slot).ok_or("NO SAVE PATH")?;
        let size = unsafe { (self.retro_serialize_size)() };
        if size == 0 {
            return Err("CORE DOES NOT SUPPORT STATES".into());
        }
        let mut buf = vec![0u8; size];
        let ok = unsafe { (self.retro_serialize)(buf.as_mut_ptr() as *mut c_void, size) };
        if !ok {
            return Err("SERIALIZE FAILED".into());
        }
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
        let ok = unsafe { (self.retro_unserialize)(buf.as_ptr() as *const c_void, buf.len()) };
        if !ok {
            return Err("UNSERIALIZE FAILED".into());
        }
        Ok(())
    }

    pub fn apply_cheats(&self) {
        if !self.game_loaded {
            return;
        }
        if let Some(reset_fn) = self.retro_cheat_reset {
            unsafe { reset_fn() };
        }
        if let Some(set_fn) = self.retro_cheat_set {
            for (idx, cheat) in self.cheats.iter().enumerate() {
                if let Ok(c_code) = CString::new(cheat.code.as_str()) {
                    unsafe { set_fn(idx as c_uint, cheat.enabled, c_code.as_ptr()) };
                }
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
    }

    pub fn toggle_cheat(&mut self, idx: usize) {
        if let Some(c) = self.cheats.get_mut(idx) {
            c.enabled = !c.enabled;
            self.apply_cheats();
        }
    }

    pub fn remove_cheat(&mut self, idx: usize) {
        if idx < self.cheats.len() {
            self.cheats.remove(idx);
            self.apply_cheats();
        }
    }
}

impl Drop for LibretroCore {
    fn drop(&mut self) {
        self.unload_game();
        unsafe { (self.retro_deinit)() };
    }
}
