use crate::theme::BG_TRACK;
use eframe::egui::{self, Color32, CornerRadius, Pos2, Stroke, Vec2};

/// Real-time responsive waveform visualizer for Chat & Mic AI Noise Cancellation cards
pub fn waveform_strip(ui: &mut egui::Ui, samples: &[f32], enabled: bool, accent: Color32, width: f32) {
    let width = width.clamp(120.0, 420.0);
    let height = 44.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::hover());

    if !ui.is_rect_visible(rect) {
        return;
    }

    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(6), BG_TRACK);

    let mid_y = rect.center().y;
    let count = samples.len().max(1);
    let step = rect.width() / count as f32;
    let color = if enabled {
        accent
    } else {
        Color32::from_rgb(80, 90, 110)
    };

    for (i, &v) in samples.iter().enumerate() {
        let x = rect.left() + (i as f32 + 0.5) * step;
        let amp = (v.clamp(0.0, 1.0).powf(0.65)) * (rect.height() * 0.44);
        let h = amp.max(1.5);
        p.line_segment(
            [Pos2::new(x, mid_y - h), Pos2::new(x, mid_y + h)],
            Stroke::new(2.0, color),
        );
    }
}
