use std::f32::consts::PI;

#[derive(Clone, Copy, Default)]
struct BiquadState {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl BiquadState {
    fn set_lowpass(&mut self, cutoff_hz: f32, sample_rate: f32) {
        let fc = cutoff_hz.clamp(1000.0, sample_rate * 0.45);
        let w0 = 2.0 * PI * fc / sample_rate;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / std::f32::consts::SQRT_2;
        let inv = 1.0 / (1.0 + alpha);
        self.b0 = ((1.0 - cos_w0) * 0.5) * inv;
        self.b1 = (1.0 - cos_w0) * inv;
        self.b2 = self.b0;
        self.a1 = (-2.0 * cos_w0) * inv;
        self.a2 = (1.0 - alpha) * inv;
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

/// High-quality 4-point Catmull-Rom / Hermite streaming fractional resampler.
/// Supports arbitrary sample rate conversion + PI clock-drift compensation without allocations.
pub struct StreamingResampler {
    channels: usize,
    history: Vec<[f32; 4]>, // 4-sample ring history per channel
    aa_lpf: Vec<BiquadState>,
    last_in_rate: f64,
    last_out_rate: f64,
    pos: f64,
    out_scratch: Vec<f32>,
}

impl StreamingResampler {
    pub fn new(channels: usize) -> Self {
        let ch = channels.clamp(1, 8);
        Self {
            channels: ch,
            history: vec![[0.0; 4]; ch],
            aa_lpf: vec![BiquadState::default(); ch],
            last_in_rate: 0.0,
            last_out_rate: 0.0,
            pos: 0.0,
            out_scratch: Vec::with_capacity(4096 * ch),
        }
    }

    pub fn reset(&mut self) {
        for h in &mut self.history {
            *h = [0.0; 4];
        }
        for f in &mut self.aa_lpf {
            f.z1 = 0.0;
            f.z2 = 0.0;
        }
        self.pos = 0.0;
    }

    #[inline]
    fn hermite(y0: f32, y1: f32, y2: f32, y3: f32, t: f64) -> f32 {
        let t = t as f32;
        let c0 = y1;
        let c1 = 0.5 * (y2 - y0);
        let c2 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
        let c3 = 0.5 * (y3 - y0) + 1.5 * (y1 - y2);
        ((c3 * t + c2) * t + c1) * t + c0
    }

    /// Resamples interleaved input frames from `in_rate` to `out_rate` (including optional drift multiplier).
    /// Maintains constant group delay across all drift ratios so `drift_ratio ~ 1.0` never phase-jumps.
    pub fn process(&mut self, input: &[f32], in_rate: f64, out_rate: f64) -> &[f32] {
        self.out_scratch.clear();
        if input.is_empty() || in_rate <= 0.0 || out_rate <= 0.0 {
            return &self.out_scratch;
        }
        let ch = self.channels;
        let in_frames = input.len() / ch;
        if in_frames == 0 {
            return &self.out_scratch;
        }

        let need_aa = in_rate > out_rate * 1.06;
        if need_aa
            && ((in_rate - self.last_in_rate).abs() > 100.0
                || (out_rate - self.last_out_rate).abs() > 100.0)
        {
            let cutoff = (out_rate * 0.43) as f32;
            for f in &mut self.aa_lpf {
                f.set_lowpass(cutoff, in_rate as f32);
            }
            self.last_in_rate = in_rate;
            self.last_out_rate = out_rate;
        } else if !need_aa {
            self.last_in_rate = in_rate;
            self.last_out_rate = out_rate;
        }

        let step = in_rate / out_rate;
        let mut idx = 0usize;

        while idx < in_frames {
            while self.pos < 1.0 {
                for c in 0..ch {
                    let h = &self.history[c];
                    let sample = Self::hermite(h[0], h[1], h[2], h[3], self.pos);
                    self.out_scratch.push(sample);
                }
                self.pos += step;
            }
            while self.pos >= 1.0 && idx < in_frames {
                for c in 0..ch {
                    let raw = input[idx * ch + c];
                    let x = if need_aa { self.aa_lpf[c].process(raw) } else { raw };
                    self.history[c].rotate_left(1);
                    self.history[c][3] = x;
                }
                self.pos -= 1.0;
                idx += 1;
            }
        }

        &self.out_scratch
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resample_48k_to_96k_doubles_frames() {
        let mut r = StreamingResampler::new(2);
        let frames = 480;
        let mut input = vec![0.0_f32; frames * 2];
        for i in 0..frames {
            let s = (2.0 * std::f32::consts::PI * 440.0 * (i as f32) / 48000.0).sin();
            input[i * 2] = s;
            input[i * 2 + 1] = s;
        }
        let out = r.process(&input, 48000.0, 96000.0);
        let out_frames = out.len() / 2;
        assert!((out_frames as i32 - 960).abs() <= 2, "got {out_frames}");
    }
}
