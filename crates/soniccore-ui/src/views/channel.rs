use crate::theme::{
    centered_workspace, channel_color, responsive_two_cols, studio_card, toggle_switch,
    BG_ELEVATED, BG_TRACK, BORDER_SUBTLE, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::widgets::eq_graph::eq_graph;
use crate::widgets::icons::{icon_button, IconKind};
use crate::widgets::spatial_radar::spatial_radar;
use crate::widgets::waveform::waveform_strip;
use eframe::egui::{self, Color32, CornerRadius, RichText, Stroke, Vec2};
use soniccore_common::config::SonicCoreConfig;
use soniccore_common::i18n::texts;
use soniccore_common::presets::{export_equalizer_apo, parse_equalizer_apo, AudioPreset};
use soniccore_common::{AiDenoiseEngine, ChannelId, LiveTelemetry, MicTestState, SpatialMode};

#[derive(Debug, Clone)]
pub enum ChannelAction {
    ConfigChanged,
    ApplyPreset(String),
    SavePreset(AudioPreset),
    DeletePreset(String),
    ToggleFavorite(String),
    PlayTestSample(Option<String>),
    ToggleMicLoopback { start_rec: bool, play: bool },
    TriggerAutoGate,
}

#[derive(Default)]
pub struct ChannelViewState {
    pub selected_band: Option<usize>,
    pub dragging_speaker: Option<usize>,
    pub preset_search: String,
    pub new_preset_name: String,
    pub show_save_modal: bool,
}

pub fn render_channel_view(
    ui: &mut egui::Ui,
    ch: ChannelId,
    cfg: &mut SonicCoreConfig,
    telemetry: &LiveTelemetry,
    state: &mut ChannelViewState,
    actions: &mut Vec<ChannelAction>,
) {
    let t = texts(cfg.language);
    let accent = channel_color(ch);
    let all_presets = cfg.all_presets();
    let ch_presets: Vec<AudioPreset> = all_presets.into_iter().filter(|p| p.channel == ch).collect();

    egui::ScrollArea::vertical()
        .id_salt(("ch_scroll", ch.index()))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            centered_workspace(ui, 1340.0, |ui| {
                // 1. TOP PRESET + FAVORITES (0/9) + TEST STRIP (two clean adaptive rows)
                studio_card(ui, Some(accent), |ui| {
                    // Row A: Preset dropdown, Star, Save, APO Import/Export
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(format!("{}:", t.preset_header)).size(10.5).color(TEXT_MUTED));
                        let active_id = cfg.channels[ch.index()].active_preset_id.clone();
                        let active_name = ch_presets
                            .iter()
                            .find(|p| p.id == active_id)
                            .map(|p| p.name.clone())
                            .unwrap_or_else(|| "Custom".into());

                        egui::ComboBox::from_id_salt(("ch_preset", ch.index()))
                            .selected_text(RichText::new(active_name).strong().color(TEXT_PRIMARY))
                            .width(175.0)
                            .show_ui(ui, |ui| {
                                ui.text_edit_singleline(&mut state.preset_search);
                                ui.separator();
                                let q = state.preset_search.to_lowercase();
                                for p in &ch_presets {
                                    if !q.is_empty() && !p.name.to_lowercase().contains(&q) {
                                        continue;
                                    }
                                    ui.horizontal(|ui| {
                                        if ui.selectable_label(p.id == active_id, &p.name).clicked() {
                                            actions.push(ChannelAction::ApplyPreset(p.id.clone()));
                                            ui.close();
                                        }
                                        if !p.builtin
                                            && icon_button(
                                                ui,
                                                Vec2::splat(20.0),
                                                IconKind::Trash,
                                                BG_TRACK,
                                                BORDER_SUBTLE,
                                                Color32::from_rgb(248, 113, 113),
                                            )
                                            .clicked()
                                        {
                                            actions.push(ChannelAction::DeletePreset(p.id.clone()));
                                        }
                                    });
                                }
                            });

                        let favs = cfg.favorites_for(ch);
                        let is_fav = favs.contains(&active_id);
                        if icon_button(
                            ui,
                            Vec2::splat(26.0),
                            if is_fav { IconKind::StarFilled } else { IconKind::StarOutline },
                            BG_ELEVATED,
                            BORDER_SUBTLE,
                            if is_fav { Color32::GOLD } else { TEXT_SECONDARY },
                        )
                        .on_hover_text(t.favorites)
                        .clicked()
                        {
                            actions.push(ChannelAction::ToggleFavorite(active_id));
                        }

                        if ui.button(format!("+ {}", t.save_preset)).clicked() {
                            state.show_save_modal = !state.show_save_modal;
                        }

                        if ui.button(t.import_apo).clicked() {
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter("EqualizerAPO / AutoEq", &["txt"])
                                .pick_file()
                            {
                                if let Ok(content) = std::fs::read_to_string(path) {
                                    let (preamp, bands) = parse_equalizer_apo(&content);
                                    if !bands.is_empty() {
                                        let c = &mut cfg.channels[ch.index()];
                                        c.eq_enabled = true;
                                        c.eq_bands = bands;
                                        if preamp > 0.0 {
                                            c.gain_db = preamp.clamp(0.0, 18.0);
                                        }
                                        actions.push(ChannelAction::ConfigChanged);
                                    }
                                }
                            }
                        }

                        if ui.button(t.export_apo).clicked() {
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter("EqualizerAPO", &["txt"])
                                .set_file_name("soniccore_eq.txt")
                                .save_file()
                            {
                                let c = &cfg.channels[ch.index()];
                                let txt = export_equalizer_apo(c.gain_db, &c.eq_bands);
                                let _ = std::fs::write(path, txt);
                            }
                        }
                    });

                    if state.show_save_modal {
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Name:");
                            ui.text_edit_singleline(&mut state.new_preset_name);
                            if ui.button("OK").clicked() && !state.new_preset_name.trim().is_empty() {
                                let name = state.new_preset_name.trim().to_string();
                                let id = format!(
                                    "user_{}_{}",
                                    ch.index(),
                                    name.to_lowercase().replace(' ', "_")
                                );
                                let c = &cfg.channels[ch.index()];
                                actions.push(ChannelAction::SavePreset(AudioPreset {
                                    id,
                                    name,
                                    channel: ch,
                                    builtin: false,
                                    description: "User custom preset".into(),
                                    eq_enabled: c.eq_enabled,
                                    eq_bands: c.eq_bands.clone(),
                                    macro_bass_db: c.macro_bass_db,
                                    macro_voice_db: c.macro_voice_db,
                                    macro_treble_db: c.macro_treble_db,
                                    gain_db: c.gain_db,
                                    spatial: Some(c.spatial.clone()),
                                    smart_volume: Some(c.smart_volume.clone()),
                                    voice: Some(c.voice.clone()),
                                }));
                                state.new_preset_name.clear();
                                state.show_save_modal = false;
                            }
                        });
                    }

                    ui.add_space(6.0);

                    // Row B: Favorites (0/9) + Built-in Test Audio buttons (never squeezes or overflows!)
                    ui.horizontal_wrapped(|ui| {
                        let favs = cfg.favorites_for(ch);
                        ui.label(
                            RichText::new(format!("{} ({}/9):", t.favorites, favs.len()))
                                .size(10.5)
                                .color(TEXT_MUTED),
                        );
                        for slot in 0..9 {
                            if let Some(pid) = favs.get(slot) {
                                let pname = ch_presets
                                    .iter()
                                    .find(|p| &p.id == pid)
                                    .map(|p| p.name.chars().take(4).collect::<String>())
                                    .unwrap_or_else(|| format!("#{}", slot + 1));
                                let active = cfg.channels[ch.index()].active_preset_id == *pid;
                                let btn = egui::Button::new(RichText::new(pname).size(10.5))
                                    .fill(if active { accent.gamma_multiply(0.35) } else { BG_ELEVATED })
                                    .stroke(Stroke::new(1.0, if active { accent } else { BORDER_SUBTLE }));
                                let resp = ui.add_sized([38.0, 24.0], btn);
                                if resp.clicked() {
                                    actions.push(ChannelAction::ApplyPreset(pid.clone()));
                                }
                                if resp.secondary_clicked() {
                                    actions.push(ChannelAction::ToggleFavorite(pid.clone()));
                                }
                            } else {
                                let (r, _) = ui.allocate_exact_size(Vec2::new(32.0, 24.0), egui::Sense::hover());
                                ui.painter().rect_stroke(
                                    r,
                                    CornerRadius::same(4),
                                    Stroke::new(1.0, Color32::from_rgb(46, 54, 68)),
                                    egui::StrokeKind::Inside,
                                );
                            }
                        }

                        ui.add_space(14.0);
                        ui.label(RichText::new(format!("{}:", t.test_header)).size(10.5).color(TEXT_MUTED));
                        if ch == ChannelId::Mic {
                            let is_rec = telemetry.mic_loopback_state == MicTestState::Recording;
                            let is_play = telemetry.mic_loopback_state == MicTestState::Playing;
                            if icon_button(
                                ui,
                                Vec2::splat(26.0),
                                if is_rec { IconKind::Stop } else { IconKind::Record },
                                if is_rec { Color32::from_rgb(180, 38, 48) } else { BG_ELEVATED },
                                BORDER_SUBTLE,
                                Color32::from_rgb(248, 113, 113),
                            )
                            .on_hover_text("Record Mic Test")
                            .clicked()
                            {
                                actions.push(ChannelAction::ToggleMicLoopback {
                                    start_rec: !is_rec,
                                    play: false,
                                });
                            }
                            if icon_button(
                                ui,
                                Vec2::splat(26.0),
                                if is_play { IconKind::Stop } else { IconKind::Play },
                                if is_play { accent.gamma_multiply(0.35) } else { BG_ELEVATED },
                                BORDER_SUBTLE,
                                TEXT_PRIMARY,
                            )
                            .on_hover_text("Play Recorded Mic")
                            .clicked()
                            {
                                actions.push(ChannelAction::ToggleMicLoopback {
                                    start_rec: false,
                                    play: !is_play,
                                });
                            }
                        } else {
                            let samples: &[(IconKind, &str)] = match ch {
                                ChannelId::Game => &[
                                    (IconKind::Gamepad, "game_fps"),
                                    (IconKind::SpatialWaves, "game_spatial"),
                                    (IconKind::MusicNote, "game_music"),
                                ],
                                ChannelId::Chat => &[
                                    (IconKind::ChatBubble, "chat_voice_clean"),
                                    (IconKind::Mic, "chat_voice_noisy"),
                                ],
                                _ => &[
                                    (IconKind::MusicNote, "media_music"),
                                    (IconKind::SpatialWaves, "game_spatial"),
                                ],
                            };
                            for &(icon, sid) in samples {
                                let playing = telemetry.test_sample_playing.as_deref() == Some(sid);
                                if icon_button(
                                    ui,
                                    Vec2::splat(26.0),
                                    icon,
                                    if playing { accent.gamma_multiply(0.4) } else { BG_ELEVATED },
                                    if playing { accent } else { BORDER_SUBTLE },
                                    TEXT_PRIMARY,
                                )
                                .on_hover_text(sid)
                                .clicked()
                                {
                                    actions.push(ChannelAction::PlayTestSample(if playing {
                                        None
                                    } else {
                                        Some(sid.to_string())
                                    }));
                                }
                            }
                        }
                    });
                });

                ui.add_space(10.0);

                // 2. PARAMETRIC EQUALIZER CARD
                studio_card(ui, None, |ui| {
                    let c = &mut cfg.channels[ch.index()];
                    ui.horizontal_wrapped(|ui| {
                        if toggle_switch(ui, &mut c.eq_enabled, accent).changed() {
                            actions.push(ChannelAction::ConfigChanged);
                        }
                        ui.label(RichText::new(t.equalizer).strong().size(13.5).color(TEXT_PRIMARY));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Reset EQ").clicked() {
                                for b in &mut c.eq_bands {
                                    b.gain_db = 0.0;
                                }
                                c.macro_bass_db = 0.0;
                                c.macro_voice_db = 0.0;
                                c.macro_treble_db = 0.0;
                                actions.push(ChannelAction::ConfigChanged);
                            }
                        });
                    });

                    ui.add_space(6.0);

                    let is_voice_zones = ch == ChannelId::Mic || ch == ChannelId::Chat;
                    if eq_graph(
                        ui,
                        &mut c.eq_bands,
                        c.eq_enabled,
                        c.macro_bass_db,
                        c.macro_voice_db,
                        c.macro_treble_db,
                        accent,
                        is_voice_zones,
                        &mut state.selected_band,
                    ) {
                        actions.push(ChannelAction::ConfigChanged);
                    }

                    if matches!(ch, ChannelId::Game | ChannelId::Media | ChannelId::Aux) {
                        ui.add_space(8.0);
                        let avail_w = ui.available_width();
                        if avail_w >= 800.0 {
                            let col_w = ((avail_w - 24.0) / 3.0).max(210.0);
                            ui.horizontal(|ui| {
                                macro_slider_block(ui, col_w, t.bass, &mut c.macro_bass_db, actions);
                                ui.add_space(12.0);
                                macro_slider_block(ui, col_w, t.voice_tone, &mut c.macro_voice_db, actions);
                                ui.add_space(12.0);
                                macro_slider_block(ui, col_w, t.treble, &mut c.macro_treble_db, actions);
                            });
                        } else {
                            macro_slider_block(ui, avail_w, t.bass, &mut c.macro_bass_db, actions);
                            macro_slider_block(ui, avail_w, t.voice_tone, &mut c.macro_voice_db, actions);
                            macro_slider_block(ui, avail_w, t.treble, &mut c.macro_treble_db, actions);
                        }
                    }
                });

                ui.add_space(10.0);

                // 3. CHANNEL-SPECIFIC PROCESSING CARDS
                if matches!(ch, ChannelId::Game | ChannelId::Media | ChannelId::Aux) {
                    // Spatial Audio Card
                    studio_card(ui, None, |ui| {
                        let c = &mut cfg.channels[ch.index()];
                        ui.horizontal_wrapped(|ui| {
                            if toggle_switch(ui, &mut c.spatial.enabled, accent).changed() {
                                actions.push(ChannelAction::ConfigChanged);
                            }
                            ui.label(RichText::new(t.spatial_audio).strong().size(13.5).color(TEXT_PRIMARY));
                            ui.add_space(12.0);
                            let is_sp = c.spatial.mode == SpatialMode::Speakers;
                            if ui.selectable_label(!is_sp, t.headphone_mode).clicked() {
                                c.spatial.mode = SpatialMode::Headphones;
                                actions.push(ChannelAction::ConfigChanged);
                            }
                            if ui.selectable_label(is_sp, t.speaker_mode).clicked() {
                                c.spatial.mode = SpatialMode::Speakers;
                                actions.push(ChannelAction::ConfigChanged);
                            }
                        });

                        ui.add_space(8.0);

                        let avail_w = ui.available_width();
                        let radar_size = (avail_w * 0.24).clamp(150.0, 195.0);
                        if avail_w >= 560.0 {
                            ui.horizontal_top(|ui| {
                                if spatial_radar(
                                    ui,
                                    &mut c.spatial.speakers,
                                    c.spatial.enabled,
                                    accent,
                                    radar_size,
                                    &mut state.dragging_speaker,
                                ) {
                                    actions.push(ChannelAction::ConfigChanged);
                                }
                                ui.add_space(16.0);
                                let right_w = (avail_w - radar_size - 16.0).max(160.0);
                                ui.allocate_ui_with_layout(
                                    Vec2::new(right_w, 0.0),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| {
                                        ui.set_width(right_w);
                                        spatial_controls(ui, c, t, actions);
                                    },
                                );
                            });
                        } else {
                            ui.vertical_centered(|ui| {
                                if spatial_radar(
                                    ui,
                                    &mut c.spatial.speakers,
                                    c.spatial.enabled,
                                    accent,
                                    160.0,
                                    &mut state.dragging_speaker,
                                ) {
                                    actions.push(ChannelAction::ConfigChanged);
                                }
                            });
                            ui.add_space(8.0);
                            spatial_controls(ui, c, t, actions);
                        }
                    });

                    ui.add_space(10.0);

                    let mut pair = (&mut *cfg, &mut *actions);
                    responsive_two_cols(
                        ui,
                        660.0,
                        12.0,
                        &mut pair,
                        |ui, (cfg, actions)| {
                            studio_card(ui, None, |ui| {
                                let c = &mut cfg.channels[ch.index()];
                                ui.label(RichText::new(t.gain_boost).strong().size(13.0));
                                ui.add_space(8.0);
                                let row_w = ui.available_width();
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(t.gain_label).size(11.5).color(TEXT_SECONDARY));
                                    ui.spacing_mut().slider_width = (row_w - 140.0).clamp(80.0, 320.0);
                                    if ui
                                        .add(egui::Slider::new(&mut c.gain_db, 0.0..=18.0).suffix(" dB"))
                                        .changed()
                                    {
                                        actions.push(ChannelAction::ConfigChanged);
                                    }
                                });
                            });
                        },
                        |ui, (cfg, actions)| {
                            studio_card(ui, None, |ui| {
                                let c = &mut cfg.channels[ch.index()];
                                ui.horizontal(|ui| {
                                    if toggle_switch(ui, &mut c.smart_volume.enabled, accent).changed() {
                                        actions.push(ChannelAction::ConfigChanged);
                                    }
                                    ui.label(RichText::new(t.smart_volume).strong().size(13.0));
                                });
                                ui.add_space(8.0);
                                let row_w = ui.available_width();
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(t.level).size(11.5).color(TEXT_SECONDARY));
                                    ui.spacing_mut().slider_width = (row_w - 130.0).clamp(80.0, 320.0);
                                    if ui.add(egui::Slider::new(&mut c.smart_volume.level, 0.0..=1.0)).changed() {
                                        actions.push(ChannelAction::ConfigChanged);
                                    }
                                });
                            });
                        },
                    );
                } else {
                    // CHAT & MIC VOICE CARDS
                    studio_card(ui, None, |ui| {
                        let c = &mut cfg.channels[ch.index()];
                        ui.horizontal_wrapped(|ui| {
                            if toggle_switch(ui, &mut c.voice.ai_noise_cancel_enabled, accent).changed() {
                                actions.push(ChannelAction::ConfigChanged);
                            }
                            ui.label(RichText::new(t.ai_noise_cancel).strong().size(13.5));
                            ui.label(
                                RichText::new(format!("[{}]", telemetry.ai_active_engine))
                                    .size(11.0)
                                    .color(accent),
                            );
                            ui.add_space(10.0);
                            egui::ComboBox::from_id_salt(("ai_eng", ch.index()))
                                .selected_text(format!("{:?}", c.voice.ai_engine))
                                .show_ui(ui, |ui| {
                                    for eng in [
                                        AiDenoiseEngine::HybridAuto,
                                        AiDenoiseEngine::RnNoise,
                                        AiDenoiseEngine::OnnxNeural,
                                    ] {
                                        if ui.selectable_value(&mut c.voice.ai_engine, eng, format!("{eng:?}")).changed() {
                                            actions.push(ChannelAction::ConfigChanged);
                                        }
                                    }
                                });
                        });

                        ui.add_space(8.0);
                        let wf = if ch == ChannelId::Mic {
                            &telemetry.waveform_mic
                        } else {
                            &telemetry.waveform_chat
                        };
                        let avail_w = ui.available_width();
                        if avail_w >= 540.0 {
                            let wf_w = (avail_w * 0.40).clamp(150.0, 360.0);
                            ui.horizontal(|ui| {
                                waveform_strip(ui, wf, c.voice.ai_noise_cancel_enabled, accent, wf_w);
                                ui.add_space(12.0);
                                ui.label(RichText::new(t.min_label).size(11.5).color(TEXT_MUTED));
                                ui.spacing_mut().slider_width = (avail_w - wf_w - 135.0).clamp(80.0, 400.0);
                                if ui
                                    .add(
                                        egui::Slider::new(&mut c.voice.ai_noise_cancel_strength, 0.0..=1.0)
                                            .show_value(false),
                                    )
                                    .changed()
                                {
                                    actions.push(ChannelAction::ConfigChanged);
                                }
                                ui.label(RichText::new(t.max_label).size(11.5).color(TEXT_MUTED));
                            });
                        } else {
                            waveform_strip(ui, wf, c.voice.ai_noise_cancel_enabled, accent, avail_w);
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(t.min_label).size(11.0).color(TEXT_MUTED));
                                ui.spacing_mut().slider_width = (avail_w - 95.0).clamp(80.0, 320.0);
                                if ui
                                    .add(
                                        egui::Slider::new(&mut c.voice.ai_noise_cancel_strength, 0.0..=1.0)
                                            .show_value(false),
                                    )
                                    .changed()
                                {
                                    actions.push(ChannelAction::ConfigChanged);
                                }
                                ui.label(RichText::new(t.max_label).size(11.0).color(TEXT_MUTED));
                            });
                        }

                        ui.add_space(8.0);
                        ui.separator();

                        // ONNX Model Inspector & Custom Model Picker (always fits neatly inside card)
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(format!("{}:", t.onnx_model_label)).strong().size(11.5).color(TEXT_SECONDARY));
                            if ui.small_button(t.onnx_model_pick).clicked() {
                                if let Some(path) = rfd::FileDialog::new()
                                    .add_filter("ONNX Neural Model", &["onnx"])
                                    .pick_file()
                                {
                                    c.voice.custom_onnx_model_path = Some(path.to_string_lossy().to_string());
                                    c.voice.ai_engine = AiDenoiseEngine::HybridAuto;
                                    actions.push(ChannelAction::ConfigChanged);
                                }
                            }
                            if c.voice.custom_onnx_model_path.is_some()
                                && ui.small_button(t.onnx_model_reset).clicked()
                            {
                                c.voice.custom_onnx_model_path = None;
                                actions.push(ChannelAction::ConfigChanged);
                            }
                        });
                        let status_txt = match (&telemetry.onnx_model_info, telemetry.onnx_model_bytes) {
                            (Some(info), Some(bytes)) => {
                                format!("{info} ({:.1} KB)", bytes as f64 / 1024.0)
                            }
                            _ if c.voice.custom_onnx_model_path.is_some() => {
                                let p = c.voice.custom_onnx_model_path.as_deref().unwrap_or("");
                                let sz = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
                                format!("{p} ({:.1} KB)", sz as f64 / 1024.0)
                            }
                            _ => format!("{} — {}", t.onnx_missing_hint, t.onnx_built_in_desc),
                        };
                        ui.add(egui::Label::new(RichText::new(status_txt).size(11.0).color(TEXT_MUTED)).wrap());
                    });

                    ui.add_space(10.0);

                    let mut pair = (&mut *cfg, &mut *actions);
                    responsive_two_cols(
                        ui,
                        700.0,
                        12.0,
                        &mut pair,
                        |ui, (cfg, actions)| {
                            studio_card(ui, None, |ui| {
                                let c = &mut cfg.channels[ch.index()];
                                ui.label(RichText::new(t.noise_reduction).strong().size(13.0));
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(t.noise_reduction_sub).size(11.0).color(TEXT_MUTED),
                                    )
                                    .wrap(),
                                );
                                ui.add_space(8.0);
                                let row_w = ui.available_width();
                                ui.horizontal(|ui| {
                                    if toggle_switch(ui, &mut c.voice.nr_background_enabled, accent).changed() {
                                        actions.push(ChannelAction::ConfigChanged);
                                    }
                                    ui.label(RichText::new(t.background).size(11.5).color(TEXT_SECONDARY));
                                    ui.spacing_mut().slider_width = (row_w - 175.0).clamp(70.0, 260.0);
                                    if ui.add(egui::Slider::new(&mut c.voice.nr_background_level, 0.0..=1.0)).changed() {
                                        actions.push(ChannelAction::ConfigChanged);
                                    }
                                });
                                ui.horizontal(|ui| {
                                    if toggle_switch(ui, &mut c.voice.nr_impact_enabled, accent).changed() {
                                        actions.push(ChannelAction::ConfigChanged);
                                    }
                                    ui.label(RichText::new(t.impact).size(11.5).color(TEXT_SECONDARY));
                                    ui.spacing_mut().slider_width = (row_w - 175.0).clamp(70.0, 260.0);
                                    if ui.add(egui::Slider::new(&mut c.voice.nr_impact_level, 0.0..=1.0)).changed() {
                                        actions.push(ChannelAction::ConfigChanged);
                                    }
                                });
                            });
                        },
                        |ui, (cfg, actions)| {
                            studio_card(ui, None, |ui| {
                                let c = &mut cfg.channels[ch.index()];
                                ui.horizontal(|ui| {
                                    if toggle_switch(ui, &mut c.voice.noise_gate_enabled, accent).changed() {
                                        actions.push(ChannelAction::ConfigChanged);
                                    }
                                    ui.label(RichText::new(t.noise_gate).strong().size(13.0));
                                });
                                ui.add_space(8.0);
                                let row_w = ui.available_width();
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(t.threshold).size(11.5).color(TEXT_SECONDARY));
                                    ui.spacing_mut().slider_width = (row_w - 140.0).clamp(70.0, 260.0);
                                    if ui
                                        .add(
                                            egui::Slider::new(&mut c.voice.noise_gate_threshold_db, -80.0..=0.0)
                                                .suffix(" dB"),
                                        )
                                        .changed()
                                    {
                                        actions.push(ChannelAction::ConfigChanged);
                                    }
                                });
                                ui.add_space(4.0);
                                if ui.checkbox(&mut c.voice.noise_gate_auto, t.auto_gate_calc).changed() {
                                    actions.push(ChannelAction::ConfigChanged);
                                    if c.voice.noise_gate_auto {
                                        actions.push(ChannelAction::TriggerAutoGate);
                                    }
                                }
                                ui.add_space(4.0);
                                if ui.button("Калибровать / Calibrate").clicked() {
                                    actions.push(ChannelAction::TriggerAutoGate);
                                }
                            });
                        },
                    );

                    ui.add_space(10.0);

                    studio_card(ui, None, |ui| {
                        let c = &mut cfg.channels[ch.index()];
                        ui.horizontal(|ui| {
                            if toggle_switch(ui, &mut c.voice.compressor_enabled, accent).changed() {
                                actions.push(ChannelAction::ConfigChanged);
                            }
                            ui.label(RichText::new(t.compressor).strong().size(13.0));
                        });
                        ui.add_space(6.0);
                        let row_w = ui.available_width();
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(t.level).size(11.5).color(TEXT_SECONDARY));
                            ui.spacing_mut().slider_width = (row_w - 140.0).clamp(90.0, 420.0);
                            if ui.add(egui::Slider::new(&mut c.voice.compressor_level, 0.0..=1.0)).changed() {
                                actions.push(ChannelAction::ConfigChanged);
                            }
                        });
                    });
                }

                ui.add_space(8.0);
            });
        });
}

fn macro_slider_block(
    ui: &mut egui::Ui,
    width: f32,
    label: &str,
    val: &mut f32,
    actions: &mut Vec<ChannelAction>,
) {
    ui.allocate_ui_with_layout(
        Vec2::new(width, 24.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.label(RichText::new(label).size(11.5).color(TEXT_SECONDARY));
            ui.spacing_mut().slider_width = (width - 175.0).clamp(60.0, 210.0);
            if ui
                .add(egui::Slider::new(val, -12.0..=12.0).suffix(" dB"))
                .changed()
            {
                actions.push(ChannelAction::ConfigChanged);
            }
        },
    );
}

fn spatial_controls(
    ui: &mut egui::Ui,
    c: &mut soniccore_common::ChannelConfig,
    t: &soniccore_common::i18n::Texts,
    actions: &mut Vec<ChannelAction>,
) {
    ui.add(egui::Label::new(RichText::new(t.spatial_hint).size(11.5).color(TEXT_SECONDARY)).wrap());
    ui.add_space(10.0);
    let row_w = ui.available_width();
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(t.performance).size(11.0).color(TEXT_MUTED));
        ui.spacing_mut().slider_width = (row_w - 220.0).clamp(80.0, 320.0);
        if ui
            .add(
                egui::Slider::new(&mut c.spatial.performance_immersion, 0.0..=1.0)
                    .show_value(false),
            )
            .changed()
        {
            actions.push(ChannelAction::ConfigChanged);
        }
        ui.label(RichText::new(t.immersion).size(11.0).color(TEXT_MUTED));
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(t.distance).size(11.0).color(TEXT_MUTED));
        ui.spacing_mut().slider_width = (row_w - 150.0).clamp(80.0, 320.0);
        if ui
            .add(egui::Slider::new(&mut c.spatial.distance, 0.0..=100.0))
            .changed()
        {
            actions.push(ChannelAction::ConfigChanged);
        }
    });
}
