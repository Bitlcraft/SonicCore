use crate::theme::{BG_TRACK, BORDER_SUBTLE, TEXT_MUTED};
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};

/// Studio vertical volume fader with embedded live peak meter and double-click reset to 100%
pub fn vertical_fader(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash,
    volume: &mut f32,
    peak: f32,
    muted: bool,
    accent: Color32,
    height: f32,
) -> bool {
    let mut changed = false;
    let width = 56.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::click_and_drag());

    if resp.double_clicked() {
        *volume = 1.0;
        changed = true;
    } else if resp.dragged() || resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let pad = 12.0;
            let top = rect.top() + pad;
            let bot = rect.bottom() - pad;
            let norm = 1.0 - ((pos.y - top) / (bot - top).max(1.0)).clamp(0.0, 1.0);
            if (*volume - norm).abs() > 1e-4 {
                *volume = norm;
                changed = true;
            }
        }
    }

    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let pad = 12.0;
        let top = rect.top() + pad;
        let bot = rect.bottom() - pad;
        let track_h = (bot - top).max(1.0);
        let cx = rect.center().x;

        // Faint dB tick marks
        for i in 0..=4 {
            let y = top + track_h * (i as f32 / 4.0);
            p.line_segment(
                [Pos2::new(cx - 18.0, y), Pos2::new(cx - 12.0, y)],
                Stroke::new(1.0, Color32::from_rgb(58, 66, 82)),
            );
            p.line_segment(
                [Pos2::new(cx + 12.0, y), Pos2::new(cx + 18.0, y)],
                Stroke::new(1.0, Color32::from_rgb(58, 66, 82)),
            );
        }

        // Track background
        let track_rect = Rect::from_min_max(Pos2::new(cx - 3.5, top), Pos2::new(cx + 3.5, bot));
        p.rect_filled(track_rect, CornerRadius::same(3), BG_TRACK);

        // Live peak meter inside track
        let peak_clamped = peak.clamp(0.0, 1.0);
        if peak_clamped > 0.005 && !muted {
            let meter_h = track_h * peak_clamped.powf(0.55);
            let meter_rect = Rect::from_min_max(
                Pos2::new(cx - 2.5, bot - meter_h),
                Pos2::new(cx + 2.5, bot),
            );
            p.rect_filled(meter_rect, CornerRadius::same(2), accent.gamma_multiply(0.55));
        }

        // Active fill up to thumb
        let thumb_y = bot - track_h * volume.clamp(0.0, 1.0);
        let fill_color = if muted {
            TEXT_MUTED
        } else {
            accent.gamma_multiply(0.85)
        };
        let fill_rect = Rect::from_min_max(Pos2::new(cx - 2.0, thumb_y), Pos2::new(cx + 2.0, bot));
        p.rect_filled(fill_rect, CornerRadius::same(2), fill_color);

        // White studio fader cap
        let cap_rect = Rect::from_center_size(Pos2::new(cx, thumb_y), Vec2::new(16.0, 24.0));
        let cap_bg = if resp.hovered() || resp.dragged() {
            Color32::WHITE
        } else {
            Color32::from_rgb(235, 240, 248)
        };
        p.rect_filled(cap_rect, CornerRadius::same(4), cap_bg);
        p.rect_stroke(cap_rect, CornerRadius::same(4), Stroke::new(1.0, BORDER_SUBTLE), egui::StrokeKind::Outside);
        // Center indicator line on fader cap
        p.line_segment(
            [Pos2::new(cx - 4.5, thumb_y), Pos2::new(cx + 4.5, thumb_y)],
            Stroke::new(1.5, accent),
        );
    }

    let _ = id_salt;
    changed
}
