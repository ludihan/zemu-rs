use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

const OUTPUT_SAMPLE_RATE: u32 = 48000;
const TARGET_BUFFERED_SAMPLES: usize = 4096;
const MAX_BUFFERED_SAMPLES: usize = 32768;
const CHUNK_FRAMES: usize = 512;

/// Dynamic ALSA (`libasound.so.2`) fallback when PulseAudio/PipeWire-Pulse is unavailable.
mod alsa_fallback {
    use libloading::{Library, Symbol};
    use std::ffi::{CString, c_char, c_int, c_long, c_uint, c_void};
    use std::ptr::NonNull;

    const SND_PCM_STREAM_PLAYBACK: c_int = 0;
    const SND_PCM_FORMAT_S16_LE: c_int = 2;
    const SND_PCM_ACCESS_RW_INTERLEAVED: c_int = 3;

    type SndPcmOpenFn = unsafe extern "C" fn(
        pcm: *mut *mut c_void,
        name: *const c_char,
        stream: c_int,
        mode: c_int,
    ) -> c_int;
    type SndPcmSetParamsFn = unsafe extern "C" fn(
        pcm: *mut c_void,
        format: c_int,
        access: c_int,
        channels: c_uint,
        rate: c_uint,
        soft_resample: c_int,
        latency: c_uint,
    ) -> c_int;
    type SndPcmWriteiFn =
        unsafe extern "C" fn(pcm: *mut c_void, buffer: *const c_void, size: usize) -> c_long;
    type SndPcmPrepareFn = unsafe extern "C" fn(pcm: *mut c_void) -> c_int;
    type SndPcmCloseFn = unsafe extern "C" fn(pcm: *mut c_void) -> c_int;

    pub struct AlsaStream {
        handle: NonNull<c_void>,
        writei: SndPcmWriteiFn,
        prepare: SndPcmPrepareFn,
        close: SndPcmCloseFn,
        _lib: Library,
    }

    // SAFETY: `AlsaStream` uniquely owns its `snd_pcm_t` handle and is moved once to the audio thread.
    unsafe impl Send for AlsaStream {}

    impl AlsaStream {
        pub fn open(rate: u32, channels: u8) -> Option<Self> {
            let dev = CString::new("default").ok()?;
            // SAFETY: Loading standard system `libasound.so.2` and resolving documented ALSA PCM symbols.
            let lib = unsafe { Library::new("libasound.so.2") }.ok()?;
            let (open_fn, set_params_fn, writei, prepare, close) = unsafe {
                let s_open: Symbol<SndPcmOpenFn> = lib.get(b"snd_pcm_open\0").ok()?;
                let s_params: Symbol<SndPcmSetParamsFn> = lib.get(b"snd_pcm_set_params\0").ok()?;
                let s_write: Symbol<SndPcmWriteiFn> = lib.get(b"snd_pcm_writei\0").ok()?;
                let s_prep: Symbol<SndPcmPrepareFn> = lib.get(b"snd_pcm_prepare\0").ok()?;
                let s_close: Symbol<SndPcmCloseFn> = lib.get(b"snd_pcm_close\0").ok()?;
                (*s_open, *s_params, *s_write, *s_prep, *s_close)
            };
            let mut raw: *mut c_void = std::ptr::null_mut();
            let err = unsafe { open_fn(&mut raw, dev.as_ptr(), SND_PCM_STREAM_PLAYBACK, 0) };
            if err < 0 {
                return None;
            }
            let handle = NonNull::new(raw)?;
            let perr = unsafe {
                set_params_fn(
                    handle.as_ptr(),
                    SND_PCM_FORMAT_S16_LE,
                    SND_PCM_ACCESS_RW_INTERLEAVED,
                    channels as c_uint,
                    rate as c_uint,
                    1,
                    50_000,
                )
            };
            if perr < 0 {
                unsafe { close(handle.as_ptr()) };
                return None;
            }
            Some(Self {
                handle,
                writei,
                prepare,
                close,
                _lib: lib,
            })
        }

        pub fn write_i16(&mut self, samples: &[i16]) {
            let frames = samples.len() / 2;
            // SAFETY: `self.handle` is valid and `samples` holds `frames` stereo i16 frames.
            let res = unsafe {
                (self.writei)(self.handle.as_ptr(), samples.as_ptr() as *const c_void, frames)
            };
            if res < 0 {
                unsafe { (self.prepare)(self.handle.as_ptr()) };
            }
        }
    }

    impl Drop for AlsaStream {
        fn drop(&mut self) {
            // SAFETY: `self.handle` is uniquely owned and closed once before `_lib` drops.
            unsafe { (self.close)(self.handle.as_ptr()) };
        }
    }
}

/// Isolated FFI boundary for dynamic `libpulse-simple.so.0` playback.
mod pulse {
    use libloading::{Library, Symbol};
    use std::ffi::{CString, c_char, c_int, c_void};
    use std::ptr::NonNull;

    #[repr(C)]
    struct PaSampleSpec {
        format: c_int,
        rate: u32,
        channels: u8,
    }

    #[repr(C)]
    struct PaBufferAttr {
        maxlength: u32,
        tlength: u32,
        prebuf: u32,
        minreq: u32,
        fragsize: u32,
    }

    const PA_SAMPLE_S16LE: c_int = 3;
    const PA_STREAM_PLAYBACK: c_int = 1;

    type PaSimpleNewFn = unsafe extern "C" fn(
        server: *const c_char,
        name: *const c_char,
        dir: c_int,
        dev: *const c_char,
        stream_name: *const c_char,
        ss: *const PaSampleSpec,
        map: *const c_void,
        attr: *const PaBufferAttr,
        error: *mut c_int,
    ) -> *mut c_void;

    type PaSimpleWriteFn = unsafe extern "C" fn(
        s: *mut c_void,
        data: *const c_void,
        bytes: usize,
        error: *mut c_int,
    ) -> c_int;

    type PaSimpleFreeFn = unsafe extern "C" fn(s: *mut c_void);

    /// Safe RAII wrapper over a `pa_simple` playback stream.
    /// Field order guarantees `handle` is freed in `Drop` before `_lib` is unloaded.
    pub struct PulseStream {
        handle: NonNull<c_void>,
        pa_write: PaSimpleWriteFn,
        pa_free: PaSimpleFreeFn,
        _lib: Library,
    }

    // SAFETY: `PulseStream` exclusively owns its `pa_simple` handle and is moved once to the audio thread.
    unsafe impl Send for PulseStream {}

    impl PulseStream {
        pub fn open(
            app_name: &str,
            stream_name: &str,
            rate: u32,
            channels: u8,
            chunk_frames: usize,
        ) -> Option<Self> {
            let app_c = CString::new(app_name).ok()?;
            let stream_c = CString::new(stream_name).ok()?;

            // SAFETY: Loading the standard system PulseAudio simple library and resolving its C ABI symbols.
            let lib = unsafe { Library::new("libpulse-simple.so.0") }.ok()?;
            let (pa_new, pa_write, pa_free) = unsafe {
                let s_new: Symbol<PaSimpleNewFn> = lib.get(b"pa_simple_new\0").ok()?;
                let s_write: Symbol<PaSimpleWriteFn> = lib.get(b"pa_simple_write\0").ok()?;
                let s_free: Symbol<PaSimpleFreeFn> = lib.get(b"pa_simple_free\0").ok()?;
                (*s_new, *s_write, *s_free)
            };

            let spec = PaSampleSpec {
                format: PA_SAMPLE_S16LE,
                rate,
                channels,
            };
            let attr = PaBufferAttr {
                maxlength: u32::MAX,
                tlength: (chunk_frames * 4 * 4) as u32,
                prebuf: u32::MAX,
                minreq: u32::MAX,
                fragsize: u32::MAX,
            };
            let mut err: c_int = 0;

            // SAFETY: All pointers passed are valid for the duration of the call.
            let raw = unsafe {
                pa_new(
                    std::ptr::null(),
                    app_c.as_ptr(),
                    PA_STREAM_PLAYBACK,
                    std::ptr::null(),
                    stream_c.as_ptr(),
                    &spec,
                    std::ptr::null(),
                    &attr,
                    &mut err,
                )
            };
            let handle = NonNull::new(raw)?;

            Some(Self {
                handle,
                pa_write,
                pa_free,
                _lib: lib,
            })
        }

        pub fn write_i16(&mut self, samples: &[i16]) -> bool {
            let mut err: c_int = 0;
            // SAFETY: `self.handle` is valid and `samples` is a valid contiguous slice of i16.
            let res = unsafe {
                (self.pa_write)(
                    self.handle.as_ptr(),
                    samples.as_ptr() as *const c_void,
                    std::mem::size_of_val(samples),
                    &mut err,
                )
            };
            res >= 0
        }
    }

    impl Drop for PulseStream {
        fn drop(&mut self) {
            // SAFETY: `self.handle` is uniquely owned and freed exactly once before `_lib` drops.
            unsafe { (self.pa_free)(self.handle.as_ptr()) };
        }
    }
}

use alsa_fallback::AlsaStream;
use pulse::PulseStream;

enum AudioBackend {
    Pulse(PulseStream),
    Alsa(AlsaStream),
}

impl AudioBackend {
    fn open() -> Option<Self> {
        if let Some(p) = PulseStream::open("zemu", "audio", OUTPUT_SAMPLE_RATE, 2, CHUNK_FRAMES) {
            return Some(Self::Pulse(p));
        }
        AlsaStream::open(OUTPUT_SAMPLE_RATE, 2).map(Self::Alsa)
    }

    fn write_i16(&mut self, samples: &[i16]) {
        match self {
            Self::Pulse(p) => {
                p.write_i16(samples);
            }
            Self::Alsa(a) => a.write_i16(samples),
        }
    }
}

struct RingState {
    samples: VecDeque<f32>,
    volume: f32,
    enabled: bool,
}

pub struct AudioOutput {
    state: Arc<Mutex<RingState>>,
    running: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    output_sample_rate: f64,
    input_sample_rate: f64,
    resample_frac: f64,
    last_l: f32,
    last_r: f32,
}

impl AudioOutput {
    pub fn new(enabled: bool, volume: u8) -> Self {
        let state = Arc::new(Mutex::new(RingState {
            samples: VecDeque::with_capacity(8192),
            volume: (volume.min(100) as f32) / 100.0,
            enabled,
        }));
        let running = Arc::new(AtomicBool::new(true));
        let worker = Self::spawn_pulse_worker(Arc::clone(&state), Arc::clone(&running));

        Self {
            state,
            running,
            worker,
            output_sample_rate: OUTPUT_SAMPLE_RATE as f64,
            input_sample_rate: 44100.0,
            resample_frac: 0.0,
            last_l: 0.0,
            last_r: 0.0,
        }
    }

    fn spawn_pulse_worker(
        state: Arc<Mutex<RingState>>,
        running: Arc<AtomicBool>,
    ) -> Option<JoinHandle<()>> {
        let mut backend = AudioBackend::open()?;

        Some(thread::spawn(move || {
            let mut out_chunk = vec![0i16; CHUNK_FRAMES * 2];
            while running.load(Ordering::Relaxed) {
                let has_audio = if let Ok(mut st) = state.lock() {
                    if !st.enabled {
                        st.samples.clear();
                        out_chunk.fill(0);
                        false
                    } else if st.samples.len() >= 2 {
                        let vol = st.volume;
                        for sample in &mut out_chunk {
                            let s = st.samples.pop_front().unwrap_or(0.0) * vol;
                            *sample = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
                        }
                        true
                    } else {
                        out_chunk.fill(0);
                        false
                    }
                } else {
                    false
                };

                if !has_audio {
                    thread::sleep(Duration::from_millis(5));
                    continue;
                }

                backend.write_i16(&out_chunk);
            }
        }))
    }

    pub fn set_input_sample_rate(&mut self, rate: f64) {
        if rate > 1000.0 && rate < 384000.0 {
            self.input_sample_rate = rate;
        }
    }

    pub fn set_settings(&self, enabled: bool, volume: u8) {
        if let Ok(mut st) = self.state.lock() {
            st.enabled = enabled;
            st.volume = (volume.min(100) as f32) / 100.0;
            if !enabled {
                st.samples.clear();
            }
        }
    }

    pub fn clear(&self) {
        if let Ok(mut st) = self.state.lock() {
            st.samples.clear();
        }
    }

    /// Push interleaved stereo i16 samples from a libretro core and linearly resample to 48kHz.
    pub fn push_samples(&mut self, stereo_i16: &[i16]) {
        if stereo_i16.is_empty() {
            return;
        }
        let Ok(mut st) = self.state.lock() else {
            return;
        };
        if !st.enabled {
            return;
        }
        if st.samples.len() > MAX_BUFFERED_SAMPLES {
            let drop_count = st.samples.len() - (MAX_BUFFERED_SAMPLES / 2);
            st.samples.drain(..drop_count);
        }

        // Dynamic Rate Control (DRC): gently adjust resampling ratio (±0.5%) based on buffer fill
        let fill_err = ((st.samples.len() as f64) - (TARGET_BUFFERED_SAMPLES as f64))
            / (TARGET_BUFFERED_SAMPLES as f64);
        let drc_adjust = 1.0 + (fill_err.clamp(-1.0, 1.0) * 0.005);
        let ratio = (self.input_sample_rate / self.output_sample_rate) * drc_adjust;
        for pair in stereo_i16.chunks_exact(2) {
            let cur_l = pair[0] as f32 / 32768.0;
            let cur_r = pair[1] as f32 / 32768.0;

            while self.resample_frac < 1.0 {
                let t = self.resample_frac as f32;
                let out_l = self.last_l + (cur_l - self.last_l) * t;
                let out_r = self.last_r + (cur_r - self.last_r) * t;
                st.samples.push_back(out_l);
                st.samples.push_back(out_r);
                self.resample_frac += ratio;
            }
            self.resample_frac -= 1.0;
            self.last_l = cur_l;
            self.last_r = cur_r;
        }
    }
}

impl Drop for AudioOutput {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}
