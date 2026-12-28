//! Formatting is stored in the editable cue itself. Only the preview and list
//! hide markup. Character positions refer to the logical Unicode sequence.
use cosmic_text::{
    Align, Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, Style, SwashCache,
    UnderlineStyle, Weight,
};
use eframe::egui::{self, pos2, vec2, Color32, Rect, Ui};
use std::{cell::RefCell, ops::Range};

mod captions;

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
    position: Option<u8>,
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
        "font/" => return Some((3, None, true)),
        _ => {
            let mut args = s.strip_prefix("font ")?.trim();
            let mut found = false;
            while !args.is_empty() {
                let (field, rest) = args.split_once('=')?;
                let rest = rest.trim_start();
                let (value, remain) = if rest.starts_with(['"', '\'']) {
                    let quote = rest.chars().next()?;
                    let end = rest[1..].find(quote)? + 1;
                    (&rest[1..end], rest[end + 1..].trim_start())
                } else {
                    let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
                    (&rest[..end], rest[end..].trim_start())
                };
                match field.trim() {
                    "color" => color = Some(rgb(value)?),
                    "face" if !value.is_empty() => {}
                    "size" if value.parse::<i32>().is_ok() => {}
                    _ => return None,
                }
                found = true;
                args = remain;
            }
            if !found {
                return None;
            }
            3
        }
    };
    Some((key, color, s.starts_with('/')))
}

const MARKERS: [&str; 10] = [
    "", r"{\an1}", r"{\an2}", r"{\an3}", r"{\an4}", r"{\an5}", r"{\an6}", r"{\an7}", r"{\an8}",
    r"{\an9}",
];

pub(super) fn prefix(original: &str) -> (Option<u8>, &str) {
    let text = original.trim_start_matches([
        '\u{202b}', '\u{202a}', '\u{200f}', '\u{200e}', '\u{2067}', '\u{feff}',
    ]);
    if text.starts_with(r"{\an") {
        if let Some(&n @ b'1'..=b'9') = text.as_bytes().get(4) {
            if text.as_bytes().get(5) == Some(&b'}') {
                return (Some(n - b'0'), &text[6..]);
            }
        }
    }
    (None, original)
}

fn horizontal(position: u8) -> Align {
    match position % 3 {
        1 => Align::Left,
        0 => Align::Right,
        _ => Align::Center,
    }
}

fn reposition(current: Option<u8>, align: Align) -> Option<u8> {
    let row = (current.unwrap_or(2) - 1) / 3;
    let col = match align {
        Align::Left => 1,
        Align::Right => 3,
        _ => 2,
    };
    (row != 0 || col != 2).then_some(3 * row + col)
}

fn marker(position: Option<u8>) -> &'static str {
    MARKERS[position.unwrap_or_default() as usize]
}

/// Explicit preview values take priority over the style stored in the SRT.
#[derive(Clone, Copy, Debug, Hash)]
pub(super) struct Caption<'a> {
    pub text: &'a str,
    pub color: Option<Color32>,
    pub position: Option<u8>,
}

pub(super) fn ass_lines(text: &str) -> String {
    let mut out = String::new();
    let mut last = [false; 3];
    for g in Cue::parse(text).glyphs {
        let next = [g.style.italic, g.style.bold, g.style.underline];
        for (i, key) in ["i", "b", "u"].iter().enumerate() {
            if last[i] != next[i] {
                out.push_str(&format!(r"{{\{key}{}}}", u8::from(next[i])));
            }
        }
        last = next;
        out.push(g.ch);
    }
    for (i, key) in ["i", "b", "u"].iter().enumerate() {
        if last[i] {
            out.push_str(&format!(r"{{\{key}0}}"));
        }
    }
    out
}

pub(super) fn speaker_style(text: &str) -> (Option<Color32>, Option<u8>) {
    let cue = Cue::parse(text);
    let mut visible = cue.glyphs.iter().filter(|g| !g.ch.is_whitespace());
    let uniform = visible
        .next()
        .and_then(|g| g.style.color)
        .filter(|&rgb| visible.all(|g| g.style.color == Some(rgb)))
        .map(|[r, g, b]| Color32::from_rgb(r, g, b));
    (uniform, cue.position)
}

/// Replace only supported color tags. Keep inline styles, unknown literal
/// markup, whitespace, and Unicode ordering exactly as the author typed them.
pub(super) fn style_speaker(text: &str, color: Color32, position: u8) -> String {
    let (existing, mut body) = prefix(text);
    if body.trim().is_empty() {
        return text.to_owned();
    }
    let valid = (1..=9).contains(&position).then_some(position);
    let [r, g, b, _] = color.to_srgba_unmultiplied();
    let mut styled = format!(
        r##"{}<font color="#{r:02X}{g:02X}{b:02X}">"##,
        marker(valid.or(existing).or(Some(2)))
    );
    let mut depth = 0usize;
    while let Some((head, tail)) = body.split_once('<') {
        styled.push_str(head);
        if let Some(end) = tail.bytes().take(79).position(|b| b == b'>') {
            if let Some((3, _, close)) = tag(&tail[..end]) {
                if !close || depth > 0 {
                    if close {
                        depth -= 1;
                    } else {
                        depth += 1;
                    }
                    body = &tail[end + 1..];
                    continue;
                }
            }
        }
        styled.push('<');
        body = tail;
    }
    styled.push_str(body);
    styled.push_str("</font>");
    styled
}

impl Cue {
    fn parse(text: &str) -> Self {
        let (position, mut s) = prefix(text);
        let align = horizontal(position.unwrap_or(2));
        let mut glyphs = Vec::new();
        let mut i = text[..text.len() - s.len()].chars().count();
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
                                colors.push(rgb.or_else(|| colors.last().copied().flatten()));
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
                    color: colors.last().copied().flatten(),
                },
            });
            i += 1;
            s = &s[c.len_utf8()..];
        }
        Self {
            glyphs,
            align,
            position,
        }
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
            Action::Align(a) => {
                self.align = a;
                self.position = reposition(self.position, a);
            }
            Action::Clear if range.len() == self.glyphs.len() => {
                self.align = Align::Center;
                self.position = None;
            }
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
        let mut output = String::from(marker(self.position));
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
        let marker = marker(reposition(cue.position, a));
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

// Keep the font and glyph caches across frames. The texture cache lives in
// the egui context that uploaded each occupied speaker position.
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
        let explicit_rows = cue.glyphs.iter().filter(|g| g.ch == '\n').count() + 1;
        let mut size = size
            .min(max_height as f32 / explicit_rows as f32 / 1.48)
            .max(6.);
        let metrics = |s: f32| Metrics::new(s, (s * 1.48).ceil());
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
        let mut buffer = Buffer::new(&mut self.fonts, metrics(size));
        // Shape all paragraphs so wrapped lines count toward the same height
        // budget as explicit line breaks. A clipped viewport hides overflow.
        buffer.set_size(Some(width as f32), None);
        buffer.set_rich_text(rich, &base, Shaping::Advanced, Some(cue.align));
        let used = loop {
            buffer.shape_until_scroll(&mut self.fonts, false);
            let used = buffer
                .layout_runs()
                .last()
                .map_or(1, |r| (r.line_top + r.line_height).ceil() as usize);
            if used <= max_height || size <= 6. {
                break used;
            }
            let ratio = (max_height as f32 / used as f32).sqrt().clamp(0.25, 0.9);
            size = (size * ratio).max(6.);
            buffer.set_metrics(metrics(size));
        };
        // A very small panel may still have more rows than fit at 6px.
        // Project all glyphs into the bounded texture instead of dropping
        // the end of the dialogue. Keep its ASS horizontal anchor fixed.
        let h = used.min(max_height).max(1);
        let scale = h as f32 / used.max(1) as f32;
        let dx = width as f32
            * (1. - scale)
            * match cue.align {
                Align::Left => 0.,
                Align::Right => 1.,
                _ => 0.5,
            };
        let project = |x: f32, y: f32| pos2(x * scale + dx, y * scale);
        let mut bounds = Vec::new();
        for run in buffer.layout_runs() {
            let mut left = width as f32;
            let mut right = 0f32;
            for g in run.glyphs {
                left = left.min(g.x);
                right = right.max(g.x + g.w);
            }
            if right > left {
                bounds.push(Rect::from_min_max(
                    project(left, run.line_top),
                    project(right, run.line_top + run.line_height),
                ));
            }
        }
        let mut pixels = vec![Color32::TRANSPARENT; width * h];
        buffer.draw(
            &mut self.fonts,
            &mut self.swash,
            Color::rgb(255, 255, 255),
            |x, y, w, dy, c| {
                let min = project(x as f32, y as f32);
                let max = project(x as f32 + w as f32, y as f32 + dy as f32);
                for py in min.y as usize..(max.y.ceil() as usize).min(h) {
                    for px in min.x as usize..(max.x.ceil() as usize).min(width) {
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

pub(super) fn paint_captions(ui: &mut Ui, rect: Rect, lines: &[Caption<'_>]) {
    captions::paint(ui, rect, lines)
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
        assert_eq!(plain(r#"<font face="Arial">مرحبا</font>"#), "مرحبا");
        assert_eq!(
            plain(r#"<font face="Arial" size="20">Hallo<font/>"#),
            "Hallo"
        );
        assert_eq!(
            plain(r#"<font unknown="x">Hallo</font>"#),
            r#"<font unknown="x">Hallo</font>"#
        );
        assert!(
            speaker_style(r##"<font color="#ff0000"><font face="Arial">Hi</font></font>"##)
                .0
                .is_some()
        );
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
            let pair = ["<b>Guten Tag!</b>", "مرحبا!"].map(|text| Caption {
                text,
                color: None,
                position: None,
            });
            for _ in 0..2 {
                paint_captions(ui, rect, &pair);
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
