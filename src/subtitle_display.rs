//! Render Arabic and mixed-direction subtitles with shaping and Unicode bidi.
//! The logical cue string is never changed by this presentation layer.
use cosmic_text::{Align, Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, SwashCache};
use eframe::egui;
use std::{cell::RefCell, collections::VecDeque};

const ARABIC_FONT: &[u8] = include_bytes!("../assets/fonts/NotoSansArabic-Regular.ttf");

pub(crate) fn install_font(ctx: &egui::Context) {
    use egui::epaint::text::{FontInsert, FontPriority, InsertFontFamily};
    ctx.add_font(FontInsert::new(
        "SubLoader Arabic",
        egui::FontData::from_static(ARABIC_FONT),
        vec![
            InsertFontFamily { family: egui::FontFamily::Proportional, priority: FontPriority::Lowest },
            InsertFontFamily { family: egui::FontFamily::Monospace, priority: FontPriority::Lowest },
        ],
    ));
}

pub(crate) fn needs_rtl(text: &str) -> bool {
    text.chars().any(|c| matches!(c, '\u{0590}'..='\u{08ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{feff}' | '\u{200f}' | '\u{202b}' | '\u{202e}' | '\u{2067}'))
}

// A bounded texture cache avoids re-rasterizing visible cues every frame.
struct Entry {
    text: String,
    width: usize,
    scale: u32,
    color: egui::Color32,
    centered: bool,
    single_line: bool,
    height: usize,
    texture: egui::TextureHandle,
    truncated: bool,
}
struct Renderer {
    context: Option<egui::Context>,
    fonts: FontSystem,
    swash: SwashCache,
    textures: VecDeque<Entry>,
    pixels: usize,
}

impl Renderer {
    fn new() -> Self {
        let mut fonts = FontSystem::new();
        fonts.db_mut().load_font_data(ARABIC_FONT.to_vec());
        Self { context: None, fonts, swash: SwashCache::new(), textures: VecDeque::new(), pixels: 0 }
    }

    fn show(&mut self, ui: &mut egui::Ui, text: &str, centered: bool, single_line: bool) {
        // Texture IDs are scoped to one context, even on the same thread.
        if self.context.as_ref() != Some(ui.ctx()) {
            self.textures.clear();
            self.pixels = 0;
            self.context = Some(ui.ctx().clone());
        }
        let scale = ui.ctx().pixels_per_point().clamp(0.75, 3.0);
        let width = (ui.available_width().max(1.0) * scale).floor().clamp(1.0, 2048.0) as usize;
        let color = ui.visuals().text_color();
        let scale_bits = scale.to_bits();
        // Keep pathological input bounded. Original text remains intact for export.
        let cutoff = text.char_indices().nth(4096).map(|(i, _)| i).unwrap_or(text.len());
        let shown = &text[..cutoff];
        if let Some(i) = self.textures.iter().position(|e| e.text == shown && e.width == width && e.scale == scale_bits && e.color == color && e.centered == centered && e.single_line == single_line && (e.truncated || cutoff == text.len())) {
            let entry = self.textures.remove(i).unwrap();
            let (rect, response) = ui.allocate_exact_size(egui::vec2(width as f32 / scale, entry.height as f32 / scale), egui::Sense::hover());
            response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, response.enabled(), text));
            if ui.is_rect_visible(rect) {
                paint(ui, rect, &entry.texture);
            }
            if entry.truncated || cutoff < text.len() { ui.small("Preview shortened; export retains the full cue."); }
            self.textures.push_back(entry);
            return;
        }

        let line_height = 24.0 * scale;
        let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(16.0 * scale, line_height));
        if single_line {
            buffer.set_ellipsize(cosmic_text::Ellipsize::End(cosmic_text::EllipsizeHeightLimit::Lines(1)));
        }
        buffer.set_size(Some(width as f32), Some(line_height * 21.0));
        buffer.set_text(shown, &Attrs::new().family(Family::Name("Noto Sans Arabic")), Shaping::Advanced, centered.then_some(Align::Center));
        buffer.shape_until_scroll(&mut self.fonts, false);
        let lines = buffer.layout_runs().count();
        let truncated = lines > 20 || cutoff < text.len();
        let height = (lines.clamp(1, 20) as f32 * line_height).ceil() as usize;
        let (rect, response) = ui.allocate_exact_size(egui::vec2(width as f32 / scale, height as f32 / scale), egui::Sense::hover());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, response.enabled(), text));
        if ui.is_rect_visible(rect) {
            let mut pixels = vec![egui::Color32::TRANSPARENT; width * height];
            buffer.draw(&mut self.fonts, &mut self.swash, Color::rgb(color.r(), color.g(), color.b()), |x, y, w, h, rgba| {
                for dy in 0..h as i32 {
                    for dx in 0..w as i32 {
                        let (px, py) = (x + dx, y + dy);
                        if px < 0 || py < 0 || px >= width as i32 || py >= height as i32 { continue; }
                        let i = py as usize * width + px as usize;
                        let a = u32::from(rgba.a());
                        let alpha = (a + u32::from(pixels[i].a()) * (255 - a) / 255) as u8;
                        pixels[i] = egui::Color32::from_rgba_unmultiplied(rgba.r(), rgba.g(), rgba.b(), alpha);
                    }
                }
            });
            let texture = ui.ctx().load_texture("shaped subtitle", egui::ColorImage::new([width, height], pixels), egui::TextureOptions::LINEAR);
            paint(ui, rect, &texture);
            let area = width * height;
            while self.pixels + area > 8 * 1024 * 1024 || self.textures.len() >= 128 {
                if let Some(old) = self.textures.pop_front() { self.pixels -= old.width * old.height; } else { break; }
            }
            self.pixels += area;
            self.textures.push_back(Entry { text: shown.to_owned(), width, scale: scale_bits, color, centered, single_line, height, texture, truncated });
        }
        if truncated { ui.small("Preview shortened; export retains the full cue."); }
    }
}

fn paint(ui: &egui::Ui, rect: egui::Rect, texture: &egui::TextureHandle) {
    ui.painter().image(texture.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
}

thread_local! {
    static RENDERER: RefCell<Option<Renderer>> = const { RefCell::new(None) };
}

pub(crate) fn show(ui: &mut egui::Ui, text: &str, centered: bool) {
    if !needs_rtl(text) {
        if centered {
            ui.vertical_centered(|ui| { for line in text.lines() { ui.label(line); } });
        } else {
            ui.label(text);
        }
        return;
    }
    RENDERER.with(|r| r.borrow_mut().get_or_insert_with(Renderer::new).show(ui, text, centered, false));
}

/// Fit a shaped, centered timeline label on one line.
pub(crate) fn show_fragment(ui: &mut egui::Ui, text: &str) {
    RENDERER.with(|r| r.borrow_mut().get_or_insert_with(Renderer::new).show(ui, text, true, true));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn detects_mixed_direction() {
        assert!(needs_rtl("Hallo\nمرحبا 123!"));
        assert!(needs_rtl("שלום"));
        assert!(!needs_rtl("Grüße, 123!"));
    }
    #[test]
    fn shapes_arabic_with_embedded_font() {
        let mut renderer = Renderer::new();
        let mut buffer = Buffer::new(&mut renderer.fonts, Metrics::new(16.0, 24.0));
        buffer.set_size(Some(300.0), None);
        buffer.set_text("Hallo\nمرحبا", &Attrs::new().family(Family::Name("Noto Sans Arabic")), Shaping::Advanced, Some(Align::Center));
        buffer.shape_until_scroll(&mut renderer.fonts, false);
        let lines: Vec<_> = buffer.layout_runs().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[1].rtl);
        assert!(lines[1].glyphs.iter().all(|g| g.glyph_id != 0));
    }
}
