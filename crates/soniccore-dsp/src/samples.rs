use soniccore_common::{ChannelId, MicTestState};
use std::f64::consts::PI;

pub struct TestSampleGenerator {
    phase: f64,
    noise_lfsr: u32,
    sample_id: Option<(ChannelId, String)>,
}

impl Default for TestSampleGenerator {
    fn default() -> Self {
        Self::new()
    }
}

impl TestSampleGenerator {
    pub fn new() -> Self {
        Self {
            phase: 0.0,
            noise_lfsr: 0x1357_9BDF,
            sample_id: None,
        }
    }

    pub fn set_active(&mut self, active: Option<(ChannelId, String)>) {
        self.sample_id = active;
        self.phase = 0.0;
    }

    pub fn active(&self) -> Option<(ChannelId, &str)> {
        self.sample_id.as_ref().map(|(c, s)| (*c, s.as_str()))
    }

    #[inline]
    fn next_noise_from(lfsr: &mut u32) -> f32 {
        let mut x = *lfsr;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        *lfsr = x;
        ((x & 0xFFFF) as f32 / 32768.0) - 1.0
    }

    /// Generates an interleaved 7.1 (8ch) or 2ch test buffer into `out` (zeroing first, or adding).
    pub fn render_channel_test(
        &mut self,
        channel: ChannelId,
        out: &mut [f32],
        channels: usize,
        sample_rate: u32,
    ) {
        let Some((target_ch, ref id)) = self.sample_id else {
            return;
        };
        if target_ch != channel || channels == 0 {
            return;
        }
        let id = id.as_str();
        let sr = sample_rate.max(8000) as f64;
        let frames = out.len() / channels;
        let lfsr = &mut self.noise_lfsr;

        for f in 0..frames {
            let t = self.phase;
            self.phase += 1.0 / sr;
            if self.phase > 16.0 {
                self.phase -= 16.0;
            }

            let mut s8 = [0.0_f32; 8];
            match id {
                // Orbiting footsteps & distant tactical impulse (tests 7.1 + EQ + Spatial)
                "game_fps" => {
                    let step_period = 0.42_f64;
                    let step_t = t % step_period;
                    let env = (-step_t * 32.0).exp() as f32;
                    let thump = (2.0 * PI * 145.0 * step_t).sin() as f32 * 0.35;
                    let grit = Self::next_noise_from(lfsr) * 0.45 * ((-step_t * 55.0).exp() as f32);
                    let high_snap = (2.0 * PI * 3200.0 * step_t).sin() as f32 * 0.25 * ((-step_t * 85.0).exp() as f32);
                    let sig = (thump + grit + high_snap) * env;

                    // Orbit around 7.1 speakers every 4 seconds
                    let angle = (t / 4.0) * 2.0 * std::f64::consts::PI;
                    Self::pan_71(&mut s8, angle as f32, sig);
                }
                // 7.1 surround sweep & warm sub drone
                "game_spatial" => {
                    let angle = (t * 0.65) * 2.0 * std::f64::consts::PI;
                    let chord = ((2.0 * PI * 220.0 * t).sin()
                        + 0.6 * (2.0 * PI * 330.0 * t).sin()
                        + 0.4 * (2.0 * PI * 440.0 * t).sin()) as f32
                        * 0.14;
                    let pulse = (0.5 + 0.5 * (2.0 * PI * 2.0 * t).sin()) as f32;
                    Self::pan_71(&mut s8, angle as f32, chord * pulse);
                    s8[3] = (2.0 * PI * 55.0 * t).sin() as f32 * 0.15; // LFE
                }
                // Cinematic low-end rumble + bright chime
                "game_cinema" => {
                    let sub = (2.0 * PI * 52.0 * t).sin() as f32 * 0.28;
                    let mid = (2.0 * PI * 196.0 * t).sin() as f32 * 0.16;
                    let air = (2.0 * PI * 3920.0 * t).sin() as f32 * 0.08 * ((t * 1.5).sin().abs() as f32);
                    s8[0] = (sub + mid + air) * 0.8;
                    s8[1] = (sub + mid - air * 0.5) * 0.8;
                    s8[2] = mid * 0.5;
                    s8[3] = sub;
                    s8[4] = mid * 0.4;
                    s8[5] = mid * 0.4;
                }
                // Punchy music synth groove
                "game_music" | "media_music" => {
                    let beat = t % 0.5;
                    let kick_f = 50.0 + 110.0 * (-beat * 26.0).exp();
                    let kick = (2.0 * PI * kick_f * beat).sin() as f32 * (-beat * 9.0).exp() as f32 * 0.45;
                    let hat_t = (t + 0.25) % 0.25;
                    let hat = Self::next_noise_from(lfsr) * (-hat_t * 60.0).exp() as f32 * 0.14;
                    let pad = ((2.0 * PI * 261.63 * t).sin()
                        + 0.7 * (2.0 * PI * 329.63 * t).sin()
                        + 0.5 * (2.0 * PI * 392.0 * t).sin()) as f32
                        * 0.10;
                    s8[0] = kick + pad + hat * 0.8;
                    s8[1] = kick + pad + hat * 1.0;
                }
                // Formant-like synthetic speech + fan/keyboard noise (tests Chat AI Denoise & Gate!)
                "chat_voice_clean" | "chat_voice_noisy" => {
                    let word_gate = if (t % 1.8) < 1.25 { 1.0_f32 } else { 0.0 };
                    let f0 = 135.0 + 22.0 * (2.0 * PI * 2.2 * t).sin();
                    let glottal = ((2.0 * PI * f0 * t).sin()
                        + 0.55 * (2.0 * PI * f0 * 2.0 * t).sin()
                        + 0.35 * (2.0 * PI * f0 * 3.0 * t).sin()
                        + 0.25 * (2.0 * PI * 680.0 * t).sin()
                        + 0.18 * (2.0 * PI * 1450.0 * t).sin()) as f32
                        * 0.18
                        * word_gate;

                    let noise = if id == "chat_voice_noisy" {
                        let fan = Self::next_noise_from(lfsr) * 0.045;
                        let key_t = t % 0.35;
                        let key_click = if key_t < 0.008 {
                            Self::next_noise_from(lfsr) * 0.28
                        } else {
                            0.0
                        };
                        fan + key_click
                    } else {
                        0.0
                    };
                    let mono = glottal + noise;
                    s8[0] = mono;
                    s8[1] = mono;
                }
                _ => {
                    let tone = (2.0 * PI * 440.0 * t).sin() as f32 * 0.18;
                    s8[0] = tone;
                    s8[1] = tone;
                }
            }

            let dst = &mut out[f * channels..(f + 1) * channels];
            if channels == 2 {
                let l = s8[0] + s8[2] * 0.7 + s8[3] * 0.5 + (s8[4] + s8[6]) * 0.6;
                let r = s8[1] + s8[2] * 0.7 + s8[3] * 0.5 + (s8[5] + s8[7]) * 0.6;
                dst[0] += l;
                dst[1] += r;
            } else {
                for c in 0..channels.min(8) {
                    dst[c] += s8[c];
                }
            }
        }
    }

    fn pan_71(s8: &mut [f32; 8], angle_rad: f32, val: f32) {
        // 0=FL(-30), 1=FR(+30), 7=SR(+95), 5=BR(+145), 4=BL(-145), 6=SL(-95)
        let speakers = [
            (0usize, -30.0_f32.to_radians()),
            (1, 30.0_f32.to_radians()),
            (7, 95.0_f32.to_radians()),
            (5, 145.0_f32.to_radians()),
            (4, -145.0_f32.to_radians()),
            (6, -95.0_f32.to_radians()),
        ];
        let mut weights = [0.0_f32; 6];
        let mut sum_sq = 0.0_f32;
        for (i, &(_, sp_a)) in speakers.iter().enumerate() {
            let diff = (angle_rad - sp_a).cos();
            let w = diff.max(0.0).powf(2.0);
            weights[i] = w;
            sum_sq += w * w;
        }
        let norm = if sum_sq > 1e-6 { 1.0 / sum_sq.sqrt() } else { 0.0 };
        for (i, &(slot, _)) in speakers.iter().enumerate() {
            s8[slot] += val * weights[i] * norm;
        }
    }
}

/// Records up to 12 seconds of processed stereo Mic audio and plays it back for testing
pub struct MicLoopbackRecorder {
    sample_rate: u32,
    buffer: Vec<f32>,
    play_pos: usize,
    pub state: MicTestState,
}

impl MicLoopbackRecorder {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate,
            buffer: Vec::with_capacity(48000 * 2 * 12),
            play_pos: 0,
            state: MicTestState::Idle,
        }
    }

    pub fn set_sample_rate(&mut self, sr: u32) {
        if self.sample_rate != sr {
            self.sample_rate = sr;
            self.buffer.clear();
            self.play_pos = 0;
            self.state = MicTestState::Idle;
        }
    }

    pub fn start_recording(&mut self) {
        self.buffer.clear();
        self.play_pos = 0;
        self.state = MicTestState::Recording;
    }

    pub fn start_playback(&mut self) {
        if !self.buffer.is_empty() {
            self.play_pos = 0;
            self.state = MicTestState::Playing;
        } else {
            self.state = MicTestState::Idle;
        }
    }

    pub fn stop(&mut self) {
        self.state = MicTestState::Idle;
    }

    pub fn feed_mic_stereo(&mut self, stereo: &[f32]) {
        if self.state != MicTestState::Recording {
            return;
        }
        let max_len = self.sample_rate as usize * 2 * 12;
        let avail = max_len.saturating_sub(self.buffer.len());
        let n = avail.min(stereo.len());
        self.buffer.extend_from_slice(&stereo[..n]);
        if self.buffer.len() >= max_len {
            self.state = MicTestState::Idle;
        }
    }

    pub fn mix_playback_stereo(&mut self, out_stereo: &mut [f32]) {
        if self.state != MicTestState::Playing || self.buffer.is_empty() {
            return;
        }
        for s in out_stereo.iter_mut() {
            if self.play_pos >= self.buffer.len() {
                self.play_pos = 0;
                self.state = MicTestState::Idle;
                break;
            }
            *s += self.buffer[self.play_pos];
            self.play_pos += 1;
        }
    }
}
