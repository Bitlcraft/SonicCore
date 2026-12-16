use crate::theme::{channel_color, BG_ELEVATED, BG_PANEL, BORDER_SUBTLE, TEXT_MUTED, TEXT_PRIMARY};
use crate::widgets::icons::{icon_button, paint_icon, IconKind};
use eframe::egui::{self, Color32, RichText, Vec2};
use soniccore_common::config::SonicCoreConfig;
use soniccore_common::i18n::{channel_title, texts};
use soniccore_common::{ChannelId, LiveTelemetry};

pub enum TrayPopupAction {
    ConfigChanged,
    OpenMainWindow,
    ClosePopup,
}

pub fn render_tray_popup(
    ui: &mut egui::Ui,
    cfg: &mut SonicCoreConfig,
    telemetry: &LiveTelemetry,
    actions: &mut Vec<TrayPopupAction>,
) {
    let t = texts(cfg.language);
    egui::Frame::NONE
        .fill(BG_PANEL)
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (logo_r, _) = ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
                paint_icon(ui.painter(), logo_r, IconKind::BrandWave, channel_color(ChannelId::Master));
                ui.label(RichText::new("SonicCore").strong().size(14.5).color(TEXT_PRIMARY));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icon_button(
                        ui,
                        Vec2::splat(22.0),
                        IconKind::Close,
                        BG_ELEVATED,
                        BORDER_SUBTLE,
                        TEXT_PRIMARY,
                    )
                    .clicked()
                    {
                        actions.push(TrayPopupAction::ClosePopup);
                    }
                    if ui.small_button(t.open_mixer).clicked() {
                        actions.push(TrayPopupAction::OpenMainWindow);
                    }
                });
            });

            ui.separator();

            for &ch in &ChannelId::ALL {
                let idx = ch.index();
                let col = channel_color(ch);
                let title = channel_title(cfg.language, ch);
                let c = &mut cfg.channels[idx];
                let is_input = ch.is_input();

                ui.horizontal(|ui| {
                    let kind = match (is_input, c.muted) {
                        (true, true) => IconKind::MicMuted,
                        (true, false) => IconKind::Mic,
                        (false, true) => IconKind::SpeakerMuted,
                        (false, false) => IconKind::Speaker,
                    };
                    let fill = if c.muted { Color32::from_rgb(130, 38, 48) } else { BG_ELEVATED };
                    if icon_button(ui, Vec2::new(26.0, 22.0), kind, fill, BORDER_SUBTLE, TEXT_PRIMARY).clicked() {
                        c.muted = !c.muted;
                        actions.push(TrayPopupAction::ConfigChanged);
                    }
                    ui.colored_label(col, RichText::new(title).strong().size(12.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{}%", (c.volume * 100.0).round() as i32))
                                .size(11.0)
                                .monospace()
                                .color(TEXT_MUTED),
                        );
                        let mut v = c.volume * 100.0;
                        if ui
                            .add(egui::Slider::new(&mut v, 0.0..=100.0).show_value(false))
                            .changed()
                        {
                            c.volume = v / 100.0;
                            actions.push(TrayPopupAction::ConfigChanged);
                        }
                    });
                });
            }

            ui.separator();

            ui.horizontal(|ui| {
                let (g_r, _) = ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
                paint_icon(ui.painter(), g_r, IconKind::Gamepad, channel_color(ChannelId::Game));
                if ui
                    .add(egui::Slider::new(&mut cfg.chat_mix.balance, -1.0..=1.0).show_value(false))
                    .changed()
                {
                    actions.push(TrayPopupAction::ConfigChanged);
                }
                let (c_r, _) = ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
                paint_icon(ui.painter(), c_r, IconKind::ChatBubble, channel_color(ChannelId::Chat));
            });

            let cur_out = telemetry
                .active_output_device
                .as_deref()
                .and_then(|id| telemetry.devices.iter().find(|d| d.id == id))
                .map(|d| d.name.clone())
                .unwrap_or_else(|| "Default Output".into());

            egui::ComboBox::from_id_salt("tray_out_dev")
                .selected_text(cur_out)
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    for d in telemetry
                        .devices
                        .iter()
                        .filter(|d| !d.is_input && d.is_active && !d.is_soniccore_virtual)
                    {
                        let sel = telemetry.active_output_device.as_deref() == Some(d.id.as_str());
                        if ui.selectable_label(sel, &d.name).clicked() {
                            for och in [ChannelId::Game, ChannelId::Chat, ChannelId::Media, ChannelId::Aux] {
                                cfg.channels[och.index()].device_id = Some(d.id.clone());
                            }
                            actions.push(TrayPopupAction::ConfigChanged);
                        }
                    }
                });
        });
}
