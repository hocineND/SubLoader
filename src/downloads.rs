//! Result identity and exact paths. Never store provider URLs or scan the library.
use crate::{
    app::App,
    feedback::Feedback,
    model::{Media, Subtitle},
    result_tree::{self, Group},
    workers::DownloadJob,
};
use eframe::egui;
use sha2::{Digest, Sha256};
use std::{
    collections::{HashSet, VecDeque},
    path::PathBuf,
};

pub fn key(s: &Subtitle) -> String {
    let id = crate::pairing::download_id(s).unwrap_or_else(|| s.name.clone());
    let source = if s.offline_id.is_some() {
        s.release_name.as_str()
    } else {
        ""
    };
    format!(
        "{:x}",
        Sha256::digest(format!("{id:?}|{}|{source:?}", s.language))
    )
}
pub fn compatible(a: &Subtitle, b: &Subtitle) -> bool {
    let x = result_tree::classify(a);
    a.media == b.media
        && !a.language.is_empty()
        && !b.language.is_empty()
        && a.language != b.language
        && result_tree::conflict(a).is_none()
        && result_tree::conflict(b).is_none()
        && x == result_tree::classify(b)
        && (a.media == Media::Movie || matches!(x, Some((_, Group::Episode(_)))))
}
#[derive(serde::Serialize, serde::Deserialize, Default)]
struct Record {
    id: String,
    files: Vec<PathBuf>,
    title: String,
    language: String,
    source: String,
}
type History = VecDeque<Record>;
pub(crate) struct PendingPair {
    pub tracks: [(String, String); 2],
    pub video: Option<crate::video::Video>,
}

#[derive(Default)]
pub struct Downloads {
    history: History,
    pub paused: bool,
    retry: VecDeque<(String, DownloadJob)>,
    pub pending: VecDeque<(String, DownloadJob)>,
    pub failed: HashSet<String>,
    pub pair: Option<PendingPair>,
    pub errors: Vec<String>,
    pub total: usize,
    preview: Option<Preview>,
}
fn history_path() -> Option<PathBuf> {
    Some(
        crate::preferences::path()
            .ok()?
            .with_file_name("downloads.json"),
    )
}
impl Downloads {
    pub fn load() -> Self {
        let history = history_path()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| {
                serde_json::from_slice(&b).ok().or_else(|| {
                    serde_json::from_slice::<Vec<(String, Vec<PathBuf>)>>(&b)
                        .ok()
                        .map(|old| {
                            old.into_iter()
                                .map(|(id, files)| Record {
                                    id,
                                    files,
                                    ..Default::default()
                                })
                                .collect()
                        })
                })
            })
            .unwrap_or_default();
        Self {
            history,
            ..Default::default()
        }
    }
    pub(crate) fn library_hints(&self) -> Vec<crate::collection::Hint> {
        self.history
            .iter()
            .flat_map(|record| {
                record.files.iter().map(|path| crate::collection::Hint {
                    path: path.clone(),
                    title: record.title.clone(),
                    source: record.source.clone(),
                    language: record.language.clone(),
                    ..Default::default()
                })
            })
            .take(10_000)
            .collect()
    }
    pub fn clear_history(&mut self) -> Result<(), String> {
        self.history.clear();
        self.retry.clear();
        self.preview = None;
        self.failed.clear();
        self.persist()
    }
    fn persist(&self) -> Result<(), String> {
        let path = history_path().ok_or("Missing configuration folder")?;
        let tmp = path.with_extension("tmp");
        let bytes = serde_json::to_vec(&self.history).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(path.parent().unwrap())
            .and_then(|_| std::fs::write(&tmp, bytes))
            .and_then(|_| std::fs::rename(tmp, path))
            .map_err(|e| e.to_string())
    }
    pub fn files(&self, key: &str) -> Option<&[PathBuf]> {
        let files = &self.history.iter().find(|r| r.id == key)?.files;
        (!files.is_empty() && files.iter().all(|p| p.is_file())).then_some(files)
    }
    fn record(&mut self, key: String, files: Vec<PathBuf>) {
        self.history.retain(|r| r.id != key);
        self.retry.retain(|(k, _)| k != &key);
        self.history.push_front(Record {
            id: key,
            files,
            ..Default::default()
        });
        self.history.truncate(500);
    }
    pub fn register_local(&mut self, key: String, s: &Subtitle, title: &str, file: PathBuf) {
        self.record(key, vec![file]);
        if let Some(r) = self.history.front_mut() {
            r.title = title.into();
            r.source = "Local folder".into();
            r.language = s.language.clone();
        }
    }
    pub fn preview(&mut self, key: &str) {
        if let Some(paths) = self.files(key) {
            self.preview = Some(Preview::new(paths.to_vec()));
        }
    }
    pub fn modal(&mut self, ui: &mut egui::Ui) {
        if let Some(view) = &mut self.preview {
            let modal =
                egui::Modal::new("download-preview".into()).show(ui.ctx(), |ui| view.show(ui));
            if modal.should_close() {
                self.preview = None;
            }
        }
    }
}

pub fn advance(app: &mut App, ctx: &egui::Context) {
    let d = &mut app.downloads;
    if let Some((_, job)) = d.pending.front() {
        if d.paused {
            app.download_feedback = Feedback::Running("Queue paused".into());
            return;
        }
        app.download_feedback = Feedback::Running(format!(
            "Saving {} of {} · {}",
            d.total - d.pending.len() + 1,
            d.total,
            job.subtitle.language
        ));
        let wake = ctx.clone();
        app.download_pending = Some(crate::workers::save(job.clone(), move || {
            wake.request_repaint()
        }));
        return;
    }
    if let Some(pair) = d.pair.take() {
        let mut tracks = vec![];
        for (key, lang) in pair.tracks {
            let Some([p]) = d.files(&key) else { break };
            if p.extension().is_none_or(|x| !x.eq_ignore_ascii_case("srt")) {
                break;
            }
            tracks.push((lang, vec![p.clone()]));
        }
        if tracks.len() == 2 && tracks[0].1 != tracks[1].1 {
            let mut tracks = tracks.into_iter();
            let (a, mut first) = tracks.next().unwrap();
            let (b, mut second) = tracks.next().unwrap();
            let auto = pair.video.as_ref().is_some_and(|video| {
                crate::video_match::consistent_file(video, &first[0], &a)
                    && crate::video_match::consistent_file(video, &second[0], &b)
            });
            app.recent.select_pair(
                app.search_generation,
                (a, first.remove(0)),
                (b, second.remove(0)),
            );
            if pair.video.is_some() && !auto {
                d.errors.push("Check the saved filenames against the video before merging. Automatic alignment skipped.".into());
            }
            if app.page == 0 && !app.settings {
                match app.tools.open_recent_pair(&app.recent) {
                    Ok(()) => {
                        app.page = 3;
                        if auto {
                            app.tools.preview_video_pair(ctx);
                        }
                    }
                    Err(e) => d.errors.push(e),
                }
            }
        } else if d.errors.is_empty() {
            d.errors
                .push("Choose one extracted SRT per language in the editor.".into());
        }
    }
    if !d.errors.is_empty() {
        let summary = d
            .errors
            .iter()
            .take(3)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n");
        app.download_feedback =
            if d.total == 1 && matches!(app.download_feedback, Feedback::Error(_)) {
                Feedback::Error(summary)
            } else {
                Feedback::Partial(summary)
            };
    } else if d.total > 1 {
        app.download_feedback = Feedback::Success(format!("Saved {} downloads", d.total));
    }
}

pub fn complete(app: &mut App, mut result: crate::workers::DownloadResult, ctx: &egui::Context) {
    app.download_pending = None;
    let d = &mut app.downloads;
    if let Some((key, mut job)) = d.pending.pop_front() {
        let files = result.files.pop().unwrap_or_default();
        if files.is_empty() {
            job.provider_key.clear();
            d.retry.retain(|(k, _)| k != &key);
            d.retry.push_front((key.clone(), job));
            d.retry.truncate(500);
            d.failed.insert(key);
            if let Feedback::Error(msg) = &result.feedback {
                d.errors.push(msg.clone());
            }
        } else {
            d.failed.remove(&key);
            d.record(key, files);
            app.saved.invalidate();
            if let Some(r) = d.history.front_mut() {
                r.title = job.title;
                r.source = crate::search_ui::Provider::for_subtitle(&job.subtitle)
                    .label()
                    .into();
                r.language = job.subtitle.language;
            }
            if d.persist().is_err() {
                d.errors
                    .push("Saved files, but could not remember paths for next time.".into());
            }
        }
    }
    if result.generation != app.search_generation {
        d.pair = None;
    }
    // Do not suggest a track from an earlier save when a batch only partially succeeds.
    app.recent.record(
        result.generation,
        result.tracks,
        result.pair || d.total > 1 || d.pair.is_some(),
    );
    app.download_feedback = result.feedback;
    advance(app, ctx);
}

struct Preview {
    paths: Vec<PathBuf>,
    index: usize,
    text: Result<Vec<String>, String>,
    encoding: crate::subtitle_encoding::Encoding,
    detected: Option<crate::subtitle_encoding::Encoding>,
    page: usize,
}
impl Preview {
    fn new(paths: Vec<PathBuf>) -> Self {
        let mut view = Self {
            paths,
            index: 0,
            text: Ok(vec![]),
            encoding: Default::default(),
            detected: None,
            page: 0,
        };
        view.read();
        view
    }
    fn read(&mut self) {
        self.page = 0;
        self.detected = None;
        let path = &self.paths[self.index];
        self.text = if path
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("zip"))
        {
            Ok(vec![
                "Saved archive. Extract the subtitles to preview the dialogue.".into(),
            ])
        } else {
            crate::tools_ui::read_text(path, self.encoding).map(|(text, encoding)| {
                self.detected = Some(encoding);
                text.lines()
                    .take(400)
                    .map(|l| l.chars().take(512).collect::<String>())
                    .collect::<Vec<_>>()
            })
        };
    }
    fn show(&mut self, ui: &mut egui::Ui) {
        let size = ui.ctx().content_rect().size();
        ui.set_width((size.x - 60.).clamp(150., 600.));
        ui.horizontal(|ui| {
            ui.heading("Preview");
            if ui.button("Close").clicked() {
                ui.close();
            }
        });
        let old = self.index;
        if self.paths.len() > 1 {
            egui::ComboBox::from_id_salt("files")
                .selected_text(format!("File {} of {}", self.index + 1, self.paths.len()))
                .show_ui(ui, |ui| {
                    for (i, p) in self.paths.iter().enumerate() {
                        ui.selectable_value(
                            &mut self.index,
                            i,
                            p.file_name().unwrap_or_default().to_string_lossy(),
                        );
                    }
                });
        }
        if old != self.index {
            self.encoding = Default::default();
            self.read();
        }
        if !self.paths[self.index]
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("zip"))
        {
            ui.horizontal_wrapped(|ui| {
                let old = self.encoding;
                egui::ComboBox::from_id_salt("preview-encoding")
                    .selected_text(self.encoding.label())
                    .show_ui(ui, |ui| {
                        for mode in crate::subtitle_encoding::Encoding::ALL {
                            ui.selectable_value(&mut self.encoding, mode, mode.label());
                        }
                    });
                if old != self.encoding {
                    if self.encoding == crate::subtitle_encoding::Encoding::Auto {
                        let _ = crate::inventory::forget_encoding(&self.paths[self.index]);
                    }
                    self.read();
                }
                if ui
                    .button("Redetect")
                    .on_hover_text("Forget a saved manual encoding and detect again")
                    .clicked()
                {
                    self.encoding = crate::subtitle_encoding::Encoding::Auto;
                    let _ = crate::inventory::forget_encoding(&self.paths[self.index]);
                    self.read();
                }
                if let Some(e) = self.detected {
                    ui.weak(format!("Decoded as {}", e.label()));
                }
            });
        }
        let path = self.paths[self.index].display().to_string();
        ui.add(egui::Label::new(path.clone()).truncate())
            .on_hover_text(path);
        match &self.text {
            Err(e) => {
                ui.label(e);
            }
            Ok(text) => {
                if text.len() > 32 {
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(self.page > 0, egui::Button::new("Previous"))
                            .clicked()
                        {
                            self.page -= 1;
                        }
                        ui.label(format!("{}/{}", self.page + 1, text.len().div_ceil(32)));
                        if ui
                            .add_enabled(
                                (self.page + 1) * 32 < text.len(),
                                egui::Button::new("Next"),
                            )
                            .clicked()
                        {
                            self.page += 1;
                        }
                    });
                }
                egui::ScrollArea::vertical()
                    .id_salt((self.index, self.page))
                    .max_height(size.y * 0.52)
                    .show(ui, |ui| {
                        for line in text.iter().skip(32 * self.page).take(32) {
                            crate::subtitle_display::show(ui, line, false);
                        }
                    });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(lang: &str, ep: u32) -> Subtitle {
        let mut s:Subtitle=serde_json::from_value(serde_json::json!({"language":lang,"release_name":"Show","season":1,"episode":ep,"url":"/x.zip?secret"})).unwrap();
        s.media = Media::Series;
        s
    }
    #[test]
    fn pair_requires_distinct_languages_and_matching_episode() {
        assert!(compatible(&row("DE", 1), &row("AR", 1)));
        assert!(!compatible(&row("DE", 1), &row("DE", 1)));
        assert!(!compatible(&row("DE", 1), &row("AR", 2)));
    }
    #[test]
    fn only_a_complete_selected_pair_opens_dual() {
        let ctx = egui::Context::default();
        let mut app = App::default();
        app.downloads = Downloads::default();
        let pair = [
            ("a".to_owned(), "DE".to_owned()),
            ("b".to_owned(), "AR".to_owned()),
        ];
        let folder = std::env::temp_dir().join(format!("subloader-pair-{}", std::process::id()));
        std::fs::create_dir(&folder).unwrap();
        let de = folder.join("show.de.srt");
        let ar = folder.join("show.ar.srt");
        std::fs::write(&de, "1\n00:00:01,000 --> 00:00:02,000\nHallo").unwrap();
        std::fs::write(&ar, "1\n00:00:01,000 --> 00:00:02,000\nمرحبا").unwrap();
        app.downloads.record("a".into(), vec![de.clone()]);
        app.downloads.pair = Some(PendingPair {
            tracks: pair.clone(),
            video: None,
        });
        advance(&mut app, &ctx);
        assert_eq!(app.page, 0);
        app.downloads.errors.clear();
        app.downloads.record("b".into(), vec![ar.clone()]);
        app.downloads.preview("b");
        assert!(app
            .downloads
            .preview
            .take()
            .unwrap()
            .text
            .unwrap()
            .iter()
            .any(|line| line == "مرحبا"));
        app.downloads.pair = Some(PendingPair {
            tracks: pair,
            video: None,
        });
        advance(&mut app, &ctx);
        assert_eq!(app.page, 3);
        assert_eq!(app.tools.editor_tracks(), (Some(&de), Some(&ar)));
        assert_eq!(app.recent.suggestion(), (Some(de), Some(ar)));
        std::fs::remove_dir_all(folder).unwrap();
    }
    #[test]
    fn history_round_trip_and_deleted_file() {
        let mut d = Downloads::default();
        let id = key(&row("AR", 1));
        let path =
            std::env::temp_dir().join(format!("subloader-history-{}.srt", std::process::id()));
        std::fs::File::create_new(&path).unwrap();
        d.record(id.clone(), vec![path.clone()]);
        let json = serde_json::to_string(&d.history).unwrap();
        assert!(!json.contains("secret"));
        let restored = Downloads {
            history: serde_json::from_str(&json).unwrap(),
            ..Default::default()
        };
        assert!(restored.files(&id).is_some());
        std::fs::remove_file(path).unwrap();
        assert!(restored.files(&id).is_none());
    }
}

pub(crate) fn page(app: &mut App, ui: &mut egui::Ui) {
    use std::sync::atomic::Ordering;
    let d = &mut app.downloads;
    d.modal(ui);
    let running = app.download_pending.is_some();
    let mut resume = false;
    ui.heading("Downloads");
    ui.horizontal_wrapped(|ui| {
        if !d.pending.is_empty() {
            if running
                && d.pending.len() > 1
                && ui
                    .button(if d.paused {
                        "Continue queue"
                    } else {
                        "Pause after this file"
                    })
                    .clicked()
            {
                d.paused = !d.paused;
            }
            if !running && ui.button("Resume").clicked() {
                d.paused = false;
                resume = true;
            }
            if ui.button("Cancel queue").clicked() {
                d.paused = false;
                d.pair = None;
                for (id, mut job) in d.pending.drain(usize::from(running)..) {
                    job.provider_key.clear();
                    job.cancel.store(true, Ordering::Release);
                    d.failed.insert(id.clone());
                    d.retry.retain(|(k, _)| k != &id);
                    d.retry.push_back((id, job));
                    d.retry.truncate(500);
                }
                if let Some((_, job)) = d.pending.front() {
                    job.cancel.store(true, Ordering::Release);
                } else {
                    app.download_feedback = Feedback::Idle;
                }
            }
        } else if ui
            .button("Clear history")
            .on_hover_text("Keep all files on disk")
            .clicked()
        {
            app.recent.clear();
            app.saved.invalidate();
            if let Err(e) = d.clear_history() {
                app.download_feedback = Feedback::Error(e);
            }
        }
    });
    let mut pair = None;
    let mut retry = None;
    let mut preview = None;
    let mut search = None;
    egui::ScrollArea::vertical().show(ui, |ui| {
        for (i, (_, job)) in d.pending.iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                crate::language_ui::badge(ui, &job.subtitle.language, 28.);
                ui.label(&job.title);
                ui.weak(if i == 0 && running {
                    "Saving"
                } else {
                    "Queued"
                });
                if i == 0 && running && ui.button("Cancel").clicked() {
                    job.cancel.store(true, Ordering::Release);
                }
            });
        }
        for (i, (_, job)) in d.retry.iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                crate::language_ui::badge(ui, &job.subtitle.language, 28.);
                ui.label(&job.title);
                ui.weak(crate::search_ui::Provider::for_subtitle(&job.subtitle).label());
                ui.weak(if job.cancel.load(Ordering::Acquire) {
                    "Cancelled"
                } else {
                    "Failed"
                });
                let online = job.subtitle.offline_id.is_some() || app.prefs.online;
                if ui
                    .add_enabled(online && d.pending.is_empty(), egui::Button::new("Retry"))
                    .clicked()
                {
                    retry = Some(i);
                }
                if ui.button("Search again").clicked() {
                    search = Some((
                        job.title.clone(),
                        job.subtitle.media,
                        job.subtitle.language.clone(),
                    ));
                }
            });
            ui.small(job.folder.display().to_string());
        }
        if d.history.is_empty() && d.pending.is_empty() && d.retry.is_empty() {
            ui.weak("Your saved subtitles will appear here.");
        }
        pair = pack_picker(ui, &d.history);
        for r in &d.history {
            let Some(first) = r.files.first() else {
                continue;
            };
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                if !r.language.is_empty() {
                    crate::language_ui::badge(ui, &r.language, 28.);
                }
                ui.strong(&r.title);
                ui.weak(&r.source);
                if r.files.iter().all(|p| p.is_file()) {
                    ui.label("Saved");
                    if ui.button("Preview").clicked() {
                        preview = Some(r.id.clone());
                    }
                } else {
                    ui.weak("Missing file");
                }
                if let Some(folder) = first.parent().filter(|p| p.is_absolute() && p.is_dir()) {
                    if ui.button("Open folder").clicked() {
                        #[cfg(windows)]
                        let opened = std::process::Command::new("explorer.exe")
                            .arg(folder)
                            .spawn();
                        #[cfg(not(windows))]
                        let opened = std::process::Command::new("xdg-open").arg(folder).spawn();
                        if opened.is_err() {
                            app.download_feedback = Feedback::Error("Cannot open folder".into());
                        }
                    }
                }
            });
            ui.add(egui::Label::new(first.display().to_string()).truncate())
                .on_hover_text(first.display().to_string());
        }
    });
    if let Some([a, b]) = pair {
        app.recent.select_pair(app.search_generation, a, b);
        match app.tools.open_recent_pair(&app.recent) {
            Ok(()) => app.page = 3,
            Err(e) => app.download_feedback = Feedback::Error(e),
        }
    }
    if let Some(id) = preview {
        d.preview(&id);
    }
    if let Some(i) = retry {
        if let Some((id, mut job)) = d.retry.remove(i) {
            job.provider_key = if job.subtitle.ss_id.is_some() {
                app.ss_key.clone()
            } else if job.subtitle.os_id.is_some() {
                app.os_key.clone()
            } else {
                String::new()
            };
            job.cancel = Default::default();
            d.pending.push_back((id, job));
            d.total = 1;
            d.errors.clear();
            d.paused = false;
            d.pair = None;
            resume = true;
        }
    }
    if resume {
        advance(app, ui.ctx());
    }
    if let Some((title, media, lang)) = search {
        crate::search_ui::retry_title(app, title, media, lang);
    }
}

type Tracks = Vec<(String, PathBuf)>;
type Episodes = std::collections::BTreeMap<(String, u32, u32), Tracks>;
fn episodes(history: &History) -> Episodes {
    let mut groups = Episodes::new();
    for record in history {
        if record.title.is_empty() || record.language.is_empty() {
            continue;
        }
        for file in &record.files {
            if file
                .extension()
                .is_none_or(|x| !x.eq_ignore_ascii_case("srt"))
            {
                continue;
            }
            let Some(name) = file.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if crate::language::file_code(file).is_some_and(|tag| tag != record.language) {
                continue;
            }
            if let Some((s, Group::Episode(e))) = result_tree::parse_name(name) {
                groups
                    .entry((record.title.clone(), s, e))
                    .or_default()
                    .push((record.language.clone(), file.clone()));
            }
        }
    }
    groups.retain(|_, files| {
        files.sort();
        files.dedup();
        files
            .first()
            .zip(files.last())
            .is_some_and(|(a, b)| a.0 != b.0)
    });
    groups
}

fn pack_picker(ui: &mut egui::Ui, history: &History) -> Option<[(String, PathBuf); 2]> {
    let mut selected = None;
    ui.collapsing("Episode pairs", |ui| {
        let groups = episodes(history);
        if groups.is_empty() {
            ui.weak(
                "Save two languages for the same episode. Files need an episode number such as S02E03.",
            );
        }
        for ((title, s, e), files) in groups {
            ui.push_id((&title, s, e), |ui| {
                ui.strong(format!("{title} · S{s:02}E{e:02}"));
                let mut choices = Vec::new();
                for (slot, label) in ["Top", "Bottom"].iter().enumerate() {
                    let id = ui.make_persistent_id(slot);
                    let mut choice = ui
                        .data(|d| d.get_temp::<(String, PathBuf)>(id))
                        .filter(|v| files.contains(v));
                    if files.len() == 2 && choice.is_none() {
                        let swap = files[0].0 == "AR";
                        choice = Some(files[slot ^ usize::from(swap)].clone());
                    }
                    let name = |t: &(String, PathBuf)| {
                        format!(
                            "{} · {}",
                            t.0,
                            t.1.file_name().unwrap_or_default().to_string_lossy()
                        )
                    };
                    egui::ComboBox::from_id_salt(slot)
                        .selected_text(
                            choice
                                .as_ref()
                                .map(name)
                                .unwrap_or_else(|| format!("Choose {label}")),
                        )
                        .width(ui.available_width().min(480.))
                        .truncate()
                        .show_ui(ui, |ui| {
                            for item in &files {
                                ui.selectable_value(&mut choice, Some(item.clone()), name(item))
                                    .on_hover_text(item.1.display().to_string());
                            }
                        });
                    if let Some(v) = choice {
                        ui.data_mut(|d| d.insert_temp(id, v.clone()));
                        choices.push(v);
                    }
                }
                if let [a, b] = choices.as_slice() {
                    let valid = a.0 != b.0 && a.1 != b.1 && a.1.is_file() && b.1.is_file();
                    let edition = |(lang, path): &(String, PathBuf)| {
                        crate::pairing::signature(path.file_name()?.to_str()?, lang)
                    };
                    if edition(a).is_some_and(|k| Some(k) == edition(b)) {
                        ui.weak("Same release name");
                    } else {
                        ui.weak("Verify the release and timing before exporting.");
                    }
                    if ui.add_enabled(valid, egui::Button::new("Review pair")).clicked() {
                        selected = Some([a.clone(), b.clone()]);
                    }
                }
                ui.separator();
            });
        }
    });
    selected
}

#[test]
fn shuffled_packs_preserve_choices_and_skip_unmatched_files() {
    let record = |title: &str, lang: &str, files: &[&str]| Record {
        title: title.into(),
        language: lang.into(),
        files: files.iter().map(PathBuf::from).collect(),
        ..Default::default()
    };
    let history = VecDeque::from([
        record(
            "North (2025)",
            "AR",
            &["North.S02E02.ar.srt", "North.S02E01.ar.srt"],
        ),
        record("North (2024)", "DE", &["North.S02E02.de.srt"]),
        record(
            "North (2025)",
            "DE",
            &[
                "North.S02E01.alt.de.srt",
                "North.S02E01.de.srt",
                "North.de.srt",
            ],
        ),
    ]);
    let groups = episodes(&history);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[&("North (2025)".into(), 2, 1)].len(), 3);
}
