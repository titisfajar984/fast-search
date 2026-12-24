use crate::model::FileCategory;
use crate::ui::theme::Palette;
use egui::{pos2, vec2, Color32, Painter, Rect, Rounding, Sense, Stroke, Ui};

/// Crisp minimalist vector icons drawn with egui::Painter (consistent 1.5px stroke, zero emojis).
pub fn draw_search_icon(painter: &Painter, rect: Rect, color: Color32) {
    let c = rect.center() - vec2(1.5, 1.5);
    let r = rect.width().min(rect.height()) * 0.30;
    let stroke = Stroke::new(1.6_f32, color);
    painter.circle_stroke(c, r, stroke);
    let start = c + vec2(r * 0.72, r * 0.72);
    let end = rect.right_bottom() - vec2(2.0, 2.0);
    painter.line_segment([start, end], Stroke::new(1.8_f32, color));
}

pub fn draw_category_icon(ui: &mut Ui, category: FileCategory, size: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let p = ui.painter();
    let s = rect.width().min(rect.height());

    match category {
        FileCategory::All => {
            let color = Palette::INK;
            let gap = s * 0.14;
            let box_s = (s - gap * 3.0) * 0.5;
            for r in 0..2 {
                for c in 0..2 {
                    let min = pos2(
                        rect.left() + gap + c as f32 * (box_s + gap),
                        rect.top() + gap + r as f32 * (box_s + gap),
                    );
                    p.rect_stroke(
                        Rect::from_min_size(min, vec2(box_s, box_s)),
                        Rounding::same(1.8),
                        Stroke::new(1.3_f32, color),
                    );
                }
            }
        }
        FileCategory::Folder => {
            let color = Palette::FOLDER;
            let tab = Rect::from_min_max(
                pos2(rect.left() + s * 0.10, rect.top() + s * 0.18),
                pos2(rect.left() + s * 0.48, rect.top() + s * 0.36),
            );
            let body = Rect::from_min_max(
                pos2(rect.left() + s * 0.10, rect.top() + s * 0.30),
                pos2(rect.right() - s * 0.10, rect.bottom() - s * 0.14),
            );
            p.rect_filled(tab, Rounding::same(2.0), color);
            p.rect_filled(body, Rounding::same(2.5), color);
        }
        FileCategory::Image => {
            let color = Palette::IMAGE;
            let frame = rect.shrink(s * 0.12);
            p.rect_stroke(frame, Rounding::same(2.5), Stroke::new(1.4_f32, color));
            p.circle_filled(
                pos2(
                    frame.left() + frame.width() * 0.32,
                    frame.top() + frame.height() * 0.32,
                ),
                s * 0.08,
                color,
            );
            let b = frame.bottom() - 1.5;
            p.line_segment(
                [pos2(frame.left() + 2.0, b), pos2(frame.center().x, frame.center().y)],
                Stroke::new(1.4_f32, color),
            );
            p.line_segment(
                [pos2(frame.center().x, frame.center().y), pos2(frame.right() - 2.0, b)],
                Stroke::new(1.4_f32, color),
            );
        }
        FileCategory::Video => {
            let color = Palette::VIDEO;
            let frame = rect.shrink(s * 0.12);
            p.rect_stroke(frame, Rounding::same(2.5), Stroke::new(1.4_f32, color));
            let tri = vec![
                pos2(frame.center().x - s * 0.10, frame.center().y - s * 0.16),
                pos2(frame.center().x - s * 0.10, frame.center().y + s * 0.16),
                pos2(frame.center().x + s * 0.18, frame.center().y),
            ];
            p.add(egui::Shape::convex_polygon(tri, color, Stroke::NONE));
        }
        FileCategory::Audio => {
            let color = Palette::AUDIO;
            let stroke = Stroke::new(1.5_f32, color);
            let x1 = rect.left() + s * 0.35;
            let x2 = rect.left() + s * 0.72;
            p.line_segment(
                [pos2(x1, rect.top() + s * 0.25), pos2(x1, rect.bottom() - s * 0.28)],
                stroke,
            );
            p.line_segment(
                [pos2(x2, rect.top() + s * 0.18), pos2(x2, rect.bottom() - s * 0.34)],
                stroke,
            );
            p.line_segment(
                [pos2(x1, rect.top() + s * 0.25), pos2(x2, rect.top() + s * 0.18)],
                stroke,
            );
            p.circle_filled(pos2(x1 - s * 0.07, rect.bottom() - s * 0.26), s * 0.10, color);
            p.circle_filled(pos2(x2 - s * 0.07, rect.bottom() - s * 0.32), s * 0.10, color);
        }
        FileCategory::Code => {
            let color = Palette::CODE;
            let stroke = Stroke::new(1.5_f32, color);
            let cy = rect.center().y;
            p.line_segment(
                [pos2(rect.left() + s * 0.34, cy - s * 0.22), pos2(rect.left() + s * 0.14, cy)],
                stroke,
            );
            p.line_segment(
                [pos2(rect.left() + s * 0.14, cy), pos2(rect.left() + s * 0.34, cy + s * 0.22)],
                stroke,
            );
            p.line_segment(
                [pos2(rect.right() - s * 0.34, cy - s * 0.22), pos2(rect.right() - s * 0.14, cy)],
                stroke,
            );
            p.line_segment(
                [pos2(rect.right() - s * 0.14, cy), pos2(rect.right() - s * 0.34, cy + s * 0.22)],
                stroke,
            );
        }
        FileCategory::Archive => {
            let color = Palette::ARCHIVE;
            let frame = rect.shrink(s * 0.14);
            p.rect_stroke(frame, Rounding::same(2.5), Stroke::new(1.4_f32, color));
            p.line_segment(
                [
                    pos2(frame.left(), frame.top() + frame.height() * 0.35),
                    pos2(frame.right(), frame.top() + frame.height() * 0.35),
                ],
                Stroke::new(1.4_f32, color),
            );
            p.rect_filled(
                Rect::from_center_size(
                    pos2(frame.center().x, frame.center().y + 1.5),
                    vec2(s * 0.18, s * 0.18),
                ),
                Rounding::same(1.0),
                color,
            );
        }
        FileCategory::Document | FileCategory::Other => {
            let color = if category == FileCategory::Document {
                Palette::DOC
            } else {
                Palette::INK_SECONDARY
            };
            let doc = Rect::from_min_max(
                pos2(rect.left() + s * 0.18, rect.top() + s * 0.10),
                pos2(rect.right() - s * 0.18, rect.bottom() - s * 0.10),
            );
            p.rect_stroke(doc, Rounding::same(2.5), Stroke::new(1.4_f32, color));
            let l1 = doc.top() + doc.height() * 0.35;
            let l2 = doc.top() + doc.height() * 0.58;
            p.line_segment(
                [pos2(doc.left() + 3.0, l1), pos2(doc.right() - 3.0, l1)],
                Stroke::new(1.2_f32, color),
            );
            p.line_segment(
                [pos2(doc.left() + 3.0, l2), pos2(doc.right() - 5.0, l2)],
                Stroke::new(1.2_f32, color),
            );
        }
    }
}

pub fn draw_drive_dot(ui: &mut Ui, online: bool, scanning: bool, external: bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
    let color = if scanning {
        Palette::AMBER
    } else if !online {
        Palette::INK_MUTED
    } else if external {
        Palette::IMAGE
    } else {
        Palette::LIME
    };
    ui.painter().circle_filled(rect.center(), 4.0_f32, color);
}

/// Draws a sleek lime-green horizontal progress bar like the reference's "Monthly spending limit" bar.
pub fn draw_storage_bar(ui: &mut Ui, used_ratio: f32, height: f32) {
    let ratio = used_ratio.clamp(0.0, 1.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let p = ui.painter();
    let r = Rounding::same(height * 0.5);
    p.rect_filled(rect, r, Palette::PILL_BG);
    if ratio > 0.01 {
        let fill_color = if ratio > 0.90 {
            Palette::AMBER
        } else {
            Palette::LIME
        };
        let fill_rect = Rect::from_min_size(rect.min, vec2(rect.width() * ratio, rect.height()));
        p.rect_filled(fill_rect, r, fill_color);
    }
}
