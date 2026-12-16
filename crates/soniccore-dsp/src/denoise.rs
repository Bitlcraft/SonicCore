use crate::resampler::StreamingResampler;
use nnnoiseless::DenoiseState;
use ort::environment::Environment;
use ort::session::Session;
use ort::value::TensorRef;
use soniccore_common::{AiDenoiseEngine, VoiceDspConfig};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const RNNOISE_FRAME: usize = DenoiseState::FRAME_SIZE; // 480 samples @ 48 kHz

static ORT_ENV: OnceLock<Option<Environment>> = OnceLock::new();

fn shared_ort_env(dll_path: &Path) -> Option<&'static Environment> {
    ORT_ENV
        .get_or_init(|| ort::init_from(dll_path).ok()?.build().ok())
        .as_ref()
}

struct OnnxNeuralBackend {
    session: Session,
    input_name: String,
    frame_samples: usize,
    rank: usize,
    model_name: String,
    model_bytes: u64,
    #[allow(dead_code)]
    sample_rate: u32,
}

impl OnnxNeuralBackend {
    fn try_load(custom_path: Option<&str>) -> Option<Self> {
        let mut dll_candidates: Vec<PathBuf> = Vec::new();
        let mut model_candidates: Vec<PathBuf> = Vec::new();

        if let Some(p) = custom_path.filter(|s| !s.trim().is_empty()) {
            model_candidates.push(PathBuf::from(p.trim()));
        }

        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                dll_candidates.push(dir.join("onnxruntime.dll"));
                dll_candidates.push(dir.join("models").join("onnxruntime.dll"));
                model_candidates.push(dir.join("models").join("denoiser.onnx"));
                model_candidates.push(dir.join("assets").join("models").join("denoiser.onnx"));
            }
        }
        if let Ok(pd) = std::env::var("ProgramData") {
            let base = PathBuf::from(pd).join("SonicCore").join("models");
            dll_candidates.push(base.join("onnxruntime.dll"));
            model_candidates.push(base.join("denoiser.onnx"));
        }
        // Workspace dev fallback path
        let dev_models = Path::new("assets/models");
        dll_candidates.push(dev_models.join("onnxruntime.dll"));
        model_candidates.push(dev_models.join("denoiser.onnx"));

        let dll_path = dll_candidates.into_iter().find(|p| p.exists())?;
        let model_path = model_candidates.into_iter().find(|p| p.exists())?;
        let model_bytes = std::fs::metadata(&model_path).map(|m| m.len()).unwrap_or(0);
        let model_name = model_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("denoiser.onnx")
            .to_string();

        let env = shared_ort_env(&dll_path)?;
        let session = Session::builder(env)
            .ok()?
            .with_intra_threads(1)
            .ok()?
            .commit_from_file(&model_path)
            .ok()?;

        // Support 1D [N], 2D [1, N], or 3D [1, 1, N] audio frame models
        if session.inputs().len() != 1 {
            return None;
        }
        let input_outlet = session.inputs().first()?;
        let input_name = input_outlet.name().to_string();
        let shape = input_outlet.dtype().tensor_shape()?;
        let rank = shape.len();
        if !(1..=3).contains(&rank) {
            return None;
        }
        let last_dim = shape.last().copied().unwrap_or(480);
        let frame_samples = if last_dim > 0 && last_dim <= 4096 {
            last_dim as usize
        } else {
            480
        };

        Some(Self {
            session,
            input_name,
            frame_samples,
            rank,
            model_name,
            model_bytes,
            sample_rate: 48000,
        })
    }

    fn process_chunk_48k(&mut self, input: &[f32], output: &mut [f32]) -> bool {
        if input.len() < self.frame_samples || output.len() < self.frame_samples {
            return false;
        }
        let slice = &input[..self.frame_samples];
        let result = match self.rank {
            1 => {
                let arr = ndarray::Array1::from_vec(slice.to_vec());
                TensorRef::from_array_view(&arr)
                    .ok()
                    .and_then(|t| self.session.run(ort::inputs![self.input_name.as_str() => t]).ok())
            }
            3 => {
                let Ok(arr) = ndarray::Array3::from_shape_vec((1, 1, self.frame_samples), slice.to_vec()) else {
                    return false;
                };
                TensorRef::from_array_view(&arr)
                    .ok()
                    .and_then(|t| self.session.run(ort::inputs![self.input_name.as_str() => t]).ok())
            }
            _ => {
                let Ok(arr) = ndarray::Array2::from_shape_vec((1, self.frame_samples), slice.to_vec()) else {
                    return false;
                };
                TensorRef::from_array_view(&arr)
                    .ok()
                    .and_then(|t| self.session.run(ort::inputs![self.input_name.as_str() => t]).ok())
            }
        };
        let Some(outputs) = result else {
            return false;
        };
        if let Some((_, val)) = outputs.iter().next() {
            if let Ok((_shape, data)) = val.try_extract_tensor::<f32>() {
                if data.len() >= self.frame_samples {
                    output[..self.frame_samples].copy_from_slice(&data[..self.frame_samples]);
                    return true;
                }
            }
        }
        false
    }
}

/// 2nd-order High-Pass Filter (75 Hz) + adaptive background noise floor expander
struct BackgroundNoiseReducer {
    z1: f32,
    z2: f32,
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    short_env: f32,
    noise_floor: f32,
    speech_env: f32,
    gain: f32,
    warmup_samples: usize,
}

impl BackgroundNoiseReducer {
    fn new(sample_rate: f32) -> Self {
        let mut s = Self {
            z1: 0.0,
            z2: 0.0,
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            short_env: 0.0,
            noise_floor: 0.001,
            speech_env: 0.0,
            gain: 1.0,
            warmup_samples: (sample_rate * 0.4) as usize,
        };
        s.set_sample_rate(sample_rate);
        s
    }

    fn set_sample_rate(&mut self, sr: f32) {
        let w0 = 2.0 * std::f32::consts::PI * 75.0 / sr.max(8000.0);
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / (2.0 * 0.707);
        let inv = 1.0 / (1.0 + alpha);
        self.b0 = ((1.0 + cos_w0) * 0.5) * inv;
        self.b1 = -(1.0 + cos_w0) * inv;
        self.b2 = ((1.0 + cos_w0) * 0.5) * inv;
        self.a1 = (-2.0 * cos_w0) * inv;
        self.a2 = (1.0 - alpha) * inv;
    }

    fn process_mono(&mut self, x: f32, level: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;

        let abs_y = y.abs();
        // ~20ms short-term smoothed envelope (avoids zero-crossing collapse)
        self.short_env = 0.9985 * self.short_env + 0.0015 * abs_y;

        if abs_y > self.speech_env {
            self.speech_env = 0.988 * self.speech_env + 0.012 * abs_y;
        } else {
            self.speech_env = 0.9992 * self.speech_env + 0.0008 * abs_y;
        }

        if self.warmup_samples > 0 {
            self.warmup_samples -= 1;
            self.noise_floor = (0.999 * self.noise_floor + 0.001 * self.short_env).min(0.03);
        } else if self.short_env < self.noise_floor {
            self.noise_floor = 0.9992 * self.noise_floor + 0.0008 * self.short_env;
        } else {
            self.noise_floor = (0.999985 * self.noise_floor + 0.000015 * self.short_env).min(0.025);
        }

        let thresh = (self.noise_floor * (1.8 + level * 2.4)).max(0.0005);
        let target_gain = if self.speech_env < thresh {
            let ratio = (self.speech_env / thresh).clamp(0.0, 1.0);
            (ratio * ratio).max(1.0 - level * 0.94)
        } else {
            1.0
        };
        let coeff = if target_gain > self.gain { 0.985 } else { 0.998 };
        self.gain = coeff * self.gain + (1.0 - coeff) * target_gain;
        y * self.gain
    }
}

/// Mechanical keyboard & mouse click transient suppressor ("Удар")
struct ImpactSuppressor {
    fast_env: f32,
    slow_env: f32,
    duck_gain: f32,
    hold_samples: usize,
}

impl ImpactSuppressor {
    fn new() -> Self {
        Self {
            fast_env: 0.0,
            slow_env: 0.005,
            duck_gain: 1.0,
            hold_samples: 0,
        }
    }

    #[inline]
    fn process_mono(&mut self, x: f32, level: f32, sample_rate: f32) -> f32 {
        let a = x.abs();
        self.fast_env = 0.88 * self.fast_env + 0.12 * a;
        self.slow_env = 0.9985 * self.slow_env + 0.0015 * a;

        // Sharp percussive transient: fast envelope spikes far above sustained voice baseline
        let crest = self.fast_env / (self.slow_env + 0.004);
        let trigger = 4.2 - level * 1.8;

        if crest > trigger && self.fast_env > 0.02 {
            self.hold_samples = (sample_rate * 0.012) as usize; // 12 ms transient window
        }

        let target = if self.hold_samples > 0 {
            self.hold_samples -= 1;
            1.0 - level * 0.88
        } else {
            1.0
        };

        let coeff = if target < self.duck_gain { 0.65 } else { 0.995 };
        self.duck_gain = coeff * self.duck_gain + (1.0 - coeff) * target;
        x * self.duck_gain
    }
}

/// Hybrid Native AI Denoiser:
/// - Always includes pure Rust `nnnoiseless` (RNNoise @ 48 kHz)
/// - Optionally activates ONNX Runtime neural denoising (`assets/models/denoiser.onnx`)
/// - Includes Background NR ("Фон") and Transient/Impact ("Удар") stages
pub struct VoiceDenoiser {
    sample_rate: u32,
    rnnoise: Box<DenoiseState<'static>>,
    onnx: Option<OnnxNeuralBackend>,
    in_resampler: StreamingResampler,
    out_resampler: StreamingResampler,
    in_fifo_48k: VecDeque<f32>,
    dry_delay_48k: VecDeque<f32>,
    out_fifo_48k: VecDeque<f32>,
    out_fifo_ch: VecDeque<f32>,
    bg_reducer: BackgroundNoiseReducer,
    impact: ImpactSuppressor,
    pub active_engine_label: String,
    custom_onnx_path: Option<String>,
    scratch_mono_in: Vec<f32>,
    scratch_mono_out: Vec<f32>,
    scratch_tmp_48k: Vec<f32>,
    onnx_in_scratch: Vec<f32>,
    onnx_out_scratch: Vec<f32>,
}

impl VoiceDenoiser {
    pub fn new(sample_rate: u32) -> Self {
        Self::new_with_custom_onnx(sample_rate, None)
    }

    pub fn new_with_custom_onnx(sample_rate: u32, custom_path: Option<&str>) -> Self {
        let onnx = OnnxNeuralBackend::try_load(custom_path);
        let label = Self::format_label(&onnx);

        let mut dry_delay_48k = VecDeque::with_capacity(RNNOISE_FRAME * 2);
        let mut out_fifo_48k = VecDeque::with_capacity(RNNOISE_FRAME * 4);
        for _ in 0..RNNOISE_FRAME {
            dry_delay_48k.push_back(0.0);
            out_fifo_48k.push_back(0.0);
        }

        Self {
            sample_rate: sample_rate.max(8000),
            rnnoise: DenoiseState::new(),
            onnx,
            in_resampler: StreamingResampler::new(1),
            out_resampler: StreamingResampler::new(1),
            in_fifo_48k: VecDeque::with_capacity(4096),
            dry_delay_48k,
            out_fifo_48k,
            out_fifo_ch: VecDeque::with_capacity(4096),
            bg_reducer: BackgroundNoiseReducer::new(sample_rate.max(8000) as f32),
            impact: ImpactSuppressor::new(),
            active_engine_label: label,
            custom_onnx_path: custom_path.map(|s| s.to_string()),
            scratch_mono_in: Vec::with_capacity(2048),
            scratch_mono_out: Vec::with_capacity(2048),
            scratch_tmp_48k: Vec::with_capacity(2048),
            onnx_in_scratch: Vec::with_capacity(1024),
            onnx_out_scratch: Vec::with_capacity(1024),
        }
    }

    fn format_label(onnx: &Option<OnnxNeuralBackend>) -> String {
        if let Some(m) = onnx {
            format!("ONNX ({}) + RNNoise", m.model_name)
        } else {
            "RNNoise (Built-in)".to_string()
        }
    }

    pub fn reload_onnx(&mut self, custom_path: Option<&str>) {
        let normalized = custom_path.map(|s| s.to_string());
        if self.custom_onnx_path == normalized {
            return;
        }
        self.custom_onnx_path = normalized;
        self.onnx = OnnxNeuralBackend::try_load(self.custom_onnx_path.as_deref());
        self.active_engine_label = Self::format_label(&self.onnx);
    }

    pub fn onnx_info(&self) -> Option<(String, u64)> {
        self.onnx
            .as_ref()
            .map(|o| (format!("{} [{} samples @ 48k]", o.model_name, o.frame_samples), o.model_bytes))
    }

    pub fn set_sample_rate(&mut self, sr: u32) {
        let sr = sr.max(8000);
        if self.sample_rate != sr {
            self.sample_rate = sr;
            self.bg_reducer.set_sample_rate(sr as f32);
            self.in_resampler.reset();
            self.out_resampler.reset();
        }
    }

    pub fn process_stereo_inplace(&mut self, buf: &mut [f32], cfg: &VoiceDspConfig) {
        let frames = buf.len() / 2;
        if frames == 0 {
            return;
        }

        // Convert stereo to mono voice channel
        self.scratch_mono_in.clear();
        for frame in buf.chunks_exact(2) {
            self.scratch_mono_in.push(0.5 * (frame[0] + frame[1]));
        }

        // Stage 1: AI Noise Cancellation (RNNoise / ONNX @ 48 kHz)
        self.scratch_mono_out.clear();
        if cfg.ai_noise_cancel_enabled && cfg.ai_noise_cancel_strength > 0.005 {
            let rate = self.sample_rate as f64;
            if self.sample_rate == 48000 {
                for &s in &self.scratch_mono_in {
                    self.in_fifo_48k.push_back(s);
                    self.dry_delay_48k.push_back(s);
                }
            } else {
                let resampled_in = self.in_resampler.process(&self.scratch_mono_in, rate, 48000.0);
                for &s in resampled_in {
                    self.in_fifo_48k.push_back(s);
                    self.dry_delay_48k.push_back(s);
                }
            }

            let strength = cfg.ai_noise_cancel_strength.clamp(0.0, 1.0);
            let use_onnx = match cfg.ai_engine {
                AiDenoiseEngine::RnNoise => false,
                AiDenoiseEngine::HybridAuto | AiDenoiseEngine::OnnxNeural => self.onnx.is_some(),
            };

            let chunk_size = if use_onnx {
                self.onnx.as_ref().map(|o| o.frame_samples).unwrap_or(RNNOISE_FRAME)
            } else {
                RNNOISE_FRAME
            };

            while self.in_fifo_48k.len() >= chunk_size {
                if use_onnx && chunk_size != RNNOISE_FRAME {
                    self.onnx_in_scratch.clear();
                    for _ in 0..chunk_size {
                        self.onnx_in_scratch.push(self.in_fifo_48k.pop_front().unwrap_or(0.0));
                    }
                    self.onnx_out_scratch.resize(chunk_size, 0.0);
                    let ok = self
                        .onnx
                        .as_mut()
                        .is_some_and(|onnx| onnx.process_chunk_48k(&self.onnx_in_scratch, &mut self.onnx_out_scratch));
                    for i in 0..chunk_size {
                        let dry = self.dry_delay_48k.pop_front().unwrap_or(0.0);
                        let wet = if ok { self.onnx_out_scratch[i] } else { self.onnx_in_scratch[i] };
                        self.out_fifo_48k.push_back(dry * (1.0 - strength) + wet * strength);
                    }
                    continue;
                }

                let mut in_frame = [0.0_f32; RNNOISE_FRAME];
                let mut out_frame = [0.0_f32; RNNOISE_FRAME];
                for s in &mut in_frame {
                    *s = self.in_fifo_48k.pop_front().unwrap_or(0.0);
                }

                let mut used_onnx = false;
                if use_onnx {
                    if let Some(onnx) = &mut self.onnx {
                        used_onnx = onnx.process_chunk_48k(&in_frame, &mut out_frame);
                    }
                }
                if !used_onnx {
                    // nnnoiseless expects i16-range [-32768.0, 32767.0]
                    for s in &mut in_frame {
                        *s *= 32767.0;
                    }
                    self.rnnoise.process_frame(&mut out_frame, &in_frame);
                    for s in &mut out_frame {
                        *s /= 32767.0;
                    }
                }

                for (i, out_s) in out_frame.iter().enumerate() {
                    let _ = i;
                    let dry = self.dry_delay_48k.pop_front().unwrap_or(0.0);
                    let blended = dry * (1.0 - strength) + *out_s * strength;
                    self.out_fifo_48k.push_back(blended);
                }
            }

            if self.sample_rate == 48000 {
                for _ in 0..frames {
                    self.scratch_mono_out.push(self.out_fifo_48k.pop_front().unwrap_or(0.0));
                }
            } else {
                self.scratch_tmp_48k.clear();
                while let Some(s) = self.out_fifo_48k.pop_front() {
                    self.scratch_tmp_48k.push(s);
                }
                if !self.scratch_tmp_48k.is_empty() {
                    let back = self.out_resampler.process(&self.scratch_tmp_48k, 48000.0, rate);
                    for &s in back {
                        self.out_fifo_ch.push_back(s);
                    }
                }
                for _ in 0..frames {
                    self.scratch_mono_out.push(self.out_fifo_ch.pop_front().unwrap_or(0.0));
                }
            }
        } else {
            self.scratch_mono_out.extend_from_slice(&self.scratch_mono_in);
        }

        // Stage 2: Background Noise Reduction ("Фон") & Impact Suppressor ("Удар")
        let sr_f = self.sample_rate as f32;
        for (i, frame) in buf.chunks_exact_mut(2).enumerate() {
            let mut s = self.scratch_mono_out[i];
            if cfg.nr_background_enabled && cfg.nr_background_level > 0.005 {
                s = self.bg_reducer.process_mono(s, cfg.nr_background_level);
            }
            if cfg.nr_impact_enabled && cfg.nr_impact_level > 0.005 {
                s = self.impact.process_mono(s, cfg.nr_impact_level, sr_f);
            }
            frame[0] = s;
            frame[1] = s;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use soniccore_common::presets::default_voice_config;

    #[test]
    fn rnnoise_suppresses_background_noise_and_preserves_voice() {
        let mut den = VoiceDenoiser::new(48000);
        let mut cfg = default_voice_config(true);
        cfg.ai_noise_cancel_enabled = true;
        cfg.ai_noise_cancel_strength = 1.0;
        cfg.nr_background_enabled = true;
        cfg.nr_background_level = 0.85;

        // Feed 2 seconds of realistic ambient fan/mic hiss (~ -44 dBFS)
        let mut lfsr = 0xACE1_u32;
        let mut noise = vec![0.0_f32; 48000 * 2 * 2];
        for frame in noise.chunks_exact_mut(2) {
            lfsr ^= lfsr << 13;
            lfsr ^= lfsr >> 17;
            lfsr ^= lfsr << 5;
            let s = ((lfsr & 0xFFFF) as f32 / 32768.0 - 1.0) * 0.008;
            frame[0] = s;
            frame[1] = s;
        }

        let in_rms = (noise.iter().map(|x| x * x).sum::<f32>() / noise.len() as f32).sqrt();
        for chunk in noise.chunks_exact_mut(480 * 2) {
            den.process_stereo_inplace(chunk, &cfg);
        }
        let tail = &noise[noise.len() / 2..];
        let out_rms = (tail.iter().map(|x| x * x).sum::<f32>() / tail.len() as f32).sqrt();
        assert!(out_rms < in_rms * 0.35, "in_rms={in_rms} out_rms={out_rms}");

        // Now verify voiced harmonic speech passes through cleanly
        let mut voice = vec![0.0_f32; 48000 * 2];
        for (i, frame) in voice.chunks_exact_mut(2).enumerate() {
            let t = i as f32 / 48000.0;
            let v = 0.20 * (2.0 * std::f32::consts::PI * 160.0 * t).sin()
                + 0.12 * (2.0 * std::f32::consts::PI * 320.0 * t).sin()
                + 0.08 * (2.0 * std::f32::consts::PI * 640.0 * t).sin();
            frame[0] = v;
            frame[1] = v;
        }
        for chunk in voice.chunks_exact_mut(480 * 2) {
            den.process_stereo_inplace(chunk, &cfg);
        }
        let voice_tail = &voice[voice.len() / 2..];
        let voice_rms = (voice_tail.iter().map(|x| x * x).sum::<f32>() / voice_tail.len() as f32).sqrt();
        assert!(voice_rms > 0.08, "voice was over-attenuated: voice_rms={voice_rms}");
    }
}
