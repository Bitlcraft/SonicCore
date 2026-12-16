#[inline]
pub fn db_to_linear(db: f32) -> f32 {
    10.0_f32.powf(db / 20.0)
}

#[inline]
pub fn linear_to_db(lin: f32) -> f32 {
    20.0 * lin.max(1e-7).log10()
}

/// Noise Gate with hysteresis and Auto-Threshold ambient noise calibration
pub struct NoiseGate {
    sample_rate: f32,
    envelope: f32,
    gain: f32,
    is_open: bool,
    calibrating: bool,
    calib_samples_left: usize,
    calib_rms_accum: f64,
    calib_count: usize,
    pub last_auto_threshold_db: Option<f32>,
}

impl NoiseGate {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate: sample_rate.max(8000) as f32,
            envelope: 0.0,
            gain: 1.0,
            is_open: true,
            calibrating: false,
            calib_samples_left: 0,
            calib_rms_accum: 0.0,
            calib_count: 0,
            last_auto_threshold_db: None,
        }
    }

    pub fn set_sample_rate(&mut self, sr: u32) {
        self.sample_rate = sr.max(8000) as f32;
    }

    pub fn start_auto_calibration(&mut self) {
        self.calibrating = true;
        self.calib_samples_left = (self.sample_rate * 1.2) as usize;
        self.calib_rms_accum = 0.0;
        self.calib_count = 0;
    }

    pub fn process_stereo(&mut self, buf: &mut [f32], enabled: bool, threshold_db: f32) -> Option<f32> {
        let mut newly_calibrated = None;

        if self.calibrating {
            for frame in buf.chunks_exact(2) {
                let mono = 0.5 * (frame[0].abs() + frame[1].abs());
                self.calib_rms_accum += (mono as f64) * (mono as f64);
                self.calib_count += 1;
                if self.calib_samples_left > 0 {
                    self.calib_samples_left -= 1;
                }
            }
            if self.calib_samples_left == 0 && self.calib_count > 0 {
                let rms = (self.calib_rms_accum / self.calib_count as f64).sqrt() as f32;
                let floor_db = linear_to_db(rms);
                let suggested = (floor_db + 7.5).clamp(-72.0, -18.0);
                self.last_auto_threshold_db = Some(suggested);
                self.calibrating = false;
                newly_calibrated = Some(suggested);
            }
        }

        if !enabled {
            self.gain = 1.0;
            self.is_open = true;
            return newly_calibrated;
        }

        let open_thresh = db_to_linear(threshold_db);
        let close_thresh = db_to_linear(threshold_db - 4.5);

        let attack_coeff = (-1.0 / (0.002 * self.sample_rate)).exp();
        let release_coeff = (-1.0 / (0.110 * self.sample_rate)).exp();
        let env_atk = (-1.0 / (0.003 * self.sample_rate)).exp();
        let env_rel = (-1.0 / (0.060 * self.sample_rate)).exp();

        for frame in buf.chunks_exact_mut(2) {
            let level = frame[0].abs().max(frame[1].abs());
            if level > self.envelope {
                self.envelope = env_atk * self.envelope + (1.0 - env_atk) * level;
            } else {
                self.envelope = env_rel * self.envelope + (1.0 - env_rel) * level;
            }

            if self.is_open {
                if self.envelope < close_thresh {
                    self.is_open = false;
                }
            } else if self.envelope >= open_thresh {
                self.is_open = true;
            }

            let target = if self.is_open { 1.0 } else { 0.0 };
            let c = if target > self.gain { attack_coeff } else { release_coeff };
            self.gain = c * self.gain + (1.0 - c) * target;

            frame[0] *= self.gain;
            frame[1] *= self.gain;
        }

        newly_calibrated
    }
}

/// Smooth soft-knee voice & channel compressor
pub struct Compressor {
    sample_rate: f32,
    envelope_db: f32,
}

impl Compressor {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate: sample_rate.max(8000) as f32,
            envelope_db: -60.0,
        }
    }

    pub fn set_sample_rate(&mut self, sr: u32) {
        self.sample_rate = sr.max(8000) as f32;
    }

    pub fn process_stereo(&mut self, buf: &mut [f32], enabled: bool, level: f32) {
        if !enabled || level <= 0.001 {
            return;
        }
        let lvl = level.clamp(0.0, 1.0);
        let threshold_db = -14.0 - lvl * 18.0; // -14 dB down to -32 dB
        let ratio = 1.5 + lvl * 4.5;           // 1.5:1 up to 6:1
        let knee_db = 4.0;
        let makeup_db = lvl * 6.5;
        let makeup_lin = db_to_linear(makeup_db);

        let atk = (-1.0 / (0.006 * self.sample_rate)).exp();
        let rel = (-1.0 / (0.095 * self.sample_rate)).exp();

        for frame in buf.chunks_exact_mut(2) {
            let peak = frame[0].abs().max(frame[1].abs());
            let in_db = linear_to_db(peak);

            let c = if in_db > self.envelope_db { atk } else { rel };
            self.envelope_db = c * self.envelope_db + (1.0 - c) * in_db;

            let over = self.envelope_db - threshold_db;
            let gain_red_db = if over <= -knee_db * 0.5 {
                0.0
            } else if over >= knee_db * 0.5 {
                over * (1.0 / ratio - 1.0)
            } else {
                let x = over + knee_db * 0.5;
                ((1.0 / ratio - 1.0) * x * x) / (2.0 * knee_db)
            };

            let g = db_to_linear(gain_red_db) * makeup_lin;
            frame[0] *= g;
            frame[1] *= g;
        }
    }
}

/// Smart Volume (AGC Loudness Leveler + Brickwall Limiter)
pub struct SmartVolume {
    sample_rate: f32,
    rms_env: f32,
    agc_gain: f32,
    limiter_gain: f32,
}

impl SmartVolume {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate: sample_rate.max(8000) as f32,
            rms_env: 0.05,
            agc_gain: 1.0,
            limiter_gain: 1.0,
        }
    }

    pub fn set_sample_rate(&mut self, sr: u32) {
        self.sample_rate = sr.max(8000) as f32;
    }

    pub fn process_stereo(&mut self, buf: &mut [f32], smart_enabled: bool, smart_level: f32, gain_db: f32) {
        let user_gain = db_to_linear(gain_db);
        let smart_amt = if smart_enabled { smart_level.clamp(0.0, 1.0) } else { 0.0 };
        let target_rms = 0.14; // ~ -17 dBFS comfortable target
        let max_boost = 1.0 + smart_amt * 3.0; // up to +12 dB
        let min_cut = 0.25;

        let rms_coeff = (-1.0 / (0.250 * self.sample_rate)).exp();
        let agc_smooth = (-1.0 / (0.180 * self.sample_rate)).exp();
        let lim_atk = (-1.0 / (0.0005 * self.sample_rate)).exp();
        let lim_rel = (-1.0 / (0.050 * self.sample_rate)).exp();
        let ceiling = 0.955_f32; // -0.4 dBFS

        for frame in buf.chunks_exact_mut(2) {
            let mut l = frame[0] * user_gain;
            let mut r = frame[1] * user_gain;

            if smart_amt > 0.001 {
                let power = 0.5 * (l * l + r * r);
                self.rms_env = rms_coeff * self.rms_env + (1.0 - rms_coeff) * power;
                let cur_rms = self.rms_env.sqrt();
                let desired = if cur_rms > 0.0025 {
                    (target_rms / cur_rms).clamp(min_cut, max_boost)
                } else {
                    1.0
                };
                let blended = 1.0 + smart_amt * (desired - 1.0);
                self.agc_gain = agc_smooth * self.agc_gain + (1.0 - agc_smooth) * blended;
                l *= self.agc_gain;
                r *= self.agc_gain;
            } else {
                self.agc_gain = 1.0;
            }

            // Always run protective transparent soft-ceiling limiter to prevent digital clipping
            let peak = l.abs().max(r.abs());
            let lim_target = if peak > ceiling { ceiling / peak } else { 1.0 };
            let lc = if lim_target < self.limiter_gain { lim_atk } else { lim_rel };
            self.limiter_gain = lc * self.limiter_gain + (1.0 - lc) * lim_target;

            frame[0] = (l * self.limiter_gain).clamp(-0.99, 0.99);
            frame[1] = (r * self.limiter_gain).clamp(-0.99, 0.99);
        }
    }
}

/// Computes Game and Chat multipliers for ChatMix balance (-1.0 = Game, 0.0 = Both 100%, +1.0 = Chat)
#[inline]
pub fn chatmix_gains(balance: f32) -> (f32, f32) {
    let b = balance.clamp(-1.0, 1.0);
    if b <= 0.0 {
        // Attenuate Chat smoothly as balance goes toward -1.0
        (1.0, (1.0 + b).powf(1.5))
    } else {
        // Attenuate Game smoothly as balance goes toward +1.0
        ((1.0 - b).powf(1.5), 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chatmix_behavior() {
        assert_eq!(chatmix_gains(0.0), (1.0, 1.0));
        let (g, c) = chatmix_gains(-1.0);
        assert_eq!(g, 1.0);
        assert!(c < 1e-5);
        let (g2, c2) = chatmix_gains(1.0);
        assert!(g2 < 1e-5);
        assert_eq!(c2, 1.0);
    }

    #[test]
    fn noise_gate_closes_below_threshold() {
        let mut gate = NoiseGate::new(48000);
        let mut quiet = vec![0.0005_f32; 48000]; // ~ -66 dB
        gate.process_stereo(&mut quiet, true, -35.0);
        let tail_peak = quiet[40000..].iter().map(|x| x.abs()).fold(0.0_f32, f32::max);
        assert!(tail_peak < 0.0001, "expected gated tail, got {tail_peak}");
    }
}
