//! Local model management and subtitle translation.
use crate::neural::{self, Local, Progress};
use crate::{
    extension_worker::{self, Cancel},
    subtitle_encoding::Encoding,
    subtitle_text::{parse_srt, write_srt, Cue},
    theme::surface,
};
use eframe::egui;
use std::{
    path::{Path, PathBuf},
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
// Source identity travels with the dialogue. An editor path is a display
// label and a suggested output name only. Never reopen it or write a temp SRT.
#[derive(Clone)]
enum Source {
    File(PathBuf),
    Editor { path: PathBuf, cues: Arc<[Cue]> },
}

impl Source {
    fn as_path(&self) -> &Path {
        match self {
            Self::File(path) | Self::Editor { path, .. } => path,
        }
    }

    #[cfg(test)]
    fn cues(self, encoding: Encoding) -> Result<Arc<[Cue]>, String> {
        self.cues_language(encoding, None)
    }
    fn cues_language(
        self,
        encoding: Encoding,
        language: Option<&str>,
    ) -> Result<Arc<[Cue]>, String> {
        let cues = match self {
            Self::File(path) => {
                let (text, _) =
                    crate::tools_ui::read_text_with_language(&path, encoding, language)?;
                Arc::from(parse_srt(&text)?)
            }
            Self::Editor { cues, .. } => cues,
        };
        if cues.is_empty() || cues.len() > 5000 || cues.iter().any(|c| c.text.len() > 4096) {
            return Err("Translation supports 1–5000 cues, each up to 4096 bytes".into());
        }
        Ok(cues)
    }
}

fn save_copy(path: &Path, cues: &[Cue], marks: bool) -> Result<(), String> {
    if path
        .extension()
        .and_then(|e| e.to_str())
        .is_none_or(|e| !e.eq_ignore_ascii_case("srt"))
    {
        return Err("Choose an SRT filename.".into());
    }
    let encoded = write_srt(&crate::rtl::protect(cues, marks)?);
    crate::tools_ui::save_new(path, encoded.as_bytes())
        .map_err(|e| format!("Choose a new file. {e}"))
}

fn run(
    cues: Arc<[Cue]>,
    engine: Engine,
    bilingual: bool,
    cancel: Cancel,
    progress: Arc<std::sync::atomic::AtomicUsize>,
) -> Result<Vec<Cue>, String> {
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
type Completed = (Arc<[Cue]>, Vec<Cue>);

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
    source: Option<Source>,
    id: String,
    bilingual: bool,
    encoding: Encoding,
    pending: Option<Receiver<Result<Completed, String>>>,
    original: Option<Arc<[Cue]>>,
    cancel: Option<Cancel>,
    progress: Arc<std::sync::atomic::AtomicUsize>,
    output: Vec<Cue>,
    status: String,
    approved: bool,
}
impl Translation {
    fn set_source(&mut self, source: Source, code: Option<&str>) {
        self.source = Some(source);
        self.original = None;
        self.from = SOURCES
            .iter()
            .position(|&s| Some(s) == code)
            .unwrap_or(SOURCES.len());
        self.to = usize::from(code == Some("AR"));
        if code.is_some_and(|s| !matches!(s, "EN" | "DE")) {
            self.worker = false;
        }
        self.encoding = Encoding::Auto;
        self.output.clear();
        self.approved = false;
        self.status.clear();
    }

    pub(crate) fn load_editor(&mut self, code: String, cues: Vec<Cue>, path: PathBuf) -> bool {
        if self.active() || self.has_preview() {
            return false;
        }
        self.set_source(
            Source::Editor {
                path,
                cues: cues.into(),
            },
            crate::language::code(&code),
        );
        true
    }

    pub(crate) fn load_download(&mut self, path: PathBuf, code: &str) -> bool {
        if self.active() || self.has_preview() {
            return false;
        }
        let Some(code) = crate::language::code(code) else {
            return false;
        };
        self.set_source(Source::File(path), Some(code));
        true
    }

    fn engine(&self) -> Option<Engine> {
        let from = *SOURCES.get(self.from)?;
        if self.worker {
            if self.id.trim().is_empty() || !matches!(from, "EN" | "DE") {
                return None;
            }
            Some(Engine::Worker(self.id.trim().to_owned(), from == "DE"))
        } else {
            let to = *TARGETS.get(self.to)?;
            (from != to).then_some(Engine::Local(from, to))
        }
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
            ui.hyperlink_to(
                "Get Ollama for Windows",
                "https://ollama.com/download/windows",
            );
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
                    .add_enabled(
                        !self.active(),
                        egui::Button::new(format!("Download · {size}")),
                    )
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
    fn source_panel(&mut self, ui: &mut egui::Ui) {
        if !matches!(self.source, Some(Source::Editor { .. })) && ui.button("Select SRT…").clicked()
        {
            if let Some(p) = rfd::FileDialog::new()
                .add_filter("SubRip", &["srt"])
                .pick_file()
            {
                self.set_source(Source::File(p), None);
            }
        }
        match &self.source {
            Some(Source::Editor { path, cues }) => {
                ui.strong(format!("Editor copy · {} cues", cues.len()));
                ui.label(path.display().to_string());
                ui.weak("Includes your current edits. To include later changes, open Translate again from the editor.");
                if let Some(first) = cues.first() {
                    ui.collapsing("Check first cue", |ui| {
                        ui.label(format!(
                            "{} → {}",
                            crate::subtitle_text::format_time(first.start_ms),
                            crate::subtitle_text::format_time(first.end_ms)
                        ));
                        crate::subtitle_display::show(ui, &first.text, false);
                    });
                }
            }
            Some(Source::File(path)) => {
                ui.label(path.display().to_string());
            }
            None => {
                ui.label("No file selected");
            }
        }
    }
    pub(crate) fn cancel(&self) {
        if let Some(c) = &self.cancel {
            c.store(true, Ordering::Release);
        }
    }
    pub(crate) fn clear_source(&mut self) {
        self.original = None;
        self.source = None;
        self.approved = false;
        self.output.clear();
        self.status.clear();
    }
    pub(crate) fn prefer_target(&mut self, lang: &str) {
        if let Some(i) = TARGETS
            .iter()
            .position(|&s| Some(s) == crate::language::code(lang))
        {
            self.to = i;
            if TARGETS[i] != "AR" {
                self.worker = false;
            }
        }
    }

    fn send_to_editor(
        &mut self,
        ctx: &egui::Context,
        tools: &mut crate::tools_ui::Tools,
    ) -> Result<(), String> {
        let path = self
            .source
            .as_ref()
            .ok_or("Select a subtitle first.")?
            .as_path();
        let original = self
            .original
            .as_ref()
            .ok_or("Translate the current subtitle first.")?;
        let source = *SOURCES
            .get(self.from)
            .ok_or("Choose the original language.")?;
        let target = if self.worker {
            "AR"
        } else {
            *TARGETS.get(self.to).ok_or("Choose a target language.")?
        };
        let mut translated = self.output.clone();
        if self.bilingual {
            for (cue, old) in translated.iter_mut().zip(original.iter()) {
                cue.text = cue
                    .text
                    .strip_prefix(&old.text)
                    .and_then(|s| s.strip_prefix('\n'))
                    .filter(|s| !s.trim().is_empty())
                    .ok_or("The bilingual preview no longer matches the original.")?
                    .to_owned();
            }
        }
        tools.accept_translation(ctx, path, source, original, target, translated)?;
        self.clear_source();
        Ok(())
    }

    pub(crate) fn dialog(&mut self, ui: &egui::Ui, tools: &mut crate::tools_ui::Tools) -> bool {
        self.poll(ui);
        let mut done = false;
        let modal = egui::Modal::new("editor-translate".into()).show(ui.ctx(), |ui| {
            let bounds = ui.ctx().content_rect();
            ui.set_width((bounds.width() - 55.).clamp(210., 680.));
            // Allocate vertical space before laying out the scroll area.
            // Newly completed translations should not inherit the short form's height.
            ui.set_height((bounds.height() - 60.).clamp(200., 810.));
            let sync = tools.editor_tracks().1.is_some();
            ui.horizontal_wrapped(|ui| {
                ui.heading("Translate");
                if ui.add_enabled(!self.active(), egui::Button::new("Back to Editor")).clicked() {
                    ui.close();
                }
                if self.has_preview() {
                    let label = if sync { "Preview translation-based sync" } else { "Open translation in Dual" };
                    if ui.add_enabled(!self.active(),egui::Button::new(label)).clicked() {
                        match self.send_to_editor(ui.ctx(), tools) {
                            Ok(()) => done = true,
                            Err(e) => self.status = e,
                        }
                    }
                }
            });
            if done {return;}
            crate::theme::task_status(ui, &self.status);
            ui.separator();
            egui::ScrollArea::vertical()
                .id_salt("translator-controls")
                .max_height(ui.available_height())
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let hint = if sync {
                        "Translate into the reference language to match lines. Both original texts are kept."
                    } else {
                        "Open the translation in Dual beside the locked original, or save a translated copy."
                    };
                    ui.weak(hint);
                    self.controls(ui);
                });
        });
        done || modal.should_close() && !self.active()
    }
    fn poll(&mut self, ui: &egui::Ui) {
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
                        Ok((original, cues)) => {
                            self.original = Some(original);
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
    }
    fn controls(&mut self, ui: &mut egui::Ui) {
        let busy = self.active();
        ui.add_enabled_ui(!busy, |ui| {
            let mut changed = false;
            ui.horizontal_wrapped(|ui| {
                changed |= ui
                    .selectable_value(&mut self.worker, false, "Ollama")
                    .changed();
                changed |= ui
                    .selectable_value(&mut self.worker, true, "Extension worker")
                    .changed();
            });
            if !self.worker {
                surface(ui, |ui| self.model_panel(ui));
            }
            surface(ui, |ui| {
                self.source_panel(ui);
                if !self.worker {
                    ui.horizontal_wrapped(|ui| {
                        for (title, codes, index) in [
                            ("From", SOURCES, &mut self.from),
                            ("To", TARGETS, &mut self.to),
                        ] {
                            ui.label(title);
                            egui::ComboBox::from_id_salt(title)
                                .selected_text(
                                    codes
                                        .get(*index)
                                        .map_or("Choose language", |s| crate::language::name(s)),
                                )
                                .show_ui(ui, |ui| {
                                    for (i, code) in codes.iter().enumerate() {
                                        changed |= ui
                                            .selectable_value(index, i, crate::language::name(code))
                                            .changed();
                                    }
                                });
                        }
                    });
                    if SOURCES.get(self.from).is_none() {
                        ui.weak("Choose the language of the original dialogue.");
                    } else if SOURCES.get(self.from) == TARGETS.get(self.to) {
                        ui.weak("Choose two different languages.");
                    }
                } else {
                    ui.horizontal_wrapped(|ui| {
                        if crate::language_ui::route(
                            ui,
                            &["EN", "AR"],
                            SOURCES.get(self.from) == Some(&"EN"),
                        ) {
                            self.from = 0;
                            changed = true;
                        }
                        if crate::language_ui::route(
                            ui,
                            &["DE", "EN", "AR"],
                            SOURCES.get(self.from) == Some(&"DE"),
                        ) {
                            self.from = 1;
                            changed = true;
                        }
                    });
                }
                changed |= ui
                    .checkbox(
                        &mut self.bilingual,
                        "Keep original dialogue (bilingual SRT)",
                    )
                    .changed();
                if matches!(self.source, Some(Source::File(_))) {
                    egui::ComboBox::from_id_salt("translation_encoding")
                        .selected_text(self.encoding.label())
                        .show_ui(ui, |ui| {
                            for mode in Encoding::ALL {
                                changed |= ui
                                    .selectable_value(&mut self.encoding, mode, mode.label())
                                    .changed();
                            }
                        });
                }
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
                let engine = self.engine();
                let ready = !self.active() && self.source.is_some() && engine.is_some();
                ui.add_enabled(
                    ready,
                    egui::Checkbox::new(
                        &mut self.approved,
                        match (self.worker, &self.source) {
                            (true, Some(Source::Editor { .. })) => {
                                "Allow this worker to process the editor copy"
                            }
                            (false, Some(Source::Editor { .. })) => {
                                "Send the editor copy to local Ollama on this PC"
                            }
                            (true, _) => "Allow this worker to process the selected subtitle",
                            (false, _) => "Send the selected dialogue to local Ollama on this PC",
                        },
                    ),
                );
                if ui
                    .add_enabled(self.approved && ready, egui::Button::new("Translate"))
                    .clicked()
                {
                    self.approved = false;
                    self.output.clear();
                    self.status = "Translating…".into();
                    let cancel = Arc::new(AtomicBool::new(false));
                    self.cancel = Some(cancel.clone());
                    let progress = self.progress.clone();
                    progress.store(0, Ordering::Release);
                    let source = self.source.clone().unwrap();
                    let engine = engine.unwrap();
                    let bilingual = self.bilingual;
                    let encoding = self.encoding;
                    let lang = SOURCES.get(self.from).copied();
                    let (tx, rx) = mpsc::channel();
                    self.pending = Some(rx);
                    let ctx = ui.ctx().clone();
                    std::thread::spawn(move || {
                        let result = source.cues_language(encoding, lang).and_then(|original| {
                            let output =
                                run(original.clone(), engine, bilingual, cancel, progress)?;
                            Ok((original, output))
                        });
                        let _ = tx.send(result);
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
        if !self.output.is_empty() {
            ui.checkbox(
                self.rtl_marks.get_or_insert(true),
                "Protect RTL punctuation in exports",
            );
            if ui.button("Clear preview").clicked() {
                self.output.clear();
                self.approved = false;
                self.status.clear();
                return;
            }
            if ui.button("Save translated copy…").clicked() {
                let stem = self
                    .source
                    .as_ref()
                    .and_then(|src| src.as_path().file_stem())
                    .and_then(|s| s.to_str())
                    .unwrap_or("subtitle");
                let name = format!("{stem}.translated.srt");
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("SubRip", &["srt"])
                    .set_file_name(name)
                    .save_file()
                {
                    let result = save_copy(&path, &self.output, self.rtl_marks.unwrap_or(true));
                    self.status = result
                        .map(|_| "Saved new SRT".to_owned())
                        .unwrap_or_else(|e| e);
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

    fn edited_cue() -> Cue {
        Cue {
            start_ms: 18_060,
            end_ms: 20_062,
            text: "<i>Guten Morgen!</i>".into(),
        }
    }

    #[test]
    fn editor_copy_preserves_edits_without_opening_source_or_authorizing_workers() {
        let mut t = Translation::default();
        t.approved = true;
        t.encoding = Encoding::Windows1252;
        assert!(t.load_editor("deu".into(), vec![edited_cue()], "missing/movie.srt".into()));
        assert!(!t.approved);
        assert_eq!(t.encoding, Encoding::Auto);
        assert!(matches!(t.engine(), Some(Engine::Local("DE", "AR"))));
        t.worker = true;
        assert!(t.engine().is_none());
        t.id = "local-worker".into();
        assert!(matches!(t.engine(), Some(Engine::Worker(_, true))));
        let cues = t.source.clone().unwrap().cues(Encoding::Utf16Le).unwrap();
        assert_eq!(&*cues, &[edited_cue()]);
        let out = assemble(&cues, vec!["صباح الخير!".into()], true).unwrap();
        assert_eq!((out[0].start_ms, out[0].end_ms), (18_060, 20_062));
        assert_eq!(out[0].text, "<i>Guten Morgen!</i>\nصباح الخير!");
    }

    #[test]
    fn completed_translation_action_stays_visible_and_clickable_without_scrolling() {
        use egui::{vec2, Event, Modifiers, PointerButton, Pos2, RawInput, Rect};
        for (width, height) in [(420., 460.), (1400., 990.)] {
            let mut t = Translation::default();
            let mut tools = crate::tools_ui::Tools::studio();
            let ctx = egui::Context::default();
            crate::theme::apply_theme(&ctx, false, false, true);
            ctx.enable_accesskit();
            let path = PathBuf::from("nonexistent/demo.de.srt");
            let input = vec![edited_cue()];
            assert!(t.load_editor("DE".into(), input.clone(), path));
            let (tx, rx) = mpsc::channel();
            t.pending = Some(rx);
            let mut done = false;
            let mut frame = |events: Vec<Event>| {
                let out = ctx.run_ui(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, height))),
                        events,
                        ..Default::default()
                    },
                    |ui| done |= t.dialog(ui, &mut tools),
                );
                out.platform_output
                    .accesskit_update
                    .unwrap()
                    .nodes
                    .into_iter()
                    .find(|(_, n)| n.label() == Some("Open translation in Dual"))
                    .and_then(|(_, n)| n.bounds())
            };
            for _ in 0..3 {
                assert!(frame(vec![]).is_none());
            }
            let output = assemble(&input, vec!["صباح الخير!".into()], false).unwrap();
            tx.send(Ok((input.into(), output))).unwrap();
            frame(vec![]);
            frame(vec![]);
            let b = frame(vec![]).unwrap();
            assert!(b.x0 >= 0. && b.y0 >= 0. && b.x1 <= width as f64 && b.y1 <= height as f64);
            let pos = egui::pos2((b.x0 + b.x1) as f32 * 0.5, (b.y0 + b.y1) as f32 * 0.5);
            for pressed in [true, false] {
                frame(vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ]);
            }
            assert!(done && tools.has_unsaved_edits());
            assert_eq!(tools.reference_code(), Some("DE"));
        }
    }

    #[test]
    fn translation_becomes_an_unsaved_editable_track_and_preserves_locked_original() {
        let mut t = Translation::default();
        let ctx = egui::Context::default();
        let mut tools = crate::tools_ui::Tools::studio();
        let path = PathBuf::from("nonexistent/Wunderkerzen.de.srt");
        let source = vec![edited_cue()];
        assert!(t.load_editor("DE".into(), source.clone(), path.clone()));
        t.bilingual = true;
        t.original = Some(source.clone().into());
        t.output = assemble(&source, vec!["صباح الخير!".into()], true).unwrap();
        t.send_to_editor(&ctx, &mut tools).unwrap();
        assert!(!t.has_preview() && !t.approved);
        assert!(tools.has_unsaved_edits() && !tools.can_load_downloads());
        assert_eq!(tools.reference_code(), Some("DE"));
        assert_eq!(tools.editor_tracks().1, Some(&path));
        let (lang, cues, proposal) = tools.translation_snapshot().unwrap();
        assert_ne!(proposal, path);
        assert_eq!(lang, "AR");
        assert_eq!(cues[0].text, "صباح الخير!");
        assert_eq!((cues[0].start_ms, cues[0].end_ms), (18_060, 20_062));
        assert!(!proposal.exists());
    }
    #[test]
    fn a_stale_translation_cannot_replace_the_open_editor() {
        let mut t = Translation::default();
        let mut tools = crate::tools_ui::Tools::studio();
        let path = PathBuf::from("docs/samples/spark.de.srt");
        let other = PathBuf::from("docs/samples/spark.ar.srt");
        let mut recent = crate::recent_tracks::RecentTracks::default();
        recent.select_pair(1, ("DE".into(), path.clone()), ("AR".into(), other));
        tools.open_recent_pair(&recent).unwrap();
        let original = tools.translation_snapshot().unwrap();
        assert!(t.load_editor("DE".into(), vec![edited_cue()], path));
        t.original = Some(vec![edited_cue()].into());
        t.output = assemble(&[edited_cue()], vec!["مرحبا".into()], false).unwrap();
        assert!(t
            .send_to_editor(&egui::Context::default(), &mut tools)
            .is_err());
        assert_eq!(tools.translation_snapshot().unwrap(), original);
        assert!(t.has_preview());
    }

    #[test]
    fn changing_source_replaces_snapshot_and_resets_approval() {
        let mut t = Translation::default();
        let load = |t: &mut Translation| {
            t.load_editor("unknown".into(), vec![edited_cue()], "edited.srt".into())
        };
        let (_tx, rx) = mpsc::channel();
        t.pending = Some(rx);
        assert!(!load(&mut t));
        t.pending = None;
        t.output.push(edited_cue());
        assert!(!load(&mut t));
        t.output.clear();
        assert!(load(&mut t));
        assert!(t.engine().is_none());
        t.approved = true;
        assert!(t.load_download("new.srt".into(), "EN"));
        assert!(!t.approved);
        assert!(matches!(t.source.as_ref(), Some(Source::File(_))));
        assert!(matches!(t.engine(), Some(Engine::Local("EN", "AR"))));
    }

    #[test]
    fn editor_sources_have_the_same_translation_limits_as_files() {
        for cues in [
            vec![],
            vec![Cue {
                text: "x".repeat(4097),
                ..edited_cue()
            }],
            vec![edited_cue(); 5001],
        ] {
            let source = Source::Editor {
                path: "edited.srt".into(),
                cues: cues.into(),
            };
            assert!(source.cues(Encoding::Auto).is_err());
        }
    }

    #[test]
    fn export_writes_only_a_new_srt_and_keeps_source_intact() {
        let dir = std::env::temp_dir().join(format!(
            "subloader-translation-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&dir).unwrap();
        let original = dir.join("movie.srt");
        let copy = dir.join("movie.translated.srt");
        let cues = [edited_cue()];
        let translated = assemble(&cues, vec!["صباح الخير!".into()], false).unwrap();
        save_copy(&original, &cues, false).unwrap();
        assert!(save_copy(&original, &translated, false).is_err());
        assert!(save_copy(&copy.with_extension("txt"), &translated, false).is_err());
        save_copy(&copy, &translated, false).unwrap();
        assert_eq!(
            std::fs::read_to_string(&original).unwrap(),
            write_srt(&cues)
        );
        assert_eq!(
            parse_srt(&std::fs::read_to_string(&copy).unwrap()).unwrap(),
            translated
        );
        std::fs::remove_file(original).unwrap();
        std::fs::remove_file(copy).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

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
