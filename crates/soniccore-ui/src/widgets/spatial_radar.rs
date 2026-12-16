use crate::theme::{BG_TRACK, BORDER_SUBTLE, TEXT_MUTED, TEXT_PRIMARY};
use eframe::egui::{self, Color32, FontId, Pos2, Stroke, Vec2};
use soniccore_common::SpatialSpeaker;

/// Interactive circular 7.1 speaker placement radar around listener head
pub fn spatial_radar(
    ui: &mut egui::Ui,
    speakers: &mut [SpatialSpeaker],
    enabled: bool,
    accent: Color32,
    size: f32,
    dragging_idx: &mut Option<usize>,
) -> bool {
    let mut changed = false;
    let size = size.clamp(140.0, 210.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::click_and_drag());
    let center = rect.center();
    let max_r = size * 0.42;

    if resp.drag_started() || resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let mut best = None;
            let mut best_d = 18.0_f32;
            for (i, sp) in speakers.iter().enumerate() {
                if sp.label == "LFE" {
                    continue;
                }
                let sp_pos = speaker_pos(center, max_r, sp.angle_deg, sp.distance);
                let d = pos.distance(sp_pos);
                if d < best_d {
                    best_d = d;
                    best = Some(i);
                }
            }
            *dragging_idx = best;
        }
    }

    if resp.dragged() {
        if let (Some(idx), Some(pos)) = (*dragging_idx, resp.interact_pointer_pos()) {
            if let Some(sp) = speakers.get_mut(idx) {
                let dx = pos.x - center.x;
                let dy = center.y - pos.y; // +Y is front (0 deg)
                let angle_deg = dx.atan2(dy).to_degrees().clamp(-180.0, 180.0);
                let dist = ((dx * dx + dy * dy).sqrt() / max_r).clamp(0.45, 1.25);
                sp.angle_deg = angle_deg;
                sp.distance = dist;
                changed = true;
            }
        }
    }
    if resp.drag_stopped() {
        *dragging_idx = None;
    }

    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        p.circle_filled(center, max_r + 10.0, BG_TRACK);
        p.circle_stroke(center, max_r + 10.0, Stroke::new(1.0, BORDER_SUBTLE));
        p.circle_stroke(center, max_r * 0.65, Stroke::new(0.8, Color32::from_rgb(38, 44, 58)));

        // Center listener head icon
        let head_col = if enabled { accent } else { TEXT_MUTED };
        p.circle_filled(center, 11.0, Color32::from_rgb(56, 64, 80));
        p.circle_stroke(center, 11.0, Stroke::new(1.5, head_col));
        p.line_segment(
            [Pos2::new(center.x, center.y - 11.0), Pos2::new(center.x, center.y - 16.0)],
            Stroke::new(2.0, head_col),
        );

        for (i, sp) in speakers.iter().enumerate() {
            if sp.label == "LFE" {
                continue;
            }
            let pos = speaker_pos(center, max_r, sp.angle_deg, sp.distance);
            let is_drag = *dragging_idx == Some(i);
            let ring_col = if !enabled {
                TEXT_MUTED
            } else if is_drag {
                Color32::WHITE
            } else {
                accent
            };
            p.circle_filled(pos, 11.0, Color32::from_rgb(32, 38, 48));
            p.circle_stroke(pos, 11.0, Stroke::new(1.5, ring_col));
            p.text(
                pos,
                egui::Align2::CENTER_CENTER,
                &sp.label,
                FontId::proportional(9.5),
                if enabled { TEXT_PRIMARY } else { TEXT_MUTED },
            );
        }
    }

    changed
}

fn speaker_pos(center: Pos2, max_r: f32, angle_deg: f32, dist: f32) -> Pos2 {
    let rad = angle_deg.to_radians();
    let r = max_r * dist.clamp(0.45, 1.25) * 0.85;
    Pos2::new(center.x + r * rad.sin(), center.y - r * rad.cos())
}
