use soniccore_common::{SpatialConfig, SpatialMode};
use std::f32::consts::PI;

const MAX_DELAY_SAMPLES: usize = 4096;

#[derive(Clone)]
struct SinglePoleLp {
    z: f32,
    alpha: f32,
}

impl Default for SinglePoleLp {
    fn default() -> Self {
        Self { z: 0.0, alpha: 1.0 }
    }
}

impl SinglePoleLp {
    fn set_cutoff(&mut self, cutoff_hz: f32, sample_rate: f32) {
        let fc = cutoff_hz.clamp(300.0, sample_rate * 0.45);
        let dt = 1.0 / sample_rate;
        let rc = 1.0 / (2.0 * PI * fc);
        self.alpha = (dt / (rc + dt)).clamp(0.01, 1.0);
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        self.z += self.alpha * (x - self.z);
        self.z
    }
}

#[derive(Clone)]
struct RearPinnaNotch {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Default for RearPinnaNotch {
    fn default() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1: 0.0,
            z2: 0.0,
        }
    }
}

impl RearPinnaNotch {
    fn configure(&mut self, freq_hz: f32, gain_db: f32, q: f32, sample_rate: f32) {
        if gain_db.abs() < 0.05 {
            self.b0 = 1.0;
            self.b1 = 0.0;
            self.b2 = 0.0;
            self.a1 = 0.0;
            self.a2 = 0.0;
            return;
        }
        let w0 = 2.0 * PI * freq_hz.clamp(200.0, sample_rate * 0.45) / sample_rate;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let a = 10.0_f32.powf(gain_db / 40.0);
        let alpha = sin_w0 / (2.0 * q);
        let a0 = 1.0 + alpha / a;
        let inv = 1.0 / a0;
        self.b0 = (1.0 + alpha * a) * inv;
        self.b1 = (-2.0 * cos_w0) * inv;
        self.b2 = (1.0 - alpha * a) * inv;
        self.a1 = (-2.0 * cos_w0) * inv;
        self.a2 = (1.0 - alpha / a) * inv;
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

#[derive(Clone)]
struct DelayLine {
    buf: Vec<f32>,
    write_idx: usize,
}

impl DelayLine {
    fn new() -> Self {
        Self {
            buf: vec![0.0; MAX_DELAY_SAMPLES],
            write_idx: 0,
        }
    }

    #[inline]
    fn push(&mut self, x: f32) {
        self.buf[self.write_idx] = x;
        self.write_idx = (self.write_idx + 1) % MAX_DELAY_SAMPLES;
    }

    #[inline]
    fn read_frac(&self, delay_samples: f32) -> f32 {
        let d = delay_samples.clamp(0.0, (MAX_DELAY_SAMPLES - 2) as f32);
        let d_int = d as usize;
        let frac = d - d_int as f32;
        let i0 = (self.write_idx + MAX_DELAY_SAMPLES - 1 - d_int) % MAX_DELAY_SAMPLES;
        let i1 = (i0 + MAX_DELAY_SAMPLES - 1) % MAX_DELAY_SAMPLES;
        self.buf[i0] * (1.0 - frac) + self.buf[i1] * frac
    }
}

#[derive(Clone)]
struct SpeakerChannelFilter {
    delay_l: DelayLine,
    delay_r: DelayLine,
    shadow_l: SinglePoleLp,
    shadow_r: SinglePoleLp,
    pinna_l: RearPinnaNotch,
    pinna_r: RearPinnaNotch,
    itd_l_samples: f32,
    itd_r_samples: f32,
    gain_l: f32,
    gain_r: f32,
    is_lfe: bool,
}

impl SpeakerChannelFilter {
    fn new() -> Self {
        Self {
            delay_l: DelayLine::new(),
            delay_r: DelayLine::new(),
            shadow_l: SinglePoleLp::default(),
            shadow_r: SinglePoleLp::default(),
            pinna_l: RearPinnaNotch::default(),
            pinna_r: RearPinnaNotch::default(),
            itd_l_samples: 0.0,
            itd_r_samples: 0.0,
            gain_l: 0.707,
            gain_r: 0.707,
            is_lfe: false,
        }
    }
}

/// 7.1 Binaural HRTF Virtualizer + Early-Reflections Immersion Engine
pub struct SpatialProcessor {
    sample_rate: f32,
    // Indexed by standard Windows 7.1 order: 0=FL, 1=FR, 2=FC, 3=LFE, 4=BL, 5=BR, 6=SL, 7=SR
    speakers: [SpeakerChannelFilter; 8],
    refl_l: DelayLine,
    refl_r: DelayLine,
    refl_lp_l: SinglePoleLp,
    refl_lp_r: SinglePoleLp,
    config: SpatialConfig,
}

impl SpatialProcessor {
    pub fn new(sample_rate: u32, config: &SpatialConfig) -> Self {
        let mut s = Self {
            sample_rate: sample_rate.max(8000) as f32,
            speakers: std::array::from_fn(|_| SpeakerChannelFilter::new()),
            refl_l: DelayLine::new(),
            refl_r: DelayLine::new(),
            refl_lp_l: SinglePoleLp::default(),
            refl_lp_r: SinglePoleLp::default(),
            config: config.clone(),
        };
        s.update_coefficients();
        s
    }

    pub fn set_sample_rate(&mut self, sr: u32) {
        let sr_f = sr.max(8000) as f32;
        if (self.sample_rate - sr_f).abs() > 1.0 {
            self.sample_rate = sr_f;
            self.update_coefficients();
        }
    }

    pub fn configure(&mut self, cfg: &SpatialConfig) {
        self.config = cfg.clone();
        self.update_coefficients();
    }

    fn speaker_slot_for_label(label: &str) -> Option<usize> {
        match label {
            "L" | "FL" => Some(0),
            "R" | "FR" => Some(1),
            "C" | "FC" => Some(2),
            "LFE" => Some(3),
            "BL" => Some(4),
            "BR" => Some(5),
            "SL" => Some(6),
            "SR" => Some(7),
            _ => None,
        }
    }

    fn update_coefficients(&mut self) {
        let sr = self.sample_rate;
        let head_radius = 0.0875_f32;
        let c_sound = 343.0_f32;
        let is_headphones = self.config.mode == SpatialMode::Headphones;

        // Defaults for all 8 Windows 7.1 speaker positions
        let defaults = [
            (-30.0_f32, 1.0_f32, 0.0_f32, false), // FL
            (30.0, 1.0, 0.0, false),              // FR
            (0.0, 1.0, 0.0, false),               // FC
            (0.0, 1.0, 0.0, true),                // LFE
            (-145.0, 1.0, 0.0, false),            // BL
            (145.0, 1.0, 0.0, false),             // BR
            (-95.0, 1.0, 0.0, false),             // SL
            (95.0, 1.0, 0.0, false),              // SR
        ];

        let mut params = defaults;
        for sp in &self.config.speakers {
            if let Some(slot) = Self::speaker_slot_for_label(&sp.label) {
                params[slot] = (sp.angle_deg, sp.distance.clamp(0.3, 1.5), sp.gain_db, slot == 3);
            }
        }

        for (slot, &(angle_deg, dist, gain_db, is_lfe)) in params.iter().enumerate() {
            let ch = &mut self.speakers[slot];
            ch.is_lfe = is_lfe;
            let user_lin = 10.0_f32.powf(gain_db / 20.0) / dist.clamp(0.5, 1.5);

            if is_lfe {
                ch.itd_l_samples = 0.0;
                ch.itd_r_samples = 0.0;
                ch.gain_l = 0.55 * user_lin;
                ch.gain_r = 0.55 * user_lin;
                ch.shadow_l.set_cutoff(180.0, sr);
                ch.shadow_r.set_cutoff(180.0, sr);
                ch.pinna_l.configure(7500.0, 0.0, 2.0, sr);
                ch.pinna_r.configure(7500.0, 0.0, 2.0, sr);
                continue;
            }

            let theta = angle_deg.clamp(-180.0, 180.0).to_radians();
            let sin_t = theta.sin();
            let abs_t = theta.abs();

            // Woodworth spherical head ITD
            let itd_sec = if is_headphones {
                (head_radius / c_sound) * (abs_t.sin().min(1.0) + abs_t.min(PI * 0.5)) * sin_t.abs()
            } else {
                0.00018 * sin_t.abs()
            };
            let itd_samp = itd_sec * sr;

            if angle_deg >= 0.0 {
                // Sound on right: left ear delayed
                ch.itd_r_samples = 0.0;
                ch.itd_l_samples = itd_samp;
            } else {
                // Sound on left: right ear delayed
                ch.itd_l_samples = 0.0;
                ch.itd_r_samples = itd_samp;
            }

            // Equal-power + ILD head shadowing
            let pan = sin_t * 0.5 + 0.5; // 0 = full left, 1 = full right
            let ild_depth = if is_headphones { 0.85 } else { 0.65 };
            let raw_l = ((1.0 - pan * ild_depth).max(0.08)).sqrt();
            let raw_r = ((1.0 - (1.0 - pan) * ild_depth).max(0.08)).sqrt();

            ch.gain_l = raw_l * user_lin * 0.68;
            ch.gain_r = raw_r * user_lin * 0.68;

            // Head shadow lowpass on contralateral ear
            let cut_l = if angle_deg > 10.0 {
                (18000.0 - 14500.0 * sin_t.abs()).max(2100.0)
            } else {
                19000.0
            };
            let cut_r = if angle_deg < -10.0 {
                (18000.0 - 14500.0 * sin_t.abs()).max(2100.0)
            } else {
                19000.0
            };
            ch.shadow_l.set_cutoff(cut_l, sr);
            ch.shadow_r.set_cutoff(cut_r, sr);

            // Front vs Rear pinna cue (7.5 kHz dip for rear cues)
            let rear_amt = ((-theta.cos()).max(0.0)).powf(1.2);
            let notch_db = if is_headphones { -5.5 * rear_amt } else { -2.0 * rear_amt };
            ch.pinna_l.configure(7200.0, notch_db, 2.2, sr);
            ch.pinna_r.configure(7200.0, notch_db, 2.2, sr);
        }

        self.refl_lp_l.set_cutoff(4800.0, sr);
        self.refl_lp_r.set_cutoff(4500.0, sr);
    }

    /// Processes `in_channels` (2, 6, or 8) interleaved frames into `out_stereo` (interleaved 2ch).
    /// Returns number of stereo frames written.
    pub fn process_to_stereo(&mut self, input: &[f32], in_channels: usize, out_stereo: &mut Vec<f32>) {
        out_stereo.clear();
        if input.is_empty() || in_channels == 0 {
            return;
        }
        let frames = input.len() / in_channels;
        out_stereo.reserve(frames * 2);

        if !self.config.enabled {
            // Clean downmix without spatial processing
            for frame in input.chunks_exact(in_channels) {
                let (l, r) = Self::simple_downmix(frame, in_channels);
                out_stereo.push(l);
                out_stereo.push(r);
            }
            return;
        }

        let imm = self.config.performance_immersion.clamp(0.0, 1.0);
        let dist_scale = 0.45 + 0.85 * (self.config.distance / 100.0).clamp(0.0, 1.0);
        let wet_refl = imm * 0.30;
        let sr = self.sample_rate;

        let t1_l = 0.0083 * dist_scale * sr;
        let t2_l = 0.0149 * dist_scale * sr;
        let t1_r = 0.0097 * dist_scale * sr;
        let t2_r = 0.0171 * dist_scale * sr;

        for frame in input.chunks_exact(in_channels) {
            let mut ch8 = [0.0_f32; 8];
            match in_channels {
                1 => {
                    ch8[2] = frame[0]; // Mono -> Center
                }
                2 => {
                    // Stereo upmix into FL/FR + gentle virtual side ambience
                    let l = frame[0];
                    let r = frame[1];
                    let mid = 0.5 * (l + r);
                    let side = 0.5 * (l - r);
                    ch8[0] = l * 0.88;
                    ch8[1] = r * 0.88;
                    ch8[2] = mid * 0.25;
                    ch8[6] = side * 0.45 * (0.4 + 0.6 * imm);
                    ch8[7] = -side * 0.45 * (0.4 + 0.6 * imm);
                }
                6 => {
                    // 5.1 -> 7.1 mapping
                    ch8[0] = frame[0];
                    ch8[1] = frame[1];
                    ch8[2] = frame[2];
                    ch8[3] = frame[3];
                    ch8[4] = frame[4] * 0.707;
                    ch8[5] = frame[5] * 0.707;
                    ch8[6] = frame[4] * 0.707;
                    ch8[7] = frame[5] * 0.707;
                }
                _ => {
                    for i in 0..8.min(in_channels) {
                        ch8[i] = frame[i];
                    }
                }
            }

            let mut sum_l = 0.0_f32;
            let mut sum_r = 0.0_f32;

            for (slot, &x) in ch8.iter().enumerate() {
                if x.abs() < 1e-12 && !self.speakers[slot].is_lfe {
                    self.speakers[slot].delay_l.push(0.0);
                    self.speakers[slot].delay_r.push(0.0);
                    continue;
                }
                let sp = &mut self.speakers[slot];
                sp.delay_l.push(x);
                sp.delay_r.push(x);

                let dl = sp.delay_l.read_frac(sp.itd_l_samples);
                let dr = sp.delay_r.read_frac(sp.itd_r_samples);

                let fl = sp.pinna_l.process(sp.shadow_l.process(dl)) * sp.gain_l;
                let fr = sp.pinna_r.process(sp.shadow_r.process(dr)) * sp.gain_r;

                sum_l += fl;
                sum_r += fr;
            }

            self.refl_l.push(sum_l);
            self.refl_r.push(sum_r);

            if wet_refl > 0.002 {
                let early_l = self.refl_lp_l.process(
                    0.55 * self.refl_l.read_frac(t1_l) + 0.45 * self.refl_r.read_frac(t2_l),
                );
                let early_r = self.refl_lp_r.process(
                    0.55 * self.refl_r.read_frac(t1_r) + 0.45 * self.refl_l.read_frac(t2_r),
                );
                sum_l += early_l * wet_refl;
                sum_r += early_r * wet_refl;
            }

            out_stereo.push(sum_l.clamp(-1.5, 1.5));
            out_stereo.push(sum_r.clamp(-1.5, 1.5));
        }
    }

    #[inline]
    fn simple_downmix(frame: &[f32], ch: usize) -> (f32, f32) {
        match ch {
            1 => (frame[0], frame[0]),
            2 => (frame[0], frame[1]),
            6 => {
                let c = frame[2] * 0.707;
                let lfe = frame[3] * 0.5;
                let l = frame[0] + c + lfe + frame[4] * 0.707;
                let r = frame[1] + c + lfe + frame[5] * 0.707;
                (l, r)
            }
            8 => {
                let c = frame[2] * 0.707;
                let lfe = frame[3] * 0.5;
                let l = frame[0] + c + lfe + (frame[4] + frame[6]) * 0.5;
                let r = frame[1] + c + lfe + (frame[5] + frame[7]) * 0.5;
                (l, r)
            }
            _ => (frame[0], frame.get(1).copied().unwrap_or(frame[0])),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use soniccore_common::presets::default_spatial_config;

    #[test]
    fn spatial_localizes_side_right_louder_in_right_ear() {
        let mut cfg = default_spatial_config();
        cfg.enabled = true;
        cfg.performance_immersion = 0.0;
        let mut sp = SpatialProcessor::new(48000, &cfg);

        // Put signal strictly into SR (slot 7 in 7.1)
        let mut input = vec![0.0_f32; 480 * 8];
        for f in 0..480 {
            let s = 0.4 * (2.0 * PI * 1000.0 * f as f32 / 48000.0).sin();
            input[f * 8 + 7] = s;
        }
        let mut out = Vec::new();
        sp.process_to_stereo(&input, 8, &mut out);

        let energy_l: f32 = out.iter().step_by(2).map(|x| x * x).sum();
        let energy_r: f32 = out.iter().skip(1).step_by(2).map(|x| x * x).sum();
        assert!(energy_r > energy_l * 3.0, "R={energy_r} L={energy_l}");
    }
}
