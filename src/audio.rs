use libloading::{Library, Symbol};
use std::collections::VecDeque;
use std::ffi::{CString, c_char, c_int, c_void};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

const OUTPUT_SAMPLE_RATE: u32 = 48000;
const MAX_BUFFERED_SAMPLES: usize = 32768;
const CHUNK_FRAMES: usize = 512;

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
        // Probe libpulse-simple.so.0 dynamically so no C dev headers are needed at compile time
        let lib = unsafe { Library::new("libpulse-simple.so.0") }.ok()?;

        Some(thread::spawn(move || {
            let (pa_new, pa_write, pa_free) = unsafe {
                let Ok(s_new): Result<Symbol<PaSimpleNewFn>, _> = lib.get(b"pa_simple_new\0")
                else {
                    return;
                };
                let Ok(s_write): Result<Symbol<PaSimpleWriteFn>, _> =
                    lib.get(b"pa_simple_write\0")
                else {
                    return;
                };
                let Ok(s_free): Result<Symbol<PaSimpleFreeFn>, _> = lib.get(b"pa_simple_free\0")
                else {
                    return;
                };
                (*s_new, *s_write, *s_free)
            };

            let app_name = CString::new("zemu").unwrap();
            let stream_name = CString::new("audio").unwrap();
            let spec = PaSampleSpec {
                format: PA_SAMPLE_S16LE,
                rate: OUTPUT_SAMPLE_RATE,
                channels: 2,
            };
            let attr = PaBufferAttr {
                maxlength: u32::MAX,
                tlength: (CHUNK_FRAMES * 4 * 4) as u32,
                prebuf: u32::MAX,
                minreq: u32::MAX,
                fragsize: u32::MAX,
            };
            let mut err: c_int = 0;
            let handle = unsafe {
                pa_new(
                    std::ptr::null(),
                    app_name.as_ptr(),
                    PA_STREAM_PLAYBACK,
                    std::ptr::null(),
                    stream_name.as_ptr(),
                    &spec,
                    std::ptr::null(),
                    &attr,
                    &mut err,
                )
            };
            if handle.is_null() {
                return;
            }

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

                let mut werr: c_int = 0;
                unsafe {
                    pa_write(
                        handle,
                        out_chunk.as_ptr() as *const c_void,
                        out_chunk.len() * std::mem::size_of::<i16>(),
                        &mut werr,
                    );
                }
            }

            unsafe { pa_free(handle) };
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

        let ratio = self.input_sample_rate / self.output_sample_rate;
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
