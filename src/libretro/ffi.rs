//! Isolated, audited FFI boundary over libretro C ABI symbols and callback pointers.

use super::sys::*;
use libloading::{Library, Symbol};
use std::ffi::{CStr, CString, c_char, c_int, c_uint, c_void};
use std::path::Path;
use std::sync::OnceLock;
use std::time::Instant;

static START_TIME: OnceLock<Instant> = OnceLock::new();

unsafe extern "C" fn cb_log_noop(_level: c_int, _fmt: *const c_char) {}

unsafe extern "C" fn cb_perf_get_time_usec() -> i64 {
    START_TIME.get_or_init(Instant::now).elapsed().as_micros() as i64
}

unsafe extern "C" fn cb_perf_get_cpu_features() -> u64 {
    0
}

unsafe extern "C" fn cb_perf_get_counter() -> u64 {
    START_TIME.get_or_init(Instant::now).elapsed().as_nanos() as u64
}

unsafe extern "C" fn cb_perf_noop_ptr(_counter: *mut c_void) {}
unsafe extern "C" fn cb_perf_noop() {}

pub fn default_log_callback() -> retro_log_callback {
    retro_log_callback {
        log: Some(cb_log_noop),
    }
}

pub fn default_perf_callback() -> retro_perf_callback {
    retro_perf_callback {
        get_time_usec: Some(cb_perf_get_time_usec),
        get_cpu_features: Some(cb_perf_get_cpu_features),
        get_perf_counter: Some(cb_perf_get_counter),
        perf_register: Some(cb_perf_noop_ptr),
        perf_start: Some(cb_perf_noop_ptr),
        perf_stop: Some(cb_perf_noop_ptr),
        perf_log: Some(cb_perf_noop),
    }
}

/// Safe wrapper over an optional core-registered `retro_disk_control_callback`.
#[derive(Clone, Copy, Default)]
pub struct DiskControlApi {
    raw: Option<retro_disk_control_callback>,
}

impl DiskControlApi {
    pub fn from_raw(cb: retro_disk_control_callback) -> Self {
        Self { raw: Some(cb) }
    }

    pub fn is_supported(&self) -> bool {
        self.raw.is_some()
    }

    pub fn is_ejected(&self) -> bool {
        self.raw
            .and_then(|c| c.get_eject_state)
            .map(|f| unsafe { f() })
            .unwrap_or(false)
    }

    pub fn set_eject_state(&self, ejected: bool) -> bool {
        self.raw
            .and_then(|c| c.set_eject_state)
            .map(|f| unsafe { f(ejected) })
            .unwrap_or(false)
    }

    pub fn image_index(&self) -> u32 {
        self.raw
            .and_then(|c| c.get_image_index)
            .map(|f| unsafe { f() })
            .unwrap_or(0)
    }

    pub fn num_images(&self) -> u32 {
        self.raw
            .and_then(|c| c.get_num_images)
            .map(|f| unsafe { f() })
            .unwrap_or(0)
    }

    pub fn set_image_index(&self, index: u32) -> bool {
        self.raw
            .and_then(|c| c.set_image_index)
            .map(|f| unsafe { f(index as c_uint) })
            .unwrap_or(false)
    }
}

/// Safe wrapper to invoke a core-registered keyboard event callback.
pub fn invoke_keyboard_callback(
    cb: Option<retro_keyboard_event_t>,
    down: bool,
    retrok: u32,
    character: u32,
    modifiers: u16,
) {
    if let Some(f) = cb {
        // SAFETY: Callback pointer was registered by the currently loaded core.
        unsafe { f(down, retrok as c_uint, character, modifiers) };
    }
}

pub struct SystemInfoOwned {
    pub name: String,
    pub version: String,
    pub valid_extensions: Vec<String>,
    pub need_fullpath: bool,
    pub block_extract: bool,
}

pub struct RawCoreOption {
    pub key: String,
    pub description: String,
    pub values: Vec<String>,
    pub selected: usize,
}

/// Safe pointer-write helper for libretro environment out-parameters.
///
/// # Safety
/// `data` must either be null or point to a valid, properly aligned writable `T`.
pub unsafe fn write_out<T>(data: *mut c_void, val: T) -> bool {
    if data.is_null() {
        return false;
    }
    // SAFETY: Caller guarantees `data` points to valid writable storage for `T`.
    unsafe { *(data as *mut T) = val };
    true
}

/// Safe pointer-read helper for libretro environment in-parameters.
///
/// # Safety
/// `data` must either be null or point to a valid, properly aligned readable `T`.
pub unsafe fn read_in<T: Copy>(data: *const c_void) -> Option<T> {
    if data.is_null() {
        return None;
    }
    // SAFETY: Caller guarantees `data` points to valid readable storage for `T`.
    Some(unsafe { *(data as *const T) })
}

/// Read an optional NUL-terminated C string into an owned `String`.
///
/// # Safety
/// `ptr` must either be null or a valid NUL-terminated C string.
pub unsafe fn read_cstr(ptr: *const c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    // SAFETY: Caller guarantees `ptr` is a valid NUL-terminated C string.
    Some(unsafe { CStr::from_ptr(ptr) }.to_string_lossy().into_owned())
}

/// Safely view an incoming libretro video framebuffer as a byte slice (`height * pitch` bytes).
/// Rejects null and `RETRO_HW_FRAME_BUFFER_VALID` (`-1`).
///
/// # Safety
/// `data` must be null, `-1`, or point to at least `height * pitch` readable bytes.
pub unsafe fn video_bytes_slice<'a>(
    data: *const c_void,
    height: usize,
    pitch: usize,
) -> Option<&'a [u8]> {
    if data.is_null() || data as usize == usize::MAX || height == 0 || pitch == 0 {
        return None;
    }
    let total = height.checked_mul(pitch)?;
    // SAFETY: Caller guarantees `data` covers `height * pitch` valid bytes.
    Some(unsafe { std::slice::from_raw_parts(data as *const u8, total) })
}

/// Safely view an incoming libretro stereo audio batch as an `&[i16]` slice (`frames * 2`).
///
/// # Safety
/// `data` must be null or point to at least `frames * 2` readable `i16` samples.
pub unsafe fn audio_batch_slice<'a>(data: *const i16, frames: usize) -> Option<&'a [i16]> {
    if data.is_null() || frames == 0 {
        return None;
    }
    let len = frames.checked_mul(2)?;
    // SAFETY: Caller guarantees `data` covers `frames * 2` valid i16 samples.
    Some(unsafe { std::slice::from_raw_parts(data, len) })
}

/// Parse a `RETRO_ENVIRONMENT_SET_VARIABLES` null-terminated array into safe Rust structs.
///
/// # Safety
/// `data` must be null or point to a valid null-terminated `retro_variable` array.
pub unsafe fn parse_variables(data: *const c_void) -> Option<Vec<RawCoreOption>> {
    if data.is_null() {
        return None;
    }
    let mut out = Vec::new();
    let mut ptr = data as *const retro_variable;
    // SAFETY: Libretro spec guarantees `SET_VARIABLES` ends with `{ NULL, NULL }`.
    unsafe {
        while !(*ptr).key.is_null() && !(*ptr).value.is_null() {
            if let (Some(key), Some(raw_val)) = (read_cstr((*ptr).key), read_cstr((*ptr).value)) {
                if let Some((desc, opts_str)) = raw_val.split_once(';') {
                    let values: Vec<String> = opts_str
                        .trim()
                        .split('|')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    if !values.is_empty() {
                        out.push(RawCoreOption {
                            key,
                            description: desc.trim().to_string(),
                            values,
                            selected: 0,
                        });
                    }
                }
            }
            ptr = ptr.add(1);
        }
    }
    Some(out)
}

/// Parse `RETRO_ENVIRONMENT_SET_CORE_OPTIONS` into safe Rust structs.
///
/// # Safety
/// `data` must be null or point to a valid null-terminated `retro_core_option_definition` array.
pub unsafe fn parse_core_options_v1(data: *const c_void) -> Option<Vec<RawCoreOption>> {
    if data.is_null() {
        return None;
    }
    let mut out = Vec::new();
    let mut ptr = data as *const retro_core_option_definition;
    // SAFETY: Libretro spec guarantees array ends with `key == NULL`.
    unsafe {
        while !(*ptr).key.is_null() {
            let key = read_cstr((*ptr).key).unwrap_or_default();
            let desc = read_cstr((*ptr).desc).unwrap_or_else(|| key.clone());
            let default_val = read_cstr((*ptr).default_value);
            let mut values = Vec::new();
            for v in &(*ptr).values {
                if v.value.is_null() {
                    break;
                }
                if let Some(s) = read_cstr(v.value) {
                    values.push(s);
                }
            }
            if !values.is_empty() {
                let selected = default_val
                    .as_deref()
                    .and_then(|d| values.iter().position(|v| v == d))
                    .unwrap_or(0);
                out.push(RawCoreOption {
                    key,
                    description: desc,
                    values,
                    selected,
                });
            }
            ptr = ptr.add(1);
        }
    }
    Some(out)
}

/// Parse `RETRO_ENVIRONMENT_SET_CORE_OPTIONS_V2` into safe Rust structs.
///
/// # Safety
/// `data` must be null or point to a valid `retro_core_options_v2` struct.
pub unsafe fn parse_core_options_v2(data: *const c_void) -> Option<Vec<RawCoreOption>> {
    if data.is_null() {
        return None;
    }
    // SAFETY: Caller guarantees `data` points to `retro_core_options_v2`.
    let v2 = unsafe { &*(data as *const retro_core_options_v2) };
    if v2.definitions.is_null() {
        return None;
    }
    let mut out = Vec::new();
    let mut ptr = v2.definitions;
    // SAFETY: Libretro spec guarantees definitions array ends with `key == NULL`.
    unsafe {
        while !(*ptr).key.is_null() {
            let key = read_cstr((*ptr).key).unwrap_or_default();
            let desc = read_cstr((*ptr).desc).unwrap_or_else(|| key.clone());
            let default_val = read_cstr((*ptr).default_value);
            let mut values = Vec::new();
            for v in &(*ptr).values {
                if v.value.is_null() {
                    break;
                }
                if let Some(s) = read_cstr(v.value) {
                    values.push(s);
                }
            }
            if !values.is_empty() {
                let selected = default_val
                    .as_deref()
                    .and_then(|d| values.iter().position(|v| v == d))
                    .unwrap_or(0);
                out.push(RawCoreOption {
                    key,
                    description: desc,
                    values,
                    selected,
                });
            }
            ptr = ptr.add(1);
        }
    }
    Some(out)
}

/// Parse `RETRO_ENVIRONMENT_SET_CORE_OPTIONS_INTL` into safe Rust structs.
///
/// # Safety
/// `data` must be null or point to a valid `retro_core_options_intl` struct.
pub unsafe fn parse_core_options_v1_intl(data: *const c_void) -> Option<Vec<RawCoreOption>> {
    if data.is_null() {
        return None;
    }
    // SAFETY: Caller guarantees `data` points to `retro_core_options_intl`.
    let intl = unsafe { &*(data as *const retro_core_options_intl) };
    unsafe { parse_core_options_v1(intl.us as *const c_void) }
}

/// Parse `RETRO_ENVIRONMENT_SET_CORE_OPTIONS_V2_INTL` into safe Rust structs.
///
/// # Safety
/// `data` must be null or point to a valid `retro_core_options_v2_intl` struct.
pub unsafe fn parse_core_options_v2_intl(data: *const c_void) -> Option<Vec<RawCoreOption>> {
    if data.is_null() {
        return None;
    }
    // SAFETY: Caller guarantees `data` points to `retro_core_options_v2_intl`.
    let intl = unsafe { &*(data as *const retro_core_options_v2_intl) };
    unsafe { parse_core_options_v2(intl.us as *const c_void) }
}

/// Answer a `RETRO_ENVIRONMENT_GET_VARIABLE` query via a safe key-lookup closure.
///
/// # Safety
/// `data` must be null or point to a valid writable `retro_variable`.
pub unsafe fn handle_get_variable<F>(data: *mut c_void, lookup: F) -> bool
where
    F: FnOnce(&str) -> Option<*const c_char>,
{
    if data.is_null() {
        return false;
    }
    // SAFETY: Caller guarantees `data` points to a valid `retro_variable`.
    let var = unsafe { &mut *(data as *mut retro_variable) };
    let Some(key) = (unsafe { read_cstr(var.key) }) else {
        return false;
    };
    if let Some(val_ptr) = lookup(&key) {
        var.value = val_ptr;
        true
    } else {
        var.value = std::ptr::null();
        false
    }
}

/// Safe RAII wrapper around a dynamically loaded libretro core's C ABI functions.
/// `_lib` is declared last so `Drop` calls `retro_deinit()` before unloading the shared library.
pub struct RawCoreApi {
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
    retro_set_controller_port_device: Option<unsafe extern "C" fn(c_uint, c_uint)>,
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
    initialized: bool,
    _lib: Library,
}

impl RawCoreApi {
    pub fn open(core_path: &Path) -> Result<Self, String> {
        // SAFETY: Loading a user-selected libretro dynamic library and validating `retro_api_version`.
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
            let retro_get_system_info = load_sym!(
                b"retro_get_system_info\0",
                unsafe extern "C" fn(*mut retro_system_info)
            );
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
            let retro_set_controller_port_device = lib
                .get::<unsafe extern "C" fn(c_uint, c_uint)>(
                    b"retro_set_controller_port_device\0",
                )
                .ok()
                .map(|s| *s);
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

            Ok(Self {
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
                retro_set_controller_port_device,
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
                initialized: false,
                _lib: lib,
            })
        }
    }

    pub fn system_info(&self, fallback_name: &str) -> SystemInfoOwned {
        let mut raw = retro_system_info {
            library_name: std::ptr::null(),
            library_version: std::ptr::null(),
            valid_extensions: std::ptr::null(),
            need_fullpath: false,
            block_extract: false,
        };
        // SAFETY: `raw` is a valid mutable stack struct.
        unsafe { (self.retro_get_system_info)(&mut raw) };
        let name = unsafe { read_cstr(raw.library_name) }.unwrap_or_else(|| fallback_name.into());
        let version = unsafe { read_cstr(raw.library_version) }.unwrap_or_else(|| "1.0".into());
        let valid_extensions = unsafe { read_cstr(raw.valid_extensions) }
            .map(|s| {
                s.split('|')
                    .map(|e| e.trim().to_lowercase())
                    .filter(|e| !e.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        SystemInfoOwned {
            name,
            version,
            valid_extensions,
            need_fullpath: raw.need_fullpath,
            block_extract: raw.block_extract,
        }
    }

    pub fn set_callbacks_and_init(
        &mut self,
        env: retro_environment_t,
        video: retro_video_refresh_t,
        audio: retro_audio_sample_t,
        audio_batch: retro_audio_sample_batch_t,
        input_poll: retro_input_poll_t,
        input_state: retro_input_state_t,
    ) {
        // SAFETY: Registering static `extern "C"` callbacks and initializing core once.
        unsafe {
            (self.retro_set_environment)(env);
            (self.retro_set_video_refresh)(video);
            (self.retro_set_audio_sample)(audio);
            (self.retro_set_audio_sample_batch)(audio_batch);
            (self.retro_set_input_poll)(input_poll);
            (self.retro_set_input_state)(input_state);
            (self.retro_init)();
        }
        self.initialized = true;
    }

    pub fn system_av_info(&self) -> retro_system_av_info {
        let mut av = retro_system_av_info {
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
        // SAFETY: `av` is a valid mutable stack struct.
        unsafe { (self.retro_get_system_av_info)(&mut av) };
        av
    }

    pub fn load_game(&self, path: &CString, data: Option<&[u8]>) -> bool {
        let info = retro_game_info {
            path: path.as_ptr(),
            data: data
                .map(|b| b.as_ptr() as *const c_void)
                .unwrap_or(std::ptr::null()),
            size: data.map(|b| b.len()).unwrap_or(0),
            meta: std::ptr::null(),
        };
        // SAFETY: `info` and its pointed buffers remain valid for the duration of the call.
        unsafe { (self.retro_load_game)(&info) }
    }

    pub fn load_no_game(&self) -> bool {
        // SAFETY: Passing NULL to `retro_load_game` is valid per libretro spec for contentless cores.
        unsafe { (self.retro_load_game)(std::ptr::null()) }
    }

    pub fn set_controller_port_device(&self, port: u32, device: u32) {
        if let Some(f) = self.retro_set_controller_port_device {
            // SAFETY: Standard libretro controller port assignment.
            unsafe { f(port as c_uint, device as c_uint) };
        }
    }

    pub fn unload_game(&self) {
        // SAFETY: Called only when a game is loaded.
        unsafe { (self.retro_unload_game)() };
    }

    pub fn reset(&self) {
        // SAFETY: Standard libretro reset entry point.
        unsafe { (self.retro_reset)() };
    }

    pub fn run(&self) {
        // SAFETY: Standard libretro per-frame entry point.
        unsafe { (self.retro_run)() };
    }

    pub fn serialize(&self) -> Result<Vec<u8>, String> {
        // SAFETY: Querying size and serializing into a freshly allocated buffer of that exact size.
        let size = unsafe { (self.retro_serialize_size)() };
        if size == 0 {
            return Err("CORE DOES NOT SUPPORT STATES".into());
        }
        let mut buf = vec![0u8; size];
        let ok = unsafe { (self.retro_serialize)(buf.as_mut_ptr() as *mut c_void, size) };
        if ok {
            Ok(buf)
        } else {
            Err("SERIALIZE FAILED".into())
        }
    }

    pub fn unserialize(&self, data: &[u8]) -> bool {
        // SAFETY: `data` is a valid readable slice for the duration of the call.
        unsafe { (self.retro_unserialize)(data.as_ptr() as *const c_void, data.len()) }
    }

    pub fn read_system_ram(&self) -> Option<Vec<u8>> {
        // SAFETY: Core owns system RAM buffer of `size` bytes when non-null and `size > 0`.
        let size = unsafe { (self.retro_get_memory_size)(RETRO_MEMORY_SYSTEM_RAM) };
        let ptr = unsafe { (self.retro_get_memory_data)(RETRO_MEMORY_SYSTEM_RAM) };
        if size == 0 || ptr.is_null() {
            return None;
        }
        let bytes = unsafe { std::slice::from_raw_parts(ptr as *const u8, size) };
        Some(bytes.to_vec())
    }

    pub fn poke_system_ram(&self, addr: usize, val: u8) -> bool {
        // SAFETY: Bounds-checked single-byte write into core-owned `RETRO_MEMORY_SYSTEM_RAM`.
        let size = unsafe { (self.retro_get_memory_size)(RETRO_MEMORY_SYSTEM_RAM) };
        let ptr = unsafe { (self.retro_get_memory_data)(RETRO_MEMORY_SYSTEM_RAM) };
        if ptr.is_null() || addr >= size {
            return false;
        }
        let slice = unsafe { std::slice::from_raw_parts_mut(ptr as *mut u8, size) };
        slice[addr] = val;
        true
    }

    pub fn read_sram(&self) -> Option<Vec<u8>> {
        // SAFETY: Core owns SRAM buffer of `size` bytes when non-null and `size > 0`.
        let size = unsafe { (self.retro_get_memory_size)(RETRO_MEMORY_SAVE_RAM) };
        let ptr = unsafe { (self.retro_get_memory_data)(RETRO_MEMORY_SAVE_RAM) };
        if size == 0 || ptr.is_null() {
            return None;
        }
        let bytes = unsafe { std::slice::from_raw_parts(ptr as *const u8, size) };
        Some(bytes.to_vec())
    }

    pub fn write_sram(&self, data: &[u8]) {
        // SAFETY: Core owns SRAM buffer of `size` bytes; copy is clamped to `size.min(data.len())`.
        let size = unsafe { (self.retro_get_memory_size)(RETRO_MEMORY_SAVE_RAM) };
        let ptr = unsafe { (self.retro_get_memory_data)(RETRO_MEMORY_SAVE_RAM) };
        if size == 0 || ptr.is_null() || data.is_empty() {
            return;
        }
        let dst = unsafe { std::slice::from_raw_parts_mut(ptr as *mut u8, size) };
        let copy_len = size.min(data.len());
        dst[..copy_len].copy_from_slice(&data[..copy_len]);
    }

    pub fn cheat_reset(&self) {
        if let Some(f) = self.retro_cheat_reset {
            // SAFETY: Optional libretro cheat reset symbol.
            unsafe { f() };
        }
    }

    pub fn cheat_set(&self, index: u32, enabled: bool, code: &CString) {
        if let Some(f) = self.retro_cheat_set {
            // SAFETY: `code` is a valid NUL-terminated C string.
            unsafe { f(index as c_uint, enabled, code.as_ptr()) };
        }
    }
}

impl Drop for RawCoreApi {
    fn drop(&mut self) {
        if self.initialized {
            // SAFETY: Called once before `_lib` is dropped.
            unsafe { (self.retro_deinit)() };
        }
    }
}
