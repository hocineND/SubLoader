pub(crate) mod video_input;

use crate::{
    app::App,
    feedback::Feedback,
    icons::{self, Icon},
    language::{name as language_name, SUPPORTED as LANGUAGES},
    language_ui,
    model::{Media, Subtitle},
    results_ui::Selection,
    storage::download_folder,
    theme,
    workers::{self, DownloadJob, SearchJob},
};
use eframe::egui;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Provider {
    #[default]
    All,
    SubDL,
    SubSource,
    OpenSubtitles,
    Offline,
    Folder,
}

impl Provider {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::All => "All sources",
            Self::SubDL => "SubDL",
            Self::SubSource => "SubSource",
            Self::OpenSubtitles => "OpenSubtitles",
            Self::Folder => "Local folder",
            Self::Offline => "Offline",
        }
    }

    pub(crate) fn for_subtitle(sub: &Subtitle) -> Self {
        if sub.ss_id.is_some() {
            Self::SubSource
        } else if sub.local.is_some() {
            Self::Folder
        } else if sub.offline_id.is_some() {
            Self::Offline
        } else if sub.os_id.is_some() {
            Self::OpenSubtitles
        } else {
            Self::SubDL
        }
    }

    pub(crate) fn includes(self, source: Self) -> bool {
        self == Self::All || self == source
    }
}

fn sources(subdl: bool, os: bool, offline: bool) -> Vec<Provider> {
    [
        (Provider::SubDL, subdl),
        (Provider::OpenSubtitles, os),
        (Provider::Offline, offline),
    ]
    .into_iter()
    .filter_map(|(p, enabled)| enabled.then_some(p))
    .collect()
}

fn catalog_allowed(posters: bool, selected: Provider, configured: &[Provider]) -> bool {
    posters
        && configured
            .iter()
            .any(|&p| !matches!(p, Provider::Offline | Provider::Folder) && selected.includes(p))
}

pub(crate) fn source_picker(ui: &mut egui::Ui, selected: &mut Provider, choices: &[Provider]) {
    if choices.len() < 2 {
        return;
    }
    let menu = egui::ComboBox::from_id_salt("subtitle_source")
        .selected_text(selected.label())
        .width(132.)
        .show_ui(ui, |ui| {
            for source in std::iter::once(Provider::All).chain(choices.iter().copied()) {
                ui.selectable_value(selected, source, source.label());
            }
        });
    icons::named(
        ui,
        &menu.response,
        &format!("Subtitle source · {}", selected.label()),
    );
}

pub(crate) fn language_codes(value: &str) -> Vec<&'static str> {
    LANGUAGES
        .iter()
        .filter(|(code, _)| value.split(',').any(|v| v.trim().eq_ignore_ascii_case(code)))
        .map(|(code, _)| *code)
        .collect()
}
pub(crate) fn normalized_languages(value: &str) -> String {
    let codes = language_codes(value);
    if codes.is_empty() {
        "DE".into()
    } else {
        codes.join(",")
    }
}

fn language_summary(value: &str) -> String {
    language_codes(value)
        .into_iter()
        .map(language_name)
        .collect::<Vec<_>>()
        .join(" + ")
}

// Commit a multi-selection once when the menu closes, never per checkbox.
fn languages(ui: &mut egui::Ui, value: &mut String, editing: bool) -> bool {
    let mut codes = language_codes(value);
    let label = format!("Change subtitle languages · {}", language_summary(value));
    let response = if editing {
        icons::action(ui, Icon::Edit, None, &label, 38., true)
    } else {
        language_ui::picker(ui, &codes, &label)
    };
    icons::named(ui, &response, &label);
    let menu = egui::Popup::menu(&response)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.strong("Subtitle languages");
            let height = (ui.ctx().content_rect().height() - 124.).max(80.);
            egui::ScrollArea::vertical().max_height(height).show(ui, |ui| {
                for (code, name) in LANGUAGES {
                    let checked = codes.contains(&code);
                    if language_ui::option(ui, code, name, checked, !checked || codes.len() > 1) {
                        if checked {
                            codes.retain(|c| *c != code);
                        } else {
                            codes.push(code);
                        }
                        *value = normalized_languages(&codes.join(","));
                    }
                }
            });
            if ui.button("Done").clicked() {
                ui.close();
            }
        });
    let open = menu.is_some();
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_expanded(open));
    open
}

fn title_field(ui: &mut egui::Ui, title: &mut String, available: bool, focus: bool) -> bool {
    let hint = "Search movies and TV series";
    let size = theme::height(ui).max(40.);
    ui.horizontal(|ui| {
        let width = (ui.available_width() - size - ui.spacing().item_spacing.x).max(40.);
        let field = ui.add_sized(
            [width, size],
            egui::TextEdit::singleline(title)
                .id_salt("title_query")
                .hint_text(hint)
                .vertical_align(egui::Align::Center)
                .desired_width(width),
        );
        icons::named(ui, &field, hint);
        if focus {
            field.request_focus();
            field.scroll_to_me(None);
        }
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let enabled = available && !title.trim().is_empty();
        let submit = icons::action(ui, Icon::Search, None, "Search (Enter)", size, enabled);
        enabled && (enter || submit.clicked())
    }).inner
}

fn media_picker(ui: &mut egui::Ui, media: &mut Media, provider: &mut Provider, choices: &[Provider]) -> bool {
    let previous = *media;
    let icon = match media {
        Media::All => Icon::MoviesAndTv,
        Media::Movie => Icon::MoviesAndTv,
        Media::Series => Icon::Tv,
    };
    let label = format!("Title type · {} · {}", media.label(), provider.label());
    let trigger = icons::action(ui, icon, None, &label, theme::height(ui).max(40.), true);
    let popup = egui::Popup::menu(&trigger)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.strong("Title type");
            for (kind, icon) in [(Media::All, Icon::Grid), (Media::Movie, Icon::MoviesAndTv), (Media::Series, Icon::Tv)] {
                if icons::choice(ui, icon, kind.label(), *media == kind).clicked() {
                    *media = kind;
                    ui.close();
                }
            }
            if choices.len() > 1 {
                ui.separator();
                ui.strong("Subtitle source");
                for source in std::iter::once(Provider::All).chain(choices.iter().copied()) {
                    if ui.selectable_value(provider, source, source.label()).clicked() {
                        ui.close();
                    }
                }
            }
        });
    ui.ctx().accesskit_node_builder(trigger.id, |node| node.set_expanded(popup.is_some()));
    previous != *media
}

fn search_form(app: &mut App, ui: &mut egui::Ui, choices: &[Provider]) -> bool {
    let mut submit = false;
    ui.horizontal_wrapped(|ui| {
        let size = theme::height(ui).max(40.);
        ui.spacing_mut().interact_size.y = size;
        let gap = ui.spacing().item_spacing.x;
        let codes = language_codes(&app.lang);
        let options = app.posters.has_titles();
        let reserved = size + language_ui::picker_width(ui, &codes)
            + if options { size + gap * 3. } else { gap * 2. };
        let available = ui.available_width();
        // Keep one toolbar at normal widths; narrow touch/desktop windows wrap
        // controls rather than clipping the title or reducing hit targets.
        let title_width = if available - reserved >= 160. {
            available - reserved
        } else {
            available
        };
        submit = ui.allocate_ui_with_layout(
            egui::vec2(title_width, size),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| title_field(ui, &mut app.title, !choices.is_empty(),
                std::mem::take(&mut app.focus_search)),
        ).inner;
        if media_picker(ui, &mut app.media, &mut app.search_provider, choices) && app.posters.browsing() {
            submit = true;
        }
        languages(ui, &mut app.lang, false);
        if options {
            app.posters.options(ui, &mut app.prefs.poster_order);
        }
    });
    submit
}

pub(crate) fn clear_results(app: &mut App) {
    // Drop the receiver so a late reply cannot replace the restored gallery.
    app.video_error.clear();
    app.search_pending = None;
    app.search_running = false;
    app.searched = false;
    app.results.clear();
    app.downloads.pair = None;
    app.results_view.reset(&[]);
    app.result_filter.clear();
    app.result_language_filter.clear();
    app.search_feedback = Feedback::Idle;
    app.season.clear();
    app.episode.clear();
    if matches!(app.download_feedback, Feedback::Success(_)) {
        app.download_feedback = Feedback::Idle;
    }
}

pub(crate) fn from_library(app: &mut App, ui: &egui::Ui, name: String, media: Media,
    year: Option<u32>, season: Option<u32>, episode: Option<u32>, matched: Option<crate::posters::Title>) {
    clear_results(app);
    app.page = 0;
    app.video = None;
    app.posters = Default::default();
    app.title = name;
    app.media = media;
    let provider = app.search_provider;
    let online = app.prefs.online && ((provider.includes(Provider::SubDL) && !app.key.trim().is_empty())
        || (provider.includes(Provider::SubSource) && !app.ss_key.trim().is_empty())
        || (provider.includes(Provider::OpenSubtitles) && !app.os_key.trim().is_empty()));
    if !online && !(provider.includes(Provider::Offline) && app.index.is_some()
        || provider.includes(Provider::Folder) && app.prefs.local_folder.is_some()) {
        app.focus_search = true;
        return;
    }
    if let Some(t) = matched.filter(|_| online && app.prefs.poster_search) { app.posters.select(t); }
    app.focus_search = false;
    let s = season.map(|n| n.to_string()).unwrap_or_default();
    let e = episode.map(|n| n.to_string()).unwrap_or_default();
    run_search(app, ui, s, e, year);
}

fn start_search(app: &mut App, ui: &egui::Ui, season: String, episode: String) {
    run_search(app, ui, season, episode, None)
}

fn run_search(app: &mut App, ui: &egui::Ui, season: String, episode: String, saved_year: Option<u32>) {
    let provider = app.search_provider;
    let job = SearchJob {
        local: if provider.includes(Provider::Folder) {
            app.prefs.local_folder.clone()
        } else {
            None
        },
        year: app
            .posters
            .chosen
            .as_ref()
            .map(|t| t.year.clone())
            .or_else(|| app.video.as_ref().map(|d| d.year.clone()))
            .or_else(|| saved_year.map(|y| y.to_string()))
            .unwrap_or_default(),
        imdb: app.posters.chosen.as_ref().map(|t| t.imdb.clone()),
        media: app.media,
        subdl: if app.prefs.online && provider.includes(Provider::SubDL) {
            app.key.clone()
        } else {
            String::new()
        },
        ss: if app.prefs.online && provider.includes(Provider::SubSource) {
            app.ss_key.clone()
        } else {
            String::new()
        },
        os: if app.prefs.online && provider.includes(Provider::OpenSubtitles) {
            app.os_key.clone()
        } else {
            String::new()
        },
        index: if provider.includes(Provider::Offline) {
            app.index.clone()
        } else {
            None
        },
        title: app.title.clone(),
        language: app.lang.clone(),
        season,
        episode,
    };
    clear_results(app);
    app.result_title = job.title.trim().to_owned();
    let video = app.video.as_ref()
        .and_then(|draft| draft.original(&job.title, job.media, &job.season, &job.episode)).cloned();
    if !job.year.is_empty() && !app.result_title.ends_with(&format!("({})", job.year)) {
        app.result_title = format!("{} ({})", app.result_title, job.year);
    }
    app.result_media = job.media;
    app.result_language = job.language.clone();
    app.result_season = job.season.clone();
    app.result_episode = job.episode.clone();
    app.search_generation = app.search_generation.wrapping_add(1);
    app.searched = true;
    app.search_running = true;
    app.search_feedback = Feedback::Running("Searching subtitle sources…".into());
    let wake = ui.ctx().clone();
    app.search_pending = Some(workers::search(job, video, move || wake.request_repaint()));
}

fn valid_number(value: &str, max: u32) -> bool {
    value.is_empty()
        || (value.bytes().all(|b| b.is_ascii_digit()) && value.parse::<u32>().is_ok_and(|n| n <= max))
}

// A provider's first page may omit entire seasons. Keep a targeted request
// reachable here, including when a series lookup returned no rows at all.
fn more_episodes(app: &mut App, ui: &mut egui::Ui) -> Option<(String, String)> {
    let mut target = None;
    if !app.result_season.is_empty() || !app.result_episode.is_empty() {
        let mut query = format!("Season {}", app.result_season);
        if !app.result_episode.is_empty() {
            query.push_str(&format!(", episode {}", app.result_episode));
        }
        if ui
            .button(format!("{query} ×"))
            .on_hover_text("Search all seasons again")
            .clicked()
        {
            target = Some((String::new(), String::new()));
        }
    }
    let more = icons::action(
        ui,
        Icon::Search,
        None,
        "Find another episode",
        theme::height(ui),
        true,
    );
    let popup = egui::Popup::menu(&more)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_width(220.);
            ui.strong("Search this series");
            let mut enter = false;
            for (name, value, hint) in [
                ("Season", &mut app.season, "0–100"),
                ("Episode", &mut app.episode, "Any"),
            ] {
                ui.horizontal(|ui| {
                    let label = ui.label(name);
                    let response = ui
                        .add(
                            egui::TextEdit::singleline(value)
                                .hint_text(hint)
                                .char_limit(4)
                                .desired_width(94.),
                        )
                        .labelled_by(label.id);
                    enter |= response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                });
            }
            let valid = !app.season.is_empty()
                && valid_number(&app.season, 100)
                && valid_number(&app.episode, 1000);
            if !valid && (!app.season.is_empty() || !app.episode.is_empty()) {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    "Enter a season from 0 to 100 and an optional episode from 0 to 1000.",
                );
            }
            if icons::primary(ui, Icon::Search, "Find subtitles", valid, 0.).clicked() || (valid && enter) {
                target = Some((app.season.clone(), app.episode.clone()));
                ui.close();
            }
        });
    ui.ctx()
        .accesskit_node_builder(more.id, |node| node.set_expanded(popup.is_some()));
    target
}

fn result_controls(app: &mut App, ui: &mut egui::Ui, available: bool) {
    if app.search_running {
        return;
    }
    let mut target = None;
    let mut editing = false;
    if app.result_media == Media::Series && available && app.video.is_none() {
        ui.horizontal_wrapped(|ui| {
            app.results_view.episode_filters(ui);
            target = more_episodes(app, ui);
        });
    }
    let width = ui.available_width();
    ui.horizontal_wrapped(|ui| {
        let codes = language_codes(&app.result_language);
        if codes.len() > 1
            && ui
                .add(egui::Button::new("All").selected(app.result_language_filter.is_empty()))
                .clicked()
        {
            app.result_language_filter.clear();
        }
        for &code in &codes {
            let count = app.results.iter().filter(|s| s.language == code).count();
            let active = app.result_language_filter == code;
            if language_ui::filter(ui, code, count, active, codes.len() > 1 && count > 0) {
                app.result_language_filter = if active { String::new() } else { code.to_owned() };
            }
        }
        if available {
            editing = languages(ui, &mut app.lang, true);
        }
        app.results_view.source_filter(ui);
        if !app.results.is_empty() {
            let remaining = ui.available_size_before_wrap().x;
            let w = if remaining < 150. {
                width
            } else {
                remaining.min(420.)
            };
            let h = theme::height(ui);
            let filter = ui.add_sized(
                [w, h],
                egui::TextEdit::singleline(&mut app.result_filter)
                    .vertical_align(egui::Align::Center)
                    .min_size(egui::vec2(w, h))
                    .hint_text("Filter releases…")
                    .desired_width(w),
            );
            icons::named(ui, &filter, "Filter subtitle releases");
        }
        if available && matches!(app.search_feedback, Feedback::Error(_)) && ui.button("Retry").clicked() {
            target = Some((app.result_season.clone(), app.result_episode.clone()));
        }
    });
    if available && !editing && app.lang != app.result_language && target.is_none() {
        target = Some((app.result_season.clone(), app.result_episode.clone()));
    }
    if let Some((season, episode)) = target {
        start_search(app, ui, season, episode);
    }
}

fn subtitle_detail(app: &mut App, ui: &mut egui::Ui, choices: &[Provider]) {
    let available = !choices.is_empty();
    if app.posters.chosen.is_some() {
        app.posters.show(ui);
        let allowed = catalog_allowed(app.prefs.poster_search, app.search_provider, choices);
        app.posters.title_details(ui, allowed);
        if let Some((query, kind)) = app.posters.take_back() {
            app.title = query;
            app.media = kind;
            clear_results(app);
            ui.ctx().request_repaint();
            return;
        }
    } else {
        let back = ui
            .horizontal(|ui| {
                let response = icons::action(ui, Icon::ChevronLeft, None, "Back to search", 38., true);
                if app.video.is_some() && app.result_media == Media::Series {
                    ui.heading(format!("{} · S{:0>2}E{:0>2}", app.result_title, app.result_season, app.result_episode));
                } else {
                    ui.heading(&app.result_title);
                }
                response.clicked()
            })
            .inner;
        if back {
            clear_results(app);
            app.focus_search = true;
            ui.ctx().request_repaint();
            return;
        }
    }
    result_controls(app, ui, available);
    if !matches!(app.search_feedback, Feedback::Success(_)) {
        app.search_feedback.show(ui);
    }
    if app.results.is_empty() && !app.search_running && !matches!(app.search_feedback, Feedback::Error(_)) {
        ui.heading("No subtitles found");
        ui.weak("Try another language or go back to choose a different title.");
    }
    if app.result_media == Media::Movie && app.results.iter().any(|s| s.offline_id.is_some()) {
        ui.weak("Offline movies are inferred from the absence of episode information.");
    }
    if !app.results_view.has_selection() && app.recent.has_pair(app.search_generation) {
        let folder = app.recent.suggestion().0.and_then(|path| {
            path.parent()?
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
        });
        let mut label = String::from("Open in Dual");
        if let Some(folder) = folder.filter(|_| app.result_media != Media::Movie) {
            label.push_str(&format!(" · {folder}"));
        }
        let ready = app.downloads.pending.is_empty() && app.tools.can_load_downloads();
        if ui
            .add_enabled(ready, icons::button(ui, Icon::Merge, &label).truncate())
            .on_disabled_hover_text("Finish the current operation or save your edits first.")
            .clicked()
        {
            match app.tools.open_recent_pair(&app.recent){
                Ok(())=>app.page=3, Err(e)=>app.download_feedback=Feedback::Error(e),
            }
        }
    }
}

fn popular_gallery(app: &mut App, ui: &mut egui::Ui) {
    if app.posters.browsing() {
        if let Some(title) = app.posters.show(ui) {
            app.title = title.name.clone();
            app.media = title.media;
            app.posters.select(title);
            start_search(app, ui, String::new(), String::new());
        }
    } else {
        if app.posters.popular_failed {
            ui.weak("Popular titles unavailable.");
        }
        let label = if app.posters.popular_failed { "Retry popular titles" } else { "Browse popular titles" };
        if ui.link(label).clicked() {
            app.posters.lookup(ui, "", app.media);
        }
    }
}

fn discover(app: &mut App, ui: &mut egui::Ui, choices: &[Provider]) {
    if app.video.is_some() {
        video_input::form(app, ui, choices);
        return;
    }
    let submit = search_form(app, ui, choices);
    let catalog = catalog_allowed(app.prefs.poster_search, app.search_provider, choices);
    app.posters.reset_if_changed(&app.title, app.media, catalog);
    let length = app.title.trim().chars().count();
    let use_catalog = catalog && (2..=160).contains(&length);
    if catalog && length == 0 {
        // This is permitted only with online access, poster search and an
        // online source enabled. A failed or dismissed gallery stays closed.
        if submit || app.posters.should_load_popular() {
            app.posters.lookup(ui, "", app.media);
        }
        ui.add_space(12.);
        let width = ui.available_width();
        if width >= 620. {
            let drop_width = (width * 0.29).clamp(196., 300.);
            let left = width - drop_width - ui.spacing().item_spacing.x;
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(left, 0.),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        // Reserve the entire gallery column even on loading,
                        // error, or when it has just one title.
                        ui.set_width(left);
                        popular_gallery(app, ui);
                    },
                );
                if !app.searched {
                    ui.allocate_ui_with_layout(
                        egui::vec2(drop_width, 0.),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| video_input::picker(app, ui),
                    );
                }
            });
        } else {
            video_input::picker(app, ui);
            if app.video.is_none() {
                ui.add_space(12.);
                popular_gallery(app, ui);
            }
        }
        return;
    }
    if submit && length > 0 && !choices.is_empty() {
        if !use_catalog {
            start_search(app, ui, String::new(), String::new());
            return;
        }
        app.posters.lookup(ui, &app.title, app.media);
    }
    if !app.posters.browsing() {
        ui.add_space(12.);
        video_input::picker(app, ui);
        return;
    }
    // A title query uses the entire width for poster results.
    ui.add_space(8.);
    if let Some(title) = app.posters.show(ui) {
        app.title = title.name.clone();
        app.media = title.media;
        app.posters.select(title);
        start_search(app, ui, String::new(), String::new());
    } else if length > 0 && !app.posters.browsing() {
        // Only a completed empty lookup or an explicit text fallback reaches here.
        start_search(app, ui, String::new(), String::new());
    }
}

pub(crate) fn show(app: &mut App, ui: &mut egui::Ui) {
    app.downloads.modal(ui);
    if app.searched {
        let base = theme::height(ui);
        ui.spacing_mut().interact_size.y = if base >= 44. {
            48.
        } else if base <= 30. {
            30.
        } else {
            40.
        };
        ui.spacing_mut().item_spacing = egui::vec2(8., 8.);
    }
    let subdl = app.prefs.online && !app.key.trim().is_empty();
    let os = app.prefs.online && !app.os_key.trim().is_empty();
    let ss = app.prefs.online && !app.ss_key.trim().is_empty();
    let mut choices = sources(subdl, os, app.index.is_some());
    if ss {
        choices.push(Provider::SubSource);
    }
    if app.prefs.local_folder.is_some() {
        choices.push(Provider::Folder);
    }
    // A selected local-only source remains pinned even while it is the only one.
    // If removed, require a new explicit submission before widening the search.
    if app.search_provider != Provider::All && !choices.contains(&app.search_provider) {
        clear_results(app);
        app.posters = Default::default();
        app.search_provider = Provider::All;
        app.focus_search = true;
    }
    if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) {
        app.posters.back_to_titles();
        if let Some((query, kind)) = app.posters.take_back() {
            app.title = query;
            app.media = kind;
        }
        clear_results(app);
        app.focus_search = true;
    }
    video_input::receive(app, ui);
    let height = if app.results.is_empty() {
        ui.available_height()
    } else {
        (ui.available_height() - 208.).max(98.)
    };
    egui::ScrollArea::vertical()
        .id_salt(("search_controls", app.searched))
        .max_height(height)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            if app.searched {
                subtitle_detail(app, ui, &choices);
            } else {
                discover(app, ui, &choices);
            }
            if choices.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Connect a subtitle source to search.");
                    if ui.link("Set up sources").clicked() {
                        app.settings_page = 2;
                        app.settings = true;
                    }
                    if ui.link("Set up offline search").clicked() {
                        app.settings_page = crate::settings_ui::OFFLINE;
                        app.settings = true;
                    }
                });
            }
            if matches!(app.download_feedback, Feedback::Success(_) | Feedback::Partial(_)) {
                ui.horizontal_wrapped(|ui| {
                    if icons::action(ui, Icon::Dismiss, None, "Dismiss download status", 34., true)
                        .clicked()
                    {
                        app.download_feedback = Feedback::Idle;
                    }
                    app.download_feedback.show(ui);
                });
            } else {
                app.download_feedback.show(ui);
            }
        });
    if app.results.is_empty() || app.page != 0 || app.settings {
        return;
    }
    let downloading = !app.downloads.pending.is_empty();
    let archive = app.blob.is_some();
    let mut refs = vec![];
    if let Some(v) = app.video.as_ref().and_then(|draft| {
        draft.original(
            &app.title,
            app.result_media,
            &app.result_season,
            &app.result_episode,
        )
    }) {
        refs.push((
            format!("Video · {}", v.release),
            v.release.clone(),
            v.season.zip(v.episode),
        ));
    }
    refs.extend(app.saved.releases(&app.result_title));
    let (a, b) = app.tools.editor_tracks();
    for path in [b, a].into_iter().flatten() {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let ep = match crate::result_tree::parse_name(&name) {
            Some((s, crate::result_tree::Group::Episode(e))) => Some((s, e)),
            _ => None,
        };
        let item = (format!("Editor · {name}"), name.into_owned(), ep);
        refs.push(item)
    }
    app.results_view.compare_to(ui, &app.results, refs);
    let selected = app.results_view.show(
        ui,
        &app.results,
        &app.result_filter,
        &app.result_language_filter,
        app.prefs.group_results && app.result_media != Media::Movie,
        app.prefs.compact,
        &app.result_season,
        &app.result_episode,
        &app.downloads,
        |sub| {
            !downloading
                && if sub.local.is_some() {
                    true
                } else if sub.offline_id.is_some() {
                    archive
                } else if sub.ss_id.is_some() {
                    ss
                } else if sub.os_id.is_some() {
                    os
                } else {
                    subdl
                }
        },
    );
    if let Some(selection) = selected {
        download_selection(app, ui, selection);
    }
}

fn download_selection(app: &mut App, ui: &egui::Ui, selection: Selection) {
    use crate::downloads::{advance, key};
    ui.ctx().request_repaint();
    let matched = matches!(selection, Selection::VideoPair(_));
    let (indices, dual) = match selection {
        Selection::One(i) => (vec![i], false),
        Selection::Save(ids) => (ids, false),
        Selection::Dual(ids) | Selection::VideoPair(ids) => (ids.to_vec(), true),
        Selection::Preview(i) => {
            let s = &app.results[i];
            if let Some(file) = &s.local {
                app.downloads
                    .register_local(key(s), s, &app.result_title, file.clone());
            }
            app.downloads.preview(&key(s));
            return;
        }
        Selection::Translate(i) => {
            let s = &app.results[i];
            if let Some([path]) = s
                .local
                .as_ref()
                .map(std::slice::from_ref)
                .or_else(|| app.downloads.files(&key(s)))
            {
                if app.translation.active() || app.translation.has_preview() {
                    app.download_feedback=Feedback::Error("Finish the current job or clear the translation preview first.".into());
                } else if let Err(e)=app.tools.open_for_translation(path.clone(),s.language.clone()) {
                    app.download_feedback=Feedback::Error(e);
                } else {
                    crate::saved_ui::translate(app);
                }
            }
            return;
        }
    };
    if !app.downloads.pending.is_empty() {
        return;
    }
    let mut pair = None;
    if dual {
        let mut ids = [indices[0], indices[1]];
        if !crate::downloads::compatible(&app.results[ids[0]], &app.results[ids[1]]) {
            return;
        }
        let video = if matched {
            let Some(v) = app.video.as_ref().and_then(|draft|
                draft.original(&app.title, app.result_media, &app.result_season, &app.result_episode))
                else { return };
            if !app.results_view.is_video_pair(ids) { return; }
            Some(v.clone())
        } else { None };
        if !matched && app.posters.chosen.is_none() && rfd::MessageDialog::new()
            .set_title("Check the title")
            .set_description("Text search can include different titles. Do both releases belong to the same movie or episode?")
            .set_buttons(rfd::MessageButtons::YesNo).show()!=rfd::MessageDialogResult::Yes{return;}
        if app.results[ids[0]].language == "AR" && app.results[ids[1]].language == "DE" {
            ids.swap(0, 1);
        }
        pair = Some(crate::downloads::PendingPair {
            tracks: ids.map(|i| (key(&app.results[i]), app.results[i].language.clone())),
            video,
        });
    }
    let mut jobs = std::collections::VecDeque::new();
    let mut root = app.prefs.destination.clone();
    for index in indices {
        let id = key(&app.results[index]);
        if app.downloads.files(&id).is_some() || jobs.iter().any(|(k, _)| k == &id) {
            continue;
        }
        if let Some(file) = &app.results[index].local {
            if file.is_file() {
                app.downloads
                    .register_local(id, &app.results[index], &app.result_title, file.clone());
            }
            continue;
        }
        if root.is_none() {
            root = rfd::FileDialog::new().pick_folder();
        }
        let Some(path) = root.as_ref() else { return };
        let sub = app.results[index].clone();
        let mut classified = crate::result_tree::classify(&sub);
        if let (Some((s, e)), Some((original, crate::result_tree::Group::Episode(number)))) =
            (crate::result_tree::conflict(&sub), classified.clone())
        {
            let choice = rfd::MessageDialog::new()
                        .set_title("Check the episode")
                        .set_description(format!("The listing says S{original:02}E{number:02}, but the file says S{s:02}E{e:02}. Use the filename for the download folder? Choose No to keep the listing."))
                        .set_buttons(rfd::MessageButtons::YesNoCancel)
                        .show();
            match choice {
                rfd::MessageDialogResult::Yes => {
                    classified = Some((s, crate::result_tree::Group::Episode(e)))
                }
                rfd::MessageDialogResult::No => (),
                _ => return,
            }
        }
        let key = if sub.ss_id.is_some() {
            app.ss_key.clone()
        } else if sub.os_id.is_some() {
            app.os_key.clone()
        } else {
            String::new()
        };
        let blob = app.blob.clone();
        let extract_archives = app.prefs.extract_archives;
        let season = classified
            .as_ref()
            .map(|(s, _)| s.to_string())
            .unwrap_or_else(|| app.result_season.clone());
        let episode = match classified {
            Some((_, crate::result_tree::Group::Episode(e))) => e.to_string(),
            Some(_) => String::new(),
            None => app.result_episode.clone(),
        };
        let folder = if sub.media == Media::Movie || app.result_media == Media::Movie {
            download_folder(path, &app.result_title, "", "")
        } else {
            download_folder(path, &app.result_title, &season, &episode)
        };
        jobs.push_back((
            id,
            DownloadJob {
                context: crate::inventory::Context {
                    imdb: app
                        .posters
                        .chosen
                        .as_ref()
                        .map(|t| t.imdb.clone())
                        .unwrap_or_default(),
                    season: season.parse().ok(),
                    episode: episode.parse().ok(),
                    series: sub.media == Media::Series || app.result_media == Media::Series,
                },
                title: app.result_title.clone(),
                cancel: Default::default(),
                generation: app.search_generation,
                subtitle: sub,
                second: None,
                folder,
                provider_key: key,
                blob,
                extract_archives,
            },
        ));
    }
    if let Some(title) = &app.posters.chosen {
        app.prefs.library.remember_title(title);
    }
    app.saved.invalidate();
    app.downloads.paused = false;
    app.downloads.pair = pair;
    app.downloads.errors.clear();
    app.downloads.total = jobs.len();
    app.downloads.pending = jobs;
    advance(app, ui.ctx());
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_requires_enabled_online_source_and_user_preference() {
        let all = sources(true, true, true);
        assert!(catalog_allowed(true, Provider::All, &all));
        assert!(!catalog_allowed(false, Provider::All, &all));
        assert!(!catalog_allowed(true, Provider::Offline, &all));
        assert!(!catalog_allowed(
            true,
            Provider::All,
            &sources(false, false, true)
        ));
        assert!(!catalog_allowed(true, Provider::All, &[]));
        assert_eq!(sources(true, false, false), [Provider::SubDL]);
    }

    #[test]
    fn title_field_accepts_enter_only_with_a_title_and_source() {
        for (text, available, expected) in
            [("Film", true, true), (" ", true, false), ("Film", false, false)]
        {
            let ctx = egui::Context::default();
            let mut query = text.to_owned();
            let mut submitted = false;
            for focus in [true, false] {
                let mut input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(290., 460.),
                    )),
                    ..Default::default()
                };
                if !focus {
                    input.events.push(egui::Event::Key {
                        key: egui::Key::Enter,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
                let _ = ctx.run_ui(input, |ui| {
                    let width = ui.available_width();
                    submitted |= title_field(ui, &mut query, available, focus);
                    assert!(ui.min_rect().width() <= width + 1.);
                });
            }
            assert_eq!(submitted, expected);
        }
    }

    #[test]
    fn search_toolbar_fits_normal_and_minimum_widths() {
        struct TestApp(App);
        impl Drop for TestApp {
            fn drop(&mut self) {
                self.0.prefs = self.0.saved_prefs.clone();
                self.0.lang = self.0.prefs.language.clone();
            }
        }
        let mut fixture = TestApp(App::default());
        let app = &mut fixture.0;
        app.lang = "DE,AR,EN".into();
        app.posters = crate::posters::Picker::match_fixture(vec![
            crate::posters::parse(&serde_json::json!({"id":"tt1234567","name":"Example","year":2024}), Media::Movie).unwrap(),
        ], false);
        for (width, touch) in [(290., true), (640., false), (1000., true)] {
            let ctx = egui::Context::default();
            theme::apply_theme(&ctx, false, false, touch);
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 460.))),
                ..Default::default()
            };
            let _ = ctx.run_ui(input, |ui| {
                let w = ui.available_width();
                search_form(app, ui, &[Provider::SubDL, Provider::OpenSubtitles]);
                assert!(ui.min_rect().width() <= w + 1., "Toolbar overflow at {width}");
                if width >= 640. {
                    assert!(ui.min_rect().height() <= theme::height(ui).max(40.) + 12.,
                        "Toolbar should stay on one row at {width}");
                }
            });
        }
    }

    #[test]
    fn unavailable_popular_gallery_keeps_drop_zone_on_the_right() {
        let mut app = App::default();
        app.title.clear();
        app.media = Media::All;
        app.posters = Default::default();
        app.posters.popular_failed = true;
        let original = app.prefs.clone();
        app.prefs.poster_search = true;
        for width in [640., 1000., 1400.] {
            let ctx = egui::Context::default();
            theme::apply_theme(&ctx, false, false, false);
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 600.))),
                ..Default::default()
            };
            let mut bounds = egui::Rect::NOTHING;
            let output = ctx.run_ui(input, |ui| {
                bounds = ui.available_rect_before_wrap();
                discover(&mut app, ui, &[Provider::SubDL]);
                assert!(ui.min_rect().right() <= bounds.right() + 1.);
            });
            let center = output.shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "Drop a video here" =>
                    Some(t.visual_bounding_rect().center().x),
                _ => None,
            }).expect("Missing drop zone");
            let drop_width = (bounds.width() * 0.29).clamp(196., 300.);
            assert!((center - (bounds.right() - drop_width / 2.)).abs() <= 8.,
                "Drop zone not right-aligned at {width}: {center}");
        }
        app.prefs = original;
        app.lang = app.prefs.language.clone();
    }

    #[test]
    fn language_picker_keeps_the_last_language_and_closes_on_done() {
        let ctx = egui::Context::default();
        theme::apply_theme(&ctx, true, false, false);
        let mut selected = "DE".to_owned();
        let frame = |value: &mut String, events| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(320., 590.),
                )),
                events,
                ..Default::default()
            };
            ctx.run_ui(input, |ui| {
                languages(ui, value, false);
            })
        };
        let key = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&mut selected, vec![]);
        frame(&mut selected, vec![key(egui::Key::Tab)]);
        frame(&mut selected, vec![key(egui::Key::Enter)]);
        frame(&mut selected, vec![]);
        for (text, expected) in [
            ("Arabic", "DE,AR"),
            ("German", "AR"),
            ("Arabic", "AR"),
            ("Done", "AR"),
        ] {
            let layout = frame(&mut selected, vec![]);
            let pos = layout
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == text => {
                        Some(t.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("Missing {text}"));
            for pressed in [true, false] {
                frame(
                    &mut selected,
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                );
            }
            assert_eq!(selected, expected);
        }
        let closed = frame(&mut selected, vec![]);
        assert!(!closed
            .shapes
            .iter()
            .any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == "Done")));
    }

    #[test]
    fn numeric_options() {
        assert!(valid_number("", 100));
        assert!(valid_number("0", 100));
        assert!(valid_number("100", 100));
        assert!(!valid_number("101", 100));
        assert!(!valid_number("-1", 100));
        assert!(!valid_number("abc", 100));
    }

    #[test]
    fn normalize() {
        assert_eq!(normalized_languages("ar,DE,ar,xx"), "DE,AR");
        assert_eq!(normalized_languages(""), "DE");
        assert_eq!(language_summary("AR,DE"), "German + Arabic");
    }
}

pub(crate) fn retry_title(app: &mut App, title: String, media: Media, lang: String) {
    clear_results(app);
    app.posters = Default::default();
    app.video = None;
    app.video_error.clear();
    app.title = title;
    app.media = media;
    app.lang = lang;
    app.focus_search = true;
    app.page = 0;
}
