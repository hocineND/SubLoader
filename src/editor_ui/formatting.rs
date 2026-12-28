//! Formatting is stored in the editable cue itself. Only the preview and list
//! hide markup. Character positions refer to the logical Unicode sequence.
use cosmic_text::{
    Align, Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, Style, SwashCache,
    UnderlineStyle, Weight,
};
use eframe::egui::{self, pos2, vec2, Color32, Rect, Ui};
use std::{cell::RefCell, ops::Range};

const FONT: &[u8] = include_bytes!("../../assets/fonts/NotoSansArabic-Regular.ttf");

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
struct Format {
    bold: bool,
    italic: bool,
    underline: bool,
    color: Option<[u8; 3]>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    Bold,
    Italic,
    Underline,
    Color(Option<[u8; 3]>),
    Align(Align),
    Clear,
}

struct Glyph {
    ch: char,
    source: usize,
    style: Format,
}
struct Cue {
    glyphs: Vec<Glyph>,
    align: Align,
}

fn rgb(value: &str) -> Option<[u8; 3]> {
    let v = value.trim().trim_matches(['\'', '"']);
    match v {
        "red" => Some([255, 0, 0]),
        "yellow" => Some([255, 255, 0]),
        "blue" => Some([0, 0, 255]),
        "white" => Some([255; 3]),
        "black" => Some([0; 3]),
        "green" => Some([0, 128, 0]),
        "orange" => Some([255, 165, 0]),
        "purple" => Some([128, 0, 128]),
        "teal" => Some([0, 128, 128]),
        "maroon" => Some([128, 0, 0]),
        "navy" => Some([0, 0, 128]),
        "olive" => Some([128, 128, 0]),
        "gray" | "grey" => Some([128; 3]),
        "silver" => Some([192; 3]),
        "lime" => Some([0, 255, 0]),
        "cyan" | "aqua" => Some([0, 255, 255]),
        "magenta" | "fuchsia" => Some([255, 0, 255]),
        _ => {
            let hex = v.strip_prefix('#')?;
            if !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
                return None;
            }
            let hex = match hex.len() {
                3 => hex.chars().flat_map(|c| [c, c]).collect::<String>(),
                6 => hex.to_string(),
                _ => return None,
            };
            let n = u32::from_str_radix(&hex, 16).ok()?;
            Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
        }
    }
}

// Unsupported tags are literal text. Never consume a whole angle-bracketed
// phrase just because it looks like markup.
fn tag(raw: &str) -> Option<(usize, Option<[u8; 3]>, bool)> {
    let s = raw.trim().to_ascii_lowercase();
    let name = s.strip_prefix('/').unwrap_or(&s);
    let mut color = None;
    let key = match name {
        "b" => 0,
        "i" => 1,
        "u" => 2,
        "font" if s.starts_with('/') => 3,
        _ => {
            let arg = s.strip_prefix("font ")?;
            let (field, value) = arg.split_once('=')?;
            if field.trim() != "color" {
                return None;
            }
            color = Some(rgb(value)?);
            3
        }
    };
    Some((key, color, s.starts_with('/')))
}

fn marker(align: Align) -> &'static str {
    match align {
        Align::Left => r"{\an1}",
        Align::Right => r"{\an3}",
        _ => "",
    }
}

fn prefix(text: &str) -> (Align, &str) {
    for (name, alignment) in [
        (r"{\an1}", Align::Left),
        (r"{\an2}", Align::Center),
        (r"{\an3}", Align::Right),
    ] {
        if let Some(t) = text.strip_prefix(name) {
            return (alignment, t);
        }
    }
    (Align::Center, text)
}

impl Cue {
    fn parse(text: &str) -> Self {
        let (align, mut s) = prefix(text);
        let mut glyphs = Vec::new();
        let mut i = text.len() - s.len(); // ASCII prefix
        let mut depth = [0usize; 3];
        let mut colors = Vec::new();
        while let Some(c) = s.chars().next() {
            if c == '<' {
                if let Some(end) = s.bytes().take(80).position(|b| b == b'>') {
                    if let Some((key, rgb, close)) = tag(&s[1..end]) {
                        let matched = if key == 3 {
                            if close {
                                colors.pop().is_some()
                            } else {
                                colors.push(rgb.unwrap());
                                true
                            }
                        } else if close && depth[key] == 0 {
                            false
                        } else {
                            if close {
                                depth[key] -= 1
                            } else {
                                depth[key] += 1
                            }
                            true
                        };
                        if matched {
                            i += s[..=end].chars().count();
                            s = &s[end + 1..];
                            continue;
                        }
                    }
                }
            }
            glyphs.push(Glyph {
                ch: c,
                source: i,
                style: Format {
                    bold: depth[0] > 0,
                    italic: depth[1] > 0,
                    underline: depth[2] > 0,
                    color: colors.last().copied(),
                },
            });
            i += 1;
            s = &s[c.len_utf8()..];
        }
        Self { glyphs, align }
    }

    fn selected(&self, range: Range<usize>) -> Range<usize> {
        if range.is_empty() {
            return 0..self.glyphs.len();
        }
        let pos = |n| self.glyphs.partition_point(|g| g.source < n);
        pos(range.start)..pos(range.end)
    }

    fn active(&self, which: Action, range: Range<usize>) -> bool {
        if let Action::Align(a) = which {
            return self.align == a;
        }
        !range.is_empty()
            && self.glyphs[range].iter().all(|g| match which {
                Action::Bold => g.style.bold,
                Action::Italic => g.style.italic,
                Action::Underline => g.style.underline,
                Action::Color(c) => g.style.color == c,
                _ => false,
            })
    }

    fn edit(&mut self, action: Action, raw: Range<usize>) -> Option<(String, Range<usize>)> {
        let range = self.selected(raw.clone());
        if self.glyphs.is_empty() || range.is_empty() {
            return None;
        }
        let active = self.active(action, range.clone());
        match action {
            Action::Align(a) => self.align = a,
            Action::Clear if range.len() == self.glyphs.len() => self.align = Align::Center,
            _ => {}
        }
        for g in &mut self.glyphs[range.clone()] {
            match action {
                Action::Bold => g.style.bold = !active,
                Action::Italic => g.style.italic = !active,
                Action::Underline => g.style.underline = !active,
                Action::Color(color) => g.style.color = color,
                Action::Clear => g.style = Format::default(),
                _ => {}
            }
        }
        let mut output = String::from(marker(self.align));
        let mut sel = 0..0;
        let mut pos = output.len();
        let mut last = Format::default();
        for (i, g) in self.glyphs.iter().enumerate() {
            let start = output.len();
            transition(&mut output, last, g.style);
            pos += output.len() - start; // formatting tags are ASCII
            if i == range.start {
                sel.start = pos
            }
            output.push(g.ch);
            pos += 1;
            if i + 1 == range.end {
                sel.end = pos
            }
            last = g.style;
        }
        transition(&mut output, last, Format::default());
        if raw.is_empty() {
            let caret = self.glyphs.partition_point(|g| g.source < raw.start);
            let restored = Cue::parse(&output);
            let index = restored.glyphs.get(caret).map_or(sel.end, |g| g.source);
            sel = index..index;
        }
        Some((output, sel))
    }
}

// Close only the suffix that changed. This keeps nested styles balanced when
// a selection crosses a previous boundary or removes one of several attributes.
fn transition(out: &mut String, old: Format, new: Format) {
    if old == new {
        return;
    }
    let first = if old.bold != new.bold {
        0
    } else if old.italic != new.italic {
        1
    } else if old.underline != new.underline {
        2
    } else {
        3
    };
    if old.color.is_some() {
        out.push_str("</font>")
    }
    if first <= 2 && old.underline {
        out.push_str("</u>")
    }
    if first <= 1 && old.italic {
        out.push_str("</i>")
    }
    if first == 0 && old.bold {
        out.push_str("</b>")
    }
    if first == 0 && new.bold {
        out.push_str("<b>")
    }
    if first <= 1 && new.italic {
        out.push_str("<i>")
    }
    if first <= 2 && new.underline {
        out.push_str("<u>")
    }
    if let Some([r, g, b]) = new.color {
        out.push_str(&format!(r##"<font color="#{r:02X}{g:02X}{b:02X}">"##))
    }
}

pub(super) fn plain(text: &str) -> String {
    if !text.contains('<') {
        return prefix(text).1.to_string();
    }
    Cue::parse(text).glyphs.into_iter().map(|g| g.ch).collect()
}

fn icon(ui: &mut Ui, action: Action, label: &str, active: bool) -> egui::Response {
    let width = if matches!(action, Action::Color(_)) {
        40.
    } else {
        29.
    };
    let (r, response) = ui.allocate_exact_size(vec2(width, 30.), egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, response.enabled(), active, label)
    });
    let p = ui.painter();
    let center = r.center();
    let col = if active {
        ui.visuals().hyperlink_color
    } else {
        ui.visuals().strong_text_color()
    };
    if active || response.hovered() || response.has_focus() {
        p.rect_filled(
            r,
            5.,
            if active {
                ui.visuals().hyperlink_color.gamma_multiply(0.18)
            } else {
                ui.visuals().widgets.hovered.weak_bg_fill
            },
        );
    }
    let line = |x: f32, y: f32, x2: f32, y2: f32, w: f32, color: Color32| {
        p.line_segment([center + vec2(x, y), center + vec2(x2, y2)], (w, color));
    };
    match action {
        Action::Align(a) => {
            for i in 0..4 {
                let l = if i % 2 == 0 { 16. } else { 10. };
                let x = match a {
                    Align::Left => -8.,
                    Align::Right => 8. - l,
                    _ => -l / 2.,
                };
                let y = (i as f32 - 1.5) * 4.;
                line(x, y, x + l, y, 1.65, col);
            }
        }
        Action::Italic => {
            line(-2., -6., 6., -6., 2., col);
            line(-6., 6., 2., 6., 2., col);
            line(2., -6., -2., 6., 2.2, col);
        }
        Action::Clear => {
            line(-8., -6., 4., -6., 1.9, col);
            line(-2., -6., -4., 6., 1.9, col);
            line(1., 1., 7., 7., 1.6, col);
            line(1., 7., 7., 1., 1.6, col);
        }
        button => {
            let (letter, x) = match button {
                Action::Bold => ("B", 0.),
                Action::Underline => ("U", 0.),
                _ => ("A", -5.),
            };
            let text = |x| {
                p.text(
                    center + vec2(x, -1.),
                    egui::Align2::CENTER_CENTER,
                    letter,
                    egui::FontId::proportional(17.),
                    col,
                );
            };
            text(x);
            match button {
                Action::Bold => text(0.8),
                Action::Underline => line(-6., 8., 6., 8., 1.5, col),
                Action::Color(c) => {
                    let color = c.map_or(ui.visuals().hyperlink_color, |[r, g, b]| {
                        Color32::from_rgb(r, g, b)
                    });
                    line(-13., 8., 3., 8., 3., color);
                    line(6., -1., 10., 3., 1.6, col);
                    line(10., 3., 14., -1., 1.6, col);
                }
                _ => {}
            }
        }
    }
    response.on_hover_text(label)
}

pub(super) fn toolbar(ui: &mut Ui, text: &mut String, editor_id: egui::Id) -> bool {
    use egui::text::{CCursor, CCursorRange};
    let mut state = egui::TextEdit::load_state(ui.ctx(), editor_id).unwrap_or_default();
    let selected = state
        .cursor
        .char_range()
        .map(|r| r.as_sorted_char_range())
        .map(|r| r.start.0..r.end.0)
        .unwrap_or(0..0);
    let mut cue = Cue::parse(text);
    let visible = cue.selected(selected.clone());
    let color = cue.glyphs.get(visible.start).and_then(|g| g.style.color);
    let mut command = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(2., 3.);
        for (action, label) in [
            (Action::Bold, "Bold"),
            (Action::Italic, "Italic"),
            (Action::Underline, "Underline"),
            (Action::Color(color), "Text color"),
            (Action::Align(Align::Left), "Align left"),
            (Action::Align(Align::Center), "Center"),
            (Action::Align(Align::Right), "Align right"),
            (Action::Clear, "Clear formatting"),
        ] {
            let active = cue.active(action, visible.clone()) && action != Action::Color(None);
            let response = icon(ui, action, label, active);
            if matches!(action, Action::Color(_)) {
                egui::Popup::menu(&response).show(|ui| {
                    ui.horizontal(|ui| {
                        for (name, rgb) in [
                            ("White", [255, 255, 255]),
                            ("Yellow", [255, 226, 60]),
                            ("Orange", [255, 140, 56]),
                            ("Red", [253, 86, 86]),
                            ("Green", [94, 237, 130]),
                            ("Cyan", [68, 227, 255]),
                            ("Blue", [84, 145, 255]),
                            ("Violet", [193, 135, 255]),
                        ] {
                            let [r, g, b] = rgb;
                            if ui
                                .add_sized(
                                    vec2(21., 21.),
                                    egui::Button::new("").fill(Color32::from_rgb(r, g, b)),
                                )
                                .on_hover_text(name)
                                .clicked()
                            {
                                command = Some(Action::Color(Some(rgb)));
                                ui.close();
                            }
                        }
                    });
                    if ui.button("Default color").clicked() {
                        command = Some(Action::Color(None));
                        ui.close();
                    }
                });
            } else if response.clicked() {
                command = Some(action)
            }
        }
    });
    let Some(action) = command else { return false };
    // Alignment belongs to the whole cue. Avoid touching any inline tags,
    // including syntax that this editor does not recognize.
    let (updated, range) = if let Action::Align(a) = action {
        let (_, body) = prefix(text);
        if body.is_empty() || a == cue.align {
            return false;
        }
        let before = text.len() - body.len();
        let marker = marker(a);
        let after = marker.len();
        let map = |i: usize| i.saturating_sub(before) + after;
        (
            format!("{marker}{body}"),
            map(selected.start)..map(selected.end),
        )
    } else {
        let Some(updated) = cue.edit(action, selected) else {
            return false;
        };
        updated
    };
    if updated == *text {
        return false;
    }
    *text = updated;
    state.cursor.set_char_range(Some(CCursorRange::two(
        CCursor::new(range.start),
        CCursor::new(range.end),
    )));
    egui::TextEdit::store_state(ui.ctx(), editor_id, state);
    ui.memory_mut(|m| m.request_focus(editor_id));
    true
}

// Draw shaped glyphs, not the underlying SRT syntax. Cache the last texture
// per visible track so normal video frames only issue small textured draws.
struct Renderer {
    fonts: FontSystem,
    swash: SwashCache,
}
thread_local! {
    static RENDERER: RefCell<Renderer> = RefCell::new(Renderer::new());
}

#[derive(Clone)]
struct Layer {
    key: egui::Id,
    image: egui::TextureHandle,
    bounds: Vec<Rect>,
}

impl Renderer {
    fn new() -> Self {
        let mut fonts = FontSystem::new();
        fonts.db_mut().load_font_data(FONT.to_vec());
        Self {
            fonts,
            swash: SwashCache::new(),
        }
    }

    fn raster(
        &mut self,
        cue: &Cue,
        width: usize,
        size: f32,
        max_height: usize,
    ) -> (egui::ColorImage, Vec<Rect>) {
        let line_height = (size * 1.48).ceil();
        let base = Attrs::new()
            .family(Family::SansSerif)
            .weight(Weight::MEDIUM);
        let mut spans: Vec<(String, Format)> = Vec::new();
        for glyph in &cue.glyphs {
            if spans.last().is_none_or(|s| s.1 != glyph.style) {
                spans.push((String::new(), glyph.style))
            }
            spans.last_mut().unwrap().0.push(glyph.ch);
        }
        let rich = spans.iter().map(|(text, fmt)| {
            let mut a = base.clone();
            if text.chars().any(|c| {
                matches!(c, '\u{0600}'..='\u{08ff}' | '\u{fb50}'..='\u{fdff}' | '\u{fe70}'..='\u{feff}')
            }) {
                a = a.family(Family::Name("Noto Sans Arabic"));
            }
            if fmt.bold {
                a = a.weight(Weight::BOLD)
            }
            if fmt.italic {
                a = a.style(Style::Italic)
            }
            if fmt.underline {
                a = a.underline(UnderlineStyle::Single)
            }
            if let Some([r, g, b]) = fmt.color {
                a = a.color(Color::rgb(r, g, b));
            }
            (text.as_str(), a)
        });
        let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(size, line_height));
        let height =
            ((max_height as f32 / line_height).floor().clamp(1., 10.) * line_height).max(1.);
        buffer.set_size(Some(width as f32), Some(height + line_height));
        buffer.set_rich_text(rich, &base, Shaping::Advanced, Some(cue.align));
        buffer.shape_until_scroll(&mut self.fonts, false);
        let mut bounds = Vec::new();
        let mut used = 1usize;
        for run in buffer.layout_runs() {
            used = used.max((run.line_top + run.line_height).ceil() as usize);
            let mut left = width as f32;
            let mut right = 0f32;
            for g in run.glyphs {
                left = left.min(g.x);
                right = right.max(g.x + g.w);
            }
            if right > left {
                bounds.push(Rect::from_min_max(
                    pos2(left, run.line_top),
                    pos2(right, run.line_top + run.line_height),
                ));
            }
        }
        // Inspect one extra line to detect overflow. Reduce the type before
        // clipping unusually long dialogue in a small video frame.
        if used > height as usize && size > 10.0 {
            return self.raster(cue, width, (size * 0.8).max(10.), max_height);
        }
        let h = used.min(height as usize).max(1);
        let mut pixels = vec![Color32::TRANSPARENT; width * h];
        buffer.draw(
            &mut self.fonts,
            &mut self.swash,
            Color::rgb(255, 255, 255),
            |x, y, w, dy, c| {
                let x0 = x.max(0) as usize;
                let y0 = y.max(0) as usize;
                let y1 = y.saturating_add_unsigned(dy).max(0) as usize;
                let x1 = x.saturating_add_unsigned(w).max(0) as usize;
                for py in y0..y1.min(h) {
                    for px in x0..x1.min(width) {
                        let pixel = &mut pixels[py * width + px];
                        let a = u32::from(c.a());
                        let alpha = (a + (255 - a) * u32::from(pixel.a()) / 255) as u8;
                        *pixel = Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha);
                    }
                }
            },
        );
        (egui::ColorImage::new([width, h], pixels), bounds)
    }
}

pub(super) fn paint(ui: &mut Ui, rect: Rect, lines: &[&str]) {
    if rect.width() < 16. || rect.height() < 14. || !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let scale = ui.ctx().pixels_per_point().clamp(0.75, 3.);
    let width = (rect.width() * 0.92 * scale).round().clamp(1., 2048.) as usize;
    let px = width as f32 / (rect.width() * 0.92);
    // Bound raster work independently of the 64 KiB editor input limit.
    // The full cue remains available in the text editor and SRT export.
    let tracks: Vec<_> = lines
        .iter()
        .copied()
        .filter(|s| !s.trim().is_empty())
        .take(6)
        .collect();
    let count = tracks.len().max(1) as f32;
    let height = ((rect.height() * 0.86 / count) * px)
        .floor()
        .clamp(8., 768.) as usize;
    let size = (width as f32 * 0.047)
        .min(height as f32 / 1.5)
        .clamp(6., 96.);
    let mut bottom = rect.bottom() - rect.height() * 0.055;
    for (i, text) in tracks.into_iter().enumerate().rev() {
        let cutoff = text.char_indices().nth(2048).map_or(text.len(), |(n, _)| n);
        let part = &text[..cutoff];
        let slot = ui.id().with(("video-caption", i));
        let key = egui::Id::new((part, width, height));
        let layer = ui
            .ctx()
            .data(|d| d.get_temp::<Layer>(slot))
            .filter(|l| l.key == key)
            .unwrap_or_else(|| {
                let cue = Cue::parse(part);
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
        let origin = pos2(rect.center().x - dims.x / 2., bottom - dims.y);
        let dst = Rect::from_min_size(origin, dims);
        let uv = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
        for b in &layer.bounds {
            let bounds = Rect::from_min_size(origin + b.min.to_vec2() / px, b.size() / px);
            painter.rect_filled(
                bounds.expand2(vec2(4., 0.)),
                4.,
                Color32::from_black_alpha(54),
            );
        }
        let outline = (size / px * 0.063).clamp(0.8, 2.1);
        for n in 0..8 {
            let delta = egui::Vec2::angled(n as f32 * std::f32::consts::FRAC_PI_4) * outline;
            painter.image(layer.image.id(), dst.translate(delta), uv, Color32::BLACK);
        }
        painter.image(layer.image.id(), dst, uv, Color32::WHITE);
        bottom = dst.top();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn styles_follow_visible_unicode_characters() {
        let mut cue = Cue::parse("Ö 🙂 مرحبا!");
        let (bold, range) = cue.edit(Action::Bold, 4..9).unwrap();
        assert_eq!(bold, "Ö 🙂 <b>مرحبا</b>!");
        assert_eq!(range, 7..12);
        let (italic, range) = Cue::parse(&bold).edit(Action::Italic, range).unwrap();
        assert_eq!(italic, "Ö 🙂 <b><i>مرحبا</i></b>!");
        let (undo, _) = Cue::parse(&italic).edit(Action::Clear, range).unwrap();
        assert_eq!(undo, "Ö 🙂 مرحبا!");
    }

    #[test]
    fn toggling_partial_styles_and_alignment_is_balanced() {
        let (t, _) = Cue::parse("<b>abc</b>").edit(Action::Bold, 4..5).unwrap();
        assert_eq!(t, "<b>a</b>b<b>c</b>");
        let (t, _) = Cue::parse(&t)
            .edit(Action::Align(Align::Right), 0..0)
            .unwrap();
        assert_eq!(t, r"{\an3}<b>a</b>b<b>c</b>");
        let (t, _) = Cue::parse(&t)
            .edit(Action::Align(Align::Left), 0..0)
            .unwrap();
        assert!(t.starts_with(r"{\an1}"));
        let (t, _) = Cue::parse(&t).edit(Action::Clear, 0..0).unwrap();
        assert_eq!(t, "abc");
    }

    #[test]
    fn color_and_underline_keep_text_and_unknown_markup() {
        let input = "A&B <unknown>\nسؤال؟";
        let (a, _) = Cue::parse(input).edit(Action::Underline, 0..0).unwrap();
        let (b, _) = Cue::parse(&a)
            .edit(Action::Color(Some([10, 128, 255])), 0..0)
            .unwrap();
        assert_eq!(
            b,
            format!(r##"<u><font color="#0A80FF">{input}</font></u>"##)
        );
        assert_eq!(plain(&b), input);
        assert_eq!(plain("<B>Hallo</B> <3"), "Hallo <3");
        assert_eq!(plain("2 < 5 > 1"), "2 < 5 > 1");
    }

    #[test]
    fn styled_glyphs_are_visible_and_aligned() {
        let mut renderer = Renderer::new();
        for text in ["Ärztin", "مرحبا!"] {
            let mut cue = Cue::parse(&format!(
                "<font color='#ff0000'><b><u>{text}</u></b></font>"
            ));
            for align in [Align::Left, Align::Center, Align::Right] {
                cue.align = align;
                let (bitmap, bounds) = renderer.raster(&cue, 330, 24., 80);
                assert!(
                    bitmap
                        .pixels
                        .iter()
                        .filter(|p| p.r() > 64 && p.g() < 10)
                        .count()
                        > 20
                );
                assert_eq!(bounds.len(), 1);
                match align {
                    Align::Left => assert!(bounds[0].left().abs() < 2.),
                    Align::Right => assert!((bounds[0].right() - 330.).abs() < 2.),
                    _ => assert!((bounds[0].center().x - 165.).abs() < 2.),
                }
            }
        }
    }

    #[test]
    fn video_overlay_does_not_move_widgets() {
        egui::__run_test_ui(|ui| {
            let mut text = String::from("Guten Tag!");
            assert!(!toolbar(ui, &mut text, ui.id().with("text")));
            let cursor = ui.cursor();
            let rect = Rect::from_min_size(cursor.min, vec2(600., 280.));
            for _ in 0..2 {
                paint(ui, rect, &["<b>Guten Tag!</b>", "مرحبا!"]);
                assert_eq!(cursor, ui.cursor());
            }
        });
    }
    #[test]
    fn toolbar_click_preserves_selected_text_and_focus() {
        use egui::text::{CCursor, CCursorRange};
        let ctx = egui::Context::default();
        let mut text = "Hi Welt!".to_string();
        let id = egui::Id::new("edited-cue");
        let mut state = egui::text_edit::TextEditState::default();
        state.cursor.set_char_range(Some(CCursorRange::two(
            CCursor::new(3usize),
            CCursor::new(7usize),
        )));
        state.store(&ctx, id);
        let mut clicked = false;
        let pos = pos2(14., 15.);
        for event in [None, Some(true), Some(false)] {
            let mut input = egui::RawInput::default();
            input.events.push(egui::Event::PointerMoved(pos));
            if let Some(pressed) = event {
                input.events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                });
            }
            let _ = ctx.run_ui(input, |ui| {
                ui.set_width(360.);
                clicked |= toolbar(ui, &mut text, id);
                ui.add(egui::TextEdit::multiline(&mut text).id(id));
            });
        }
        assert!(clicked);
        assert_eq!(text, "Hi <b>Welt</b>!");
        let range = egui::TextEdit::load_state(&ctx, id)
            .unwrap()
            .cursor
            .char_range()
            .unwrap()
            .as_sorted_char_range();
        assert_eq!(range.start.0..range.end.0, 6..10);
    }
}
