use super::super::sdh::Kind;
use eframe::egui::{vec2, Color32, Rect, Shape, Stroke, Ui};

/// Reserve the same space for all marks, even with a right-to-left caption.
/// Vector paths keep the symbols independent of the installed text fonts.
pub(in crate::editor_ui) fn paint_marker(
    ui: &Ui,
    content: &mut Rect,
    color: Color32,
    kind: Option<Kind>,
) {
    if content.width() < 36. {
        return;
    }
    let p = ui.painter();
    let center = content.left_center() + vec2(8., 0.);
    let at = |x, y| center + vec2(x, y);
    let pen = Stroke::new(1.55, color);
    match kind {
        Some(Kind::Sound) => {
            p.add(Shape::closed_line(
                vec![
                    at(-7., -2.5),
                    at(-4., -2.5),
                    at(-0.5, -5.8),
                    at(-0.5, 5.8),
                    at(-4., 2.5),
                    at(-7., 2.5),
                ],
                pen,
            ));
            for r in [3.8, 7.2] {
                let arc = (-4..=4)
                    .map(|i| {
                        let a = i as f32 * 0.21;
                        at(r * a.cos(), r * a.sin())
                    })
                    .collect();
                p.add(Shape::line(arc, pen));
            }
        }
        Some(Kind::Music) => {
            p.add(Shape::line(
                vec![at(-3., 4.), at(-3., -4.), at(6., -6.), at(6., 2.)],
                pen,
            ));
            p.line_segment([at(-3., -2.), at(6., -4.)], pen);
            p.circle_filled(at(-4.6, 4.), 2.4, color);
            p.circle_filled(at(4.4, 2.), 2.4, color);
        }
        _ => {
            let rim = ui.visuals().text_color().gamma_multiply(0.35);
            p.circle(center, 5.8, color, Stroke::new(0.8, rim));
        }
    }
    content.min.x += 22.;
}
