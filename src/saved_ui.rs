//! Navigation and file handoffs for the saved subtitle workspace. The database
//! management UI remains independent, under Settings → Offline search.
mod artwork;
mod matching;
#[cfg(test)]
mod tests;

use crate::{
    app::App,
    collection::{self, Collection, Hint, Title, Track},
    feedback::Feedback,
    icons::{self, Icon},
    saved_views::{Action, Views},
};
pub(crate) use artwork::Artwork;
use artwork::Identity;
use eframe::egui;
use matching::Matching;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::mpsc,
};

#[derive(Default, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct LibraryPrefs {
    folders: Vec<PathBuf>,
    copies: Vec<Hint>,
    matches: BTreeMap<String, Identity>,
    resume: Option<(PathBuf, usize)>,
}

impl LibraryPrefs {
    fn roots(&self, destination: Option<&Path>) -> Vec<PathBuf> {
        let mut roots = self.folders.clone();
        if let Some(path) = destination.filter(|p| !roots.iter().any(|r| r == p)) {
            roots.insert(0, path.to_owned());
        }
        roots
    }
    fn copy(&mut self, mut hint: Hint, path: PathBuf) {
        self.copies.retain(|c| c.path != path);
        hint.path = path;
        hint.source = "Edited copy".into();
        self.copies.insert(0, hint);
        self.copies.truncate(500);
    }
}

#[derive(Default)]
pub(crate) struct Saved {
    views: Views,
    data: Collection,
    artwork: Artwork,
    scan: Option<mpsc::Receiver<Collection>>,
    active: bool,
    refresh: bool,
    configured: bool,
    folders_open: bool,
    confirm_forget: bool,
    matching: Option<Matching>,
    properties: Option<crate::metadata::Properties>,
    notice: Feedback,
    // Preserve the originating title and episode even when the edited file is renamed.
    editing: Option<Hint>,
    searching: bool,
    locate: Option<PathBuf>,
}
impl Saved {
    pub(crate) fn releases(&self, query: &str) -> Vec<crate::compatibility::Reference> {
        let (q, y) = collection::split_year(query);
        self.data
            .titles
            .iter()
            .filter(|t| {
                t.title.eq_ignore_ascii_case(q) && (y.is_none() || t.year.is_none() || t.year == y)
            })
            .flat_map(|t| &t.files)
            .map(|t| {
                let file = t.path.file_name().unwrap_or_default().to_string_lossy();
                (
                    format!("Library · {} · {file}", t.language),
                    crate::compatibility::reference(
                        if t.release.is_empty() || !t.release.contains('.') {
                            &file
                        } else {
                            &t.release
                        },
                        &t.metadata,
                    ),
                    t.season.zip(t.episode),
                )
            })
            .collect()
    }
}
fn locate<'a>(library: &'a Collection, path: &Path) -> Option<(&'a Title, &'a Track)> {
    library.titles.iter().find_map(|title| {
        title
            .files
            .iter()
            .find(|t| t.path == path)
            .map(|track| (title, track))
    })
}

fn context(title: &Title, track: &Track) -> String {
    match (track.season, track.episode) {
        (Some(s), Some(e)) => format!("{}  S{s:02}E{e:02}", title.title),
        _ => title.title.clone(),
    }
}

fn origin(title: &Title, track: &Track, second: Option<&Track>) -> Hint {
    Hint {
        title: match title.year {
            Some(y) => format!("{} ({y})", title.title),
            None => title.title.clone(),
        },
        path: track.path.clone(),
        language: track.language.clone(),
        source: track.source.clone(),
        episode: track.season.zip(track.episode),
        reference: second.map(|t| t.path.clone()),
    }
}

fn reference<'a>(title: &'a Title, track: &Track, prefs: &LibraryPrefs) -> Option<&'a Track> {
    // An edited file may have any name. Keep the original reading companion only
    // while it is still in the scanned inventory for this exact title and episode.
    if let Some(path) = prefs
        .copies
        .iter()
        .find(|h| h.path == track.path)
        .and_then(|h| h.reference.as_ref())
    {
        return title.files.iter().find(|t| {
            t.path == *path
                && t.path != track.path
                && t.format == "SRT"
                && t.season == track.season
                && t.episode == track.episode
                && !t.language.is_empty()
                && t.language != track.language
        });
    }
    let sig = track.signature.as_ref()?;
    let tracks: Vec<_> = title
        .files
        .iter()
        .filter(|t| {
            t.season == track.season
                && t.episode == track.episode
                && t.signature.as_ref() == Some(sig)
        })
        .collect();
    let (a, b) = collection::pair(&tracks)?;
    if a.path == track.path {
        Some(b)
    } else if b.path == track.path {
        Some(a)
    } else {
        None
    }
}

impl Saved {
    pub(crate) fn invalidate(&mut self) {
        self.refresh = true;
    }
    pub(crate) fn to_grid(&mut self) {
        self.views.back();
    }
    pub(crate) fn leave(&mut self) {
        if self.active {
            self.active = false;
            self.matching = None;
            self.properties = None;
            self.folders_open = false;
        }
    }
    fn rescan(&mut self, app: &App, ctx: &egui::Context) {
        let library = app.prefs.library.clone();
        let roots = library.roots(app.prefs.destination.as_deref());
        let mut hints = library.copies.clone();
        hints.extend(app.downloads.library_hints());
        let (tx, rx) = mpsc::channel();
        self.scan = Some(rx);
        self.refresh = false;
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut data = collection::scan_indexed(roots, hints);
            library.apply_matches(&mut data);
            let _ = tx.send(data);
            ctx.request_repaint();
        });
    }

    pub(crate) fn reset_artwork(&mut self) {
        self.artwork = Artwork::default();
        self.active = false;
    }

    fn poll(&mut self, app: &App, ctx: &egui::Context) {
        use crate::search_ui::Provider;
        let enabled = app.prefs.online
            && app.prefs.poster_search
            && !matches!(app.search_provider, Provider::Offline | Provider::Folder)
            && [&app.key, &app.ss_key, &app.os_key]
                .iter()
                .any(|key| !key.trim().is_empty());
        if !self.active || self.configured != enabled || self.refresh {
            self.artwork.configure(&app.prefs.library.matches, enabled);
            self.configured = enabled;
            if !self.active {
                self.refresh = true;
            }
            self.active = true;
        }
        self.artwork.poll(ctx);
        if let Some(rx) = &self.scan {
            match rx.try_recv() {
                Ok(data) => {
                    self.scan = None;
                    if !self.refresh {
                        self.data = data;
                        if let Some(path) = self.locate.take() {
                            if let Some((title, track)) = locate(&self.data, &path) {
                                self.views.open(title, track);
                            }
                        }
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.scan = None;
                    self.notice =
                        Feedback::Error("Folder scan stopped. Refresh Library to retry.".into());
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if self.refresh && self.scan.is_none() {
            self.rescan(app, ctx);
        }
    }

    fn edit(&mut self, app: &mut App, path: PathBuf, cue: usize) -> Result<(), String> {
        let (title, track) = locate(&self.data, &path)
            .ok_or("File missing. Refresh Library or locate the original file.")?;
        let second = reference(title, track, &app.prefs.library);
        let release = [track.release.as_str(), track.details.as_str()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        app.tools.open_editor(
            path,
            context(title, track),
            track.language.clone(),
            release,
            second.map(|t| (t.path.clone(), t.language.clone())),
            cue,
        )?;
        self.editing = Some(origin(title, track, second));
        self.views.open(title, track);
        app.page = 3;
        Ok(())
    }

    fn review(&mut self, app: &mut App, a: PathBuf, b: PathBuf) -> Result<(), String> {
        let (title, first) = locate(&self.data, &a).ok_or("Refresh Library and try again.")?;
        let second = title
            .files
            .iter()
            .find(|t| t.path == b)
            .ok_or("Select files from the same title.")?;
        if a == b
            || first.format != "SRT"
            || second.format != "SRT"
            || first.episode != second.episode
            || first.season != second.season
        {
            return Err("Choose two SRT files for the same movie or episode.".into());
        }
        app.recent.select_pair(
            app.search_generation,
            (first.language.clone(), a.clone()),
            (second.language.clone(), b.clone()),
        );
        app.tools.open_recent_pair(&app.recent)?;
        app.tools.set_library_origin(context(title, first));
        self.editing = Some(origin(title, first, Some(second)));
        self.views.open(title, first);
        app.page = 3;
        Ok(())
    }

    fn dispatch(&mut self, app: &mut App, ui: &egui::Ui, action: Action) -> Result<(), String> {
        self.notice = Feedback::Idle;
        match action {
            Action::Refresh => self.invalidate(),
            Action::ManageFolders => {
                self.folders_open = true;
                self.confirm_forget = false;
            }
            Action::AddFolder => self.add_folder(app)?,
            Action::Edit(path) => self.edit(app, path, 0)?,
            Action::Resume => {
                if let Some((path, cue)) = app.prefs.library.resume.clone() {
                    self.edit(app, path, cue)?;
                }
            }
            Action::OpenFolder(path) => open_parent(&path)?,
            Action::Properties(path) => self.properties = Some(crate::inventory::properties(&path)),
            Action::Review(a, b) => self.review(app, a, b)?,
            Action::Search(name, media, year, season, episode) => {
                let key = Title::key_for(&name, year, media);
                let matched = app
                    .prefs
                    .library
                    .matches
                    .get(&key)
                    .and_then(Identity::catalog);
                self.searching = true;
                crate::search_ui::from_library(
                    app, ui, name, media, year, season, episode, matched,
                );
            }
            Action::Match(key) => {
                self.matching = self
                    .data
                    .titles
                    .iter()
                    .find(|t| t.key() == key)
                    .map(Matching::new);
            }
        }
        Ok(())
    }

    fn add_folder(&mut self, app: &mut App) -> Result<(), String> {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Add subtitle folder")
            .pick_folder()
        {
            if app
                .prefs
                .library
                .roots(app.prefs.destination.as_deref())
                .contains(&path)
            {
                return Err("This folder is already in Library.".into());
            }
            app.prefs.library.folders.push(path);
            self.invalidate();
        }
        Ok(())
    }
    fn folders(&mut self, app: &mut App, ctx: &egui::Context) {
        let modal = egui::Modal::new("saved_folders".into()).show(ctx, |ui| {
            let size = ctx.content_rect().size();
            ui.set_width((size.x - 60.).clamp(210., 560.));
            if self.confirm_forget {
                ui.heading("Forget Library activity?");
                ui.label("Clear the metadata index, last cue, edited file shortcuts and title matches. Files, folders and download history stay in place.");
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Cancel").clicked() {
                        self.confirm_forget = false;
                    }
                    if ui.button("Forget activity").clicked() {
                        if let Err(e)=crate::inventory::forget(){self.notice=Feedback::Error(e);return;}
                        let prefs = &mut app.prefs.library;
                        prefs.resume = None;
                        prefs.matches.clear();
                        prefs.copies.clear();
                        self.artwork = Default::default();
                        self.views = Default::default();
                        self.locate = None;
                        self.invalidate();
                        ui.close();
                    }
                });
                return;
            }
            ui.heading("Library folders");
            ui.label("Removing a folder leaves files on disk. Individual downloads may still appear through download history.");
            egui::ScrollArea::vertical().max_height((size.y - 290.).max(60.)).show(ui, |ui| {
                if let Some(dir) = &app.prefs.destination {
                    ui.strong("Download folder");
                    ui.label(dir.display().to_string());
                    if ui.link("Change in Settings").clicked() {
                        app.settings = true;
                        app.settings_page = 3;
                        ui.close();
                    }
                }
                let mut remove = None;
                for (i,p) in app.prefs.library.folders.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui.button("Remove").clicked() {remove=Some(i);}
                        ui.add(egui::Label::new(p.display().to_string()).truncate()).on_hover_text(p.display().to_string());
                    });
                }
                if let Some(i) = remove {
                    app.prefs.library.folders.remove(i);
                    self.invalidate();
                }
            });
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                if ui.button("Add folder").clicked() {
                    if let Err(e) = self.add_folder(app) {
                        self.notice = Feedback::Error(e);
                    }
                }
                if ui.button("Forget Library activity…").clicked() {
                    self.confirm_forget = true;
                }
                if ui.button("Done").clicked() {ui.close();}
            });
        });
        if modal.should_close() {
            self.folders_open = false;
        }
    }

    fn render(&mut self, app: &mut App, ui: &mut egui::Ui) {
        self.poll(app, ui.ctx());
        if self.scan.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.weak("Scanning saved subtitles…");
            });
        }
        if !matches!(self.notice, Feedback::Idle) {
            ui.horizontal_wrapped(|ui| {
                if icons::action(ui, Icon::Dismiss, None, "Dismiss", 36., true).clicked() {
                    self.notice = Feedback::Idle;
                }
                self.notice.show(ui);
            });
        }
        for warning in &self.data.warnings {
            ui.colored_label(ui.visuals().warn_fg_color, warning);
        }
        let resume = app
            .prefs
            .library
            .resume
            .as_ref()
            .map(|(p, i)| (p.as_path(), *i));
        if self.scan.is_none() && !self.views.is_detail() {
            if let Some((path, cue)) = resume.filter(|(p, _)| locate(&self.data, p).is_none()) {
                let previous = path.to_owned();
                ui.horizontal_wrapped(|ui| {
                    ui.weak("The last edited track is missing.");
                    if ui.button("Locate file").clicked() {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("SubRip", &["srt"])
                            .pick_file()
                        {
                            let library = &mut app.prefs.library;
                            if let Some(hint) =
                                library.copies.iter_mut().find(|c| c.path == previous)
                            {
                                hint.path = path.clone();
                            } else {
                                library.copies.insert(
                                    0,
                                    Hint {
                                        path: path.clone(),
                                        ..Default::default()
                                    },
                                );
                                library.copies.truncate(500);
                            }
                            library.resume = Some((path, cue));
                            self.invalidate();
                        }
                    }
                    if ui.button("Forget").clicked() {
                        app.prefs.library.resume = None;
                    }
                });
            }
        }
        if self.matching.is_none()
            && self.properties.is_none()
            && !self.folders_open
            && self.views.is_detail()
            && !egui::Popup::is_any_open(ui.ctx())
            && !ui.ctx().egui_wants_keyboard_input()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.views.back();
        }
        let resume = app
            .prefs
            .library
            .resume
            .as_ref()
            .map(|(p, i)| (p.as_path(), *i));
        let action = self.views.show(ui, &self.data, resume, &mut self.artwork);
        if let Some(a) = action {
            if let Err(e) = self.dispatch(app, ui, a) {
                self.notice = Feedback::Error(e);
            }
            ui.ctx().request_repaint();
        }
        if self.folders_open {
            self.folders(app, ui.ctx());
        }
        if let Some(p) = self.properties.as_mut() {
            let mut changed = false;
            let response = egui::Modal::new("library-properties".into()).show(ui.ctx(), |ui| {
                ui.set_width((ui.ctx().content_rect().width() - 60.).clamp(220., 560.));
                ui.horizontal(|ui| {
                    ui.heading("Subtitle properties");
                    if ui.button("Close").clicked() {
                        ui.close();
                    }
                });
                egui::ScrollArea::vertical()
                    .max_height((ui.ctx().content_rect().height() - 150.).max(100.))
                    .show(ui, |ui| {
                        p.show(ui);
                        changed = p.correction_form(ui);
                    });
            });
            if response.should_close() {
                self.properties = None;
            }
            if changed {
                self.invalidate();
            }
        }
        if let Some(dialog) = self.matching.as_mut() {
            let (assigned, close) = dialog.dialog(ui.ctx(), self.configured);
            if let Some(item) = assigned {
                self.locate = self
                    .data
                    .titles
                    .iter()
                    .find(|t| t.key() == dialog.key)
                    .and_then(|t| t.files.first())
                    .map(|file| file.path.clone());
                app.prefs.library.assign(dialog.key.clone(), item);
                self.matching = None;
                self.invalidate();
                ui.ctx().request_repaint();
            } else if close {
                self.matching = None;
            }
        }
    }
}

fn open_parent(path: &Path) -> Result<(), String> {
    let folder = path
        .parent()
        .filter(|p| p.is_absolute() && p.is_dir())
        .ok_or("Folder not found.")?;
    #[cfg(windows)]
    let program = "explorer.exe";
    #[cfg(not(windows))]
    let program = "xdg-open";
    std::process::Command::new(program)
        .arg(folder)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Cannot open folder. {e}"))
}

pub(crate) fn show(app: &mut App, ui: &mut egui::Ui) {
    let mut saved = std::mem::take(&mut app.saved);
    saved.render(app, ui);
    app.saved = saved;
}

pub(crate) fn remember_editor(app: &mut App) {
    let prefs = &mut app.prefs.library;
    if let Some((path, cue)) = app.tools.editor_location() {
        if prefs
            .resume
            .as_ref()
            .is_none_or(|(p, n)| p != path || *n != cue)
        {
            prefs.resume = Some((path.to_owned(), cue));
        }
    }
    if let Some(path) = app.tools.take_saved_copy() {
        if let Some(origin) = &app.saved.editing {
            let cue = prefs.resume.as_ref().map_or(0, |(_, n)| *n);
            prefs.resume = Some((path.clone(), cue));
            prefs.copy(origin.clone(), path.clone());
            app.saved.locate = Some(path);
        }
        app.saved.invalidate();
    }
}

pub(crate) fn show_tools(app: &mut App, ui: &mut egui::Ui) {
    remember_editor(app);
    app.tools.show(ui, &mut app.recent);
    remember_editor(app);
    if !app.tools.library_edit() {
        app.saved.editing = None;
    }
    if let Some(target) = app.tools.take_destination() {
        use crate::editor_ui::Destination;
        match target {
            Destination::Search => {
                app.page = 0;
                app.focus_search = true;
            }
            Destination::Translate => translate(app),
            Destination::Review => {
                if let (Some(a), Some(b)) = app.tools.editor_tracks() {
                    if app.comparison.dual_paths() != (Some(a), Some(b)) {
                        let mut recent = crate::recent_tracks::RecentTracks::default();
                        let track = |p: &PathBuf| {
                            (
                                app.recent.language(p).unwrap_or_default().to_owned(),
                                p.clone(),
                            )
                        };
                        recent.select_pair(0, track(a), track(b));
                        app.comparison.load_downloads(&recent);
                    }
                }
                app.review_open = true;
            }
            _ => {}
        }
        ui.ctx().request_repaint();
    }
    if app.translate_open {
        app.tools.suspend_editor(ui.ctx());
        if app.translation.dialog(ui, &mut app.tools) {
            app.translate_open = false;
        }
    } else if app.review_open {
        app.tools.suspend_editor(ui.ctx());
        let mut done = false;
        let modal = egui::Modal::new("editor-comparison".into()).show(ui.ctx(), |ui| {
            let size = ui.ctx().content_rect().size() - egui::vec2(56., 66.);
            ui.set_width(size.x.clamp(250., 1180.));
            ui.set_height(size.y.clamp(215., 850.));
            if ui.button("Back to Editor").clicked() {
                ui.close();
            }
            if review_header(app, ui) {
                done = true;
                return;
            }
            app.comparison.show(ui, &mut app.recent);
            if let Some((path, german)) = app.comparison.gap_translation.take() {
                if app
                    .translation
                    .load_download(path, if german { "DE" } else { "EN" })
                {
                    app.translate_open = true;
                    done = true;
                } else {
                    app.download_feedback = Feedback::Error(
                        "Gap file saved. Finish your current translation before opening it.".into(),
                    );
                }
            }
        });
        if done || modal.should_close() && app.comparison.can_load_downloads() {
            app.review_open = false;
        }
    }
    if app.tools.take_editor_back() {
        app.saved.editing = None;
        app.page = 1;
        ui.ctx().request_repaint();
    }
}

fn back(ui: &mut egui::Ui) -> bool {
    icons::action(
        ui,
        Icon::ChevronLeft,
        Some("Library"),
        "Back to saved subtitles",
        0.,
        true,
    )
    .clicked()
}

pub(crate) fn search_back(app: &mut App, ui: &mut egui::Ui) -> bool {
    if !app.saved.searching {
        return false;
    }
    if !app.searched {
        app.saved.searching = false;
        return false;
    }
    if back(ui) {
        app.saved.searching = false;
        crate::search_ui::clear_results(app);
        app.posters = Default::default();
        app.focus_search = true;
        app.page = 1;
        return true;
    }
    false
}

pub(crate) fn translate(app: &mut App) {
    app.page = 3;
    if !app.translation.active() && !app.translation.has_preview() {
        if let Some((code, cues, path)) = app.tools.translation_snapshot() {
            app.translation.load_editor(code, cues, path);
            if let Some(code) = app.tools.reference_code() {
                app.translation.prefer_target(code);
            }
        } else if app.tools.editor_active() {
            return;
        } else {
            app.translation.clear_source();
        }
    }
    app.translate_open = true;
}

fn review_header(app: &mut App, ui: &mut egui::Ui) -> bool {
    let pair = app.comparison.pair_editor_paths();
    if pair.is_none() {
        return false;
    }
    let mut edit = false;
    ui.horizontal_wrapped(|ui| {
        if let Some((source, reference)) = pair {
            let enabled = app.tools.can_load_downloads() && app.comparison.can_load_downloads();
            let button = ui.add_enabled(enabled, icons::button(ui, Icon::Edit, "Edit in timeline"));
            let file = |p: &Path| {
                p.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            };
            edit = button
                .on_hover_text(format!(
                    "Edit {} with {} locked as the timing reference.",
                    file(source),
                    file(reference)
                ))
                .on_disabled_hover_text(
                    "Save the current edit or finish the active operation first.",
                )
                .clicked();
        }
    });
    if !edit {
        return false;
    }
    remember_editor(app);
    let Some((source, reference)) = app.comparison.pair_editor_paths() else {
        return false;
    };
    let saved = locate(&app.saved.data, source);
    let clock = locate(&app.saved.data, reference).map(|(_, track)| track);
    let name = saved
        .map(|(title, track)| context(title, track))
        .unwrap_or_else(|| {
            source
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        });
    let release = saved
        .map(|(_, track)| {
            [track.release.as_str(), track.details.as_str()]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" · ")
        })
        .unwrap_or_default();
    let code = |track: Option<&Track>, path: &PathBuf| {
        track
            .map(|t| t.language.as_str())
            .filter(|s| !s.is_empty())
            .or_else(|| app.recent.language(path))
            .unwrap_or_default()
            .to_owned()
    };
    let languages = [
        code(saved.map(|(_, file)| file), source),
        code(clock, reference),
    ];
    let cue = app
        .prefs
        .library
        .resume
        .as_ref()
        .filter(|(p, _)| p == source)
        .map_or(0, |(_, n)| *n);
    match app.tools.open_pair_editor(
        &app.comparison,
        name,
        languages,
        release,
        cue,
        saved.is_some(),
    ) {
        Ok(()) => {
            app.saved.editing = saved.map(|(title, track)| {
                let companion = title.files.iter().find(|f| {
                    f.path == *reference && f.episode == track.episode && f.season == track.season
                });
                app.saved.views.open(title, track);
                origin(title, track, companion)
            });
            app.page = 3;
        }
        Err(e) => app.download_feedback = Feedback::Error(e),
    }
    ui.ctx().request_repaint();
    true
}
