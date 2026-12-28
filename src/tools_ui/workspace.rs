//! All local files enter the same workspace. Validate both halves of a drop
//! before changing either track or releasing a running transport.
use super::{
    editor_session::{filename, read_track_language, same_file},
    read_text, save_new, Tools,
};
use crate::{editor_ui::Editor, recent_tracks::RecentTracks, subtitle_formats::Format};
use eframe::egui;
use std::path::PathBuf;

impl Tools {
    pub(crate) fn open_for_translation(
        &mut self,
        path: PathBuf,
        language: String,
    ) -> Result<(), String> {
        if self.editor.loaded() && self.primary.as_ref().is_some_and(|p| same_file(p, &path)) {
            return Ok(());
        }
        self.open_local(path, language)
    }
    pub(crate) fn enable_dual(&mut self) {
        if let Err(e) = self.editor.set_dual(true) {
            self.status = e;
        }
    }
    pub(crate) fn editor_tracks(&self) -> (Option<&PathBuf>, Option<&PathBuf>) {
        if self.editor.loaded() {
            (self.primary.as_ref(), self.editor_reference.as_ref())
        } else {
            (None, None)
        }
    }
    pub(crate) fn open_recent_pair(&mut self, recent: &RecentTracks) -> Result<(), String> {
        let (Some(a), Some(b)) = recent.suggestion() else {
            return Err("Choose one file per track.".into());
        };
        // Returning to the same pair must retain its synced working copy.
        if self.editor_tracks() == (Some(&a), Some(&b)) && self.editor.dual_open() {
            return Ok(());
        }
        self.open_pair_files(a, b, recent)
    }
    fn open_pair_files(
        &mut self,
        a: PathBuf,
        b: PathBuf,
        recent: &RecentTracks,
    ) -> Result<(), String> {
        self.can_change_track()?;
        if same_file(&a, &b) {
            return Err("Choose two different subtitle files.".into());
        }
        let code = |p: &PathBuf| recent.language(p).unwrap_or_default().to_owned();
        // Keep explicit track order. Only unordered OS drops infer German/Arabic roles.
        let first = read_track_language(&a, self.encoding, Some(&code(&a)))
            .map_err(|e| format!("{} · {e}", filename(&a)))?;
        let second = read_track_language(&b, self.secondary_encoding, Some(&code(&b)))
            .map_err(|e| format!("{} · {e}", filename(&b)))?;
        if second.is_empty() {
            return Err("The reference file has no cues.".into());
        }
        let next = Editor::new(
            first,
            filename(&a),
            code(&a),
            String::new(),
            Some((code(&b), second)),
            0,
        )?;
        self.editor = next;
        self.primary = Some(a);
        self.editor_reference = Some(b);
        self.library_edit = false;
        self.editor_back = false;
        self.status.clear();
        Ok(())
    }
    pub(super) fn drop_subtitles(
        &mut self,
        paths: Vec<PathBuf>,
        recent: &RecentTracks,
    ) -> Result<(), String> {
        if self.pending.is_some() || self.editor.busy() {
            return Err("Finish the current operation before opening subtitles.".into());
        }
        let mut files = paths.into_iter();
        match files.len() {
            1 => {
                let path = files.next().unwrap();
                let code = recent.language(&path).unwrap_or_default().to_owned();
                if self.editor.loaded() {
                    if self.editor_reference.is_some() {
                        return Err(
                            "Two tracks are open. Use the track selectors to replace one.".into(),
                        );
                    }
                    self.add_reference(path, code)?;
                } else {
                    self.open_local(path, code)?;
                }
            }
            2 => {
                let mut a = files.next().unwrap();
                let mut b = files.next().unwrap();
                if recent.language(&a).and_then(crate::language::code) == Some("AR")
                    && recent.language(&b).and_then(crate::language::code) == Some("DE")
                {
                    std::mem::swap(&mut a, &mut b);
                }
                // Returning to the same pair must retain its synced working copy.
        if self.editor_tracks() == (Some(&a), Some(&b)) && self.editor.dual_open() {
            return Ok(());
        }
        self.open_pair_files(a, b, recent)?;
            }
            _ => return Err("Drop one subtitle or a pair of subtitles.".into()),
        }
        Ok(())
    }
    pub(super) fn handle_drop(&mut self, ui: &mut egui::Ui, recent: &RecentTracks) {
        if self.import_open
            || self.inspect_open
            || ui.ctx().memory(|m| m.top_modal_layer().is_some())
        {
            return;
        }
        let files = ui.input_mut(|i| std::mem::take(&mut i.raw.dropped_files));
        if files.is_empty() {
            return;
        }
        let paths = files
            .into_iter()
            .map(|f| {
                f.path
                    .ok_or_else(|| "Drop local subtitle files from a folder.".to_owned())
            })
            .collect::<Result<Vec<_>, _>>();
        if let Err(e) = paths.and_then(|p| self.drop_subtitles(p, recent)) {
            self.status = e;
        }
        ui.ctx().request_repaint();
    }
    pub(super) fn open_inspection(&mut self) -> Result<(), String> {
        if self.editor_reference.is_none() {
            return Err("Add a reference to inspect timing.".into());
        }
        self.editor.for_save()?;
        self.sync_panel = Default::default();
        self.output.clear();
        self.status.clear();
        self.inspect_open = true;
        Ok(())
    }
    pub(super) fn open_import(&mut self) {
        self.import_open = true;
        self.import_path = self.primary.clone().filter(|p| p.is_file());
        self.validation = None;
        self.import_message.clear();
    }
    fn save_utf8(&self, path: &PathBuf) -> Result<String, String> {
        let format = Format::from_path(path)?;
        let (text, encoding) = read_text(path, self.encoding)?;
        if text.contains('\0') {
            return Err("The decoded text contains NUL characters.".into());
        }
        let Some(out) = rfd::FileDialog::new()
            .set_file_name(format!("converted-utf8.{}", format.ext()))
            .save_file()
        else {
            return Ok(String::new());
        };
        if Format::from_path(&out)? != format {
            return Err("Keep the original file extension.".into());
        }
        save_new(&out, text.as_bytes()).map_err(|e| e.to_string())?;
        let notice = crate::inventory::inherit(path, &out, None, &[], false, None)
            .err()
            .map(|e| format!(" · Metadata unavailable: {e}"))
            .unwrap_or_default();
        Ok(format!(
            "{} → UTF-8 · {}",
            encoding.label(),
            format!("{}{notice}", filename(&out))
        ))
    }
    fn import_body(&mut self, ui: &mut egui::Ui) {
        ui.weak("These settings apply when you open a file. The current dialogue stays unchanged.");
        if super::encoding_picker(ui, "source-encoding", &mut self.encoding) {
            self.validation = None;
            self.import_message.clear();
        }
        super::named_encoding_picker(
            ui,
            "reference-encoding",
            &mut self.secondary_encoding,
            "Reference encoding",
        );
        ui.separator();
        if super::picker(ui, "Original file", &mut self.import_path, true) {
            self.validation = None;
            self.import_message.clear();
        }
        if let Some(path) = self.import_path.clone() {
            ui.weak("A UTF-8 copy retains the original timestamps, line endings and numbering. Use Export to include editor changes.");
            ui.horizontal_wrapped(|ui| {
                if ui.button("Save UTF-8 copy…").clicked() {
                    self.import_message = self.save_utf8(&path).unwrap_or_else(|e| e);
                }
                if Format::from_path(&path) == Ok(Format::Srt)
                    && ui.button("Check original SRT").clicked()
                {
                    self.validation = None;
                    self.import_message = match read_text(&path, self.encoding) {
                        Ok((text, _)) => {
                            let report = crate::subtitle_validate::validate(&text);
                            let note =
                                format!("{} errors · {} warnings", report.errors, report.warnings);
                            self.validation = Some(report);
                            note
                        }
                        Err(e) => e,
                    };
                }
            });
        }
        if !self.import_message.is_empty() {
            ui.label(&self.import_message);
        }
        if let Some(report) = &self.validation {
            for issue in &report.issues {
                ui.label(format!("Line {} · {}", issue.line, issue.message));
            }
        }
    }
    pub(super) fn import_dialog(&mut self, ui: &egui::Ui) {
        let dialog = egui::Modal::new("editor-import".into()).show(ui.ctx(), |ui| {
            let bounds = ui.ctx().content_rect();
            ui.set_width((bounds.width() - 60.).clamp(210., 525.));
            ui.heading("Encoding");
            egui::ScrollArea::vertical()
                .max_height((bounds.height() - 140.).clamp(105., 420.))
                .auto_shrink([false, false])
                .show(ui, |ui| self.import_body(ui));
            if ui.button("Done").clicked() {
                ui.close();
            }
        });
        if dialog.should_close() {
            self.import_open = false;
            self.validation = None;
        }
    }
}

impl Tools {
    pub(crate) fn reference_code(&self) -> Option<&str> {
        self.editor.reference_code()
    }
    pub(crate) fn set_library_origin(&mut self, title: String) {
        self.editor.set_title(title);
        self.library_edit = true;
    }
    pub(crate) fn preview_video_pair(&mut self, ctx: &egui::Context) {
        self.editor.preview_video(ctx);
    }

    /// Keep a translation in memory until the user actually chooses a save path.
    /// For an existing pair the translation is only evidence for the clock fit.
    pub(crate) fn accept_translation(
        &mut self,
        ctx: &egui::Context,
        path: &std::path::Path,
        from: &str,
        source: &[crate::subtitle_text::Cue],
        target: &str,
        translated: Vec<crate::subtitle_text::Cue>,
    ) -> Result<(), String> {
        if self.editor.busy() || self.pending.is_some() {
            return Err("Finish the current operation first.".into());
        }
        if source.len() != translated.len()
            || source.is_empty()
            || source
                .iter()
                .zip(&translated)
                .any(|(a, b)| a.start_ms != b.start_ms || a.end_ms != b.end_ms)
        {
            return Err("The translation no longer matches the original timing.".into());
        }
        let same = self.primary.as_ref().is_some_and(|p| same_file(p, path));
        if self.editor.loaded() && (!same || self.editor.for_save()? != source) {
            return Err(
                "The open subtitle has changed. Close it or translate its latest working copy."
                    .into(),
            );
        }
        if self.editor.reference_code().is_some() {
            if !self.editor.dual_open() {
                self.editor.set_dual(true)?;
            }
            return self.editor.sync_translation(ctx, target, translated);
        }
        self.can_change_track()?;
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        let name = format!("{stem}.translated.{}.srt", target.to_ascii_lowercase());
        let mut next = Editor::new(
            translated,
            name.clone(),
            target.into(),
            String::new(),
            Some((from.into(), source.to_vec())),
            self.editor.selected(),
        )?;
        if self.editor.loaded() {
            next.adopt_transport(&mut self.editor);
        }
        next.generated();
        self.editor = next;
        self.primary = Some(path.with_file_name(name));
        self.editor_reference = Some(path.to_owned());
        self.secondary_encoding = self.encoding;
        self.encoding = crate::subtitle_encoding::Encoding::Auto;
        self.library_edit = false;
        self.status =
            "Translation is editable · original timing locked · Export to save a new copy.".into();
        Ok(())
    }
}
