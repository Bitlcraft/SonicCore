use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    BrandWave,
    Sliders,
    Speaker,
    SpeakerMuted,
    Mic,
    MicMuted,
    DeviceHeadphones,
    StarFilled,
    StarOutline,
    Trash,
    Refresh,
    ArrowUp,
    ArrowDown,
    Plus,
    Close,
    Play,
    Stop,
    Record,
    Gamepad,
    ChatBubble,
    MusicNote,
    SpatialWaves,
}

pub fn paint_icon(p: &egui::Painter, rect: Rect, kind: IconKind, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height()) * 0.42;
    let st = Stroke::new((s * 0.24).clamp(1.2, 2.2), color);

    match kind {
        IconKind::BrandWave => {
            let heights = [0.45_f32, 0.95, 0.65, 1.0, 0.5];
            let bar_w = s * 0.28;
            let gap = s * 0.36;
            let start_x = c.x - gap * 2.0;
            for (i, h) in heights.iter().enumerate() {
                let x = start_x + i as f32 * gap;
                let half_h = s * h;
                let r = Rect::from_center_size(Pos2::new(x, c.y), Vec2::new(bar_w, half_h * 2.0));
                p.rect_filled(r, CornerRadius::same(2), color);
            }
        }
        IconKind::Sliders => {
            for (row, knob_x) in [(-0.55_f32, 0.25_f32), (0.0, -0.35), (0.55, 0.4)] {
                let y = c.y + row * s * 1.1;
                p.line_segment([Pos2::new(c.x - s, y), Pos2::new(c.x + s, y)], st);
                p.circle_filled(Pos2::new(c.x + knob_x * s, y), s * 0.24, color);
            }
        }
        IconKind::Speaker | IconKind::SpeakerMuted => {
            let pts = vec![
                Pos2::new(c.x - s * 0.85, c.y - s * 0.35),
                Pos2::new(c.x - s * 0.4, c.y - s * 0.35),
                Pos2::new(c.x + s * 0.15, c.y - s * 0.78),
                Pos2::new(c.x + s * 0.15, c.y + s * 0.78),
                Pos2::new(c.x - s * 0.4, c.y + s * 0.35),
                Pos2::new(c.x - s * 0.85, c.y + s * 0.35),
            ];
            p.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
            if kind == IconKind::Speaker {
                p.line_segment(
                    [Pos2::new(c.x + s * 0.48, c.y - s * 0.38), Pos2::new(c.x + s * 0.48, c.y + s * 0.38)],
                    st,
                );
                p.line_segment(
                    [Pos2::new(c.x + s * 0.82, c.y - s * 0.62), Pos2::new(c.x + s * 0.82, c.y + s * 0.62)],
                    st,
                );
            } else {
                p.line_segment(
                    [Pos2::new(c.x + s * 0.4, c.y - s * 0.38), Pos2::new(c.x + s * 0.95, c.y + s * 0.38)],
                    st,
                );
                p.line_segment(
                    [Pos2::new(c.x + s * 0.95, c.y - s * 0.38), Pos2::new(c.x + s * 0.4, c.y + s * 0.38)],
                    st,
                );
            }
        }
        IconKind::Mic | IconKind::MicMuted => {
            let cap = Rect::from_center_size(Pos2::new(c.x, c.y - s * 0.2), Vec2::new(s * 0.72, s * 1.15));
            p.rect_stroke(cap, CornerRadius::same(4), st, egui::StrokeKind::Middle);
            p.line_segment(
                [Pos2::new(c.x - s * 0.62, c.y + s * 0.05), Pos2::new(c.x - s * 0.62, c.y + s * 0.45)],
                st,
            );
            p.line_segment(
                [Pos2::new(c.x - s * 0.62, c.y + s * 0.45), Pos2::new(c.x + s * 0.62, c.y + s * 0.45)],
                st,
            );
            p.line_segment(
                [Pos2::new(c.x + s * 0.62, c.y + s * 0.45), Pos2::new(c.x + s * 0.62, c.y + s * 0.05)],
                st,
            );
            p.line_segment([Pos2::new(c.x, c.y + s * 0.45), Pos2::new(c.x, c.y + s * 0.9)], st);
            p.line_segment([Pos2::new(c.x - s * 0.4, c.y + s * 0.9), Pos2::new(c.x + s * 0.4, c.y + s * 0.9)], st);
            if kind == IconKind::MicMuted {
                p.line_segment(
                    [Pos2::new(c.x - s * 0.8, c.y + s * 0.7), Pos2::new(c.x + s * 0.8, c.y - s * 0.7)],
                    st,
                );
            }
        }
        IconKind::DeviceHeadphones => {
            p.circle_stroke(Pos2::new(c.x, c.y + s * 0.1), s * 0.72, st);
            let ear_l = Rect::from_center_size(Pos2::new(c.x - s * 0.68, c.y + s * 0.32), Vec2::new(s * 0.36, s * 0.65));
            let ear_r = Rect::from_center_size(Pos2::new(c.x + s * 0.68, c.y + s * 0.32), Vec2::new(s * 0.36, s * 0.65));
            p.rect_filled(ear_l, CornerRadius::same(2), color);
            p.rect_filled(ear_r, CornerRadius::same(2), color);
        }
        IconKind::StarFilled | IconKind::StarOutline => {
            let mut outer = Vec::with_capacity(10);
            for i in 0..10 {
                let r = if i % 2 == 0 { s * 0.95 } else { s * 0.42 };
                let a = -std::f32::consts::FRAC_PI_2 + (i as f32) * std::f32::consts::PI / 5.0;
                outer.push(Pos2::new(c.x + a.cos() * r, c.y + a.sin() * r));
            }
            if kind == IconKind::StarFilled {
                p.add(egui::Shape::closed_line(outer.clone(), st));
                p.circle_filled(c, s * 0.42, color);
            } else {
                p.add(egui::Shape::closed_line(outer, st));
            }
        }
        IconKind::Trash => {
            p.line_segment([Pos2::new(c.x - s * 0.7, c.y - s * 0.5), Pos2::new(c.x + s * 0.7, c.y - s * 0.5)], st);
            p.line_segment([Pos2::new(c.x - s * 0.28, c.y - s * 0.75), Pos2::new(c.x + s * 0.28, c.y - s * 0.75)], st);
            let bin = Rect::from_min_max(Pos2::new(c.x - s * 0.5, c.y - s * 0.32), Pos2::new(c.x + s * 0.5, c.y + s * 0.78));
            p.rect_stroke(bin, CornerRadius::same(2), st, egui::StrokeKind::Middle);
            p.line_segment([Pos2::new(c.x, c.y - s * 0.1), Pos2::new(c.x, c.y + s * 0.55)], st);
        }
        IconKind::Refresh => {
            p.circle_stroke(c, s * 0.68, st);
            let tip = Pos2::new(c.x + s * 0.68, c.y - s * 0.2);
            p.line_segment([tip, Pos2::new(tip.x - s * 0.35, tip.y - s * 0.2)], st);
            p.line_segment([tip, Pos2::new(tip.x + s * 0.1, tip.y - s * 0.4)], st);
        }
        IconKind::ArrowUp => {
            p.line_segment([Pos2::new(c.x, c.y + s * 0.7), Pos2::new(c.x, c.y - s * 0.7)], st);
            p.line_segment([Pos2::new(c.x, c.y - s * 0.7), Pos2::new(c.x - s * 0.5, c.y - s * 0.15)], st);
            p.line_segment([Pos2::new(c.x, c.y - s * 0.7), Pos2::new(c.x + s * 0.5, c.y - s * 0.15)], st);
        }
        IconKind::ArrowDown => {
            p.line_segment([Pos2::new(c.x, c.y - s * 0.7), Pos2::new(c.x, c.y + s * 0.7)], st);
            p.line_segment([Pos2::new(c.x, c.y + s * 0.7), Pos2::new(c.x - s * 0.5, c.y + s * 0.15)], st);
            p.line_segment([Pos2::new(c.x, c.y + s * 0.7), Pos2::new(c.x + s * 0.5, c.y + s * 0.15)], st);
        }
        IconKind::Plus => {
            p.line_segment([Pos2::new(c.x - s * 0.65, c.y), Pos2::new(c.x + s * 0.65, c.y)], st);
            p.line_segment([Pos2::new(c.x, c.y - s * 0.65), Pos2::new(c.x, c.y + s * 0.65)], st);
        }
        IconKind::Close => {
            p.line_segment([Pos2::new(c.x - s * 0.55, c.y - s * 0.55), Pos2::new(c.x + s * 0.55, c.y + s * 0.55)], st);
            p.line_segment([Pos2::new(c.x + s * 0.55, c.y - s * 0.55), Pos2::new(c.x - s * 0.55, c.y + s * 0.55)], st);
        }
        IconKind::Play => {
            let pts = vec![
                Pos2::new(c.x - s * 0.5, c.y - s * 0.7),
                Pos2::new(c.x + s * 0.75, c.y),
                Pos2::new(c.x - s * 0.5, c.y + s * 0.7),
            ];
            p.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        IconKind::Stop => {
            let box_r = Rect::from_center_size(c, Vec2::splat(s * 1.15));
            p.rect_filled(box_r, CornerRadius::same(2), color);
        }
        IconKind::Record => {
            p.circle_filled(c, s * 0.58, color);
        }
        IconKind::Gamepad => {
            let body = Rect::from_center_size(c, Vec2::new(s * 1.6, s * 1.0));
            p.rect_stroke(body, CornerRadius::same(4), st, egui::StrokeKind::Middle);
            p.line_segment([Pos2::new(c.x - s * 0.48, c.y), Pos2::new(c.x - s * 0.16, c.y)], st);
            p.line_segment([Pos2::new(c.x - s * 0.32, c.y - s * 0.16), Pos2::new(c.x - s * 0.32, c.y + s * 0.16)], st);
            p.circle_filled(Pos2::new(c.x + s * 0.36, c.y - s * 0.1), s * 0.14, color);
            p.circle_filled(Pos2::new(c.x + s * 0.52, c.y + s * 0.12), s * 0.14, color);
        }
        IconKind::ChatBubble => {
            let box_r = Rect::from_center_size(Pos2::new(c.x, c.y - s * 0.1), Vec2::new(s * 1.5, s * 1.1));
            p.rect_stroke(box_r, CornerRadius::same(3), st, egui::StrokeKind::Middle);
            p.line_segment(
                [Pos2::new(c.x - s * 0.3, c.y + s * 0.45), Pos2::new(c.x - s * 0.55, c.y + s * 0.8)],
                st,
            );
            p.line_segment(
                [Pos2::new(c.x - s * 0.55, c.y + s * 0.8), Pos2::new(c.x + s * 0.05, c.y + s * 0.45)],
                st,
            );
        }
        IconKind::MusicNote => {
            p.circle_filled(Pos2::new(c.x - s * 0.35, c.y + s * 0.52), s * 0.28, color);
            p.circle_filled(Pos2::new(c.x + s * 0.42, c.y + s * 0.38), s * 0.28, color);
            p.line_segment([Pos2::new(c.x - s * 0.12, c.y + s * 0.45), Pos2::new(c.x - s * 0.12, c.y - s * 0.65)], st);
            p.line_segment([Pos2::new(c.x + s * 0.65, c.y + s * 0.32), Pos2::new(c.x + s * 0.65, c.y - s * 0.78)], st);
            p.line_segment([Pos2::new(c.x - s * 0.12, c.y - s * 0.65), Pos2::new(c.x + s * 0.65, c.y - s * 0.78)], st);
        }
        IconKind::SpatialWaves => {
            p.circle_filled(Pos2::new(c.x - s * 0.45, c.y), s * 0.25, color);
            p.circle_stroke(Pos2::new(c.x - s * 0.45, c.y), s * 0.58, st);
            p.circle_stroke(Pos2::new(c.x - s * 0.45, c.y), s * 0.92, st);
        }
    }
}

pub fn icon_button(
    ui: &mut egui::Ui,
    size: Vec2,
    kind: IconKind,
    fill: Color32,
    border: Color32,
    icon_color: Color32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let bg = if resp.hovered() {
            fill.gamma_multiply(1.22)
        } else {
            fill
        };
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(6), bg);
        p.rect_stroke(rect, CornerRadius::same(6), Stroke::new(1.0, border), egui::StrokeKind::Inside);
        paint_icon(p, rect.shrink(size.x.min(size.y) * 0.18), kind, icon_color);
    }
    resp
}
