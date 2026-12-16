use crate::theme::{BG_TRACK, BORDER_SUBTLE, TEXT_MUTED};
use eframe::egui::{self, Color32, CornerRadius, FontId, Pos2, Rect, Stroke, Vec2};
use soniccore_common::{EqBand, EqFilterType};
use soniccore_dsp::eq::ParametricEqBank;

const MIN_FREQ: f32 = 20.0;
const MAX_FREQ: f32 = 20000.0;
const MIN_DB: f32 = -12.0;
const MAX_DB: f32 = 12.0;

fn freq_to_x(freq: f32, rect: Rect) -> f32 {
    let t = (freq.clamp(MIN_FREQ, MAX_FREQ).ln() - MIN_FREQ.ln()) / (MAX_FREQ.ln() - MIN_FREQ.ln());
    rect.left() + t * rect.width()
}

fn x_to_freq(x: f32, rect: Rect) -> f32 {
    let t = ((x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0);
    (MIN_FREQ.ln() + t * (MAX_FREQ.ln() - MIN_FREQ.ln())).exp()
}

fn db_to_y(db: f32, rect: Rect) -> f32 {
    let t = (db.clamp(MIN_DB, MAX_DB) - MIN_DB) / (MAX_DB - MIN_DB);
    rect.bottom() - t * rect.height()
}

fn y_to_db(y: f32, rect: Rect) -> f32 {
    let t = ((rect.bottom() - y) / rect.height().max(1.0)).clamp(0.0, 1.0);
    MIN_DB + t * (MAX_DB - MIN_DB)
}

pub fn eq_graph(
    ui: &mut egui::Ui,
    bands: &mut [EqBand],
    enabled: bool,
    macro_bass: f32,
    macro_voice: f32,
    macro_treble: f32,
    accent: Color32,
    is_voice_zones: bool,
    selected_band: &mut Option<usize>,
) -> bool {
    let mut changed = false;

    // Zone bar above graph with adaptive compact labels & clip rect
    let zones: [(&str, &str, f32, f32); 6] = if is_voice_zones {
        [
            ("LOW RUMBLES", "RUMBLE", 20.0, 100.0),
            ("CORE VOICE", "CORE", 100.0, 350.0),
            ("BOX", "BOX", 350.0, 800.0),
            ("MID RANGE", "MID", 800.0, 3000.0),
            ("SIBILANCE", "SIB", 3000.0, 7000.0),
            ("AIR", "AIR", 7000.0, 20000.0),
        ]
    } else {
        [
            ("SUB BASS", "SUB", 20.0, 60.0),
            ("BASS", "BASS", 60.0, 250.0),
            ("LOW MIDS", "LMID", 250.0, 500.0),
            ("MID RANGE", "MID", 500.0, 2000.0),
            ("UPPER MIDS", "UMID", 2000.0, 6000.0),
            ("HIGHS", "HIGH", 6000.0, 20000.0),
        ]
    };

    let avail_w = ui.available_width().max(220.0);
    let graph_h = (avail_w * 0.24).clamp(155.0, 235.0);
    let zone_rect = ui.allocate_exact_size(Vec2::new(avail_w, 22.0), egui::Sense::hover()).0;
    let graph_rect = ui
        .allocate_exact_size(Vec2::new(avail_w, graph_h), egui::Sense::click_and_drag())
        .0;

    // Paint zone headers aligned to log-frequency axis cleanly clipped
    if ui.is_rect_visible(zone_rect) {
        let p = ui.painter();
        for (full_lbl, short_lbl, f0, f1) in zones {
            let x0 = freq_to_x(f0, graph_rect) + 1.0;
            let x1 = freq_to_x(f1, graph_rect) - 1.0;
            let r = Rect::from_min_max(Pos2::new(x0, zone_rect.top()), Pos2::new(x1, zone_rect.bottom()));
            p.rect_filled(r, CornerRadius::same(4), Color32::from_rgb(32, 39, 52));
            let txt = if r.width() < 64.0 { short_lbl } else { full_lbl };
            if r.width() >= 22.0 {
                p.with_clip_rect(r).text(
                    r.center(),
                    egui::Align2::CENTER_CENTER,
                    txt,
                    FontId::proportional(9.5),
                    TEXT_MUTED,
                );
            }
        }
    }

    let resp = ui.interact(graph_rect, ui.scope_id().with("eq_canvas"), egui::Sense::click_and_drag());

    // Drag / wheel interaction on colored band nodes
    if resp.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll.abs() > 0.1 {
            if let Some(idx) = *selected_band {
                if let Some(b) = bands.get_mut(idx) {
                    b.q = (b.q + scroll * 0.01).clamp(0.25, 10.0);
                    changed = true;
                }
            }
        }
    }

    if resp.drag_started() || resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let mut best: Option<(usize, f32)> = None;
            for (i, b) in bands.iter().enumerate() {
                let bx = freq_to_x(b.freq_hz, graph_rect);
                let by = db_to_y(b.gain_db, graph_rect);
                let d = pos.distance(Pos2::new(bx, by));
                if d < 18.0 && best.is_none_or(|(_, bd)| d < bd) {
                    best = Some((i, d));
                }
            }
            *selected_band = best.map(|(i, _)| i);
        }
    }

    if resp.dragged() {
        if let (Some(idx), Some(pos)) = (*selected_band, resp.interact_pointer_pos()) {
            if let Some(b) = bands.get_mut(idx) {
                b.freq_hz = x_to_freq(pos.x, graph_rect);
                b.gain_db = (y_to_db(pos.y, graph_rect) * 10.0).round() / 10.0;
                changed = true;
            }
        }
    }

    if resp.double_clicked() {
        if let Some(idx) = *selected_band {
            if let Some(b) = bands.get_mut(idx) {
                b.gain_db = 0.0;
                changed = true;
            }
        }
    }

    // Right-click nearest node cycles filter type or toggles enabled
    if resp.secondary_clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            for (i, b) in bands.iter_mut().enumerate() {
                let bx = freq_to_x(b.freq_hz, graph_rect);
                let by = db_to_y(b.gain_db, graph_rect);
                if pos.distance(Pos2::new(bx, by)) < 18.0 {
                    b.filter_type = match b.filter_type {
                        EqFilterType::Peak => EqFilterType::LowShelf,
                        EqFilterType::LowShelf => EqFilterType::HighShelf,
                        EqFilterType::HighShelf => EqFilterType::HighPass,
                        EqFilterType::HighPass => EqFilterType::LowPass,
                        EqFilterType::LowPass => EqFilterType::Peak,
                    };
                    *selected_band = Some(i);
                    changed = true;
                    break;
                }
            }
        }
    }

    if resp.drag_stopped() {
        // Keep selection visible for Q wheel adjustments
    }

    // Paint grid, frequency labels, response curve, and draggable points
    if ui.is_rect_visible(graph_rect) {
        let p = ui.painter_at(graph_rect.expand(4.0));
        p.rect_filled(graph_rect, CornerRadius::same(6), BG_TRACK);
        p.rect_stroke(graph_rect, CornerRadius::same(6), Stroke::new(1.0, BORDER_SUBTLE), egui::StrokeKind::Outside);

        // Horizontal dB lines
        for db in [-12.0_f32, -6.0, 0.0, 6.0, 12.0] {
            let y = db_to_y(db, graph_rect);
            let stroke = if db == 0.0 {
                Stroke::new(1.2, Color32::from_rgb(90, 100, 120))
            } else {
                Stroke::new(0.8, Color32::from_rgb(34, 40, 52))
            };
            p.line_segment([Pos2::new(graph_rect.left(), y), Pos2::new(graph_rect.right(), y)], stroke);
            // Skip bottom -12 dB label so it never collides with 20Hz frequency marker
            if db > -11.5 {
                let label = if db > 0.0 { format!("+{db:.0} dB") } else { format!("{db:.0} dB") };
                p.text(
                    Pos2::new(graph_rect.left() + 6.0, y + 2.0),
                    egui::Align2::LEFT_TOP,
                    label,
                    FontId::proportional(10.0),
                    TEXT_MUTED,
                );
            }
        }

        // Vertical log-frequency lines
        for (idx, &(freq, lbl)) in [
            (20.0, "20Hz"),
            (50.0, "50Hz"),
            (100.0, "100Hz"),
            (200.0, "200Hz"),
            (500.0, "500Hz"),
            (1000.0, "1kHz"),
            (2000.0, "2kHz"),
            (5000.0, "5kHz"),
            (10000.0, "10kHz"),
            (20000.0, "20kHz"),
        ]
        .iter()
        .enumerate()
        {
            let x = freq_to_x(freq, graph_rect);
            p.line_segment(
                [Pos2::new(x, graph_rect.top()), Pos2::new(x, graph_rect.bottom())],
                Stroke::new(0.8, Color32::from_rgb(34, 40, 52)),
            );
            let (pos_x, align) = if idx == 0 {
                (x + 4.0, egui::Align2::LEFT_BOTTOM)
            } else if idx == 9 {
                (x - 4.0, egui::Align2::RIGHT_BOTTOM)
            } else {
                (x, egui::Align2::CENTER_BOTTOM)
            };
            p.text(
                Pos2::new(pos_x, graph_rect.bottom() - 3.0),
                align,
                lbl,
                FontId::proportional(10.0),
                TEXT_MUTED,
            );
        }

        // Compute and plot exact biquad magnitude curve
        let steps = 160;
        let mut pts = Vec::with_capacity(steps + 1);
        for s in 0..=steps {
            let t = s as f32 / steps as f32;
            let f = (MIN_FREQ.ln() + t * (MAX_FREQ.ln() - MIN_FREQ.ln())).exp();
            let db = ParametricEqBank::magnitude_db_at(
                enabled,
                bands,
                macro_bass,
                macro_voice,
                macro_treble,
                f,
                96000.0,
            );
            let x = graph_rect.left() + t * graph_rect.width();
            let y = db_to_y(db, graph_rect);
            pts.push(Pos2::new(x, y));
        }

        let curve_color = if enabled {
            Color32::from_rgb(228, 234, 244)
        } else {
            TEXT_MUTED
        };
        p.add(egui::Shape::line(pts, Stroke::new(2.0, curve_color)));

        // Draw colored band control points
        for (i, b) in bands.iter().enumerate() {
            let bx = freq_to_x(b.freq_hz, graph_rect);
            let by = db_to_y(b.gain_db, graph_rect);
            let c = Color32::from_rgb(b.color_rgb[0], b.color_rgb[1], b.color_rgb[2]);
            let is_sel = *selected_band == Some(i);
            let r = if is_sel { 7.5 } else { 5.5 };
            if is_sel {
                p.circle_stroke(Pos2::new(bx, by), r + 3.0, Stroke::new(1.5, accent));
            }
            p.circle_filled(Pos2::new(bx, by), r, if b.enabled { c } else { TEXT_MUTED });
        }

        // Selected band badge in top-right of EQ graph
        if let Some(idx) = *selected_band {
            if let Some(b) = bands.get(idx) {
                let f_str = if b.freq_hz >= 1000.0 {
                    format!("{:.2} kHz", b.freq_hz / 1000.0)
                } else {
                    format!("{:.0} Hz", b.freq_hz)
                };
                let badge = format!("{} | {:+.1} dB | Q {:.2} | {:?}", f_str, b.gain_db, b.q, b.filter_type);
                p.text(
                    Pos2::new(graph_rect.right() - 10.0, graph_rect.top() + 8.0),
                    egui::Align2::RIGHT_TOP,
                    badge,
                    FontId::monospace(11.0),
                    accent,
                );
            }
        }
    }

    changed
}
