//! Video overlay layout. Neighboring anchors share space only if occupied.
//! All lines at one position are shaped together in the caller's order.
use super::{horizontal, prefix, Caption, Cue, Format, Glyph, Layer, RENDERER};
use eframe::egui::{self, pos2, vec2, Color32, Rect, Ui};

fn position(line: &Caption<'_>) -> u8 {
    line.position
        .filter(|n| (1..=9).contains(n))
        .or_else(|| prefix(line.text).0)
        .unwrap_or(2)
}

fn stack(lines: &[Caption<'_>], anchor: u8) -> Cue {
    let mut glyphs = Vec::new();
    for line in lines {
        let mut cue = Cue::parse(line.text);
        if cue.glyphs.is_empty() {
            continue;
        }
        if let Some(color) = line.color {
            let [r, g, b, _] = color.to_srgba_unmultiplied();
            for glyph in &mut cue.glyphs {
                glyph.style.color = Some([r, g, b]);
            }
        }
        if !glyphs.is_empty() {
            glyphs.push(Glyph {
                ch: '\n',
                source: 0,
                style: Format::default(),
            });
        }
        glyphs.append(&mut cue.glyphs);
    }
    Cue {
        glyphs,
        align: horizontal(anchor),
        position: Some(anchor),
    }
}

// A lone anchor gets the full axis. Opposite edges share halves. When a
// middle anchor is also occupied, keep it at the center of the video.
fn axis(start: f32, length: f32, occupied: [bool; 3], index: usize) -> (f32, f32) {
    if occupied.iter().filter(|&&b| b).count() <= 1 {
        return (start, start + length);
    }
    let (n, i) = if occupied[1] {
        (3., index as f32)
    } else {
        (2., (index / 2) as f32)
    };
    let width = length / n;
    let gap = (width * 0.05).min(5.);
    let lo = start + i * width;
    (
        lo + if i > 0. { gap } else { 0. },
        lo + width - if i + 1. < n { gap } else { 0. },
    )
}

fn cell(frame: Rect, occupied: &[bool; 9], index: usize) -> Rect {
    let column = index % 3;
    let row = index / 3;
    let columns = std::array::from_fn(|i| occupied[row * 3 + i]);
    let rows = std::array::from_fn(|i| occupied[(2 - i) * 3..(3 - i) * 3].iter().any(|b| *b));
    let (l, r) = axis(frame.left(), frame.width(), columns, column);
    let (t, b) = axis(frame.top(), frame.height(), rows, 2 - row);
    Rect::from_min_max(pos2(l, t), pos2(r, b))
}

pub(super) fn paint(ui: &mut Ui, rect: Rect, lines: &[Caption<'_>]) {
    if rect.width() < 16. || rect.height() < 14. || !ui.is_rect_visible(rect) {
        return;
    }
    let safe = rect.shrink2(rect.size() * vec2(0.04, 0.055));
    let mut groups: [Vec<Caption<'_>>; 9] = std::array::from_fn(|_| Vec::new());
    for line in lines.iter().filter(|line| !line.text.trim().is_empty()) {
        groups[usize::from(position(line) - 1)].push(*line);
    }
    let occupied = std::array::from_fn(|i| !groups[i].is_empty());
    let scale = ui.ctx().pixels_per_point().clamp(0.75, 3.);
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    for (i, group) in groups
        .iter()
        .enumerate()
        .filter(|(_, group)| !group.is_empty())
    {
        let area = cell(safe, &occupied, i);
        let width = (area.width() * scale).round().clamp(1., 2048.) as usize;
        let px = width as f32 / area.width();
        let height = (area.height() * px).floor().clamp(1., 1536.) as usize;
        let size = (safe.width() * 0.047 * px)
            .min(width as f32 * 0.08)
            .clamp(6., 96.);
        let slot = ui.id().with(("speaker-caption", i));
        let key = egui::Id::new((group, width, height, size.to_bits()));
        let layer = ui
            .ctx()
            .data(|d| d.get_temp::<Layer>(slot))
            .filter(|layer| layer.key == key)
            .unwrap_or_else(|| {
                let cue = stack(group, i as u8 + 1);
                let (bitmap, bounds) =
                    RENDERER.with(|r| r.borrow_mut().raster(&cue, width, size, height));
                let image =
                    ui.ctx()
                        .load_texture("Subtitle preview", bitmap, egui::TextureOptions::LINEAR);
                let layer = Layer { key, image, bounds };
                ui.ctx().data_mut(|d| d.insert_temp(slot, layer.clone()));
                layer
            });
        let dims = layer.image.size_vec2() / px;
        let y = match i / 3 {
            0 => area.bottom() - dims.y,
            1 => area.center().y - dims.y * 0.5,
            _ => area.top(),
        };
        let origin = pos2(area.left(), y);
        let dst = Rect::from_min_size(origin, dims);
        let uv = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
        let p = painter.with_clip_rect(area.expand(3.).intersect(painter.clip_rect()));
        for b in &layer.bounds {
            let bounds = Rect::from_min_size(origin + b.min.to_vec2() / px, b.size() / px);
            p.rect_filled(
                bounds.expand2(vec2(3., 0.)),
                4.,
                Color32::from_black_alpha(64),
            );
        }
        let line_height = layer.bounds.first().map_or(size, |r| r.height() / 1.48);
        let outline = (line_height / px * 0.063).clamp(0.4, 2.1);
        for n in 0..8 {
            let delta = egui::Vec2::angled(n as f32 * std::f32::consts::FRAC_PI_4) * outline;
            p.image(layer.image.id(), dst.translate(delta), uv, Color32::BLACK);
        }
        p.image(layer.image.id(), dst, uv, Color32::WHITE);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{plain, speaker_style, style_speaker, Action, Align, Renderer};
    use super::*;

    fn caption(text: &str, position: Option<u8>) -> Caption<'_> {
        Caption {
            text,
            position,
            color: None,
        }
    }

    #[test]
    fn nine_positions_round_trip_and_inline_tags_survive_restyling() {
        let input = r"{\an9}<b>Å</b> <font color='red'><i>eins</i> <font color='cyan'>zwei</font></font>
<u>عربي</u> <unrecognized>";
        let color = Color32::from_rgb(15, 128, 237);
        assert_eq!(speaker_style(input), (None, Some(9)));
        for i in 1..=9 {
            let text = style_speaker(input, color, i);
            assert_eq!(
                text,
                format!(
                    r##"{{\an{i}}}<font color="#0F80ED"><b>Å</b> <i>eins</i> zwei
<u>عربي</u> <unrecognized></font>"##
                )
            );
            assert_eq!(plain(&text), plain(input));
            assert_eq!(speaker_style(&text), (Some(color), Some(i)));
            assert_eq!(style_speaker(&text, color, i), text);
            assert_eq!(position(&caption(&text, None)), i);
        }
        let (italic, _) = Cue::parse(input).edit(Action::Italic, 0..0).unwrap();
        assert_eq!(speaker_style(&italic).1, Some(9));
        let (left, _) = Cue::parse(&italic)
            .edit(Action::Align(Align::Left), 0..0)
            .unwrap();
        assert_eq!(speaker_style(&left).1, Some(7));
        assert_eq!(plain(r"{\an0}Hi"), r"{\an0}Hi");
        assert_eq!(
            speaker_style("<font color='#f00'>A</font> <font color='red'>B</font>"),
            (Some(Color32::RED), None)
        );
        assert_eq!(speaker_style("<font color='red'>A</font>B"), (None, None));
        assert_eq!(style_speaker("   ", color, 3), "   ");
    }

    #[test]
    fn every_combination_of_positions_gets_disjoint_space_at_its_anchor() {
        let frame = Rect::from_min_size(pos2(20., 50.), vec2(720., 405.));
        for mask in 1..512 {
            let used = std::array::from_fn(|i| mask & (1 << i) != 0);
            let mut cells = Vec::new();
            for i in (0..9).filter(|&i| used[i]) {
                let area = cell(frame, &used, i);
                let center = pos2(20. + (i % 3) as f32 * 360., 455. - (i / 3) as f32 * 202.5);
                assert!(area.is_positive() && frame.contains_rect(area) && area.contains(center));
                for other in &cells {
                    assert!(!area.intersect(*other).is_positive());
                }
                cells.push(area);
            }
        }
    }

    #[test]
    fn german_above_arabic_with_independent_embedded_and_preview_colors() {
        let german = caption(r"{\an9}<font color='red'><i>Guten Tag!</i></font>", None);
        let mut arabic = caption(r"{\an1}<font color='blue'>مرحبا!</font>", Some(9));
        arabic.color = Some(Color32::GREEN);
        assert_eq!(position(&german), 9);
        assert_eq!(position(&arabic), 9);
        let cue = stack(&[german, arabic], 9);
        assert!(cue.glyphs.first().unwrap().style.italic);
        assert!(!cue.glyphs.last().unwrap().style.italic);
        let (image, bounds) = Renderer::new().raster(&cue, 600, 28., 170);
        assert_eq!(bounds.len(), 2);
        assert!(bounds[0].bottom() <= bounds[1].top());
        for rect in &bounds {
            assert!((rect.right() - 600.).abs() < 2.);
        }
        let (upper, lower) = image
            .pixels
            .split_at(bounds[1].top() as usize * image.width());
        assert!(upper.iter().filter(|p| p.r() > 64 && p.g() < 10).count() > 20);
        assert!(lower.iter().filter(|p| p.g() > 64 && p.r() < 10).count() > 20);
        assert!(!image.pixels.iter().any(|p| p.b() > 32));
    }

    #[test]
    fn small_preview_keeps_all_six_pairs_including_the_final_line() {
        let mut pair = [caption("Warte kurz.", None), caption("انتظر لحظة.", None)].repeat(6);
        pair.last_mut().unwrap().color = Some(Color32::GREEN);
        let (image, bounds) = Renderer::new().raster(&stack(&pair, 2), 260, 24., 90);
        assert_eq!(bounds.len(), 12);
        assert!(image.height() <= 90);
        assert!(bounds.windows(2).all(|p| p[0].bottom() <= p[1].top()));
        let start = bounds.last().unwrap().top().floor() as usize * image.width();
        assert!(image.pixels[start..]
            .iter()
            .any(|p| p.g() > 64 && p.r() < 10));
    }

    #[test]
    fn simultaneous_layers_refresh_only_the_changed_speaker() {
        egui::__run_test_ui(|ui| {
            let mut lines: Vec<_> = (1..=9)
                .flat_map(|i| {
                    [
                        caption("Warte kurz.", Some(i)),
                        caption("انتظر لحظة.", Some(i)),
                    ]
                })
                .collect();
            let rect = Rect::from_min_size(ui.cursor().min, vec2(900., 540.));
            let paint_ids = |ui: &mut Ui, lines: &[Caption<'_>]| {
                paint(ui, rect, lines);
                std::array::from_fn::<_, 9, _>(|i| {
                    let slot = ui.id().with(("speaker-caption", i));
                    let layer = ui.ctx().data(|d| d.get_temp::<Layer>(slot)).unwrap();
                    assert_eq!(layer.bounds.len(), 2);
                    layer.image.id()
                })
            };
            let ids = paint_ids(ui, &lines);
            assert_eq!(ids, paint_ids(ui, &lines));
            lines[1].color = Some(Color32::RED);
            let revised = paint_ids(ui, &lines);
            assert_ne!(ids[0], revised[0]);
            assert_eq!(&ids[1..], &revised[1..]);
        });
    }
}
