use crate::theme::{
    centered_workspace, channel_color, studio_card, BG_ELEVATED, BG_TRACK, BORDER_SUBTLE, TEXT_MUTED,
    TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::widgets::fader::vertical_fader;
use crate::widgets::icons::{icon_button, paint_icon, IconKind};
use eframe::egui::{self, Color32, CornerRadius, RichText, Stroke, Vec2};
use soniccore_common::config::SonicCoreConfig;
use soniccore_common::i18n::{channel_title, texts};
use soniccore_common::{AudioSessionInfo, ChannelId, LiveTelemetry, VirtualEndpoint};

#[derive(Debug, Clone)]
pub enum MixerAction {
    ConfigChanged,
    OpenChannelTab(ChannelId),
    RouteApp {
        pid: u32,
        exe_name: String,
        target: Option<VirtualEndpoint>,
        pin_rule: bool,
    },
    ApplyPreset {
        channel: ChannelId,
        preset_id: String,
    },
}

#[derive(Clone)]
struct DragAppPayload {
    pid: u32,
    exe_name: String,
    is_capture: bool,
}

pub fn render_mixer_view(
    ui: &mut egui::Ui,
    cfg: &mut SonicCoreConfig,
    telemetry: &LiveTelemetry,
    actions: &mut Vec<MixerAction>,
) {
    let t = texts(cfg.language);
    let all_presets = cfg.all_presets();
    let viewport_h = ui.available_height();

    egui::ScrollArea::vertical()
        .id_salt("mixer_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            centered_workspace(ui, 1520.0, |ui| {
                let avail_w = ui.available_width();
                let cols = if avail_w >= 1060.0 {
                    6
                } else if avail_w >= 680.0 {
                    3
                } else if avail_w >= 420.0 {
                    2
                } else {
                    1
                };
                let gap = 10.0;
                let card_w = ((avail_w - gap * (cols - 1) as f32) / cols as f32)
                    .floor()
                    .max(160.0);
                // card_frame uses 14px inner_margin on left & right (= 28px total)
                let inner_w = (card_w - 28.0).max(120.0);
                let apps_h = if cols == 6 && viewport_h > 820.0 { 112.0 } else { 76.0 };
                let fader_h = if cols == 6 {
                    (viewport_h - 305.0 - (apps_h - 76.0)).clamp(140.0, 420.0)
                } else {
                    160.0
                };

                let orig_spacing = ui.spacing().item_spacing;
                for row_chs in ChannelId::ALL.chunks(cols) {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        for (c_idx, &ch) in row_chs.iter().enumerate() {
                            if c_idx > 0 {
                                ui.add_space(gap);
                            }
                            render_mixer_channel_card(
                                ui,
                                ch,
                                card_w,
                                inner_w,
                                fader_h,
                                apps_h,
                                orig_spacing,
                                cfg,
                                telemetry,
                                &all_presets,
                                t,
                                actions,
                            );
                        }
                    });
                    ui.add_space(10.0);
                }

                // Responsive ChatMix Dock Bar
                studio_card(ui, Some(channel_color(ChannelId::Chat)), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let (pad_r, _) = ui.allocate_exact_size(Vec2::splat(18.0), egui::Sense::hover());
                        paint_icon(ui.painter(), pad_r, IconKind::Gamepad, channel_color(ChannelId::Game));
                        ui.label(RichText::new("CHATMIX").strong().size(12.0).color(TEXT_PRIMARY));

                        let mut bal = cfg.chat_mix.balance;
                        let slider_w = (ui.available_width() - 170.0).clamp(110.0, 680.0);
                        ui.spacing_mut().slider_width = slider_w;
                        let resp = ui.add(
                            egui::Slider::new(&mut bal, -1.0..=1.0)
                                .show_value(false)
                                .trailing_fill(false),
                        );
                        if resp.double_clicked() {
                            cfg.chat_mix.balance = 0.0;
                            actions.push(MixerAction::ConfigChanged);
                        } else if resp.changed() {
                            cfg.chat_mix.balance = bal;
                            actions.push(MixerAction::ConfigChanged);
                        }

                        let (chat_r, _) = ui.allocate_exact_size(Vec2::splat(18.0), egui::Sense::hover());
                        paint_icon(ui.painter(), chat_r, IconKind::ChatBubble, channel_color(ChannelId::Chat));

                        let pct_label = if bal.abs() < 0.03 {
                            "50 / 50".to_string()
                        } else if bal < 0.0 {
                            format!("Game {:.0}%", (-bal) * 100.0)
                        } else {
                            format!("Chat {:.0}%", bal * 100.0)
                        };
                        ui.label(RichText::new(pct_label).size(11.5).monospace().color(TEXT_SECONDARY));
                    });
                });
                ui.add_space(6.0);
            });
        });
}

#[allow(clippy::too_many_arguments)]
fn render_mixer_channel_card(
    ui: &mut egui::Ui,
    ch: ChannelId,
    card_w: f32,
    inner_w: f32,
    fader_h: f32,
    apps_h: f32,
    orig_spacing: Vec2,
    cfg: &mut SonicCoreConfig,
    telemetry: &LiveTelemetry,
    all_presets: &[soniccore_common::presets::AudioPreset],
    t: &soniccore_common::i18n::Texts,
    actions: &mut Vec<MixerAction>,
) {
    let accent = channel_color(ch);
    let ch_idx = ch.index();
    let ch_title = channel_title(cfg.language, ch);
    let is_input = ch.is_input();

    ui.allocate_ui_with_layout(
        Vec2::new(card_w, 0.0),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.spacing_mut().item_spacing = orig_spacing;
            studio_card(ui, Some(accent), |ui| {
                ui.set_width(inner_w);

                // 1. Header: Left-aligned channel dot + title + right DSP button (uniform 24px row)
                ui.allocate_ui_with_layout(
                    Vec2::new(inner_w, 24.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        let (dot_r, _) = ui.allocate_exact_size(Vec2::splat(8.0), egui::Sense::hover());
                        ui.painter().circle_filled(dot_r.center(), 4.0, accent);
                        let btn_space = if ch != ChannelId::Master { 40.0 } else { 14.0 };
                        ui.allocate_ui_with_layout(
                            Vec2::new((inner_w - btn_space).max(40.0), 22.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(ch_title.to_uppercase())
                                            .strong()
                                            .size(12.5)
                                            .color(accent),
                                    )
                                    .truncate(),
                                );
                            },
                        );
                        if ch != ChannelId::Master {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if icon_button(
                                    ui,
                                    Vec2::splat(22.0),
                                    IconKind::Sliders,
                                    BG_ELEVATED,
                                    BORDER_SUBTLE,
                                    TEXT_SECONDARY,
                                )
                                .on_hover_text("DSP / EQ")
                                .clicked()
                                {
                                    actions.push(MixerAction::OpenChannelTab(ch));
                                }
                            });
                        }
                    },
                );

                ui.add_space(4.0);

                // 2. Preset dropdown (uniform 24px slot across all 6 cards so faders align evenly)
                ui.allocate_ui_with_layout(
                    Vec2::new(inner_w, 24.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        if ch != ChannelId::Master {
                            let active_id = cfg.channels[ch_idx].active_preset_id.clone();
                            let active_name = all_presets
                                .iter()
                                .find(|p| p.id == active_id && p.channel == ch)
                                .map(|p| p.name.clone())
                                .unwrap_or_else(|| "Custom".into());

                            egui::ComboBox::from_id_salt(("mix_preset", ch_idx))
                                .selected_text(RichText::new(active_name).size(11.5))
                                .width(inner_w)
                                .show_ui(ui, |ui| {
                                    for p in all_presets.iter().filter(|p| p.channel == ch) {
                                        if ui.selectable_label(p.id == active_id, &p.name).clicked() {
                                            actions.push(MixerAction::ApplyPreset {
                                                channel: ch,
                                                preset_id: p.id.clone(),
                                            });
                                        }
                                    }
                                });
                        } else {
                            egui::Frame::NONE
                                .fill(BG_TRACK)
                                .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                                .corner_radius(CornerRadius::same(4))
                                .inner_margin(egui::Margin::symmetric(8, 3))
                                .show(ui, |ui| {
                                    ui.set_width((inner_w - 16.0).max(40.0));
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new("Master Bus").size(11.0).color(TEXT_MUTED),
                                        )
                                        .truncate(),
                                    );
                                });
                        }
                    },
                );

                ui.add_space(4.0);

                // 3. Physical device dropdown / readout (uniform 24px slot)
                let cur_dev_id = if ch == ChannelId::Master {
                    telemetry.active_output_device.clone()
                } else if is_input {
                    cfg.channels[ch_idx]
                        .device_id
                        .clone()
                        .or_else(|| telemetry.active_input_device.clone())
                } else {
                    cfg.channels[ch_idx]
                        .device_id
                        .clone()
                        .or_else(|| telemetry.active_output_device.clone())
                };

                let dev_label = cur_dev_id
                    .as_deref()
                    .and_then(|id| telemetry.devices.iter().find(|d| d.id == id))
                    .map(|d| d.name.clone())
                    .unwrap_or_else(|| {
                        if is_input {
                            "Default Input".to_string()
                        } else {
                            "Default Output".to_string()
                        }
                    });

                ui.allocate_ui_with_layout(
                    Vec2::new(inner_w, 24.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        if ch == ChannelId::Master {
                            egui::Frame::NONE
                                .fill(BG_TRACK)
                                .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                                .corner_radius(CornerRadius::same(4))
                                .inner_margin(egui::Margin::symmetric(8, 3))
                                .show(ui, |ui| {
                                    ui.set_width((inner_w - 16.0).max(40.0));
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&dev_label).size(11.0).color(TEXT_SECONDARY),
                                        )
                                        .truncate(),
                                    );
                                });
                        } else {
                            egui::ComboBox::from_id_salt(("mix_dev", ch_idx))
                                .selected_text(RichText::new(&dev_label).size(11.0).color(TEXT_SECONDARY))
                                .width(inner_w)
                                .show_ui(ui, |ui| {
                                    for d in telemetry
                                        .devices
                                        .iter()
                                        .filter(|d| d.is_input == is_input && d.is_active && !d.is_soniccore_virtual)
                                    {
                                        let selected = cur_dev_id.as_deref() == Some(d.id.as_str());
                                        if ui.selectable_label(selected, &d.name).clicked() {
                                            if !is_input && cfg.device_manager.use_same_output_for_all {
                                                for och in [ChannelId::Game, ChannelId::Chat, ChannelId::Media, ChannelId::Aux] {
                                                    cfg.channels[och.index()].device_id = Some(d.id.clone());
                                                }
                                            } else {
                                                cfg.channels[ch_idx].device_id = Some(d.id.clone());
                                            }
                                            actions.push(MixerAction::ConfigChanged);
                                        }
                                    }
                                });
                        }
                    },
                );

                ui.add_space(6.0);

                // 4. Mathematically Centered Vertical Studio Fader + Peak Meter
                let mut vol = cfg.channels[ch_idx].volume;
                let peak = telemetry.channel_peaks[ch_idx];
                let muted = cfg.channels[ch_idx].muted;
                let vol_pct = (vol * 100.0).round() as i32;

                ui.vertical_centered(|ui| {
                    if vertical_fader(ui, ("fader", ch_idx), &mut vol, peak, muted, accent, fader_h) {
                        cfg.channels[ch_idx].volume = vol;
                        actions.push(MixerAction::ConfigChanged);
                    }
                });

                ui.add_space(4.0);

                // 5. Crisp Mute Toggle Pill with Vector Speaker/Mic Icon + Volume %
                let (mute_rect, mute_resp) =
                    ui.allocate_exact_size(Vec2::new(inner_w, 26.0), egui::Sense::click());
                if mute_resp.clicked() {
                    cfg.channels[ch_idx].muted = !muted;
                    actions.push(MixerAction::ConfigChanged);
                }
                if ui.is_rect_visible(mute_rect) {
                    let fill = if muted {
                        Color32::from_rgb(122, 34, 44)
                    } else if mute_resp.hovered() {
                        Color32::from_rgb(44, 54, 72)
                    } else {
                        BG_ELEVATED
                    };
                    let p = ui.painter();
                    p.rect_filled(mute_rect, CornerRadius::same(6), fill);
                    p.rect_stroke(
                        mute_rect,
                        CornerRadius::same(6),
                        Stroke::new(1.0, if muted { Color32::from_rgb(190, 70, 80) } else { BORDER_SUBTLE }),
                        egui::StrokeKind::Inside,
                    );
                    let icon_kind = match (is_input, muted) {
                        (true, true) => IconKind::MicMuted,
                        (true, false) => IconKind::Mic,
                        (false, true) => IconKind::SpeakerMuted,
                        (false, false) => IconKind::Speaker,
                    };
                    let icon_rect = egui::Rect::from_center_size(
                        egui::pos2(mute_rect.center().x - 20.0, mute_rect.center().y),
                        Vec2::splat(14.0),
                    );
                    paint_icon(
                        p,
                        icon_rect,
                        icon_kind,
                        if muted { Color32::from_rgb(252, 165, 165) } else { TEXT_PRIMARY },
                    );
                    p.text(
                        egui::pos2(mute_rect.center().x + 10.0, mute_rect.center().y),
                        egui::Align2::CENTER_CENTER,
                        format!("{vol_pct}%"),
                        egui::FontId::proportional(11.5),
                        TEXT_PRIMARY,
                    );
                }

                ui.add_space(6.0);

                // 6. Routed Apps Drop Zone
                let target_ep = ch.to_virtual_endpoint();
                let header_lbl = if ch == ChannelId::Master {
                    t.apps_for_routing
                } else {
                    t.apps
                };
                ui.allocate_ui_with_layout(
                    Vec2::new(inner_w, 16.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.add(
                            egui::Label::new(RichText::new(header_lbl).size(10.5).color(TEXT_MUTED))
                                .truncate(),
                        );
                    },
                );

                let drop_frame = egui::Frame::NONE
                    .fill(BG_TRACK)
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(egui::Margin::same(6));

                let (_, dropped) = ui.dnd_drop_zone::<DragAppPayload, ()>(drop_frame, |ui| {
                    let drop_inner_w = (inner_w - 14.0).max(80.0);
                    ui.set_min_size(Vec2::new(drop_inner_w, apps_h - 14.0));
                    ui.set_max_width(drop_inner_w);
                    egui::ScrollArea::vertical()
                        .id_salt(("apps_scroll", ch_idx))
                        .max_height(apps_h)
                        .show(ui, |ui| {
                            let mut matching: Vec<AudioSessionInfo> = Vec::new();
                            for s in telemetry.sessions.iter().filter(|s| {
                                if ch == ChannelId::Master {
                                    s.routed_to.is_none()
                                } else {
                                    s.routed_to == target_ep
                                }
                            }) {
                                if let Some(prev) = matching
                                    .iter_mut()
                                    .find(|m| m.exe_name == s.exe_name && m.is_capture == s.is_capture)
                                {
                                    prev.peak_level = prev.peak_level.max(s.peak_level);
                                } else {
                                    matching.push(s.clone());
                                }
                            }

                            if matching.is_empty() {
                                ui.label(RichText::new("—").size(11.0).color(TEXT_MUTED));
                            }

                            for sess in &matching {
                                let chip_accent = if ch == ChannelId::Master {
                                    Color32::from_rgb(76, 88, 112)
                                } else {
                                    accent
                                };
                                let payload = DragAppPayload {
                                    pid: sess.pid,
                                    exe_name: sess.exe_name.clone(),
                                    is_capture: sess.is_capture,
                                };
                                let resp = ui.dnd_drag_source(
                                    ui.scope_id().with(("app_chip", sess.pid, ch_idx)),
                                    payload,
                                    |ui| {
                                        egui::Frame::NONE
                                            .fill(chip_accent.gamma_multiply(0.22))
                                            .stroke(Stroke::new(1.0, chip_accent.gamma_multiply(0.75)))
                                            .corner_radius(CornerRadius::same(4))
                                            .inner_margin(egui::Margin::symmetric(6, 3))
                                            .show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    let dot_col = if sess.peak_level > 0.01 {
                                                        Color32::from_rgb(74, 222, 128)
                                                    } else {
                                                        TEXT_MUTED
                                                    };
                                                    let (dot_r, _) = ui.allocate_exact_size(Vec2::splat(6.0), egui::Sense::hover());
                                                    ui.painter().circle_filled(dot_r.center(), 3.0, dot_col);
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(sess.display_name.to_uppercase())
                                                                .size(10.5)
                                                                .strong()
                                                                .color(TEXT_PRIMARY),
                                                        )
                                                        .truncate(),
                                                    );
                                                });
                                            });
                                    },
                                );

                                resp.response.context_menu(|ui| {
                                    ui.label(RichText::new(&sess.exe_name).strong());
                                    ui.separator();
                                    for &ep in &VirtualEndpoint::ALL {
                                        if sess.is_capture != (ep == VirtualEndpoint::Mic) {
                                            continue;
                                        }
                                        if ui.button(format!("-> {:?}", ep)).clicked() {
                                            actions.push(MixerAction::RouteApp {
                                                pid: sess.pid,
                                                exe_name: sess.exe_name.clone(),
                                                target: Some(ep),
                                                pin_rule: true,
                                            });
                                            ui.close();
                                        }
                                    }
                                    if ui.button("Default").clicked() {
                                        actions.push(MixerAction::RouteApp {
                                            pid: sess.pid,
                                            exe_name: sess.exe_name.clone(),
                                            target: None,
                                            pin_rule: true,
                                        });
                                        ui.close();
                                    }
                                });
                            }
                        });
                });

                if let Some(payload) = dropped {
                    let valid_drop = match target_ep {
                        None => true,
                        Some(VirtualEndpoint::Mic) => payload.is_capture,
                        Some(_) => !payload.is_capture,
                    };
                    if valid_drop {
                        actions.push(MixerAction::RouteApp {
                            pid: payload.pid,
                            exe_name: payload.exe_name.clone(),
                            target: target_ep,
                            pin_rule: true,
                        });
                    }
                }
            });
        },
    );
}
