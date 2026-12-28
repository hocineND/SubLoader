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
type History = VecDeque<(String, Vec<PathBuf>)>;
#[derive(Default)]
pub struct Downloads {
    history: History,
    pub pending: VecDeque<(String, DownloadJob)>,
    pub failed: HashSet<String>,
    pub pair: Option<[(String, String); 2]>,
    pub errors: Vec<String>,
    pub total: usize,
    preview: Option<Preview>,
}
fn history_path() -> Option<PathBuf> {
    Some(crate::preferences::path().ok()?.with_file_name("downloads.json"))
}
impl Downloads {
    pub fn load() -> Self {
        let history = history_path()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            history,
            ..Default::default()
        }
    }
    pub fn clear_history(&mut self) -> Result<(), String> {
        self.history.clear();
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
        let (_, files) = self.history.iter().find(|(k, _)| k == key)?;
        (!files.is_empty() && files.iter().all(|p| p.is_file())).then_some(files)
    }
    fn record(&mut self, key: String, files: Vec<PathBuf>) {
        self.history.retain(|(k, _)| k != &key);
        self.history.push_front((key, files));
        self.history.truncate(500);
    }
    pub fn preview(&mut self, key: &str) {
        if let Some(paths) = self.files(key) {
            self.preview = Some(Preview::new(paths.to_vec()));
        }
    }
    pub fn modal(&mut self, ui: &mut egui::Ui) {
        if let Some(view) = &mut self.preview {
            let modal = egui::Modal::new("download-preview".into()).show(ui.ctx(), |ui| view.show(ui));
            if modal.should_close() {
                self.preview = None;
            }
        }
    }
}

pub fn advance(app: &mut App, ctx: &egui::Context) {
    let d = &mut app.downloads;
    if let Some((_, job)) = d.pending.front() {
        app.download_feedback = Feedback::Running(format!(
            "Saving {} of {} · {}",
            d.total - d.pending.len() + 1,
            d.total,
            job.subtitle.language
        ));
        let wake = ctx.clone();
        app.download_pending = Some(crate::workers::save(job.clone(), move || wake.request_repaint()));
        return;
    }
    if let Some(pair) = d.pair.take() {
        let mut tracks = vec![];
        for (key, lang) in pair {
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
            app.recent
                .select_pair(app.search_generation, (a, first.remove(0)), (b, second.remove(0)));
            if app.page == 0 && !app.settings && app.dual.load_downloads(&app.recent) {
                app.page = 6;
            }
        } else if d.errors.is_empty() {
            d.errors
                .push("Choose one extracted SRT per language in Dual subtitles.".into());
        }
    }
    if !d.errors.is_empty() {
        let summary = d.errors.iter().take(3).cloned().collect::<Vec<_>>().join("\n");
        app.download_feedback = if d.total == 1 && matches!(app.download_feedback, Feedback::Error(_)) {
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
    if let Some((key, _)) = d.pending.pop_front() {
        let files = result.files.pop().unwrap_or_default();
        if files.is_empty() {
            d.failed.insert(key);
            if let Feedback::Error(msg) = &result.feedback {
                d.errors.push(msg.clone());
            }
        } else {
            d.failed.remove(&key);
            d.record(key, files);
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
    page: usize,
}
impl Preview {
    fn new(paths: Vec<PathBuf>) -> Self {
        let mut view = Self {
            paths,
            index: 0,
            text: Ok(vec![]),
            page: 0,
        };
        view.read();
        view
    }
    fn read(&mut self) {
        self.page = 0;
        let path = &self.paths[self.index];
        self.text = if path.extension().is_some_and(|x| x.eq_ignore_ascii_case("zip")) {
            Ok(vec![
                "Saved archive. Extract the subtitles to preview the dialogue.".into(),
            ])
        } else {
            crate::tools_ui::read_text(path, crate::subtitle_encoding::Encoding::Auto).map(|(text, _)| {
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
            self.read();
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
                            .add_enabled((self.page + 1) * 32 < text.len(), egui::Button::new("Next"))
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
        app.downloads.pair = Some(pair.clone());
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
        app.downloads.pair = Some(pair);
        advance(&mut app, &ctx);
        assert_eq!(app.page, 6);
        assert_eq!(app.recent.suggestion(), (Some(de), Some(ar)));
        std::fs::remove_dir_all(folder).unwrap();
    }
    #[test]
    fn history_round_trip_and_deleted_file() {
        let mut d = Downloads::default();
        let id = key(&row("AR", 1));
        let path = std::env::temp_dir().join(format!("subloader-history-{}.srt", std::process::id()));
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
