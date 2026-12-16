use crate::denoise::VoiceDenoiser;
use crate::dynamics::{chatmix_gains, linear_to_db, Compressor, NoiseGate, SmartVolume};
use crate::eq::ParametricEqBank;
use crate::resampler::StreamingResampler;
use crate::samples::{MicLoopbackRecorder, TestSampleGenerator};
use crate::spatial::SpatialProcessor;
use soniccore_common::config::SonicCoreConfig;
use soniccore_common::{ChannelId, MicTestState, VirtualEndpoint};
use std::collections::VecDeque;

#[inline]
pub fn perceptual_volume(v: f32) -> f32 {
    let c = v.clamp(0.0, 1.0);
    if c <= 0.0005 {
        0.0
    } else {
        c.powf(1.75)
    }
}

#[derive(Debug, Clone)]
pub struct EngineTelemetrySnapshot {
    pub channel_peaks: [f32; 6],
    pub channel_lufs: [f32; 6],
    pub waveform_chat: Vec<f32>,
    pub waveform_mic: Vec<f32>,
    pub ai_active_engine: String,
    pub onnx_model_info: Option<String>,
    pub onnx_model_bytes: Option<u64>,
    pub auto_gate_computed_db: Option<(ChannelId, f32)>,
    pub test_sample_playing: Option<String>,
    pub mic_loopback_state: MicTestState,
}

struct VirtualPlaybackPipeline {
    eq: ParametricEqBank,
    spatial: SpatialProcessor,
    smart_vol: SmartVolume,
    denoiser: Option<VoiceDenoiser>,
    gate: Option<NoiseGate>,
    compressor: Option<Compressor>,
    out_resampler: StreamingResampler,
    sample_rate: u32,
    channels: usize,
    scratch_in: Vec<f32>,
    scratch_stereo: Vec<f32>,
    out_fifo: VecDeque<f32>,
    gain_smooth: f32,
    cushion_armed: bool,
    last_out: [f32; 2],
    peak_smooth: f32,
    rms_smooth: f32,
}

impl VirtualPlaybackPipeline {
    fn new(id: ChannelId, cfg: &SonicCoreConfig, sample_rate: u32) -> Self {
        let ch_cfg = &cfg.channels[id.index()];
        let is_chat = id == ChannelId::Chat;
        let init_gain = if ch_cfg.muted {
            0.0
        } else {
            perceptual_volume(ch_cfg.volume)
        };
        Self {
            eq: ParametricEqBank::new(sample_rate),
            spatial: SpatialProcessor::new(sample_rate, &ch_cfg.spatial),
            smart_vol: SmartVolume::new(sample_rate),
            denoiser: if is_chat {
                Some(VoiceDenoiser::new_with_custom_onnx(
                    sample_rate,
                    ch_cfg.voice.custom_onnx_model_path.as_deref(),
                ))
            } else {
                None
            },
            gate: if is_chat { Some(NoiseGate::new(sample_rate)) } else { None },
            compressor: if is_chat { Some(Compressor::new(sample_rate)) } else { None },
            out_resampler: StreamingResampler::new(2),
            sample_rate,
            channels: 2,
            scratch_in: Vec::with_capacity(8192),
            scratch_stereo: Vec::with_capacity(4096),
            out_fifo: VecDeque::with_capacity(16384),
            gain_smooth: init_gain,
            cushion_armed: true,
            last_out: [0.0; 2],
            peak_smooth: 0.0,
            rms_smooth: 0.0,
        }
    }

    fn sync_config(&mut self, id: ChannelId, cfg: &SonicCoreConfig, sample_rate: u32, channels: usize) {
        let ch_cfg = &cfg.channels[id.index()];
        if self.sample_rate != sample_rate {
            self.sample_rate = sample_rate;
            self.eq.set_sample_rate(sample_rate);
            self.spatial.set_sample_rate(sample_rate);
            self.smart_vol.set_sample_rate(sample_rate);
            if let Some(d) = &mut self.denoiser {
                d.set_sample_rate(sample_rate);
            }
            if let Some(g) = &mut self.gate {
                g.set_sample_rate(sample_rate);
            }
            if let Some(c) = &mut self.compressor {
                c.set_sample_rate(sample_rate);
            }
        }
        self.channels = channels.clamp(1, 8);
        self.eq.configure(
            ch_cfg.eq_enabled,
            &ch_cfg.eq_bands,
            ch_cfg.macro_bass_db,
            ch_cfg.macro_voice_db,
            ch_cfg.macro_treble_db,
        );
        self.spatial.configure(&ch_cfg.spatial);
    }

    fn process_block(
        &mut self,
        id: ChannelId,
        input: &[f32],
        in_channels: usize,
        in_rate: u32,
        out_rate: u32,
        drift_ratio: f64,
        cfg: &SonicCoreConfig,
        test_gen: &mut TestSampleGenerator,
        target_out_frames: usize,
        waveform_out: Option<&mut Vec<f32>>,
    ) -> Option<f32> {
        let ch_cfg = &cfg.channels[id.index()];
        let ch = in_channels.clamp(1, 8);
        self.sync_config(id, cfg, in_rate, ch);

        self.scratch_in.clear();
        if !input.is_empty() {
            self.scratch_in.extend_from_slice(input);
        } else if test_gen.active().is_some_and(|(c, _)| c == id) {
            // Generate standalone test signal when no external app is playing into this channel
            let gen_frames = ((target_out_frames as f64 * in_rate as f64 / out_rate.max(1) as f64).round() as usize).max(240);
            self.scratch_in.resize(gen_frames * ch, 0.0);
        }

        if self.scratch_in.is_empty() {
            // Drain smoothly or return quickly with decayed meter
            self.peak_smooth *= 0.85;
            self.rms_smooth *= 0.85;
            return None;
        }

        test_gen.render_channel_test(id, &mut self.scratch_in, ch, in_rate);

        let mut newly_calibrated = None;

        if id == ChannelId::Chat {
            // Downmix to stereo first for Chat voice DSP
            self.scratch_stereo.clear();
            for frame in self.scratch_in.chunks_exact(ch) {
                let (l, r) = if ch == 1 { (frame[0], frame[0]) } else { (frame[0], frame[1]) };
                self.scratch_stereo.push(l);
                self.scratch_stereo.push(r);
            }

            if let Some(d) = &mut self.denoiser {
                d.process_stereo_inplace(&mut self.scratch_stereo, &ch_cfg.voice);
            }
            if let Some(w) = waveform_out {
                update_waveform(w, &self.scratch_stereo);
            }
            if let Some(g) = &mut self.gate {
                newly_calibrated =
                    g.process_stereo(&mut self.scratch_stereo, ch_cfg.voice.noise_gate_enabled, ch_cfg.voice.noise_gate_threshold_db);
            }
            if let Some(c) = &mut self.compressor {
                c.process_stereo(&mut self.scratch_stereo, ch_cfg.voice.compressor_enabled, ch_cfg.voice.compressor_level);
            }
            self.eq.process_interleaved(&mut self.scratch_stereo, 2);
            self.smart_vol.process_stereo(&mut self.scratch_stereo, false, 0.0, ch_cfg.gain_db);
        } else {
            // Game / Media / Aux: EQ -> Spatial 7.1 HRTF -> Gain & Smart Volume
            self.eq.process_interleaved(&mut self.scratch_in, ch);
            self.spatial.process_to_stereo(&self.scratch_in, ch, &mut self.scratch_stereo);
            self.smart_vol.process_stereo(
                &mut self.scratch_stereo,
                ch_cfg.smart_volume.enabled,
                ch_cfg.smart_volume.level,
                ch_cfg.gain_db,
            );
        }

        // Apply smoothed perceptual Channel Volume, Mute, and ChatMix (zero zipper clicks)
        let (cm_game, cm_chat) = chatmix_gains(cfg.chat_mix.balance);
        let chatmix_mult = match id {
            ChannelId::Game => cm_game,
            ChannelId::Chat => cm_chat,
            _ => 1.0,
        };
        let target_gain = if ch_cfg.muted {
            0.0
        } else {
            perceptual_volume(ch_cfg.volume) * chatmix_mult
        };
        let ramp_coeff = (-1.0 / (0.004 * in_rate.max(8000) as f32)).exp();

        let mut peak = 0.0_f32;
        let mut sq_sum = 0.0_f64;
        for frame in self.scratch_stereo.chunks_exact_mut(2) {
            self.gain_smooth = ramp_coeff * self.gain_smooth + (1.0 - ramp_coeff) * target_gain;
            frame[0] *= self.gain_smooth;
            frame[1] *= self.gain_smooth;
            let a = frame[0].abs().max(frame[1].abs());
            if a > peak {
                peak = a;
            }
            sq_sum += (frame[0] as f64) * (frame[0] as f64) + (frame[1] as f64) * (frame[1] as f64);
        }
        let rms = (sq_sum / self.scratch_stereo.len().max(1) as f64).sqrt() as f32;
        self.peak_smooth = peak.max(self.peak_smooth * 0.85);
        self.rms_smooth = 0.25 * rms + 0.75 * self.rms_smooth;

        // Pre-pad a 14 ms silence cushion once when starting from settled silence
        // so the channel never runs dry on the very first 10-20 ms Bluetooth burst.
        if self.cushion_armed {
            self.out_resampler.reset();
        }
        let resampled = self.out_resampler.process(
            &self.scratch_stereo,
            in_rate as f64 * drift_ratio,
            out_rate as f64,
        );
        if self.cushion_armed && !resampled.is_empty() {
            let cushion_samples = ((out_rate as usize * 14) / 1000) * 2;
            self.out_fifo.resize(self.out_fifo.len() + cushion_samples, 0.0);
            self.cushion_armed = false;
        }
        for &s in resampled {
            self.out_fifo.push_back(s);
        }

        // Cap internal FIFO latency to max 90 ms while preserving stereo L/R alignment
        let max_fifo_samples = ((out_rate as usize * 2 * 90) / 1000) & !1;
        while self.out_fifo.len() > max_fifo_samples && self.out_fifo.len() >= 2 {
            self.out_fifo.pop_front();
            self.out_fifo.pop_front();
        }

        newly_calibrated
    }

    fn mix_into(&mut self, out_stereo: &mut [f32], _out_rate: u32) {
        for frame in out_stereo.chunks_exact_mut(2) {
            if self.out_fifo.len() >= 2 {
                let l = self.out_fifo.pop_front().unwrap();
                let r = self.out_fifo.pop_front().unwrap();
                self.last_out = [l, r];
                frame[0] += l;
                frame[1] += r;
            } else {
                // Smooth ~2ms exponential decay on stream pause/underrun instead of a hard 0-step click
                self.last_out[0] *= 0.94;
                self.last_out[1] *= 0.94;
                frame[0] += self.last_out[0];
                frame[1] += self.last_out[1];
                if self.last_out[0].abs().max(self.last_out[1].abs()) < 1e-4 {
                    self.last_out = [0.0, 0.0];
                    self.cushion_armed = true;
                }
            }
        }
    }
}

pub struct SonicCoreDspEngine {
    config: SonicCoreConfig,
    play_pipelines: [VirtualPlaybackPipeline; 4], // Game, Chat, Media, Aux
    mic_in_resampler: StreamingResampler,
    mic_denoiser: VoiceDenoiser,
    mic_gate: NoiseGate,
    mic_comp: Compressor,
    mic_eq: ParametricEqBank,
    mic_smart_vol: SmartVolume,
    mic_loopback: MicLoopbackRecorder,
    test_gen: TestSampleGenerator,
    master_gain_smooth: f32,
    mic_gain_smooth: f32,
    master_peak: f32,
    master_rms: f32,
    mic_peak: f32,
    mic_rms: f32,
    waveform_chat: Vec<f32>,
    waveform_mic: Vec<f32>,
    last_auto_gate: Option<(ChannelId, f32)>,
    mic_scratch: Vec<f32>,
}

impl SonicCoreDspEngine {
    pub fn new(config: SonicCoreConfig) -> Self {
        let game = VirtualPlaybackPipeline::new(ChannelId::Game, &config, 96000);
        let chat = VirtualPlaybackPipeline::new(ChannelId::Chat, &config, 48000);
        let media = VirtualPlaybackPipeline::new(ChannelId::Media, &config, 96000);
        let aux = VirtualPlaybackPipeline::new(ChannelId::Aux, &config, 96000);

        let mic_onnx = config.channels[ChannelId::Mic.index()].voice.custom_onnx_model_path.clone();
        let master_cfg = &config.channels[ChannelId::Master.index()];
        let master_init = if master_cfg.muted {
            0.0
        } else {
            perceptual_volume(master_cfg.volume)
        };
        let mic_cfg = &config.channels[ChannelId::Mic.index()];
        let mic_init = if mic_cfg.muted {
            0.0
        } else {
            perceptual_volume(mic_cfg.volume)
        };

        Self {
            play_pipelines: [game, chat, media, aux],
            mic_in_resampler: StreamingResampler::new(2),
            mic_denoiser: VoiceDenoiser::new_with_custom_onnx(48000, mic_onnx.as_deref()),
            mic_gate: NoiseGate::new(48000),
            mic_comp: Compressor::new(48000),
            mic_eq: ParametricEqBank::new(48000),
            mic_smart_vol: SmartVolume::new(48000),
            mic_loopback: MicLoopbackRecorder::new(48000),
            test_gen: TestSampleGenerator::new(),
            master_gain_smooth: master_init,
            mic_gain_smooth: mic_init,
            master_peak: 0.0,
            master_rms: 0.0,
            mic_peak: 0.0,
            mic_rms: 0.0,
            waveform_chat: vec![0.0; 64],
            waveform_mic: vec![0.0; 64],
            last_auto_gate: None,
            mic_scratch: Vec::with_capacity(4096),
            config,
        }
    }

    pub fn update_config(&mut self, cfg: SonicCoreConfig) {
        let chat_onnx = cfg.channels[ChannelId::Chat.index()].voice.custom_onnx_model_path.clone();
        if let Some(d) = &mut self.play_pipelines[VirtualEndpoint::Chat.index()].denoiser {
            d.reload_onnx(chat_onnx.as_deref());
        }
        let mic_onnx = cfg.channels[ChannelId::Mic.index()].voice.custom_onnx_model_path.clone();
        self.mic_denoiser.reload_onnx(mic_onnx.as_deref());
        self.config = cfg;
    }

    pub fn config(&self) -> &SonicCoreConfig {
        &self.config
    }

    pub fn playback_buffered_frames(&self, idx: usize) -> usize {
        self.play_pipelines
            .get(idx)
            .map(|p| p.out_fifo.len() / 2)
            .unwrap_or(0)
    }

    pub fn set_test_sample(&mut self, active: Option<(ChannelId, String)>) {
        self.test_gen.set_active(active);
    }

    pub fn start_mic_recording(&mut self) {
        self.mic_loopback.start_recording();
    }

    pub fn play_mic_recording(&mut self) {
        self.mic_loopback.start_playback();
    }

    pub fn stop_mic_loopback(&mut self) {
        self.mic_loopback.stop();
    }

    pub fn trigger_auto_gate_calibration(&mut self, ch: ChannelId) {
        match ch {
            ChannelId::Chat => {
                if let Some(g) = &mut self.play_pipelines[VirtualEndpoint::Chat.index()].gate {
                    g.start_auto_calibration();
                }
            }
            ChannelId::Mic => {
                self.mic_gate.start_auto_calibration();
            }
            _ => {}
        }
    }

    /// Processes all 4 virtual playback channels (`Game`, `Chat`, `Media`, `Aux`), mixes them with Master
    /// volume & protective limiter into `out_master_stereo` (interleaved 2ch at `out_rate`).
    #[allow(clippy::too_many_arguments)]
    pub fn process_playback_mix(
        &mut self,
        inputs: [&[f32]; 4],
        in_channels: [usize; 4],
        in_rates: [u32; 4],
        drift_ratios: [f64; 4],
        out_rate: u32,
        out_master_stereo: &mut [f32],
    ) {
        out_master_stereo.fill(0.0);
        let target_frames = out_master_stereo.len() / 2;

        // Always ingest decoded channel frames into per-channel out_fifo even if target_frames == 0
        // (e.g. spurious WASAPI wakeup with 0 available space), so packets are never dropped.
        let ids = [ChannelId::Game, ChannelId::Chat, ChannelId::Media, ChannelId::Aux];
        let process_target_hint = target_frames.max((out_rate as usize / 100).max(240));
        for i in 0..4 {
            let wf = if ids[i] == ChannelId::Chat {
                Some(&mut self.waveform_chat)
            } else {
                None
            };
            if let Some(cal) = self.play_pipelines[i].process_block(
                ids[i],
                inputs[i],
                in_channels[i],
                in_rates[i],
                out_rate,
                drift_ratios[i],
                &self.config,
                &mut self.test_gen,
                process_target_hint,
                wf,
            ) {
                self.last_auto_gate = Some((ids[i], cal));
            }
            if target_frames > 0 {
                self.play_pipelines[i].mix_into(out_master_stereo, out_rate);
            }
        }

        if target_frames == 0 {
            return;
        }

        // Mix Mic loopback playback test if active
        self.mic_loopback.mix_playback_stereo(out_master_stereo);

        // Apply Master volume / mute and transparent soft clipper
        let master_cfg = &self.config.channels[ChannelId::Master.index()];
        let target_master = if master_cfg.muted {
            self.master_gain_smooth = 0.0;
            0.0
        } else {
            perceptual_volume(master_cfg.volume)
        };
        let master_ramp = (-1.0 / (0.004 * out_rate.max(8000) as f32)).exp();
        let mut peak = 0.0_f32;
        let mut sq = 0.0_f64;

        for frame in out_master_stereo.chunks_exact_mut(2) {
            self.master_gain_smooth =
                master_ramp * self.master_gain_smooth + (1.0 - master_ramp) * target_master;
            for s in frame.iter_mut() {
                let mut v = *s * self.master_gain_smooth;
                // Smooth soft-saturation above 0.92 to avoid harsh digital clipping
                if v.abs() > 0.92 {
                    let sign = v.signum();
                    let over = v.abs() - 0.92;
                    v = sign * (0.92 + 0.075 * (over / (0.075 + over)));
                }
                *s = v.clamp(-0.995, 0.995);
                peak = peak.max(s.abs());
                sq += (*s as f64) * (*s as f64);
            }
        }

        let rms = (sq / out_master_stereo.len().max(1) as f64).sqrt() as f32;
        self.master_peak = peak.max(self.master_peak * 0.85);
        self.master_rms = 0.25 * rms + 0.75 * self.master_rms;
    }

    /// Processes physical microphone stereo audio into clean virtual Mic stereo output at `out_rate`
    pub fn process_mic_chain(
        &mut self,
        in_stereo: &[f32],
        in_rate: u32,
        out_rate: u32,
        out_stereo: &mut Vec<f32>,
    ) {
        out_stereo.clear();
        if in_stereo.is_empty() {
            self.mic_peak *= 0.85;
            self.mic_rms *= 0.85;
            return;
        }

        let resampled = self.mic_in_resampler.process(in_stereo, in_rate as f64, out_rate as f64);
        self.mic_scratch.clear();
        self.mic_scratch.extend_from_slice(resampled);
        if self.mic_scratch.is_empty() {
            return;
        }

        let mic_cfg = &self.config.channels[ChannelId::Mic.index()];
        self.mic_denoiser.set_sample_rate(out_rate);
        self.mic_gate.set_sample_rate(out_rate);
        self.mic_comp.set_sample_rate(out_rate);
        self.mic_eq.set_sample_rate(out_rate);
        self.mic_smart_vol.set_sample_rate(out_rate);
        self.mic_loopback.set_sample_rate(out_rate);

        self.mic_denoiser.process_stereo_inplace(&mut self.mic_scratch, &mic_cfg.voice);
        update_waveform(&mut self.waveform_mic, &self.mic_scratch);

        if let Some(cal) = self.mic_gate.process_stereo(
            &mut self.mic_scratch,
            mic_cfg.voice.noise_gate_enabled,
            mic_cfg.voice.noise_gate_threshold_db,
        ) {
            self.last_auto_gate = Some((ChannelId::Mic, cal));
        }

        self.mic_comp.process_stereo(
            &mut self.mic_scratch,
            mic_cfg.voice.compressor_enabled,
            mic_cfg.voice.compressor_level,
        );

        self.mic_eq.configure(
            mic_cfg.eq_enabled,
            &mic_cfg.eq_bands,
            mic_cfg.macro_bass_db,
            mic_cfg.macro_voice_db,
            mic_cfg.macro_treble_db,
        );
        self.mic_eq.process_interleaved(&mut self.mic_scratch, 2);

        self.mic_smart_vol.process_stereo(&mut self.mic_scratch, false, 0.0, mic_cfg.gain_db);

        let target_mic_gain = if mic_cfg.muted {
            0.0
        } else {
            perceptual_volume(mic_cfg.volume)
        };
        let mic_ramp = (-1.0 / (0.004 * out_rate.max(8000) as f32)).exp();
        let mut peak = 0.0_f32;
        let mut sq = 0.0_f64;
        for frame in self.mic_scratch.chunks_exact_mut(2) {
            self.mic_gain_smooth =
                mic_ramp * self.mic_gain_smooth + (1.0 - mic_ramp) * target_mic_gain;
            frame[0] *= self.mic_gain_smooth;
            frame[1] *= self.mic_gain_smooth;
            peak = peak.max(frame[0].abs()).max(frame[1].abs());
            sq += (frame[0] as f64) * (frame[0] as f64) + (frame[1] as f64) * (frame[1] as f64);
        }

        let rms = (sq / self.mic_scratch.len().max(1) as f64).sqrt() as f32;
        self.mic_peak = peak.max(self.mic_peak * 0.85);
        self.mic_rms = 0.25 * rms + 0.75 * self.mic_rms;

        self.mic_loopback.feed_mic_stereo(&self.mic_scratch);
        out_stereo.extend_from_slice(&self.mic_scratch);
    }

    pub fn telemetry_snapshot(&mut self) -> EngineTelemetrySnapshot {
        let mut channel_peaks = [0.0_f32; 6];
        let mut channel_lufs = [-90.0_f32; 6];

        channel_peaks[0] = self.master_peak;
        channel_lufs[0] = linear_to_db(self.master_rms);

        for i in 0..4 {
            channel_peaks[i + 1] = self.play_pipelines[i].peak_smooth;
            channel_lufs[i + 1] = linear_to_db(self.play_pipelines[i].rms_smooth);
        }

        channel_peaks[5] = self.mic_peak;
        channel_lufs[5] = linear_to_db(self.mic_rms);

        let auto_gate = self.last_auto_gate.take();
        let test_playing = self.test_gen.active().map(|(_, s)| s.to_string());

        let onnx_meta = self.mic_denoiser.onnx_info();
        EngineTelemetrySnapshot {
            channel_peaks,
            channel_lufs,
            waveform_chat: self.waveform_chat.clone(),
            waveform_mic: self.waveform_mic.clone(),
            ai_active_engine: self.mic_denoiser.active_engine_label.clone(),
            onnx_model_info: onnx_meta.as_ref().map(|(s, _)| s.clone()),
            onnx_model_bytes: onnx_meta.map(|(_, b)| b),
            auto_gate_computed_db: auto_gate,
            test_sample_playing: test_playing,
            mic_loopback_state: self.mic_loopback.state,
        }
    }
}

fn update_waveform(wave: &mut Vec<f32>, stereo: &[f32]) {
    if wave.len() != 64 {
        wave.resize(64, 0.0);
    }
    let mut peak = 0.0_f32;
    for s in stereo {
        let a = s.abs();
        if a > peak {
            peak = a;
        }
    }
    wave.rotate_left(1);
    wave[63] = peak.clamp(0.0, 1.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_mixes_channels_and_applies_master_mute() {
        let mut cfg = SonicCoreConfig::default();
        let mut eng = SonicCoreDspEngine::new(cfg.clone());

        let tone: Vec<f32> = (0..960)
            .map(|i| 0.25 * (2.0 * std::f32::consts::PI * 440.0 * (i as f32) / 48000.0).sin())
            .collect();
        let mut game_stereo = Vec::with_capacity(960 * 2);
        for &s in &tone {
            game_stereo.push(s);
            game_stereo.push(s);
        }

        let mut out = vec![0.0_f32; 960 * 2];
        eng.process_playback_mix(
            [&game_stereo, &[], &[], &[]],
            [2, 2, 2, 2],
            [48000, 48000, 48000, 48000],
            [1.0; 4],
            48000,
            &mut out,
        );
        let peak_unmuted = out.iter().map(|x| x.abs()).fold(0.0_f32, f32::max);
        assert!(peak_unmuted > 0.05, "expected audible output, got {peak_unmuted}");

        cfg.channels[ChannelId::Master.index()].muted = true;
        eng.update_config(cfg);
        eng.process_playback_mix(
            [&game_stereo, &[], &[], &[]],
            [2, 2, 2, 2],
            [48000, 48000, 48000, 48000],
            [1.0; 4],
            48000,
            &mut out,
        );
        let peak_muted = out.iter().map(|x| x.abs()).fold(0.0_f32, f32::max);
        assert!(peak_muted < 1e-6, "expected muted output, got {peak_muted}");
    }

    #[test]
    fn perceptual_volume_matches_windows_taper() {
        assert_eq!(perceptual_volume(0.0), 0.0);
        assert!((perceptual_volume(1.0) - 1.0).abs() < 1e-6);
        let db_17 = 20.0 * perceptual_volume(0.17).log10();
        assert!((db_17 - (-26.9)).abs() < 0.5, "17% taper db was {db_17}");
    }

    #[test]
    fn downsampling_96k_to_48k_tone_stays_continuous_without_clicks() {
        let cfg = SonicCoreConfig::default();
        let mut eng = SonicCoreDspEngine::new(cfg);

        // Pre-feed 16ms at 96kHz into Game, then process 10 blocks checking adjacent-sample continuity
        let mut phase = 0.0_f64;
        let step = 2.0 * std::f64::consts::PI * 440.0 / 96000.0;
        let mut prev_l = 0.0_f32;
        let mut max_step_delta = 0.0_f32;

        for blk in 0..12 {
            let mut in_buf = Vec::with_capacity(960 * 2);
            for _ in 0..960 {
                let s = (0.3 * phase.sin()) as f32;
                phase += step;
                in_buf.push(s);
                in_buf.push(s);
            }
            let mut out = vec![0.0_f32; 480 * 2];
            eng.process_playback_mix(
                [&in_buf, &[], &[], &[]],
                [2, 2, 2, 2],
                [96000, 48000, 96000, 96000],
                [1.0; 4],
                48000,
                &mut out,
            );
            if blk >= 2 {
                for frame in out.chunks_exact(2) {
                    let d = (frame[0] - prev_l).abs();
                    if d > max_step_delta {
                        max_step_delta = d;
                    }
                    prev_l = frame[0];
                }
            } else if let Some(last) = out.chunks_exact(2).last() {
                prev_l = last[0];
            }
        }
        // True 440 Hz @ 48 kHz max delta at peak 0.3 is ~0.017; any >0.08 indicates a click/discontinuity
        assert!(max_step_delta < 0.06, "discontinuity spike detected: {max_step_delta}");
    }

    #[test]
    fn process_playback_mix_with_zero_output_still_queues_input() {
        let cfg = SonicCoreConfig::default();
        let mut eng = SonicCoreDspEngine::new(cfg);
        let in_buf = vec![0.25_f32; 441 * 2];
        let mut empty_out = Vec::<f32>::new();
        eng.process_playback_mix(
            [&[], &[], &[], &in_buf],
            [2, 2, 2, 2],
            [96000, 48000, 96000, 44100],
            [1.0; 4],
            48000,
            &mut empty_out,
        );
        assert!(
            eng.playback_buffered_frames(3) > 400,
            "expected Aux frames queued even when hw_avail == 0, got {}",
            eng.playback_buffered_frames(3)
        );
    }

    #[test]
    fn upsampling_44100_to_48000_aux_tone_stays_continuous_without_clicks() {
        let cfg = SonicCoreConfig::default();
        let mut eng = SonicCoreDspEngine::new(cfg);
        let mut phase = 0.0_f64;
        let step = 2.0 * std::f64::consts::PI * 440.0 / 44100.0;
        let mut prev_l = 0.0_f32;
        let mut max_step_delta = 0.0_f32;

        for blk in 0..16 {
            let mut in_buf = Vec::with_capacity(441 * 2);
            for _ in 0..441 {
                let s = (0.3 * phase.sin()) as f32;
                phase += step;
                in_buf.push(s);
                in_buf.push(s);
            }
            // Simulate occasional 0-frame and 960-frame Bluetooth bursts too
            let out_frames = if blk == 5 { 0 } else if blk == 6 { 960 } else { 480 };
            let mut out = vec![0.0_f32; out_frames * 2];
            eng.process_playback_mix(
                [&[], &[], &[], &in_buf],
                [2, 2, 2, 2],
                [96000, 48000, 96000, 44100],
                [1.0; 4],
                48000,
                &mut out,
            );
            if blk >= 2 && out_frames > 0 {
                for frame in out.chunks_exact(2) {
                    let d = (frame[0] - prev_l).abs();
                    if d > max_step_delta {
                        max_step_delta = d;
                    }
                    prev_l = frame[0];
                }
            } else if let Some(last) = out.chunks_exact(2).last() {
                prev_l = last[0];
            }
        }
        assert!(max_step_delta < 0.06, "44.1->48kHz burst click detected: {max_step_delta}");
    }
}
