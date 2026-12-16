use crate::theme::{
    centered_workspace, channel_color, responsive_two_cols, studio_card, toggle_switch,
    ACCENT_INDIGO, BG_ELEVATED, BG_TRACK, BORDER_SUBTLE, TEXT_MUTED, TEXT_PRIMARY,
    TEXT_SECONDARY,
};
use crate::widgets::icons::{icon_button, paint_icon, IconKind};
use eframe::egui::{self, Color32, CornerRadius, Key, RichText, Stroke, Vec2};
use soniccore_common::config::SonicCoreConfig;
use soniccore_common::i18n::{channel_title, hotkey_label, texts};
use soniccore_common::{
    device_auto_rank, AudioDeviceInfo, ChannelId, FallbackMode, GameProfileRule, HotkeyAction,
    LiveTelemetry, VirtualEndpoint,
};

#[derive(Default)]
pub struct DeviceManagerState {
    pub show_mic_tab: bool,
    pub hotkey_page: usize,
    pub capturing_hotkey: Option<HotkeyAction>,
    pub new_game_exe: String,
    pub new_game_preset_id: String,
}

#[derive(Debug, Clone)]
pub enum DeviceManagerAction {
    ConfigChanged,
    Close,
    RefreshDevices,
}

pub fn render_device_manager(
    ui: &mut egui::Ui,
    cfg: &mut SonicCoreConfig,
    telemetry: &LiveTelemetry,
    state: &mut DeviceManagerState,
    actions: &mut Vec<DeviceManagerAction>,
) {
    let t = texts(cfg.language);
    let is_mic = state.show_mic_tab;
    let active_phys_id = if is_mic {
        telemetry.active_input_device.as_deref()
    } else {
        telemetry.active_output_device.as_deref()
    };

    egui::ScrollArea::vertical()
        .id_salt("dm_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            centered_workspace(ui, 1340.0, |ui| {
                // 1. Top Toolbar (wraps cleanly at small widths)
                studio_card(ui, Some(ACCENT_INDIGO), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let (hdr_r, _) = ui.allocate_exact_size(Vec2::splat(18.0), egui::Sense::hover());
                        paint_icon(ui.painter(), hdr_r, IconKind::DeviceHeadphones, ACCENT_INDIGO);
                        ui.label(RichText::new(t.device_manager).strong().size(16.0).color(TEXT_PRIMARY));
                        ui.add_space(12.0);

                        let out_sel = !state.show_mic_tab;
                        if ui
                            .add(
                                egui::Button::new(RichText::new(t.all_tab).strong().size(12.5))
                                    .fill(if out_sel { ACCENT_INDIGO } else { BG_ELEVATED }),
                            )
                            .clicked()
                        {
                            state.show_mic_tab = false;
                        }
                        if ui
                            .add(
                                egui::Button::new(RichText::new(t.tab_mic).strong().size(12.5))
                                    .fill(if !out_sel { channel_color(ChannelId::Mic) } else { BG_ELEVATED }),
                            )
                            .clicked()
                        {
                            state.show_mic_tab = true;
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if icon_button(
                                ui,
                                Vec2::splat(26.0),
                                IconKind::Close,
                                BG_ELEVATED,
                                BORDER_SUBTLE,
                                TEXT_PRIMARY,
                            )
                            .on_hover_text("Close")
                            .clicked()
                            {
                                actions.push(DeviceManagerAction::Close);
                            }
                            if icon_button(
                                ui,
                                Vec2::splat(26.0),
                                IconKind::Refresh,
                                BG_ELEVATED,
                                BORDER_SUBTLE,
                                TEXT_SECONDARY,
                            )
                            .on_hover_text("Refresh")
                            .clicked()
                            {
                                actions.push(DeviceManagerAction::RefreshDevices);
                            }
                        });
                    });
                });

                ui.add_space(10.0);

                // 2. Full-Width Physical Device Priority & Exclusions Card
                studio_card(ui, None, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(if is_mic { t.mic_devices_title } else { t.all_outputs })
                                .strong()
                                .size(13.5),
                        );
                        ui.add_space(12.0);
                        if ui
                            .add(
                                egui::Button::new(RichText::new(t.active_only).size(11.5))
                                    .fill(if !cfg.device_manager.show_all_devices { ACCENT_INDIGO } else { BG_ELEVATED }),
                            )
                            .clicked()
                        {
                            cfg.device_manager.show_all_devices = false;
                            actions.push(DeviceManagerAction::ConfigChanged);
                            actions.push(DeviceManagerAction::RefreshDevices);
                        }
                        if ui
                            .add(
                                egui::Button::new(RichText::new(t.all_devices).size(11.5))
                                    .fill(if cfg.device_manager.show_all_devices { ACCENT_INDIGO } else { BG_ELEVATED }),
                            )
                            .clicked()
                        {
                            cfg.device_manager.show_all_devices = true;
                            actions.push(DeviceManagerAction::ConfigChanged);
                            actions.push(DeviceManagerAction::RefreshDevices);
                        }
                    });

                    ui.add_space(8.0);

                    let (prio_list, excl_list) = if is_mic {
                        (
                            &mut cfg.device_manager.input_priority,
                            &mut cfg.device_manager.input_excluded,
                        )
                    } else {
                        (
                            &mut cfg.device_manager.output_priority,
                            &mut cfg.device_manager.output_excluded,
                        )
                    };

                    let mut physical: Vec<&AudioDeviceInfo> = telemetry
                        .devices
                        .iter()
                        .filter(|d| d.is_input == is_mic && !d.is_soniccore_virtual)
                        .collect();
                    physical.sort_by_key(|d| device_auto_rank(&d.name, d.is_input));
                    let was_empty = prio_list.is_empty();
                    for d in &physical {
                        if !prio_list.contains(&d.id) && !excl_list.contains(&d.id) {
                            prio_list.push(d.id.clone());
                        }
                    }
                    if was_empty && !prio_list.is_empty() {
                        actions.push(DeviceManagerAction::ConfigChanged);
                    }

                    let mut swap_action: Option<(usize, usize)> = None;
                    let mut exclude_id: Option<String> = None;
                    let mut restore_id: Option<String> = None;

                    let show_all_devices = cfg.device_manager.show_all_devices;
                    responsive_two_cols(
                        ui,
                        680.0,
                        12.0,
                        &mut (),
                        |ui, _| {
                            ui.label(
                                RichText::new(if is_mic {
                                    t.priority_input_list
                                } else {
                                    t.priority_output_list
                                })
                                .size(10.5)
                                .color(TEXT_MUTED),
                            );
                            egui::Frame::NONE
                                .fill(BG_TRACK)
                                .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                                .corner_radius(CornerRadius::same(8))
                                .inner_margin(egui::Margin::same(8))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.set_min_height(130.0);

                                    let visible_prio: Vec<String> = prio_list
                                        .iter()
                                        .filter(|id| {
                                            physical.iter().any(|d| {
                                                &d.id == *id && (show_all_devices || d.is_active)
                                            })
                                        })
                                        .cloned()
                                        .collect();

                                    egui::ScrollArea::vertical()
                                        .id_salt("dm_prio_scroll")
                                        .max_height(250.0)
                                        .show(ui, |ui| {
                                            if visible_prio.is_empty() {
                                                ui.label(RichText::new("—").size(11.5).color(TEXT_MUTED));
                                            }

                                            for (vis_idx, dev_id) in visible_prio.iter().enumerate() {
                                                let Some(dev) = physical.iter().find(|d| &d.id == dev_id) else {
                                                    continue;
                                                };
                                                let is_cur = active_phys_id == Some(dev.id.as_str());
                                                egui::Frame::NONE
                                                    .fill(BG_ELEVATED)
                                                    .stroke(Stroke::new(
                                                        1.0,
                                                        if is_cur { Color32::from_rgb(34, 197, 94) } else { BORDER_SUBTLE },
                                                    ))
                                                    .corner_radius(CornerRadius::same(6))
                                                    .inner_margin(egui::Margin::symmetric(8, 5))
                                                    .show(ui, |ui| {
                                                        let row_w = ui.available_width();
                                                        ui.horizontal(|ui| {
                                                            let btns_w = 84.0;
                                                            ui.allocate_ui_with_layout(
                                                                Vec2::new((row_w - btns_w).max(60.0), 0.0),
                                                                egui::Layout::top_down(egui::Align::Min),
                                                                |ui| {
                                                                    let title_color = if is_cur {
                                                                        Color32::from_rgb(134, 239, 172)
                                                                    } else {
                                                                        TEXT_PRIMARY
                                                                    };
                                                                    ui.add(
                                                                        egui::Label::new(
                                                                            RichText::new(&dev.name).size(12.0).color(title_color),
                                                                        )
                                                                        .truncate(),
                                                                    );
                                                                    let meta = if is_cur {
                                                                        format!(
                                                                            "● {} · {} kHz · {} ch",
                                                                            t.current_device,
                                                                            dev.sample_rate / 1000,
                                                                            dev.max_channels
                                                                        )
                                                                    } else {
                                                                        format!(
                                                                            "{} kHz · {} ch",
                                                                            dev.sample_rate / 1000,
                                                                            dev.max_channels
                                                                        )
                                                                    };
                                                                    ui.label(
                                                                        RichText::new(meta)
                                                                            .size(10.0)
                                                                            .color(if is_cur { Color32::from_rgb(74, 222, 128) } else { TEXT_MUTED }),
                                                                    );
                                                                },
                                                            );
                                                            ui.with_layout(
                                                                egui::Layout::right_to_left(egui::Align::Center),
                                                                |ui| {
                                                                    if icon_button(
                                                                        ui,
                                                                        Vec2::splat(22.0),
                                                                        IconKind::Close,
                                                                        BG_TRACK,
                                                                        BORDER_SUBTLE,
                                                                        TEXT_SECONDARY,
                                                                    )
                                                                    .on_hover_text("Exclude")
                                                                    .clicked()
                                                                    {
                                                                        exclude_id = Some(dev.id.clone());
                                                                    }
                                                                    if vis_idx + 1 < visible_prio.len()
                                                                        && icon_button(
                                                                            ui,
                                                                            Vec2::splat(22.0),
                                                                            IconKind::ArrowDown,
                                                                            BG_TRACK,
                                                                            BORDER_SUBTLE,
                                                                            TEXT_SECONDARY,
                                                                        )
                                                                        .clicked()
                                                                    {
                                                                        if let (Some(a), Some(b)) = (
                                                                            prio_list.iter().position(|x| x == &visible_prio[vis_idx]),
                                                                            prio_list.iter().position(|x| x == &visible_prio[vis_idx + 1]),
                                                                        ) {
                                                                            swap_action = Some((a, b));
                                                                        }
                                                                    }
                                                                    if vis_idx > 0
                                                                        && icon_button(
                                                                            ui,
                                                                            Vec2::splat(22.0),
                                                                            IconKind::ArrowUp,
                                                                            BG_TRACK,
                                                                            BORDER_SUBTLE,
                                                                            TEXT_SECONDARY,
                                                                        )
                                                                        .clicked()
                                                                    {
                                                                        if let (Some(a), Some(b)) = (
                                                                            prio_list.iter().position(|x| x == &visible_prio[vis_idx]),
                                                                            prio_list.iter().position(|x| x == &visible_prio[vis_idx - 1]),
                                                                        ) {
                                                                            swap_action = Some((a, b));
                                                                        }
                                                                    }
                                                                },
                                                            );
                                                        });
                                                    });
                                                ui.add_space(4.0);
                                            }
                                        });
                                });
                        },
                        |ui, _| {
                            ui.label(RichText::new(t.excluded_devices).size(10.5).color(TEXT_MUTED));
                            egui::Frame::NONE
                                .fill(BG_TRACK)
                                .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                                .corner_radius(CornerRadius::same(8))
                                .inner_margin(egui::Margin::same(8))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.set_min_height(130.0);

                                    egui::ScrollArea::vertical()
                                        .id_salt("dm_excl_scroll")
                                        .max_height(250.0)
                                        .show(ui, |ui| {
                                            if excl_list.is_empty() {
                                                ui.label(RichText::new("—").size(11.5).color(TEXT_MUTED));
                                            }

                                            for dev_id in excl_list.iter() {
                                                let name = physical
                                                    .iter()
                                                    .find(|d| &d.id == dev_id)
                                                    .map(|d| d.name.as_str())
                                                    .unwrap_or(dev_id.as_str());
                                                egui::Frame::NONE
                                                    .fill(BG_ELEVATED)
                                                    .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                                                    .corner_radius(CornerRadius::same(6))
                                                    .inner_margin(egui::Margin::symmetric(8, 6))
                                                    .show(ui, |ui| {
                                                        let row_w = ui.available_width();
                                                        ui.horizontal(|ui| {
                                                            ui.allocate_ui_with_layout(
                                                                Vec2::new((row_w - 32.0).max(60.0), 22.0),
                                                                egui::Layout::left_to_right(egui::Align::Center),
                                                                |ui| {
                                                                    ui.add(
                                                                        egui::Label::new(
                                                                            RichText::new(name).size(11.5).color(TEXT_SECONDARY),
                                                                        )
                                                                        .truncate(),
                                                                    );
                                                                },
                                                            );
                                                            ui.with_layout(
                                                                egui::Layout::right_to_left(egui::Align::Center),
                                                                |ui| {
                                                                    if icon_button(
                                                                        ui,
                                                                        Vec2::splat(22.0),
                                                                        IconKind::Plus,
                                                                        BG_TRACK,
                                                                        BORDER_SUBTLE,
                                                                        Color32::from_rgb(74, 222, 128),
                                                                    )
                                                                    .on_hover_text("Restore")
                                                                    .clicked()
                                                                    {
                                                                        restore_id = Some(dev_id.clone());
                                                                    }
                                                                },
                                                            );
                                                        });
                                                    });
                                                ui.add_space(4.0);
                                            }
                                        });
                                });
                        },
                    );

                    if let Some((a, b)) = swap_action {
                        prio_list.swap(a, b);
                        actions.push(DeviceManagerAction::ConfigChanged);
                    }
                    if let Some(id) = exclude_id {
                        prio_list.retain(|x| x != &id);
                        if !excl_list.contains(&id) {
                            excl_list.push(id);
                        }
                        actions.push(DeviceManagerAction::ConfigChanged);
                    }
                    if let Some(id) = restore_id {
                        excl_list.retain(|x| x != &id);
                        if !prio_list.contains(&id) {
                            prio_list.push(id);
                        }
                        actions.push(DeviceManagerAction::ConfigChanged);
                    }

                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        if !is_mic {
                            if toggle_switch(ui, &mut cfg.device_manager.use_same_output_for_all, ACCENT_INDIGO).changed() {
                                actions.push(DeviceManagerAction::ConfigChanged);
                            }
                            ui.label(RichText::new(t.use_same_device).size(12.0));
                            ui.add_space(16.0);
                        }
                        if toggle_switch(ui, &mut cfg.device_manager.wasapi_exclusive, ACCENT_INDIGO).changed() {
                            actions.push(DeviceManagerAction::ConfigChanged);
                        }
                        ui.label(RichText::new(t.wasapi_exclusive).size(12.0));
                    });
                });

                ui.add_space(10.0);

                // 3. Lower Balanced 2-Column Workspace (stacks vertically < 820px)
                let mut pair = (cfg, state, actions);
                responsive_two_cols(
                    ui,
                    820.0,
                    12.0,
                    &mut pair,
                    |ui, (cfg, _st, actions)| {
                        // Fallback Device Switch
                        studio_card(ui, None, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(t.fallback_title).strong().size(13.0));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui
                                        .selectable_label(cfg.device_manager.fallback_mode == FallbackMode::Auto, t.auto)
                                        .clicked()
                                    {
                                        cfg.device_manager.fallback_mode = FallbackMode::Auto;
                                        actions.push(DeviceManagerAction::ConfigChanged);
                                    }
                                    if ui
                                        .selectable_label(cfg.device_manager.fallback_mode == FallbackMode::Manual, t.manual)
                                        .clicked()
                                    {
                                        cfg.device_manager.fallback_mode = FallbackMode::Manual;
                                        actions.push(DeviceManagerAction::ConfigChanged);
                                    }
                                });
                            });
                            ui.add(egui::Label::new(
                                RichText::new(t.fallback_sub).size(11.0).color(Color32::from_rgb(74, 222, 128)),
                            ).wrap());
                            ui.add_space(8.0);
                            toggle_setting_row(ui, t.fallback_on_boot, &mut cfg.device_manager.fallback_on_boot, actions);
                            ui.add_space(4.0);
                            toggle_setting_row(ui, t.fallback_on_headset, &mut cfg.device_manager.fallback_on_headset_off, actions);
                            ui.add_space(6.0);
                            ui.separator();
                            ui.add_space(6.0);
                            toggle_setting_row(ui, t.auto_start_ui, &mut cfg.device_manager.auto_start_ui, actions);
                            ui.add_space(2.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(t.auto_start_sub).size(10.5).color(TEXT_MUTED),
                                )
                                .wrap(),
                            );
                        });

                        ui.add_space(10.0);

                        // Channel Audio Formats
                        studio_card(ui, None, |ui| {
                            ui.label(RichText::new(t.channel_format).strong().size(13.0));
                            ui.add_space(8.0);
                            let indices: &[usize] = if is_mic { &[4] } else { &[0, 1, 2, 3] };
                            for &idx in indices {
                                let fmt = &mut cfg.device_manager.channel_formats[idx];
                                let ch_id = fmt.endpoint.to_channel_id();
                                let col = channel_color(ch_id);
                                ui.horizontal_wrapped(|ui| {
                                    let (dot_r, _) = ui.allocate_exact_size(Vec2::splat(8.0), egui::Sense::hover());
                                    ui.painter().circle_filled(dot_r.center(), 4.0, col);
                                    ui.label(RichText::new(channel_title(cfg.language, ch_id)).strong().color(col));

                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        egui::ComboBox::from_id_salt(("fmt_rate", idx))
                                            .selected_text(format!("{} bit / {} kHz", fmt.bit_depth, fmt.sample_rate / 1000))
                                            .show_ui(ui, |ui| {
                                                for (sr, bd) in [(44100, 16), (48000, 24), (96000, 24), (96000, 32)] {
                                                    if ui
                                                        .selectable_label(
                                                            fmt.sample_rate == sr && fmt.bit_depth == bd,
                                                            format!("{bd} bit / {} kHz", sr / 1000),
                                                        )
                                                        .clicked()
                                                    {
                                                        fmt.sample_rate = sr;
                                                        fmt.bit_depth = bd;
                                                        actions.push(DeviceManagerAction::ConfigChanged);
                                                    }
                                                }
                                            });
                                        if matches!(fmt.endpoint, VirtualEndpoint::Game | VirtualEndpoint::Media | VirtualEndpoint::Aux) {
                                            egui::ComboBox::from_id_salt(("fmt_ch", idx))
                                                .selected_text(if fmt.channels == 8 { "7.1" } else { "2.0" })
                                                .width(56.0)
                                                .show_ui(ui, |ui| {
                                                    if ui.selectable_value(&mut fmt.channels, 2, "2.0 Stereo").changed() {
                                                        actions.push(DeviceManagerAction::ConfigChanged);
                                                    }
                                                    if ui.selectable_value(&mut fmt.channels, 8, "7.1 Surround").changed() {
                                                        actions.push(DeviceManagerAction::ConfigChanged);
                                                    }
                                                });
                                        }
                                    });
                                });
                                ui.add_space(4.0);
                            }
                        });
                    },
                    |ui, (cfg, state, actions)| {
                        // Game Auto-Profile Switching
                        studio_card(ui, None, |ui| {
                            ui.label(RichText::new(t.game_profiles).strong().size(13.0));
                            ui.add_space(6.0);
                            let mut remove_idx = None;
                            for (idx, gp) in cfg.game_profiles.iter_mut().enumerate() {
                                let row_w = ui.available_width();
                                ui.horizontal(|ui| {
                                    if ui.checkbox(&mut gp.enabled, "").changed() {
                                        actions.push(DeviceManagerAction::ConfigChanged);
                                    }
                                    ui.add_sized(
                                        [(row_w - 64.0).clamp(80.0, 400.0), 20.0],
                                        egui::Label::new(
                                            RichText::new(format!("{} -> {}", gp.exe_name, gp.preset_id))
                                                .monospace()
                                                .size(11.5)
                                                .color(channel_color(gp.channel)),
                                        )
                                        .truncate(),
                                    );
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if icon_button(
                                            ui,
                                            Vec2::splat(22.0),
                                            IconKind::Trash,
                                            BG_TRACK,
                                            BORDER_SUBTLE,
                                            Color32::from_rgb(248, 113, 113),
                                        )
                                        .clicked()
                                        {
                                            remove_idx = Some(idx);
                                        }
                                    });
                                });
                            }
                            if let Some(idx) = remove_idx {
                                cfg.game_profiles.remove(idx);
                                actions.push(DeviceManagerAction::ConfigChanged);
                            }

                            ui.separator();
                            let all_game_presets: Vec<_> = cfg
                                .all_presets()
                                .into_iter()
                                .filter(|p| p.channel == ChannelId::Game)
                                .collect();
                            if state.new_game_preset_id.is_empty() {
                                if let Some(first) = all_game_presets.first() {
                                    state.new_game_preset_id = first.id.clone();
                                }
                            }
                            ui.horizontal_wrapped(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut state.new_game_exe)
                                        .hint_text("game.exe")
                                        .desired_width(115.0),
                                );
                                egui::ComboBox::from_id_salt("new_gp_preset")
                                    .selected_text(&state.new_game_preset_id)
                                    .width(135.0)
                                    .show_ui(ui, |ui| {
                                        for p in &all_game_presets {
                                            ui.selectable_value(&mut state.new_game_preset_id, p.id.clone(), &p.name);
                                        }
                                    });
                                if ui.button("+ Add").clicked() && !state.new_game_exe.trim().is_empty() {
                                    cfg.game_profiles.push(GameProfileRule {
                                        exe_name: state.new_game_exe.trim().to_ascii_lowercase(),
                                        channel: ChannelId::Game,
                                        preset_id: state.new_game_preset_id.clone(),
                                        enabled: true,
                                    });
                                    state.new_game_exe.clear();
                                    actions.push(DeviceManagerAction::ConfigChanged);
                                }
                            });
                        });

                        ui.add_space(10.0);

                        // Global Hotkeys (4 pages)
                        studio_card(ui, None, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(t.hotkeys).strong().size(13.0));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    for p in (0..4).rev() {
                                        let sel = state.hotkey_page.min(3) == p;
                                        if ui
                                            .add(
                                                egui::Button::new(RichText::new(format!("{}", p + 1)).size(11.0))
                                                    .fill(if sel { ACCENT_INDIGO } else { BG_ELEVATED }),
                                            )
                                            .clicked()
                                        {
                                            state.hotkey_page = p;
                                        }
                                    }
                                });
                            });
                            ui.add_space(6.0);

                            if let Some(target_action) = state.capturing_hotkey {
                                ui.colored_label(Color32::GOLD, "Press key combo (Esc to clear)...");
                                if let Some((mods, vk, disp)) = capture_pressed_hotkey(ui) {
                                    if let Some(binding) = cfg
                                        .device_manager
                                        .hotkeys
                                        .iter_mut()
                                        .find(|h| h.action == target_action)
                                    {
                                        binding.modifiers = mods;
                                        binding.vk_code = vk;
                                        binding.display = disp;
                                    }
                                    state.capturing_hotkey = None;
                                    actions.push(DeviceManagerAction::ConfigChanged);
                                }
                            }

                            let page = state.hotkey_page.min(3);
                            let chunk_size = 7;
                            let start = page * chunk_size;
                            let end = (start + chunk_size).min(cfg.device_manager.hotkeys.len());

                            for binding in &mut cfg.device_manager.hotkeys[start..end] {
                                let row_w = ui.available_width();
                                ui.horizontal(|ui| {
                                    ui.add_sized(
                                        [(row_w - 116.0).max(80.0), 22.0],
                                        egui::Label::new(
                                            RichText::new(hotkey_label(cfg.language, binding.action))
                                                .size(11.5)
                                                .color(TEXT_SECONDARY),
                                        )
                                        .truncate(),
                                    );
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        let is_cap = state.capturing_hotkey == Some(binding.action);
                                        let label = if is_cap {
                                            "...".to_string()
                                        } else if binding.vk_code == 0 {
                                            "—".to_string()
                                        } else {
                                            binding.display.clone()
                                        };
                                        if ui
                                            .add_sized([108.0, 22.0], egui::Button::new(label).fill(BG_TRACK))
                                            .clicked()
                                        {
                                            state.capturing_hotkey = if is_cap { None } else { Some(binding.action) };
                                        }
                                    });
                                });
                            }
                        });
                    },
                );
                ui.add_space(8.0);
            });
        });
}

fn toggle_setting_row(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut bool,
    actions: &mut Vec<DeviceManagerAction>,
) {
    let row_w = ui.available_width();
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            Vec2::new((row_w - 48.0).max(100.0), 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.add(egui::Label::new(RichText::new(label).size(11.5).color(TEXT_SECONDARY)).wrap());
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if toggle_switch(ui, value, ACCENT_INDIGO).changed() {
                actions.push(DeviceManagerAction::ConfigChanged);
            }
        });
    });
}

fn capture_pressed_hotkey(ui: &egui::Ui) -> Option<(u32, u32, String)> {
    ui.input(|i| {
        if i.key_pressed(Key::Escape) {
            return Some((0, 0, String::new()));
        }
        for ev in &i.events {
            if let egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = ev
            {
                if let Some((vk, kname)) = egui_key_to_vk(*key) {
                    let mut m = 0_u32;
                    let mut parts = Vec::new();
                    if modifiers.ctrl {
                        m |= 2;
                        parts.push("Ctrl");
                    }
                    if modifiers.alt {
                        m |= 1;
                        parts.push("Alt");
                    }
                    if modifiers.shift {
                        m |= 4;
                        parts.push("Shift");
                    }
                    parts.push(kname);
                    return Some((m, vk, parts.join("+")));
                }
            }
        }
        None
    })
}

fn egui_key_to_vk(key: Key) -> Option<(u32, &'static str)> {
    let pair = match key {
        Key::F1 => (0x70, "F1"),
        Key::F2 => (0x71, "F2"),
        Key::F3 => (0x72, "F3"),
        Key::F4 => (0x73, "F4"),
        Key::F5 => (0x74, "F5"),
        Key::F6 => (0x75, "F6"),
        Key::F7 => (0x76, "F7"),
        Key::F8 => (0x77, "F8"),
        Key::F9 => (0x78, "F9"),
        Key::F10 => (0x79, "F10"),
        Key::F11 => (0x7A, "F11"),
        Key::F12 => (0x7B, "F12"),
        Key::Num0 => (0x30, "0"),
        Key::Num1 => (0x31, "1"),
        Key::Num2 => (0x32, "2"),
        Key::Num3 => (0x33, "3"),
        Key::Num4 => (0x34, "4"),
        Key::Num5 => (0x35, "5"),
        Key::Num6 => (0x36, "6"),
        Key::Num7 => (0x37, "7"),
        Key::Num8 => (0x38, "8"),
        Key::Num9 => (0x39, "9"),
        Key::A => (0x41, "A"),
        Key::B => (0x42, "B"),
        Key::C => (0x43, "C"),
        Key::D => (0x44, "D"),
        Key::E => (0x45, "E"),
        Key::F => (0x46, "F"),
        Key::G => (0x47, "G"),
        Key::H => (0x48, "H"),
        Key::I => (0x49, "I"),
        Key::J => (0x4A, "J"),
        Key::K => (0x4B, "K"),
        Key::L => (0x4C, "L"),
        Key::M => (0x4D, "M"),
        Key::N => (0x4E, "N"),
        Key::O => (0x4F, "O"),
        Key::P => (0x50, "P"),
        Key::Q => (0x51, "Q"),
        Key::R => (0x52, "R"),
        Key::S => (0x53, "S"),
        Key::T => (0x54, "T"),
        Key::U => (0x55, "U"),
        Key::V => (0x56, "V"),
        Key::W => (0x57, "W"),
        Key::X => (0x58, "X"),
        Key::Y => (0x59, "Y"),
        Key::Z => (0x5A, "Z"),
        Key::ArrowUp => (0x26, "Up"),
        Key::ArrowDown => (0x28, "Down"),
        Key::ArrowLeft => (0x25, "Left"),
        Key::ArrowRight => (0x27, "Right"),
        Key::Plus => (0xBB, "+"),
        Key::Minus => (0xBD, "-"),
        _ => return None,
    };
    Some(pair)
}
