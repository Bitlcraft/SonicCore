use crate::{ChannelId, EqBand, EqFilterType, SpatialConfig, SpatialMode, SpatialSpeaker, SmartVolumeConfig, VoiceDspConfig, AiDenoiseEngine};
use serde::{Deserialize, Serialize};

pub const BAND_COLORS: [[u8; 3]; 10] = [
    [139, 92, 246],  // 32 Hz - Violet
    [99, 102, 241],  // 64 Hz - Indigo
    [59, 130, 246],  // 125 Hz - Blue
    [236, 72, 153],  // 250 Hz - Pink
    [244, 63, 94],   // 500 Hz - Rose
    [249, 115, 22],  // 1 kHz - Orange
    [234, 179, 8],   // 2 kHz - Amber
    [34, 197, 94],   // 4 kHz - Green
    [20, 184, 166],  // 8 kHz - Teal
    [56, 189, 248],  // 16 kHz - Cyan
];

pub const DEFAULT_EQ_FREQS: [f32; 10] = [
    32.0, 64.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioPreset {
    pub id: String,
    pub name: String,
    pub channel: ChannelId,
    pub builtin: bool,
    pub description: String,
    pub eq_enabled: bool,
    pub eq_bands: Vec<EqBand>,
    pub macro_bass_db: f32,
    pub macro_voice_db: f32,
    pub macro_treble_db: f32,
    pub gain_db: f32,
    pub spatial: Option<SpatialConfig>,
    pub smart_volume: Option<SmartVolumeConfig>,
    pub voice: Option<VoiceDspConfig>,
}

pub fn default_eq_bands_flat() -> Vec<EqBand> {
    DEFAULT_EQ_FREQS
        .iter()
        .enumerate()
        .map(|(i, &freq)| EqBand {
            enabled: true,
            freq_hz: freq,
            gain_db: 0.0,
            q: if i == 0 || i == 9 { 0.71 } else { 1.41 },
            filter_type: if i == 0 {
                EqFilterType::LowShelf
            } else if i == 9 {
                EqFilterType::HighShelf
            } else {
                EqFilterType::Peak
            },
            color_rgb: BAND_COLORS[i],
        })
        .collect()
}

pub fn bands_from_gains(gains: [f32; 10]) -> Vec<EqBand> {
    let mut bands = default_eq_bands_flat();
    for (b, g) in bands.iter_mut().zip(gains.iter()) {
        b.gain_db = *g;
    }
    bands
}

pub fn default_spatial_speakers() -> Vec<SpatialSpeaker> {
    vec![
        SpatialSpeaker { label: "C".into(), angle_deg: 0.0, distance: 1.0, gain_db: 0.0 },
        SpatialSpeaker { label: "R".into(), angle_deg: 30.0, distance: 1.0, gain_db: 0.0 },
        SpatialSpeaker { label: "SR".into(), angle_deg: 95.0, distance: 1.0, gain_db: 0.0 },
        SpatialSpeaker { label: "BR".into(), angle_deg: 145.0, distance: 1.0, gain_db: 0.0 },
        SpatialSpeaker { label: "LFE".into(), angle_deg: 0.0, distance: 1.0, gain_db: 0.0 },
        SpatialSpeaker { label: "BL".into(), angle_deg: -145.0, distance: 1.0, gain_db: 0.0 },
        SpatialSpeaker { label: "SL".into(), angle_deg: -95.0, distance: 1.0, gain_db: 0.0 },
        SpatialSpeaker { label: "L".into(), angle_deg: -30.0, distance: 1.0, gain_db: 0.0 },
    ]
}

pub fn default_spatial_config() -> SpatialConfig {
    SpatialConfig {
        enabled: false,
        mode: SpatialMode::Headphones,
        performance_immersion: 0.45,
        distance: 100.0,
        speakers: default_spatial_speakers(),
    }
}

pub fn default_voice_config(for_mic: bool) -> VoiceDspConfig {
    VoiceDspConfig {
        ai_noise_cancel_enabled: true,
        ai_noise_cancel_strength: if for_mic { 0.85 } else { 0.75 },
        ai_engine: AiDenoiseEngine::HybridAuto,
        nr_background_enabled: false,
        nr_background_level: if for_mic { 0.90 } else { 0.75 },
        nr_impact_enabled: false,
        nr_impact_level: if for_mic { 0.35 } else { 0.75 },
        noise_gate_enabled: false,
        noise_gate_threshold_db: if for_mic { -52.0 } else { -40.0 },
        noise_gate_auto: false,
        compressor_enabled: true,
        compressor_level: if for_mic { 0.65 } else { 0.80 },
        custom_onnx_model_path: None,
    }
}

pub fn builtin_presets() -> Vec<AudioPreset> {
    vec![
        // GAME presets
        AudioPreset {
            id: "game_custom".into(),
            name: "Custom".into(),
            channel: ChannelId::Game,
            builtin: true,
            description: "Neutral baseline profile for Game channel".into(),
            eq_enabled: true,
            eq_bands: default_eq_bands_flat(),
            macro_bass_db: 0.0,
            macro_voice_db: 0.0,
            macro_treble_db: 0.0,
            gain_db: 0.0,
            spatial: Some(default_spatial_config()),
            smart_volume: Some(SmartVolumeConfig { enabled: false, level: 0.0 }),
            voice: None,
        },
        AudioPreset {
            id: "game_fps_footsteps".into(),
            name: "FPS Footsteps (CS2 / Valorant)".into(),
            channel: ChannelId::Game,
            builtin: true,
            description: "Cuts muddy sub-bass explosions and boosts 2–6 kHz footsteps".into(),
            eq_enabled: true,
            eq_bands: bands_from_gains([-4.5, -3.0, -1.5, 0.0, 1.0, 2.5, 4.5, 5.5, 3.0, 1.5]),
            macro_bass_db: -2.0,
            macro_voice_db: 1.5,
            macro_treble_db: 2.5,
            gain_db: 1.5,
            spatial: Some(SpatialConfig {
                enabled: true,
                mode: SpatialMode::Headphones,
                performance_immersion: 0.10,
                distance: 85.0,
                speakers: default_spatial_speakers(),
            }),
            smart_volume: Some(SmartVolumeConfig { enabled: true, level: 0.35 }),
            voice: None,
        },
        AudioPreset {
            id: "game_warzone_apex".into(),
            name: "Battle Royale Clarity".into(),
            channel: ChannelId::Game,
            builtin: true,
            description: "Highlights distant gunshots, reloads, and positional cues".into(),
            eq_enabled: true,
            eq_bands: bands_from_gains([-3.5, -2.0, -1.0, 0.5, 1.5, 3.0, 4.0, 4.5, 3.5, 2.0]),
            macro_bass_db: -1.5,
            macro_voice_db: 2.0,
            macro_treble_db: 2.0,
            gain_db: 2.0,
            spatial: Some(SpatialConfig {
                enabled: true,
                mode: SpatialMode::Headphones,
                performance_immersion: 0.25,
                distance: 95.0,
                speakers: default_spatial_speakers(),
            }),
            smart_volume: Some(SmartVolumeConfig { enabled: true, level: 0.45 }),
            voice: None,
        },
        AudioPreset {
            id: "game_immersion_rpg".into(),
            name: "RPG & Cinema Immersion".into(),
            channel: ChannelId::Game,
            builtin: true,
            description: "Wide 7.1 virtual stage with deep cinematic bass and lush highs".into(),
            eq_enabled: true,
            eq_bands: bands_from_gains([4.5, 3.5, 1.5, 0.0, -0.5, 0.5, 1.5, 2.5, 3.5, 3.0]),
            macro_bass_db: 3.0,
            macro_voice_db: 1.0,
            macro_treble_db: 2.0,
            gain_db: 0.0,
            spatial: Some(SpatialConfig {
                enabled: true,
                mode: SpatialMode::Headphones,
                performance_immersion: 0.85,
                distance: 100.0,
                speakers: default_spatial_speakers(),
            }),
            smart_volume: Some(SmartVolumeConfig { enabled: false, level: 0.2 }),
            voice: None,
        },
        // CHAT presets
        AudioPreset {
            id: "chat_custom".into(),
            name: "Custom".into(),
            channel: ChannelId::Chat,
            builtin: true,
            description: "Clear teammate voice baseline".into(),
            eq_enabled: true,
            eq_bands: default_eq_bands_flat(),
            macro_bass_db: 0.0,
            macro_voice_db: 0.0,
            macro_treble_db: 0.0,
            gain_db: 0.0,
            spatial: None,
            smart_volume: None,
            voice: Some(default_voice_config(false)),
        },
        AudioPreset {
            id: "chat_crisp_comms".into(),
            name: "Crisp Team Comms".into(),
            channel: ChannelId::Chat,
            builtin: true,
            description: "Rolls off low rumble and brings voice presence forward".into(),
            eq_enabled: true,
            eq_bands: bands_from_gains([-8.0, -5.0, -1.5, 1.0, 2.0, 3.0, 3.5, 2.5, 1.0, 0.0]),
            macro_bass_db: 0.0,
            macro_voice_db: 0.0,
            macro_treble_db: 0.0,
            gain_db: 0.0,
            spatial: None,
            smart_volume: None,
            voice: Some(VoiceDspConfig {
                ai_noise_cancel_enabled: true,
                ai_noise_cancel_strength: 0.85,
                ai_engine: AiDenoiseEngine::HybridAuto,
                nr_background_enabled: true,
                nr_background_level: 0.65,
                nr_impact_enabled: true,
                nr_impact_level: 0.70,
                noise_gate_enabled: true,
                noise_gate_threshold_db: -48.0,
                noise_gate_auto: true,
                compressor_enabled: true,
                compressor_level: 0.85,
                custom_onnx_model_path: None,
            }),
        },
        // MEDIA presets
        AudioPreset {
            id: "media_custom".into(),
            name: "Custom".into(),
            channel: ChannelId::Media,
            builtin: true,
            description: "Clean neutral playback for music & video".into(),
            eq_enabled: true,
            eq_bands: default_eq_bands_flat(),
            macro_bass_db: 0.0,
            macro_voice_db: 0.0,
            macro_treble_db: 0.0,
            gain_db: 0.0,
            spatial: Some(default_spatial_config()),
            smart_volume: Some(SmartVolumeConfig { enabled: false, level: 0.0 }),
            voice: None,
        },
        AudioPreset {
            id: "media_music_punch".into(),
            name: "Music V-Shape Punch".into(),
            channel: ChannelId::Media,
            builtin: true,
            description: "Warm sub-bass and sparkling treble detail".into(),
            eq_enabled: true,
            eq_bands: bands_from_gains([4.0, 3.5, 2.0, -0.5, -1.0, 0.0, 1.5, 3.0, 4.0, 3.0]),
            macro_bass_db: 2.0,
            macro_voice_db: 0.0,
            macro_treble_db: 2.0,
            gain_db: 0.0,
            spatial: Some(default_spatial_config()),
            smart_volume: Some(SmartVolumeConfig { enabled: false, level: 0.0 }),
            voice: None,
        },
        AudioPreset {
            id: "media_cinema".into(),
            name: "Movie Theater".into(),
            channel: ChannelId::Media,
            builtin: true,
            description: "Wide room spatialization and dialogue clarity".into(),
            eq_enabled: true,
            eq_bands: bands_from_gains([3.5, 2.5, 1.0, 0.5, 1.0, 2.0, 2.0, 1.5, 2.0, 1.5]),
            macro_bass_db: 2.0,
            macro_voice_db: 2.0,
            macro_treble_db: 1.0,
            gain_db: 1.0,
            spatial: Some(SpatialConfig {
                enabled: true,
                mode: SpatialMode::Headphones,
                performance_immersion: 0.90,
                distance: 100.0,
                speakers: default_spatial_speakers(),
            }),
            smart_volume: Some(SmartVolumeConfig { enabled: true, level: 0.55 }),
            voice: None,
        },
        // AUX presets
        AudioPreset {
            id: "aux_custom".into(),
            name: "Custom".into(),
            channel: ChannelId::Aux,
            builtin: true,
            description: "Auxiliary channel neutral baseline".into(),
            eq_enabled: false,
            eq_bands: default_eq_bands_flat(),
            macro_bass_db: 0.0,
            macro_voice_db: 0.0,
            macro_treble_db: 0.0,
            gain_db: 0.0,
            spatial: Some(default_spatial_config()),
            smart_volume: Some(SmartVolumeConfig { enabled: false, level: 0.0 }),
            voice: None,
        },
        // MIC presets
        AudioPreset {
            id: "mic_custom".into(),
            name: "Custom".into(),
            channel: ChannelId::Mic,
            builtin: true,
            description: "Clean microphone baseline".into(),
            eq_enabled: true,
            eq_bands: default_eq_bands_flat(),
            macro_bass_db: 0.0,
            macro_voice_db: 0.0,
            macro_treble_db: 0.0,
            gain_db: 0.0,
            spatial: None,
            smart_volume: None,
            voice: Some(default_voice_config(true)),
        },
        AudioPreset {
            id: "mic_broadcast_deep".into(),
            name: "Broadcast Studio".into(),
            channel: ChannelId::Mic,
            builtin: true,
            description: "Rich low-mid warmth, anti-plosive cut, crisp sibilance control".into(),
            eq_enabled: true,
            eq_bands: bands_from_gains([-10.0, 1.5, 3.0, 1.0, -2.0, 1.5, 3.0, 2.5, -1.0, 2.0]),
            macro_bass_db: 0.0,
            macro_voice_db: 0.0,
            macro_treble_db: 0.0,
            gain_db: 2.0,
            spatial: None,
            smart_volume: None,
            voice: Some(VoiceDspConfig {
                ai_noise_cancel_enabled: true,
                ai_noise_cancel_strength: 0.90,
                ai_engine: AiDenoiseEngine::HybridAuto,
                nr_background_enabled: true,
                nr_background_level: 0.85,
                nr_impact_enabled: true,
                nr_impact_level: 0.80,
                noise_gate_enabled: true,
                noise_gate_threshold_db: -55.0,
                noise_gate_auto: true,
                compressor_enabled: true,
                compressor_level: 0.85,
                custom_onnx_model_path: None,
            }),
        },
        AudioPreset {
            id: "mic_anti_keyboard".into(),
            name: "Gaming (Zero Keyboard)".into(),
            channel: ChannelId::Mic,
            builtin: true,
            description: "Aggressive AI noise cancellation + impact de-clicker + tight gate".into(),
            eq_enabled: true,
            eq_bands: bands_from_gains([-9.0, -3.0, 1.5, 1.0, 0.0, 2.0, 3.0, 2.0, 0.5, 1.0]),
            macro_bass_db: 0.0,
            macro_voice_db: 0.0,
            macro_treble_db: 0.0,
            gain_db: 1.5,
            spatial: None,
            smart_volume: None,
            voice: Some(VoiceDspConfig {
                ai_noise_cancel_enabled: true,
                ai_noise_cancel_strength: 1.0,
                ai_engine: AiDenoiseEngine::HybridAuto,
                nr_background_enabled: true,
                nr_background_level: 1.0,
                nr_impact_enabled: true,
                nr_impact_level: 1.0,
                noise_gate_enabled: true,
                noise_gate_threshold_db: -46.0,
                noise_gate_auto: true,
                compressor_enabled: true,
                compressor_level: 0.75,
                custom_onnx_model_path: None,
            }),
        },
    ]
}

/// Parses EqualizerAPO / AutoEq `.txt` config files into up to 10 parametric bands + preamp gain.
pub fn parse_equalizer_apo(text: &str) -> (f32, Vec<EqBand>) {
    let mut preamp_db = 0.0_f32;
    let mut bands = Vec::new();

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("Preamp:") {
            let num = rest.replace("dB", "").trim().parse::<f32>().unwrap_or(0.0);
            preamp_db = num.clamp(-18.0, 18.0);
            continue;
        }
        if line.starts_with("Filter") {
            let tokens: Vec<&str> = line.split_whitespace().collect();
            let on_off_idx = tokens.iter().position(|&t| t.eq_ignore_ascii_case("ON") || t.eq_ignore_ascii_case("OFF"));
            let Some(idx) = on_off_idx else { continue; };
            let enabled = tokens[idx].eq_ignore_ascii_case("ON");
            let kind = tokens.get(idx + 1).copied().unwrap_or("PK");
            let filter_type = match kind.to_ascii_uppercase().as_str() {
                "LSC" | "LS" => EqFilterType::LowShelf,
                "HSC" | "HS" => EqFilterType::HighShelf,
                "LP" | "LPQ" => EqFilterType::LowPass,
                "HP" | "HPQ" => EqFilterType::HighPass,
                _ => EqFilterType::Peak,
            };

            let mut freq_hz = 1000.0_f32;
            let mut gain_db = 0.0_f32;
            let mut q = 1.41_f32;

            let mut i = idx + 2;
            while i + 1 < tokens.len() {
                match tokens[i].to_ascii_uppercase().as_str() {
                    "FC" => {
                        if let Ok(v) = tokens[i + 1].parse::<f32>() {
                            freq_hz = v.clamp(20.0, 20000.0);
                        }
                        i += 2;
                    }
                    "GAIN" => {
                        if let Ok(v) = tokens[i + 1].parse::<f32>() {
                            gain_db = v.clamp(-12.0, 12.0);
                        }
                        i += 2;
                    }
                    "Q" => {
                        if let Ok(v) = tokens[i + 1].parse::<f32>() {
                            q = v.clamp(0.2, 12.0);
                        }
                        i += 2;
                    }
                    _ => {
                        i += 1;
                    }
                }
            }

            let color_idx = bands.len().min(BAND_COLORS.len() - 1);
            bands.push(EqBand {
                enabled,
                freq_hz,
                gain_db,
                q,
                filter_type,
                color_rgb: BAND_COLORS[color_idx],
            });
            if bands.len() >= 10 {
                break;
            }
        }
    }

    (preamp_db, bands)
}

pub fn export_equalizer_apo(preamp_db: f32, bands: &[EqBand]) -> String {
    let mut out = format!("Preamp: {:.1} dB\n", preamp_db);
    for (idx, b) in bands.iter().enumerate() {
        let on = if b.enabled { "ON" } else { "OFF" };
        let kind = match b.filter_type {
            EqFilterType::Peak => "PK",
            EqFilterType::LowShelf => "LSC",
            EqFilterType::HighShelf => "HSC",
            EqFilterType::LowPass => "LPQ",
            EqFilterType::HighPass => "HPQ",
        };
        out.push_str(&format!(
            "Filter {}: {} {} Fc {:.0} Hz Gain {:.2} dB Q {:.2}\n",
            idx + 1,
            on,
            kind,
            b.freq_hz,
            b.gain_db,
            b.q
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_autoeq_roundtrip() {
        let txt = "\
Preamp: -4.2 dB
Filter 1: ON LSC Fc 105 Hz Gain 4.5 dB Q 0.71
Filter 2: ON PK Fc 2400 Hz Gain -3.2 dB Q 2.10
Filter 3: OFF HSC Fc 10000 Hz Gain 2.0 dB Q 0.80
";
        let (pre, bands) = parse_equalizer_apo(txt);
        assert!((pre - (-4.2)).abs() < 0.01);
        assert_eq!(bands.len(), 3);
        assert_eq!(bands[0].filter_type, EqFilterType::LowShelf);
        assert!((bands[1].freq_hz - 2400.0).abs() < 0.01);
        assert!(!bands[2].enabled);

        let exported = export_equalizer_apo(pre, &bands);
        let (pre2, bands2) = parse_equalizer_apo(&exported);
        assert!((pre2 - pre).abs() < 0.1);
        assert_eq!(bands2.len(), 3);
    }
}
