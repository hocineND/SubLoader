//! Saved subtitle navigation. No file IO or catalog work lives in this view.
use crate::{
    collection::{Collection, Title, Track},
    icons::{self, Icon},
    language,
    model::Media,
    saved_ui::Artwork,
    theme,
};
use eframe::egui::{self, pos2, vec2, Align, Color32, Layout, Rect, RichText, Sense, Ui};
use std::path::{Path, PathBuf};

mod cards;
mod detail;

pub(crate) enum Action {
    AddFolder,
    Refresh,
    ManageFolders,
    OpenFolder(PathBuf),
    Properties(PathBuf),
    Edit(PathBuf),
    Resume,
    Review(PathBuf, PathBuf),
    Search(String, Media, Option<u32>, Option<u32>, Option<u32>),
    Match(String),
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Sort {
    #[default]
    Recent,
    Name,
    Year,
}

impl Sort {
    const CHOICES: [(Self, &'static str); 3] = [
        (Self::Recent, "Recently added"),
        (Self::Name, "Title A–Z"),
        (Self::Year, "Newest year"),
    ];

    fn options(&mut self, ui: &mut Ui) {
        for (sort, label) in Self::CHOICES {
            if ui.selectable_value(self, sort, label).clicked() {
                ui.close();
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct Views {
    // None includes all titles. Media::All on a saved title means unresolved.
    filter: Option<Media>,
    query: String,
    searching: bool,
    sort: Sort,
    list: bool,
    selected: Option<String>,
    season: Option<u32>,
    episode: Option<u32>,
}

fn matches_track(track: &Track, needle: &str) -> bool {
    track
        .path
        .file_name()
        .is_some_and(|name| name.to_string_lossy().to_lowercase().contains(needle))
        || [
            track.language.as_str(),
            language::name(&track.language),
            &track.release,
            &track.details,
            &track.source,
        ]
        .iter()
        .any(|field| field.to_lowercase().contains(needle))
}

fn matches_title(title: &Title, needle: &str) -> bool {
    needle.is_empty()
        || title.title.to_lowercase().contains(needle)
        || title
            .year
            .is_some_and(|year| year.to_string().contains(needle))
        || title.files.iter().any(|track| matches_track(track, needle))
}

fn visible_titles<'a>(
    library: &'a Collection,
    filter: Option<Media>,
    needle: &str,
    sort: Sort,
) -> Vec<&'a Title> {
    let mut titles = library
        .titles
        .iter()
        .filter(|t| filter.is_none_or(|media| t.media == media) && matches_title(t, needle))
        .collect::<Vec<_>>();
    match sort {
        Sort::Recent => (), // Index order already follows the latest local file.
        Sort::Name => titles.sort_by_cached_key(|t| t.title.to_lowercase()),
        Sort::Year => titles.sort_by_key(|t| std::cmp::Reverse(t.year)),
    }
    titles
}

fn menu(ui: &mut Ui, label: &str, content: impl FnOnce(&mut Ui)) {
    let side = theme::height(ui).max(38.);
    let button = egui::Button::new(RichText::new("…").size(19.))
        .min_size(vec2(side, side))
        .frame_when_inactive(false);
    let response = ui.add(button);
    icons::named(ui, &response, label);
    icons::focus(ui, &response);
    egui::Popup::menu(&response).show(|ui| {
        ui.set_min_width(166.);
        content(ui);
    });
    response.on_hover_text(label);
}

fn number(n: usize, unit: &str) -> String {
    format!("{n} {unit}{}", if n == 1 { "" } else { "s" })
}

fn episode_code(season: Option<u32>, episode: Option<u32>) -> String {
    match (season, episode) {
        (Some(s), Some(e)) => format!("S{s:02}E{e:02}"),
        (Some(s), None) => format!("Season {s}"),
        (None, Some(e)) => format!("Episode {e}"),
        (None, None) => String::new(),
    }
}

fn category(media: Media) -> &'static str {
    match media {
        Media::Movie => "Movie",
        Media::Series => "TV series",
        Media::All => "Unmatched",
    }
}

fn languages<'a>(tracks: impl IntoIterator<Item = &'a Track>) -> Vec<&'static str> {
    let mut codes = Vec::new();
    for file in tracks {
        let code = language::code(&file.language).unwrap_or("?");
        if !codes.contains(&code) {
            codes.push(code);
        }
    }
    codes.sort_by_key(|c| {
        language::SUPPORTED
            .iter()
            .position(|(id, _)| id == c)
            .unwrap_or(usize::MAX)
    });
    codes
}

impl Views {
    pub(crate) fn back(&mut self) -> bool {
        self.selected.take().is_some()
    }

    pub(crate) fn is_detail(&self) -> bool {
        self.selected.is_some()
    }

    pub(crate) fn open(&mut self, title: &Title, track: &Track) {
        self.selected = Some(title.key());
        self.season = track.season;
        self.episode = track.episode;
    }

    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        collection: &Collection,
        resume: Option<(&Path, usize)>,
        art: &mut Artwork,
    ) -> Option<Action> {
        if let Some(key) = &self.selected {
            if let Some(title) = collection
                .titles
                .iter()
                .find(|t| t.key() == *key && !t.files.is_empty())
            {
                return self.detail(ui, title, art);
            }
            // A rescan may have removed the selected title or matched it to a new name.
            self.back();
        }
        let mut action = None;
        let reset_scroll = self.toolbar(ui, &mut action);
        let needle = self.query.trim().to_lowercase();
        let titles = visible_titles(collection, self.filter, &needle, self.sort);
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt("saved_titles")
            .auto_shrink([false, false]);
        if reset_scroll {
            scroll = scroll.vertical_scroll_offset(0.);
        }
        scroll.show(ui, |ui| {
            if collection.titles.is_empty() {
                ui.add_space(16.);
                theme::surface(ui, |ui| {
                    ui.heading("Your saved subtitles");
                    ui.label("Downloaded subtitles appear here. Add a folder to include files you already have.");
                    if icons::primary(ui, Icon::FolderOpen, "Add folder", true, 0.).clicked() {
                        action = Some(Action::AddFolder);
                    }
                });
                return;
            }
            if titles.is_empty() {
                ui.heading("No matching titles");
                if ui.button("Clear filters").clicked() {
                    self.query.clear();
                    self.filter = None;
                }
                return;
            }
            ui.add_space(6.);
            if self.filter.is_none() && needle.is_empty() {
                if let Some((path, cue)) = resume {
                    if let Some((title, track)) = titles.iter().find_map(|title|
                        title.files.iter().find(|t| t.path == path).map(|t| (*title, t))) {
                        if cards::resume_banner(ui, title, track, cue, art) {
                            action = Some(Action::Resume);
                        }
                        ui.add_space(6.);
                    }
                }
            }
            ui.heading(RichText::new(if self.filter == Some(Media::All) {
                "Unmatched files"
            } else if needle.is_empty() {
                "Saved titles"
            } else {
                "Matching titles"
            }).strong());
            ui.add_space(2.);
            if let Some(title) = cards::browse(ui, &titles, art, self.list) {
                // In a filename search, land on the matching episode, even across seasons.
                let first = title.files.iter().min_by_key(|t| (
                    !needle.is_empty() && !matches_track(t, &needle),
                    t.season.unwrap_or(u32::MAX), t.episode.unwrap_or(u32::MAX)
                ));
                if let Some(track) = first {
                    self.open(title, track);
                }
            }
        });
        action
    }

    fn toolbar(&mut self, ui: &mut Ui, action: &mut Option<Action>) -> bool {
        let wide = ui.available_width() >= 670.;
        let before = (self.list, self.sort, self.filter);
        let mut changed = false;
        let mut focus = ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F));
        if focus {
            self.searching = true;
        }
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F5)) {
            *action = Some(Action::Refresh);
        }
        ui.horizontal(|ui| {
            theme::page_heading(ui, "Library");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                menu(ui, "Library options", |ui| {
                    if ui.button("Refresh   (F5)").clicked() {
                        *action = Some(Action::Refresh);
                        ui.close();
                    }
                    if ui.button("Manage folders").clicked() {
                        *action = Some(Action::ManageFolders);
                        ui.close();
                    }
                    if !wide {
                        ui.separator();
                        ui.weak("View");
                        self.layouts(ui);
                        ui.separator();
                        ui.weak("Sort by");
                        self.sort.options(ui);
                    }
                });
                if icons::action(
                    ui,
                    Icon::FolderOpen,
                    wide.then_some("Add folder"),
                    "Add folder",
                    40.,
                    true,
                )
                .clicked()
                {
                    *action = Some(Action::AddFolder);
                }
                if wide {
                    changed |= self.search_field(ui, focus);
                } else if icons::action(
                    ui,
                    Icon::Search,
                    None,
                    "Find a title or file (Ctrl+F)",
                    40.,
                    true,
                )
                .clicked()
                {
                    self.searching = !self.searching || !self.query.is_empty();
                    focus = self.searching;
                }
            });
        });
        if !wide && (self.searching || !self.query.is_empty()) {
            ui.horizontal(|ui| {
                if icons::action(ui, Icon::Dismiss, None, "Close search", 40., true).clicked() {
                    self.query.clear();
                    self.searching = false;
                    changed = true;
                }
                changed |= self.search_field(ui, focus);
            });
        }
        let bar = ui.horizontal(|ui| {
            self.tabs(ui);
            if wide {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    self.layouts(ui);
                    let sort = egui::ComboBox::from_id_salt("saved_sort")
                        .selected_text(Sort::CHOICES[self.sort as usize].1)
                        .width(148.)
                        .show_ui(ui, |ui| self.sort.options(ui));
                    icons::named(ui, &sort.response, "Sort saved titles");
                });
            }
        });
        let r = bar.response.rect;
        ui.painter().hline(
            r.x_range(),
            r.bottom(),
            ui.visuals().widgets.noninteractive.bg_stroke,
        );
        changed || before != (self.list, self.sort, self.filter)
    }

    fn layouts(&mut self, ui: &mut Ui) {
        for (is_list, icon, name) in [
            (true, Icon::List, "List view"),
            (false, Icon::Grid, "Poster view"),
        ] {
            let item = ui.add(
                icons::button(ui, icon, "")
                    .gap(0.)
                    .selected(self.list == is_list),
            );
            item.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::RadioButton,
                    item.enabled(),
                    self.list == is_list,
                    name,
                )
            });
            icons::focus(ui, &item);
            if item.on_hover_text(name).clicked() {
                self.list = is_list;
            }
        }
    }

    fn search_field(&mut self, ui: &mut Ui, focus: bool) -> bool {
        let hint = "Find a title or file";
        let field = egui::TextEdit::singleline(&mut self.query)
            .id_salt("saved_search")
            .hint_text(hint)
            .desired_width((ui.available_width() - 24.).clamp(70., 300.))
            .min_size(vec2(0., theme::height(ui)))
            .vertical_align(Align::Center);
        let response = ui.add(field);
        icons::named(ui, &response, hint);
        if focus {
            response.request_focus();
        }
        if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.query.clear();
            self.searching = false;
            return true;
        }
        response.changed()
    }

    fn tabs(&mut self, ui: &mut Ui) {
        let width = ui.available_width().min(362.);
        let h = theme::height(ui).max(38.);
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.x = 0.;
            for (filter, label, share) in [
                (None, "All", 0.15),
                (Some(Media::Movie), "Movies", 0.235),
                (Some(Media::Series), "TV series", 0.28),
                (Some(Media::All), "Unmatched", 0.335),
            ] {
                let active = self.filter == filter;
                let (rect, r) = ui.allocate_exact_size(vec2(width * share, h), Sense::click());
                r.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::WidgetType::RadioButton,
                        r.enabled(),
                        active,
                        label,
                    )
                });
                if r.clicked() {
                    self.filter = filter;
                }
                if r.hovered() {
                    ui.painter()
                        .rect_filled(rect, 5, ui.visuals().widgets.hovered.weak_bg_fill);
                }
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    label,
                    egui::FontId::proportional(if width < 285. { 12. } else { 14. }),
                    ui.visuals().text_color(),
                );
                if active {
                    ui.painter().hline(
                        rect.shrink(5.).x_range(),
                        rect.bottom() - 2.,
                        (3., theme::accent(ui.visuals().dark_mode)),
                    );
                }
                icons::focus(ui, &r);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn library() -> Collection {
        let series = Title {
            title: "Northern Lights".into(),
            media: Media::Series,
            year: Some(2026),
            files: [(1, "DE"), (1, "AR"), (8, "EN")]
                .into_iter()
                .map(|(ep, lang)| Track {
                    release: "Atlas".into(),
                    details: "1080p WEB-DL".into(),
                    format: "SRT".into(),
                    path: format!("S01E{ep:02}-Atlas.{lang}.srt").into(),
                    language: lang.into(),
                    signature: Some("atlas".into()),
                    season: Some(1),
                    episode: Some(ep),
                    ..Track::default()
                })
                .collect(),
        };
        let single = Title {
            title: "02.srt".into(),
            files: vec![Track {
                path: "02.srt".into(),
                format: "SRT".into(),
                ..Track::default()
            }],
            ..Title::default()
        };
        Collection {
            titles: vec![series, single],
            ..Collection::default()
        }
    }

    #[test]
    fn search_filters_and_unmatched_files_remain_addressable() {
        let data = library();
        let titles = visible_titles(&data, Some(Media::All), "", Sort::Recent);
        assert_eq!(titles.len(), 1);
        assert_eq!(titles[0].title, "02.srt");
        for text in ["northern", "2026", "s01e08", "arabic", "web-dl"] {
            let matching = visible_titles(&data, None, text, Sort::Year);
            assert_eq!(matching.len(), 1);
            assert_eq!(matching[0].media, Media::Series);
        }
        assert_eq!(
            visible_titles(&data, None, "", Sort::Name)[0].title,
            "02.srt"
        );
        assert!(visible_titles(&data, Some(Media::Movie), "", Sort::Recent).is_empty());
    }
    #[test]
    fn saved_titles_and_episodes_fit_available_width() {
        let data = library();
        for (width, height, touch) in [
            (290., 420., true),
            (360., 680., false),
            (670., 490., true),
            (1000., 720., false),
        ] {
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            theme::apply_theme(&ctx, touch, false, touch);
            let mut view = Views::default();
            let mut art = Artwork::default();
            for screen in 0..4 {
                if screen == 1 {
                    view.list = true;
                    view.searching = true;
                }
                if screen >= 2 {
                    let t = &data.titles[screen - 2];
                    view.open(t, &t.files[0]);
                }
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(width, height))),
                    ..Default::default()
                };
                let output = ctx.run_ui(input, |ui| {
                    let resume = Some((data.titles[0].files[0].path.as_path(), 141));
                    assert!(view.show(ui, &data, resume, &mut art).is_none());
                    assert!(
                        ui.min_rect().width() <= width + 1.,
                        "{width}, screen {screen}: {:?}",
                        ui.min_rect()
                    );
                });
                let tree = output.platform_output.accesskit_update.unwrap();
                let named = |prefix: &str| {
                    tree.nodes
                        .iter()
                        .any(|(_, node)| node.label().is_some_and(|s| s.starts_with(prefix)))
                };
                if screen < 2 {
                    assert!(named("Resume editing Northern Lights"));
                    assert!(named("Unmatched"));
                } else {
                    assert!(named("Back to Library"));
                    assert_eq!(named("Review Atlas"), screen == 2);
                }
            }
        }
    }

    // Click actual primary controls by their accessible names instead of
    // relying on hard-coded pixels or calling the action dispatcher directly.
    fn click(view: &mut Views, data: &Collection, prefix: &str) -> Option<Action> {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        theme::apply_theme(&ctx, true, false, true);
        let mut action = None;
        let mut pos = egui::Pos2::ZERO;
        let mut art = Artwork::default();
        for pressed in [None, Some(true), Some(false)] {
            let mut input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(980., 800.))),
                events: vec![egui::Event::PointerMoved(pos)],
                ..Default::default()
            };
            if let Some(pressed) = pressed {
                input.events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let output = ctx.run_ui(input, |ui| {
                let resume = Some((data.titles[0].files[0].path.as_path(), 141));
                if let Some(selected) = view.show(ui, data, resume, &mut art) {
                    action = Some(selected);
                }
            });
            if pressed.is_none() {
                let tree = output.platform_output.accesskit_update.unwrap();
                let bounds = tree
                    .nodes
                    .iter()
                    .find(|(_, node)| node.label().is_some_and(|s| s.starts_with(prefix)))
                    .and_then(|(_, node)| node.bounds())
                    .unwrap_or_else(|| panic!("Missing {prefix}"));
                pos = pos2(
                    (bounds.x0 + bounds.x1) as f32 * 0.5,
                    (bounds.y0 + bounds.y1) as f32 * 0.5,
                );
            }
        }
        action
    }

    #[test]
    fn filename_result_opens_matched_episode_and_back_retains_search() {
        let data = library();
        let mut view = Views {
            query: "S01E08".into(),
            ..Views::default()
        };
        assert!(click(&mut view, &data, "Northern Lights").is_none());
        assert!(view.is_detail());
        assert_eq!((view.season, view.episode), (Some(1), Some(8)));
        assert!(view.back());
        assert_eq!(view.query, "S01E08");
    }

    #[test]
    fn resume_edit_and_review_are_distinct_handoffs() {
        let data = library();
        let mut view = Views::default();
        let files = &data.titles[0].files;
        assert!(matches!(
            click(&mut view, &data, "Resume editing"),
            Some(Action::Resume)
        ));
        assert!(click(&mut view, &data, "Northern Lights").is_none());
        assert!(
            matches!(click(&mut view,&data,"Edit · Arabic"),Some(Action::Edit(p)) if p == files[1].path)
        );
        assert!(
            matches!(click(&mut view,&data,"Review Atlas"),Some(Action::Review(a,b)) if a == files[0].path && b == files[1].path)
        );
        assert!(matches!(
            click(&mut view, &data, "Find more subtitles"),
            Some(Action::Search(
                _,
                Media::Series,
                Some(2026),
                Some(1),
                Some(1)
            ))
        ));
    }
}
