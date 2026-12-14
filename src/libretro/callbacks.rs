use super::ffi::{self, DiskControlApi, RawCoreOption};
use super::hw_render::{self, HwRenderRequest};
use super::options::{self, CoreOption};
use super::sys::*;
use crate::input::CoreInputSnapshot;
use std::collections::HashMap;
use std::ffi::{CString, c_char, c_int, c_uint, c_void};
use std::sync::{Mutex, OnceLock};

pub(super) struct CallbackState {
    pub(super) pixel_format: c_int,
    pub(super) frame_buf: Vec<u32>,
    pub(super) frame_width: u32,
    pub(super) frame_height: u32,
    pub(super) frame_updated: bool,
    pub(super) audio_buf: Vec<i16>,
    pub(super) input: CoreInputSnapshot,
    pub(super) keyboard_cb: Option<retro_keyboard_event_t>,
    pub(super) disk_control: DiskControlApi,
    pub(super) hw_render: Option<HwRenderRequest>,
    pub(super) hw_frame_rendered: bool,
    pub(super) rumble: [(u16, u16); 2],
    pub(super) rumble_dirty: bool,
    pub(super) fast_forwarding: bool,
    pub(super) system_dir: CString,
    pub(super) save_dir: CString,
    pub(super) core_path: CString,
    pub(super) core_name_slug: String,
    pub(super) options: Vec<CoreOption>,
    pub(super) option_cstrings: HashMap<String, CString>,
    pub(super) retired_cstrings: Vec<CString>,
    pub(super) options_updated: bool,
    pub(super) osd_messages: Vec<String>,
    pub(super) shutdown_requested: bool,
    pub(super) support_no_game: bool,
    pub(super) fps: f64,
    pub(super) sample_rate: f64,
    pub(super) base_width: u32,
    pub(super) base_height: u32,
    pub(super) aspect_ratio: f32,
    pub(super) rotation: u32,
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
            retired_cstrings: Vec::new(),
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
    pub(super) fn save_current_options(&self) {
        options::save_options(&self.core_name_slug, &self.options);
    }

    fn install_options(&mut self, parsed: Vec<RawCoreOption>) {
        let saved = options::load_saved_options(&self.core_name_slug);
        self.options.clear();
        // Keep previously returned C strings alive until the core is unloaded.
        self.retired_cstrings
            .extend(self.option_cstrings.drain().map(|(_, v)| v));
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
        if width == 0 || height == 0 || pitch == 0 {
            return;
        }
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

pub(super) fn cb_state() -> &'static Mutex<CallbackState> {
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

pub(super) unsafe extern "C" fn cb_environment(cmd: c_uint, data: *mut c_void) -> bool {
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

pub(super) unsafe extern "C" fn cb_video_refresh(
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

pub(super) unsafe extern "C" fn cb_audio_sample(left: i16, right: i16) {
    if let Ok(mut st) = cb_state().lock() {
        st.audio_buf.push(left);
        st.audio_buf.push(right);
    }
}

pub(super) unsafe extern "C" fn cb_audio_sample_batch(data: *const i16, frames: usize) -> usize {
    let Some(slice) = (unsafe { ffi::audio_batch_slice(data, frames) }) else {
        return 0;
    };
    if let Ok(mut st) = cb_state().lock() {
        st.audio_buf.extend_from_slice(slice);
    }
    frames
}

pub(super) unsafe extern "C" fn cb_input_poll() {}

pub(super) unsafe extern "C" fn cb_input_state(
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

