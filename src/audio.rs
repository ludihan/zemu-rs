use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

const TARGET_BUFFERED_SAMPLES: usize = 4096;
const MAX_BUFFERED_SAMPLES: usize = 32768;

struct RingState {
    samples: VecDeque<f32>,
    volume: f32,
    enabled: bool,
}

/// Cross-platform, 100% safe audio output powered by `cpal` with Dynamic Rate Control (DRC).
pub struct AudioOutput {
    _stream: Option<cpal::Stream>,
    state: Arc<Mutex<RingState>>,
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

        let (stream, output_rate) = Self::init_stream(Arc::clone(&state));
        Self {
            _stream: stream,
            state,
            output_sample_rate: output_rate,
            input_sample_rate: 44100.0,
            resample_frac: 0.0,
            last_l: 0.0,
            last_r: 0.0,
        }
    }

    fn init_stream(state: Arc<Mutex<RingState>>) -> (Option<cpal::Stream>, f64) {
        let host = cpal::default_host();
        let Some(device) = host.default_output_device() else {
            return (None, 48000.0);
        };
        let Ok(config) = device.default_output_config() else {
            return (None, 48000.0);
        };
        let sample_rate = config.sample_rate().0 as f64;
        let channels = config.channels() as usize;
        let err_fn = |err| eprintln!("[zemu audio] stream error: {}", err);

        let stream_res = match config.sample_format() {
            cpal::SampleFormat::F32 => device.build_output_stream(
                &config.into(),
                move |data: &mut [f32], _| Self::fill_f32(&state, data, channels),
                err_fn,
                None,
            ),
            cpal::SampleFormat::I16 => device.build_output_stream(
                &config.into(),
                move |data: &mut [i16], _| Self::fill_i16(&state, data, channels),
                err_fn,
                None,
            ),
            cpal::SampleFormat::U16 => device.build_output_stream(
                &config.into(),
                move |data: &mut [u16], _| Self::fill_u16(&state, data, channels),
                err_fn,
                None,
            ),
            _ => return (None, sample_rate),
        };

        match stream_res {
            Ok(stream) if stream.play().is_ok() => (Some(stream), sample_rate),
            _ => (None, sample_rate),
        }
    }

    fn fill_f32(state: &Arc<Mutex<RingState>>, data: &mut [f32], channels: usize) {
        let Ok(mut st) = state.lock() else {
            data.fill(0.0);
            return;
        };
        if !st.enabled {
            st.samples.clear();
            data.fill(0.0);
            return;
        }
        let vol = st.volume;
        for frame in data.chunks_mut(channels.max(1)) {
            let l = st.samples.pop_front().unwrap_or(0.0) * vol;
            let r = st.samples.pop_front().unwrap_or(0.0) * vol;
            if channels == 1 {
                frame[0] = (l + r) * 0.5;
            } else {
                frame[0] = l;
                frame[1] = r;
                for extra in frame.iter_mut().skip(2) {
                    *extra = 0.0;
                }
            }
        }
    }

    fn fill_i16(state: &Arc<Mutex<RingState>>, data: &mut [i16], channels: usize) {
        let Ok(mut st) = state.lock() else {
            data.fill(0);
            return;
        };
        if !st.enabled {
            st.samples.clear();
            data.fill(0);
            return;
        }
        let vol = st.volume;
        for frame in data.chunks_mut(channels.max(1)) {
            let l = (st.samples.pop_front().unwrap_or(0.0) * vol).clamp(-1.0, 1.0);
            let r = (st.samples.pop_front().unwrap_or(0.0) * vol).clamp(-1.0, 1.0);
            if channels == 1 {
                frame[0] = (((l + r) * 0.5) * 32767.0) as i16;
            } else {
                frame[0] = (l * 32767.0) as i16;
                frame[1] = (r * 32767.0) as i16;
                for extra in frame.iter_mut().skip(2) {
                    *extra = 0;
                }
            }
        }
    }

    fn fill_u16(state: &Arc<Mutex<RingState>>, data: &mut [u16], channels: usize) {
        let Ok(mut st) = state.lock() else {
            data.fill(32768);
            return;
        };
        if !st.enabled {
            st.samples.clear();
            data.fill(32768);
            return;
        }
        let vol = st.volume;
        for frame in data.chunks_mut(channels.max(1)) {
            let l = (st.samples.pop_front().unwrap_or(0.0) * vol).clamp(-1.0, 1.0);
            let r = (st.samples.pop_front().unwrap_or(0.0) * vol).clamp(-1.0, 1.0);
            if channels == 1 {
                frame[0] = ((((l + r) * 0.5) + 1.0) * 32767.5) as u16;
            } else {
                frame[0] = ((l + 1.0) * 32767.5) as u16;
                frame[1] = ((r + 1.0) * 32767.5) as u16;
                for extra in frame.iter_mut().skip(2) {
                    *extra = 32768;
                }
            }
        }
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

    /// Push interleaved stereo i16 samples with linear resampling and Dynamic Rate Control (DRC).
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
