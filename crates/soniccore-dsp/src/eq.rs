use soniccore_common::{EqBand, EqFilterType};
use std::f64::consts::PI;

#[derive(Debug, Clone, Copy)]
struct BiquadCoeffs {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
}

impl Default for BiquadCoeffs {
    fn default() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
        }
    }
}

impl BiquadCoeffs {
    fn design(filter_type: EqFilterType, freq_hz: f32, q: f32, gain_db: f32, sample_rate: f64) -> Self {
        let fc = (freq_hz as f64).clamp(15.0, sample_rate * 0.48);
        let q = (q as f64).clamp(0.15, 16.0);
        let gain_db = (gain_db as f64).clamp(-24.0, 24.0);

        if matches!(filter_type, EqFilterType::Peak | EqFilterType::LowShelf | EqFilterType::HighShelf)
            && gain_db.abs() < 0.005
        {
            return Self::default();
        }

        let w0 = 2.0 * PI * fc / sample_rate;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let a_lin = 10.0_f64.powf(gain_db / 40.0);

        let (b0, b1, b2, a0, a1, a2) = match filter_type {
            EqFilterType::Peak => {
                let alpha = sin_w0 / (2.0 * q);
                (
                    1.0 + alpha * a_lin,
                    -2.0 * cos_w0,
                    1.0 - alpha * a_lin,
                    1.0 + alpha / a_lin,
                    -2.0 * cos_w0,
                    1.0 - alpha / a_lin,
                )
            }
            EqFilterType::LowShelf => {
                let alpha = sin_w0 / 2.0 * ((a_lin + 1.0 / a_lin) * (1.0 / q - 1.0) + 2.0).max(0.0001).sqrt();
                let two_sqrt_a_alpha = 2.0 * a_lin.sqrt() * alpha;
                (
                    a_lin * ((a_lin + 1.0) - (a_lin - 1.0) * cos_w0 + two_sqrt_a_alpha),
                    2.0 * a_lin * ((a_lin - 1.0) - (a_lin + 1.0) * cos_w0),
                    a_lin * ((a_lin + 1.0) - (a_lin - 1.0) * cos_w0 - two_sqrt_a_alpha),
                    (a_lin + 1.0) + (a_lin - 1.0) * cos_w0 + two_sqrt_a_alpha,
                    -2.0 * ((a_lin - 1.0) + (a_lin + 1.0) * cos_w0),
                    (a_lin + 1.0) + (a_lin - 1.0) * cos_w0 - two_sqrt_a_alpha,
                )
            }
            EqFilterType::HighShelf => {
                let alpha = sin_w0 / 2.0 * ((a_lin + 1.0 / a_lin) * (1.0 / q - 1.0) + 2.0).max(0.0001).sqrt();
                let two_sqrt_a_alpha = 2.0 * a_lin.sqrt() * alpha;
                (
                    a_lin * ((a_lin + 1.0) + (a_lin - 1.0) * cos_w0 + two_sqrt_a_alpha),
                    -2.0 * a_lin * ((a_lin - 1.0) + (a_lin + 1.0) * cos_w0),
                    a_lin * ((a_lin + 1.0) + (a_lin - 1.0) * cos_w0 - two_sqrt_a_alpha),
                    (a_lin + 1.0) - (a_lin - 1.0) * cos_w0 + two_sqrt_a_alpha,
                    2.0 * ((a_lin - 1.0) - (a_lin + 1.0) * cos_w0),
                    (a_lin + 1.0) - (a_lin - 1.0) * cos_w0 - two_sqrt_a_alpha,
                )
            }
            EqFilterType::LowPass => {
                let alpha = sin_w0 / (2.0 * q);
                (
                    (1.0 - cos_w0) * 0.5,
                    1.0 - cos_w0,
                    (1.0 - cos_w0) * 0.5,
                    1.0 + alpha,
                    -2.0 * cos_w0,
                    1.0 - alpha,
                )
            }
            EqFilterType::HighPass => {
                let alpha = sin_w0 / (2.0 * q);
                (
                    (1.0 + cos_w0) * 0.5,
                    -(1.0 + cos_w0),
                    (1.0 + cos_w0) * 0.5,
                    1.0 + alpha,
                    -2.0 * cos_w0,
                    1.0 - alpha,
                )
            }
        };

        let inv_a0 = 1.0 / a0;
        Self {
            b0: b0 * inv_a0,
            b1: b1 * inv_a0,
            b2: b2 * inv_a0,
            a1: a1 * inv_a0,
            a2: a2 * inv_a0,
        }
    }

    #[inline]
    fn magnitude_sq(&self, w: f64) -> f64 {
        let cos1 = w.cos();
        let sin1 = w.sin();
        let cos2 = (2.0 * w).cos();
        let sin2 = (2.0 * w).sin();

        let num_re = self.b0 + self.b1 * cos1 + self.b2 * cos2;
        let num_im = -self.b1 * sin1 - self.b2 * sin2;
        let den_re = 1.0 + self.a1 * cos1 + self.a2 * cos2;
        let den_im = -self.a1 * sin1 - self.a2 * sin2;

        let num_sq = num_re * num_re + num_im * num_im;
        let den_sq = (den_re * den_re + den_im * den_im).max(1e-24);
        num_sq / den_sq
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct BiquadState {
    z1: f64,
    z2: f64,
}

impl BiquadState {
    #[inline]
    fn process(&mut self, x: f64, c: &BiquadCoeffs) -> f64 {
        let y = c.b0 * x + self.z1;
        let mut nz1 = c.b1 * x - c.a1 * y + self.z2;
        let mut nz2 = c.b2 * x - c.a2 * y;
        // Flush denormals
        if nz1.abs() < 1e-18 {
            nz1 = 0.0;
        }
        if nz2.abs() < 1e-18 {
            nz2 = 0.0;
        }
        self.z1 = nz1;
        self.z2 = nz2;
        y
    }
}

pub const MAX_EQ_BANDS: usize = 10;
pub const TOTAL_FILTERS: usize = MAX_EQ_BANDS + 3; // 10 parametric + 3 macro (Bass, Voice, Treble)
pub const MAX_CHANNELS: usize = 8;

pub struct ParametricEqBank {
    sample_rate: f64,
    coeffs: [BiquadCoeffs; TOTAL_FILTERS],
    states: [[BiquadState; MAX_CHANNELS]; TOTAL_FILTERS],
    enabled: bool,
}

impl ParametricEqBank {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate: sample_rate.max(8000) as f64,
            coeffs: [BiquadCoeffs::default(); TOTAL_FILTERS],
            states: [[BiquadState::default(); MAX_CHANNELS]; TOTAL_FILTERS],
            enabled: true,
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: u32) {
        let sr = sample_rate.max(8000) as f64;
        if (self.sample_rate - sr).abs() > 1.0 {
            self.sample_rate = sr;
            self.reset_state();
        }
    }

    pub fn reset_state(&mut self) {
        self.states = [[BiquadState::default(); MAX_CHANNELS]; TOTAL_FILTERS];
    }

    pub fn configure(
        &mut self,
        enabled: bool,
        bands: &[EqBand],
        macro_bass_db: f32,
        macro_voice_db: f32,
        macro_treble_db: f32,
    ) {
        self.enabled = enabled;
        for i in 0..MAX_EQ_BANDS {
            if let Some(b) = bands.get(i) {
                if b.enabled {
                    self.coeffs[i] =
                        BiquadCoeffs::design(b.filter_type, b.freq_hz, b.q, b.gain_db, self.sample_rate);
                } else {
                    self.coeffs[i] = BiquadCoeffs::default();
                }
            } else {
                self.coeffs[i] = BiquadCoeffs::default();
            }
        }
        // Macro tone shelves matching Sonar's Bass / Voice / Treble sliders
        self.coeffs[MAX_EQ_BANDS] =
            BiquadCoeffs::design(EqFilterType::LowShelf, 90.0, 0.71, macro_bass_db, self.sample_rate);
        self.coeffs[MAX_EQ_BANDS + 1] =
            BiquadCoeffs::design(EqFilterType::Peak, 1400.0, 0.80, macro_voice_db, self.sample_rate);
        self.coeffs[MAX_EQ_BANDS + 2] =
            BiquadCoeffs::design(EqFilterType::HighShelf, 6500.0, 0.71, macro_treble_db, self.sample_rate);
    }

    pub fn process_interleaved(&mut self, buffer: &mut [f32], channels: usize) {
        if !self.enabled || channels == 0 || channels > MAX_CHANNELS {
            return;
        }
        for frame in buffer.chunks_exact_mut(channels) {
            for (ch, sample) in frame.iter_mut().enumerate() {
                let mut x = *sample as f64;
                for f in 0..TOTAL_FILTERS {
                    x = self.states[f][ch].process(x, &self.coeffs[f]);
                }
                *sample = x as f32;
            }
        }
    }

    pub fn magnitude_db_at(
        enabled: bool,
        bands: &[EqBand],
        macro_bass_db: f32,
        macro_voice_db: f32,
        macro_treble_db: f32,
        freq_hz: f32,
        sample_rate: f32,
    ) -> f32 {
        if !enabled {
            return 0.0;
        }
        let sr = sample_rate.max(44100.0) as f64;
        let w = 2.0 * PI * (freq_hz as f64) / sr;
        let mut mag_sq = 1.0_f64;

        for b in bands.iter().take(MAX_EQ_BANDS) {
            if b.enabled {
                let c = BiquadCoeffs::design(b.filter_type, b.freq_hz, b.q, b.gain_db, sr);
                mag_sq *= c.magnitude_sq(w);
            }
        }
        mag_sq *= BiquadCoeffs::design(EqFilterType::LowShelf, 90.0, 0.71, macro_bass_db, sr).magnitude_sq(w);
        mag_sq *= BiquadCoeffs::design(EqFilterType::Peak, 1400.0, 0.80, macro_voice_db, sr).magnitude_sq(w);
        mag_sq *= BiquadCoeffs::design(EqFilterType::HighShelf, 6500.0, 0.71, macro_treble_db, sr).magnitude_sq(w);

        (10.0 * mag_sq.max(1e-12).log10()) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use soniccore_common::presets::default_eq_bands_flat;

    #[test]
    fn eq_boosts_target_frequency_accurately() {
        let mut bands = default_eq_bands_flat();
        bands[5].freq_hz = 1000.0;
        bands[5].gain_db = 6.0;
        bands[5].q = 1.41;

        let db_at_1k = ParametricEqBank::magnitude_db_at(true, &bands, 0.0, 0.0, 0.0, 1000.0, 48000.0);
        assert!((db_at_1k - 6.0).abs() < 0.15, "got {db_at_1k}");

        let mut eq = ParametricEqBank::new(48000);
        eq.configure(true, &bands, 0.0, 0.0, 0.0);

        let mut buf = vec![0.0_f32; 4800 * 2];
        for i in 0..4800 {
            let s = 0.25 * (2.0 * std::f32::consts::PI * 1000.0 * (i as f32) / 48000.0).sin();
            buf[i * 2] = s;
            buf[i * 2 + 1] = s;
        }
        eq.process_interleaved(&mut buf, 2);

        let tail_rms = (buf[4800..].iter().map(|x| x * x).sum::<f32>() / (buf.len() / 2) as f32).sqrt();
        let expected_rms = (0.25 / std::f32::consts::SQRT_2) * 10.0_f32.powf(6.0 / 20.0);
        assert!((tail_rms - expected_rms).abs() < 0.02, "rms={tail_rms} vs {expected_rms}");
    }
}
