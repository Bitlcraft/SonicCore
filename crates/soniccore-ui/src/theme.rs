use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Stroke, Vec2};
use soniccore_common::ChannelId;

pub const BG_MAIN: Color32 = Color32::from_rgb(15, 18, 25);
pub const BG_PANEL: Color32 = Color32::from_rgb(23, 28, 38);
pub const BG_ELEVATED: Color32 = Color32::from_rgb(33, 40, 54);
pub const BG_TRACK: Color32 = Color32::from_rgb(11, 14, 19);
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(44, 53, 70);
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(238, 242, 248);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(156, 170, 192);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(104, 118, 142);
pub const ACCENT_INDIGO: Color32 = Color32::from_rgb(91, 124, 250);

pub fn channel_color(ch: ChannelId) -> Color32 {
    match ch {
        ChannelId::Master => Color32::from_rgb(99, 130, 252),
        ChannelId::Game => Color32::from_rgb(20, 216, 162),
        ChannelId::Chat => Color32::from_rgb(34, 184, 212),
        ChannelId::Media => Color32::from_rgb(236, 72, 153),
        ChannelId::Aux => Color32::from_rgb(168, 85, 247),
        ChannelId::Mic => Color32::from_rgb(245, 158, 11),
    }
}

pub fn install_studio_theme_and_fonts(ctx: &egui::Context) {
    // Explicitly load Windows Segoe UI + Segoe UI Bold + Consolas for razor-sharp Cyrillic/Latin UI
    let mut fonts = FontDefinitions::default();
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        fonts
            .font_data
            .insert("segoe_ui".to_owned(), FontData::from_owned(bytes).into());
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "segoe_ui".to_owned());
    }
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\consola.ttf") {
        fonts
            .font_data
            .insert("consolas".to_owned(), FontData::from_owned(bytes).into());
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, "consolas".to_owned());
    }
    ctx.set_fonts(fonts);

    ctx.set_theme(egui::Theme::Dark);
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    style.visuals = egui::Visuals::dark();
    style.visuals.window_fill = BG_MAIN;
    style.visuals.panel_fill = BG_MAIN;
    style.visuals.extreme_bg_color = BG_TRACK;
    style.visuals.faint_bg_color = BG_PANEL;
    style.visuals.widgets.noninteractive.bg_fill = BG_PANEL;
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    style.visuals.widgets.inactive.bg_fill = BG_ELEVATED;
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(46, 56, 74);
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT_INDIGO);
    style.visuals.widgets.active.bg_fill = ACCENT_INDIGO;
    style.visuals.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    style.visuals.selection.bg_fill = ACCENT_INDIGO.gamma_multiply(0.32);
    style.visuals.selection.stroke = Stroke::new(1.0, ACCENT_INDIGO);
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(10.0, 5.0);
    style.spacing.scroll = egui::style::ScrollStyle::thin();
    ctx.set_style_of(egui::Theme::Dark, style);
}

pub fn card_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::same(14))
}

/// Centers content horizontally within `max_width` on large/fullscreen displays while expanding 100% on narrow windows.
pub fn centered_workspace(ui: &mut egui::Ui, max_width: f32, add_contents: impl FnOnce(&mut egui::Ui)) {
    let orig_spacing = ui.spacing().item_spacing;
    let avail_w = ui.available_width();
    let content_w = avail_w.min(max_width).max(240.0);
    let side_pad = ((avail_w - content_w) * 0.5).max(0.0);
    ui.add_space(4.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        if side_pad > 0.5 {
            ui.add_space(side_pad);
        }
        ui.allocate_ui_with_layout(
            Vec2::new(content_w, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.spacing_mut().item_spacing = orig_spacing;
                ui.set_width(content_w);
                ui.set_max_width(content_w);
                add_contents(ui);
            },
        );
    });
}

/// Side-by-side explicit columns when `available_width >= breakpoint`, stacking cleanly vertically when narrow.
pub fn responsive_two_cols<S>(
    ui: &mut egui::Ui,
    breakpoint: f32,
    gap: f32,
    state: &mut S,
    left: impl FnOnce(&mut egui::Ui, &mut S),
    right: impl FnOnce(&mut egui::Ui, &mut S),
) {
    let orig_spacing = ui.spacing().item_spacing;
    let avail_w = ui.available_width();
    if avail_w >= breakpoint {
        let col_w = ((avail_w - gap) * 0.5).floor().max(160.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.allocate_ui_with_layout(
                Vec2::new(col_w, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.spacing_mut().item_spacing = orig_spacing;
                    ui.set_width(col_w);
                    left(ui, state);
                },
            );
            ui.add_space(gap);
            ui.allocate_ui_with_layout(
                Vec2::new(col_w, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.spacing_mut().item_spacing = orig_spacing;
                    ui.set_width(col_w);
                    right(ui, state);
                },
            );
        });
    } else {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = orig_spacing;
            left(ui, state);
            ui.add_space(gap);
            right(ui, state);
        });
    }
}

/// Renders a crisp card with a top colored accent stripe occupying the exact current container width.
pub fn studio_card(
    ui: &mut egui::Ui,
    accent: Option<Color32>,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    let resp = card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        add_contents(ui);
    });
    if let Some(col) = accent {
        if ui.is_rect_visible(resp.response.rect) {
            let r = resp.response.rect;
            let bar = egui::Rect::from_min_max(
                egui::pos2(r.left() + 10.0, r.top() + 1.0),
                egui::pos2(r.right() - 10.0, r.top() + 3.5),
            );
            ui.painter().rect_filled(bar, CornerRadius::same(2), col);
        }
    }
}

pub fn toggle_switch(ui: &mut egui::Ui, on: &mut bool, accent: Color32) -> egui::Response {
    let desired = Vec2::new(38.0, 20.0);
    let (rect, mut resp) = ui.allocate_exact_size(desired, egui::Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let how_on = ui.ctx().animate_bool_responsive(resp.id, *on);
        let bg = if *on {
            accent.lerp_to_gamma(ACCENT_INDIGO, 0.30)
        } else {
            Color32::from_rgb(56, 65, 82)
        };
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(10), bg);
        let r = rect.height() * 0.5 - 3.0;
        let cx = egui::lerp((rect.left() + r + 3.0)..=(rect.right() - r - 3.0), how_on);
        p.circle_filled(egui::pos2(cx, rect.center().y), r, Color32::WHITE);
    }
    resp
}
