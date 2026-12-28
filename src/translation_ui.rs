//! Local model management and subtitle translation.
use crate::neural::{self, Local, Progress};
use crate::{
    extension_worker::{self, Cancel},
    subtitle_encoding::{self, Encoding},
    subtitle_text::{parse_srt, write_srt, Cue},
    theme::surface,
};
use eframe::egui;
use std::{
    io::{Read, Write},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
        Arc,
    },
};
fn assemble(cues: &[Cue], translated: Vec<String>, bilingual: bool) -> Result<Vec<Cue>, String> {
    if cues.len() != translated.len() {
        return Err("Translation cue count mismatch".into());
    }
    cues.iter()
        .zip(translated)
        .map(|(c, t)| {
            let text = if bilingual {
                format!("{}\n{}", c.text, t)
            } else {
                t
            };
            if text.len() > 65536
                || text.trim().is_empty()
                || text.contains(['\0', '\r'])
                || text.ends_with('\n')
                || text.lines().any(|l| l.trim().is_empty())
            {
                return Err("Invalid translated dialogue".into());
            }
            Ok(Cue {
                start_ms: c.start_ms,
                end_ms: c.end_ms,
                text,
            })
        })
        .collect()
}
const SOURCES: [&str; 8] = ["EN", "DE", "AR", "FR", "ES", "IT", "PT", "PL"];
const TARGETS: [&str; 8] = ["AR", "DE", "EN", "FR", "ES", "IT", "PT", "PL"];
enum Engine {
    Local(&'static str, &'static str),
    Worker(String, bool),
}
fn run(
    path: PathBuf,
    engine: Engine,
    bilingual: bool,
    encoding: Encoding,
    cancel: Cancel,
    progress: Arc<std::sync::atomic::AtomicUsize>,
) -> Result<Vec<Cue>, String> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(|e| e.to_string())?
        .take(4 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > 4 * 1024 * 1024 {
        return Err("Input exceeds 4 MiB".into());
    }
    let (text, _) = subtitle_encoding::decode(&bytes, encoding)?;
    let cues = parse_srt(&text)?;
    if cues.is_empty() || cues.len() > 5000 || cues.iter().any(|c| c.text.len() > 4096) {
        return Err("Translation supports 1–5000 cues, each up to 4096 bytes".into());
    }
    let (id, german) = match engine {
        Engine::Local(from, to) => {
            let translated = Local::new(cancel)?.translate(&cues, from, to, &progress)?;
            return assemble(&cues, translated, bilingual);
        }
        Engine::Worker(id, de) => (id, de),
    };
    let mut session = extension_worker::Session::start(&id, cancel.clone())?;
    let mut translated = Vec::new();
    let mut size = 0usize;
    for chunk in cues.chunks(32) {
        if cancel.load(Ordering::Acquire) {
            return Err("Cancelled".into());
        }
        let input = chunk.iter().map(|c| c.text.clone()).collect();
        let english = if german {
            session.translate("de", "en", input)?
        } else {
            input
        };
        let arabic = session.translate("en", "ar", english)?;
        size += arabic.iter().map(String::len).sum::<usize>();
        if size > 16 * 1024 * 1024 {
            return Err("Translated dialogue exceeds 16 MiB".into());
        }
        translated.extend(arabic);
        progress.store(translated.len(), Ordering::Release);
    }
    assemble(&cues, translated, bilingual)
}
#[derive(Default)]
pub(crate) struct Translation {
    worker: bool,
    rtl_marks: Option<bool>,
    from: usize,
    to: usize,
    models: Option<[bool; 2]>,
    model_job: Option<Receiver<Result<[bool; 2], String>>>,
    model_status: String,
    installed: Vec<(String, String)>,
    source: Option<PathBuf>,
    id: String,
    german: bool,
    bilingual: bool,
    encoding: Encoding,
    pending: Option<Receiver<Result<Vec<Cue>, String>>>,
    cancel: Option<Cancel>,
    progress: Arc<std::sync::atomic::AtomicUsize>,
    output: Vec<Cue>,
    status: String,
    approved: bool,
}
impl Translation {
    pub(crate) fn load_download(&mut self, path: PathBuf, code: &str) -> bool {
        if self.active() || !self.output.is_empty() {
            return false;
        }
        let Some(index) = SOURCES.iter().position(|&s| s == code) else {
            return false;
        };
        self.source = Some(path);
        self.german = code == "DE";
        if !matches!(code, "EN" | "DE") {
            self.worker = false;
        }
        self.from = index;
        self.to = usize::from(code == "AR");
        self.approved = false;
        self.status.clear();
        self.encoding = Encoding::Auto;
        true
    }
    pub(crate) fn has_preview(&self) -> bool {
        !self.output.is_empty()
    }
    pub(crate) fn active(&self) -> bool {
        self.pending.is_some() || self.model_job.is_some()
    }
    fn manage(&mut self, ui: &egui::Ui, model: Option<&'static str>) {
        let cancel = Cancel::default();
        self.cancel = Some(cancel.clone());
        self.progress = Progress::default();
        let progress = self.progress.clone();
        let (tx, rx) = mpsc::channel();
        self.model_job = Some(rx);
        self.model_status = match model {
            Some(id) => format!("Downloading {id}"),
            None => "Checking local models".into(),
        };
        let ctx = ui.ctx().clone();
        std::thread::spawn(move || {
            let result = (|| {
                let local = Local::new(cancel)?;
                if let Some(name) = model {
                    local.pull(name, &progress)?;
                }
                local.status()
            })();
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }
    fn model_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.strong("Local models");
            if ui.button("Check installed").clicked() {
                self.manage(ui, None);
            }
            ui.hyperlink_to("Get Ollama for Windows", "https://ollama.com/download/windows");
        });
        ui.weak("Start Ollama on this PC. Downloads use the internet and are stored by Ollama. Installed models work offline.");
        for (i, (tag, label, size)) in [
            (neural::TRANSLATE, "TranslateGemma · Translation", "3.3 GB"),
            (neural::MATCH, "Qwen3 · Dialogue matching", "639 MB"),
        ]
        .into_iter()
        .enumerate()
        {
            ui.horizontal_wrapped(|ui| {
                ui.hyperlink_to(label, format!("https://ollama.com/library/{tag}"));
                if self.models.is_some_and(|m| m[i]) {
                    ui.label("Installed");
                } else if ui
                    .add_enabled(!self.active(), egui::Button::new(format!("Download · {size}")))
                    .clicked()
                {
                    self.manage(ui, Some(tag));
                }
            });
        }
        if !self.model_status.is_empty() {
            ui.label(&self.model_status);
        }
    }
    pub(crate) fn cancel(&self) {
        if let Some(c) = &self.cancel {
            c.store(true, Ordering::Release);
        }
    }
    pub(crate) fn show(&mut self, ui: &mut egui::Ui) {
        if let Some(rx) = &self.model_job {
            match rx.try_recv() {
                Ok(result) => {
                    self.model_job = None;
                    self.cancel = None;
                    match result {
                        Ok(m) => {
                            self.models = Some(m);
                            self.model_status = "Model list refreshed".into();
                        }
                        Err(e) => {
                            self.models = None;
                            self.model_status = e;
                        }
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.model_job = None;
                    self.cancel = None;
                    self.model_status = "Model task stopped".into();
                }
                Err(mpsc::TryRecvError::Empty) => ui
                    .ctx()
                    .request_repaint_after(std::time::Duration::from_millis(150)),
            }
        }
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(result) => {
                    self.pending = None;
                    self.cancel = None;
                    match result {
                        Ok(cues) => {
                            self.status = format!("{} cues translated", cues.len());
                            self.output = cues;
                        }
                        Err(e) => self.status = e,
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.pending = None;
                    self.cancel = None;
                    self.status = "Translation worker stopped".into();
                }
                Err(mpsc::TryRecvError::Empty) => ui
                    .ctx()
                    .request_repaint_after(std::time::Duration::from_millis(100)),
            }
        }
        crate::theme::page_heading(ui, "Offline translation");
        let busy = self.active();
        ui.add_enabled_ui(!busy, |ui| {
            let mut changed = false;
            ui.horizontal_wrapped(|ui| {
                changed |= ui.selectable_value(&mut self.worker, false, "Ollama").changed();
                changed |= ui
                    .selectable_value(&mut self.worker, true, "Extension worker")
                    .changed();
            });
            if !self.worker {
                surface(ui, |ui| self.model_panel(ui));
            }
            surface(ui, |ui| {
                if ui.button("Select SRT…").clicked() {
                    if let Some(p) = rfd::FileDialog::new().add_filter("SubRip", &["srt"]).pick_file() {
                        self.source = Some(p);
                        changed = true;
                    }
                }
                ui.label(
                    self.source
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or("No file selected".into()),
                );
                if !self.worker {
                    ui.horizontal_wrapped(|ui| {
                        for (title, codes, index) in
                            [("From", SOURCES, &mut self.from), ("To", TARGETS, &mut self.to)]
                        {
                            ui.label(title);
                            egui::ComboBox::from_id_salt(title)
                                .selected_text(crate::language::name(codes[*index]))
                                .show_ui(ui, |ui| {
                                    for (i, code) in codes.iter().enumerate() {
                                        changed |= ui
                                            .selectable_value(index, i, crate::language::name(code))
                                            .changed();
                                    }
                                });
                        }
                    });
                    if SOURCES[self.from] == TARGETS[self.to] {
                        ui.weak("Choose two different languages.");
                    }
                } else {
                    ui.horizontal_wrapped(|ui| {
                        if crate::language_ui::route(ui, &["EN", "AR"], !self.german) {
                            self.german = false;
                            changed = true;
                        }
                        if crate::language_ui::route(ui, &["DE", "EN", "AR"], self.german) {
                            self.german = true;
                            changed = true;
                        }
                    });
                }
                changed |= ui
                    .checkbox(&mut self.bilingual, "Keep original dialogue (bilingual SRT)")
                    .changed();
                egui::ComboBox::from_id_salt("translation_encoding")
                    .selected_text(self.encoding.label())
                    .show_ui(ui, |ui| {
                        for mode in Encoding::ALL {
                            changed |= ui
                                .selectable_value(&mut self.encoding, mode, mode.label())
                                .changed();
                        }
                    });
                if self.worker {
                    if ui.button("Find installed workers").clicked() {
                        self.installed.clear();
                        match crate::extension_registry::root()
                            .and_then(|p| crate::extension_registry::discover(&p))
                        {
                            Ok(inv) => {
                                self.installed = inv
                                    .entries
                                    .into_iter()
                                    .map(|e| (e.manifest.id, e.manifest.name))
                                    .collect();
                                if self.installed.is_empty() {
                                    self.status = "No valid translation workers found.".into();
                                }
                            }
                            Err(e) => self.status = e,
                        }
                    }
                    for (id, name) in &self.installed {
                        changed |= ui
                            .selectable_value(&mut self.id, id.clone(), format!("{name} · {id}"))
                            .changed();
                    }
                    changed |= crate::theme::text_field(ui, &mut self.id, "Extension ID").changed();
                    ui.label("Workers run with your user permissions. Only run trusted workers.");
                }
                if changed {
                    self.output.clear();
                    self.approved = false;
                    self.status.clear();
                }
                ui.checkbox(
                    &mut self.approved,
                    if self.worker {
                        "Allow this worker to process the selected subtitle"
                    } else {
                        "Send the selected dialogue to local Ollama on this PC"
                    },
                );
                let ready = if self.worker {
                    !self.id.trim().is_empty()
                } else {
                    SOURCES[self.from] != TARGETS[self.to]
                };
                if ui
                    .add_enabled(
                        !self.active() && self.approved && self.source.is_some() && ready,
                        egui::Button::new("Translate"),
                    )
                    .clicked()
                {
                    self.approved = false;
                    self.output.clear();
                    self.status = "Translating…".into();
                    let cancel = Arc::new(AtomicBool::new(false));
                    self.cancel = Some(cancel.clone());
                    let progress = self.progress.clone();
                    progress.store(0, Ordering::Release);
                    let path = self.source.clone().unwrap();
                    let engine = if self.worker {
                        Engine::Worker(self.id.trim().to_owned(), self.german)
                    } else {
                        Engine::Local(SOURCES[self.from], TARGETS[self.to])
                    };
                    let bilingual = self.bilingual;
                    let encoding = self.encoding;
                    let (tx, rx) = mpsc::channel();
                    self.pending = Some(rx);
                    let ctx = ui.ctx().clone();
                    std::thread::spawn(move || {
                        let _ = tx.send(run(path, engine, bilingual, encoding, cancel, progress));
                        ctx.request_repaint();
                    });
                }
            });
        });
        if let Some(cancel) = &self.cancel {
            let n = self.progress.load(Ordering::Acquire);
            let label = if self.model_job.is_some() {
                format!("Current layer · {n}%")
            } else {
                format!("{n} cues processed")
            };
            crate::theme::task_progress(ui, &label, cancel);
        }
        crate::theme::task_status(ui, &self.status);
        if !self.output.is_empty() {
            ui.checkbox(
                self.rtl_marks.get_or_insert(true),
                "Protect RTL punctuation in exports",
            );
            if ui.button("Clear preview").clicked() {
                self.output.clear();
                self.status.clear();
                return;
            }
            if ui.button("Save translated SRT…").clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("SubRip", &["srt"])
                    .set_file_name("translated.srt")
                    .save_file()
                {
                    let result = (|| -> Result<(), String> {
                        if path
                            .extension()
                            .and_then(|e| e.to_str())
                            .is_none_or(|e| !e.eq_ignore_ascii_case("srt"))
                        {
                            return Err("Choose an SRT filename".into());
                        }
                        let encoded = write_srt(&crate::rtl::protect(
                            &self.output,
                            self.rtl_marks.unwrap_or(true),
                        )?);
                        let mut file = std::fs::OpenOptions::new()
                            .create_new(true)
                            .write(true)
                            .open(&path)
                            .map_err(|e| e.to_string())?;
                        let result = file.write_all(encoded.as_bytes()).and_then(|_| file.sync_all());
                        drop(file);
                        if let Err(e) = result {
                            let _ = std::fs::remove_file(path);
                            return Err(e.to_string());
                        }
                        Ok(())
                    })();
                    self.status = result.map(|_| "Saved new SRT".to_owned()).unwrap_or_else(|e| e);
                }
            }
            ui.scope(|ui| {
                for c in self.output.iter().take(100) {
                    crate::subtitle_display::show(ui, &c.text, false);
                    ui.separator();
                }
            });
        }
    }
}
impl Drop for Translation {
    fn drop(&mut self) {
        self.cancel();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bilingual_preserves_times() {
        let c = Cue {
            start_ms: 100,
            end_ms: 200,
            text: "Hello".into(),
        };
        let out = assemble(&[c], vec!["مرحبا".into()], true).unwrap();
        assert_eq!((out[0].start_ms, out[0].end_ms), (100, 200));
        assert_eq!(out[0].text, "Hello\nمرحبا");
    }
    #[test]
    fn language_handoff_does_not_authorize_or_overwrite() {
        let mut t = Translation::default();
        t.approved = true;
        t.worker = true;
        assert!(t.load_download("movie.ar.srt".into(), "AR"));
        assert!(!t.worker && !t.approved);
        assert_eq!((SOURCES[t.from], TARGETS[t.to]), ("AR", "DE"));
        t.output.push(Cue {
            text: "Morgen".into(),
            start_ms: 0,
            end_ms: 1000,
        });
        assert!(!t.load_download("other.de.srt".into(), "DE"));
        assert_eq!(
            t.source.as_ref().unwrap().as_path(),
            PathBuf::from("movie.ar.srt")
        );
    }
    #[test]
    fn mismatched_count() {
        assert!(assemble(&[], vec!["x".into()], false).is_err());
    }
}
