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
        self.matches.insert(item.key(), item);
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
            series: title.media == Media::Series,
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

    pub fn dialog(&mut self, ctx: &egui::Context, online: bool) -> (Option<Identity>, bool) {
        let mut picked = None;
        let modal = egui::Modal::new("match_saved_title".into()).show(ctx, |ui| {
            let size = ctx.content_rect().size();
            ui.set_width((size.x - 64.).clamp(210., 680.));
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
                    for (label, value) in
                        [("Season", &mut self.season), ("Episode", &mut self.episode)]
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
                    ui.weak(
                        "Only the title and type are sent to Cinemeta when you look up posters.",
                    );
                    if ui
                        .add_enabled(
                            self.name.trim().chars().count() >= 2,
                            egui::Button::new("Find posters"),
                        )
                        .clicked()
                    {
                        self.picker.lookup(
                            ui,
                            &self.name,
                            if self.series {
                                Media::Series
                            } else {
                                Media::Movie
                            },
                        );
                    }
                }
            } else {
                ui.weak(
                    "Local match only. Enable online sources and Show posters to use Cinemeta.",
                );
            }
            let value = self.value();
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
                    picked = value;
                    ui.close();
                }
            });
            if online && self.picker.browsing() {
                egui::ScrollArea::vertical()
                    .id_salt("saved_match_results")
                    .max_height((size.y - 352.).max(60.))
                    .show(ui, |ui| {
                        if let Some(title) = self.picker.show(ui) {
                            self.name = title.name.clone();
                            self.year = title.year.clone();
                            self.chosen = Some(Identity::from_catalog(&title));
                            self.picker = Default::default();
                        }
                    });
            }
        });
        (picked, modal.should_close())
    }
}
