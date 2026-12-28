//! User-directed catalog matching. The folder scan never sends filenames anywhere.
use super::{artwork::Identity, LibraryPrefs};
use crate::{
    collection::{Collection, Title},
    model::Media,
    posters,
};
use eframe::egui;
use std::collections::HashMap;

impl LibraryPrefs {
    pub(crate) fn remember_title(&mut self, title: &posters::Title) {
        let item = Identity::from_catalog(title);
        self.matches.entry(item.key()).or_insert(item);
    }
    pub(super) fn assign(&mut self, old: String, item: Identity) {
        // Re-matching an already assigned title also updates its original aliases.
        for entry in self.matches.values_mut().filter(|m| m.key() == old) {
            let episode = entry.episode;
            *entry = item.clone();
            if item.series && episode.is_some() {
                entry.episode = episode;
            }
        }
        let mut canonical = item.clone();
        canonical.episode = None;
        self.matches.insert(canonical.key(), canonical);
        self.matches.insert(old, item);
    }

    pub(super) fn apply_matches(&self, library: &mut Collection) {
        if self.matches.is_empty() {
            return;
        }
        let mut grouped: Vec<Title> = Vec::new();
        let mut destinations = HashMap::<String, usize>::new();
        for mut title in std::mem::take(&mut library.titles) {
            if let Some(item) = self.matches.get(&title.key()) {
                title.title = item.name.clone();
                title.media = item.media();
                title.year = item.year;
                for track in &mut title.files {
                    if !item.series {
                        track.season = None;
                        track.episode = None;
                    } else if let Some((s, e)) = item.episode {
                        track.season = Some(s);
                        track.episode = Some(e);
                    }
                }
            }
            let slot = *destinations.entry(title.key()).or_insert(grouped.len());
            if let Some(existing) = grouped.get_mut(slot) {
                existing.files.extend(title.files);
            } else {
                grouped.push(title);
            }
        }
        for t in &mut grouped {
            t.files
                .sort_by_key(|f| (f.season, f.episode, f.language.clone()));
        }
        library.titles = grouped;
    }
}

pub(super) struct Matching {
    pub key: String,
    original: String,
    name: String,
    year: String,
    series: bool,
    single: bool,
    season: String,
    episode: String,
    picker: posters::Picker,
    chosen: Option<Identity>,
}
impl Matching {
    pub fn new(title: &Title) -> Self {
        let first = title.files.first();
        Self {
            key: title.key(),
            original: title.title.clone(),
            name: if title.media == Media::All {
                String::new()
            } else {
                title.title.clone()
            },
            year: title.year.map(|y| y.to_string()).unwrap_or_default(),
            series: title.media == Media::Series || first.is_some_and(|f| f.episode.is_some()),
            single: title.files.len() == 1 && title.media != Media::Series,
            season: first.and_then(|t| t.season).unwrap_or(1).to_string(),
            episode: first.and_then(|t| t.episode).unwrap_or(1).to_string(),
            picker: Default::default(),
            chosen: None,
        }
    }

    fn value(&self) -> Option<Identity> {
        let mut item = if let Some(chosen) = self.chosen.clone() {
            chosen
        } else {
            let name = self.name.trim();
            if name.is_empty() || name.chars().any(char::is_control) {
                return None;
            }
            let year = if self.year.is_empty() {
                None
            } else {
                Some(
                    self.year
                        .parse()
                        .ok()
                        .filter(|n| (1888..=2100).contains(n))?,
                )
            };
            Identity {
                name: name.into(),
                year,
                series: self.series,
                ..Default::default()
            }
        };
        if item.series && self.single {
            item.episode = Some((
                self.season.parse().ok().filter(|&n| n <= 999)?,
                self.episode
                    .parse()
                    .ok()
                    .filter(|n| (1..=9999).contains(n))?,
            ));
        }
        Some(item)
    }

    fn form(&mut self, ui: &mut egui::Ui, online: bool, picked: &mut Option<Identity>) {
        ui.heading("Match title");
        ui.add(egui::Label::new(&self.original).truncate())
            .on_hover_text(&self.original);
        ui.weak("This changes Library only. Files keep their names and locations.");
        let label = ui.label("Title");
        let mut changed = ui
            .add(
                egui::TextEdit::singleline(&mut self.name)
                    .char_limit(160)
                    .desired_width(f32::INFINITY)
                    .hint_text("Movie or series name"),
            )
            .labelled_by(label.id)
            .changed();
        ui.horizontal_wrapped(|ui| {
            if self.single {
                changed |= ui
                    .selectable_value(&mut self.series, false, "Movie")
                    .changed();
                changed |= ui
                    .selectable_value(&mut self.series, true, "TV series")
                    .changed();
            } else {
                ui.strong(if self.series { "TV series" } else { "Movie" });
            }
            let l = ui.label("Year");
            changed |= ui
                .add(
                    egui::TextEdit::singleline(&mut self.year)
                        .hint_text("Optional")
                        .char_limit(4)
                        .desired_width(80.),
                )
                .labelled_by(l.id)
                .changed();
        });
        if changed {
            self.chosen = None;
            self.picker = Default::default();
        }
        if self.series && self.single {
            ui.horizontal_wrapped(|ui| {
                for (label, value) in [("Season", &mut self.season), ("Episode", &mut self.episode)]
                {
                    let l = ui.label(label);
                    ui.add(
                        egui::TextEdit::singleline(value)
                            .char_limit(4)
                            .desired_width(54.),
                    )
                    .labelled_by(l.id);
                }
            });
        }
        if online {
            if let Some(chosen) = &self.chosen {
                ui.strong(format!("Cinemeta · {}", chosen.imdb));
            } else {
                ui.weak("Only the title and type are sent to Cinemeta when you look up posters.");
                if ui
                    .add_enabled(
                        self.name.trim().chars().count() >= 2 && !self.picker.pending(),
                        egui::Button::new("Find posters"),
                    )
                    .clicked()
                {
                    self.picker.lookup_library(
                        ui,
                        &self.name,
                        if self.series {
                            Media::Series
                        } else {
                            Media::Movie
                        },
                    );
                    ui.ctx().request_repaint();
                }
            }
        } else {
            ui.weak("Local match only. Enable online sources and Show posters to use Cinemeta.");
        }
        if online {
            if let Some(message) = self.picker.match_message() {
                ui.colored_label(ui.visuals().warn_fg_color, message);
            }
        }
        let value = self.value();
        if value.is_none() && !self.name.trim().is_empty() {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                if !self.year.is_empty()
                    && !self
                        .year
                        .parse::<u32>()
                        .is_ok_and(|y| (1888..=2100).contains(&y))
                {
                    "Use a year from 1888 to 2100 or leave it blank."
                } else if self.series && self.single {
                    "Use season 0–999 and episode 1–9999."
                } else {
                    "Check the title."
                },
            );
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("Cancel").clicked() {
                ui.close();
            }
            let label = if self.chosen.is_some() {
                "Use this match"
            } else {
                "Use local title"
            };
            if ui
                .add_enabled(value.is_some(), egui::Button::new(label))
                .clicked()
            {
                *picked = value;
                ui.close();
            }
        });
    }

    fn gallery(&mut self, ui: &mut egui::Ui, stacked: bool) {
        if !self.picker.browsing() {
            return;
        }
        let pending = self.picker.pending();
        let top = ui.cursor().min;
        if let Some(title) = self.picker.show(ui) {
            self.name = title.name.clone();
            self.year = title.year.clone();
            self.chosen = Some(Identity::from_catalog(&title));
            self.picker = Default::default();
        } else if stacked && pending && !self.picker.pending() && self.picker.browsing() {
            // On a short window the form can fill the viewport on its own.
            ui.scroll_to_rect(
                egui::Rect::from_min_size(top, egui::vec2(1., 1.)),
                Some(egui::Align::TOP),
            );
        }
    }

    pub fn dialog(&mut self, ctx: &egui::Context, online: bool) -> (Option<Identity>, bool) {
        let mut picked = None;
        let frame = egui::Frame::popup(&ctx.global_style()).inner_margin(16);
        let modal = egui::Modal::new("match_saved_title".into())
            .frame(frame)
            .show(ctx, |ui| {
                let size = ctx.content_rect().size();
                let browsing = online && self.picker.browsing();
                let width = (size.x - 64.).clamp(120., if browsing { 1300. } else { 620. });
                let height = (size.y - 64.).clamp(48., 1000.);
                let wide = browsing && width >= 820.;
                // egui remembers the size of the original form. Reset the budget on
                // every frame so asynchronous results can use the current viewport.
                ui.set_width(width);
                ui.set_max_height(height);
                let scroll = |id: &'static str| {
                    egui::ScrollArea::vertical()
                        .id_salt((id, &self.key))
                        .min_scrolled_height(1.)
                        .max_height(height)
                        .auto_shrink([false, !wide])
                };
                let form = scroll(if wide {
                    "match_fields"
                } else if browsing {
                    "match_stack"
                } else {
                    "match_local"
                });
                let results = scroll("match_results");
                if wide {
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width((width * 0.30).clamp(298., 336.));
                            ui.set_max_height(height);
                            form.show(ui, |ui| self.form(ui, online, &mut picked));
                        });
                        ui.separator();
                        ui.vertical(|ui| {
                            ui.set_max_height(height);
                            results.show(ui, |ui| self.gallery(ui, false));
                        });
                    });
                } else {
                    // A single scroll target keeps every field and the gallery
                    // reachable even in a short, narrow window.
                    form.show(ui, |ui| {
                        self.form(ui, online, &mut picked);
                        if browsing && self.picker.browsing() {
                            ui.separator();
                            self.gallery(ui, true);
                        }
                    });
                }
            });
        (picked, modal.should_close())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, vec2, Context, Event, FullOutput, Pos2, RawInput, Rect, Vec2};

    fn new_match() -> Matching {
        let mut m = Matching::new(&Title {
            title: "Test series".into(),
            media: Media::Series,
            ..Default::default()
        });
        m.single = true;
        m
    }

    fn fixture(n: usize) -> posters::Picker {
        let rows = (1..=n).map(|i| posters::parse(&serde_json::json!({
            "id":format!("tt{i:07}"), "type":"series", "name":format!("Test series {i}"), "releaseInfo":"2026"
        }), Media::Series).unwrap()).collect();
        posters::Picker::match_fixture(rows, false)
    }

    fn frame(
        ctx: &Context,
        m: &mut Matching,
        size: Vec2,
        online: bool,
        events: Vec<Event>,
    ) -> FullOutput {
        ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                events,
                ..Default::default()
            },
            |ui| {
                m.dialog(ui.ctx(), online);
            },
        )
    }

    fn visible(out: &FullOutput, text: &str) -> Option<(Pos2, Rect)> {
        out.shapes.iter().find_map(|s| {
            let egui::Shape::Text(t) = &s.shape else {
                return None;
            };
            let center = t.pos + t.galley.size() * 0.5;
            (t.galley.text() == text && s.clip_rect.contains(center))
                .then_some((center, s.clip_rect))
        })
    }

    #[test]
    fn matching_gallery_expands_after_initial_form_and_accepts_a_card() {
        for size in [vec2(1500., 936.), vec2(1920., 1080.), vec2(940., 670.)] {
            let ctx = Context::default();
            crate::theme::apply_theme(&ctx, false, false, true);
            let mut m = new_match();
            for _ in 0..3 {
                frame(&ctx, &mut m, size, true, vec![]);
            }
            m.picker = fixture(18);
            for _ in 0..3 {
                frame(&ctx, &mut m, size, true, vec![]);
            }
            let out = frame(&ctx, &mut m, size, true, vec![]);
            let (at, clip) = visible(&out, "No poster").expect("first available card");
            assert!(
                clip.height() > size.y * 0.70,
                "clip {clip:?}, screen {size:?}"
            );
            let (name, _) = visible(&out, "Test series 1").expect("entire first row fits");
            assert!(name.y > at.y && at.y > clip.top() + 80.);
            for pressed in [true, false] {
                frame(
                    &ctx,
                    &mut m,
                    size,
                    true,
                    vec![
                        Event::PointerMoved(at),
                        Event::PointerButton {
                            pos: at,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: Default::default(),
                        },
                    ],
                );
            }
            assert_eq!(m.chosen.as_ref().unwrap().imdb, "tt0000001");
            assert_eq!(m.value().unwrap().episode, Some((1, 1)));
        }
    }

    #[test]
    fn matching_short_window_scroll_reaches_results_and_local_mode_stays_local() {
        let ctx = Context::default();
        crate::theme::apply_theme(&ctx, true, false, true);
        let mut m = new_match();
        let size = vec2(432., 326.);
        m.picker = fixture(4);
        for _ in 0..3 {
            frame(&ctx, &mut m, size, true, vec![]);
        }
        let at = pos2(242., 167.);
        frame(
            &ctx,
            &mut m,
            size,
            true,
            vec![
                Event::PointerMoved(at),
                Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0., -2200.),
                    phase: egui::TouchPhase::Move,
                    modifiers: Default::default(),
                },
            ],
        );
        for _ in 0..16 {
            frame(&ctx, &mut m, size, true, vec![]);
        }
        let out = frame(&ctx, &mut m, size, true, vec![]);
        assert!(visible(&out, "Test series 4").is_some());
        let size = vec2(980., 660.);
        for _ in 0..3 {
            frame(&ctx, &mut m, size, false, vec![]);
        }
        let out = frame(&ctx, &mut m, size, false, vec![]);
        assert!(visible(&out, "Use local title").is_some());
        assert!(visible(&out, "Find posters").is_none());
        assert!(visible(&out, "No poster").is_none());
        assert!(!m.picker.pending());
    }
}
