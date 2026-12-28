//! Subtitle Studio handoff, locked reference tracks, and copy-only saves.
use crate::editor_ui::{Action, Destination, Editor};
use crate::{
    icons::{self, Icon},
    language,
    recent_tracks::RecentTracks,
    subtitle_encoding::Encoding,
    subtitle_formats::{self, Format},
    subtitle_text::{write_srt, Cue},
    tools_ui::{read, read_text, save_new, Preview, Tools},
};
use eframe::egui;
use std::{
    path::{Path, PathBuf},
    sync::mpsc,
};

fn read_track(path: &PathBuf, encoding: Encoding) -> Result<Vec<Cue>, String> {
    let format = Format::from_path(path)?;
    if !path.is_file() {
        return Err("Choose an existing subtitle file.".into());
    }
    // Preserve the existing SRT path, including any editable style tags.
    if format == Format::Srt {
        return read(path, encoding);
    }
    let (text, _) = read_text(path, encoding)?;
    subtitle_formats::parse(&text, format)
}

fn same_file(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(),b.canonicalize()), (Ok(x),Ok(y)) if x==y)
}

fn filename(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn pick_subtitle(title: &str) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title(title)
        .add_filter("Subtitles", &["srt", "vtt", "ass", "ssa"])
        .pick_file()
}

pub(super) fn load(
    source: &PathBuf,
    encoding: Encoding,
    title: String,
    language: String,
    release: String,
    reference: Option<(PathBuf, String)>,
    cue: usize,
) -> Result<Preview, String> {
    let cues = read_track(source, encoding)?;
    let mut warning = if Format::from_path(source)? == Format::Srt {
        String::new()
    } else {
        "Imported text and timing. Save creates an SRT copy without the original styling or positioning.".to_owned()
    };
    let reference = reference.and_then(|(path, lang)| {
        if same_file(&path, source) {
            return None;
        }
        match read_track(&path, Encoding::Auto) {
            Ok(cues) if !cues.is_empty() => Some((lang, cues)),
            Ok(_) => {
                warning = "The reference file has no cues.".into();
                None
            }
            Err(error) => {
                warning = format!("Reference unavailable. {error}");
                None
            }
        }
    });
    let editor = Editor::new(cues, title, language, release, reference, cue)?;
    Ok(Preview::Editor(Box::new(editor), warning))
}
#[cfg(test)]
pub(super) fn standalone(
    source: &PathBuf,
    encoding: Encoding,
    reference: Option<PathBuf>,
) -> Result<Preview, String> {
    let title = filename(source);
    let lang = language::file_code(source).unwrap_or_default().to_owned();
    let reference = reference.map(|p| {
        let code = language::file_code(&p).unwrap_or_default().to_owned();
        (p, code)
    });
    load(source, encoding, title, lang, String::new(), reference, 0)
}

fn copy_filename(path: &Path) -> String {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Subtitle");
    if language::file_code(path).is_some() {
        if let Some((base, _)) = stem.rsplit_once(['.', '[']) {
            return format!("{base}.edited{}.srt", &stem[base.len()..]);
        }
    }
    format!("{stem}.edited.srt")
}
impl Tools {
    pub(crate) fn studio() -> Self {
        Self {
            page: 3,
            ..Default::default()
        }
    }

    pub(crate) fn suspend_editor(&mut self, ctx: &egui::Context) {
        self.editor.suspend(ctx);
    }

    pub(crate) fn take_destination(&mut self) -> Option<Destination> {
        self.destination.take()
    }

    pub(crate) fn library_edit(&self) -> bool {
        self.library_edit
    }

    pub(crate) fn translation_snapshot(&mut self) -> Option<(String, Vec<Cue>, PathBuf)> {
        if !self.editor.loaded() {
            return None;
        }
        let path = self.primary.clone()?;
        match self.editor.snapshot() {
            Ok((code, cues)) => Some((code, cues, path)),
            Err(error) => {
                self.status = error;
                None
            }
        }
    }

    pub(crate) fn open_editor(
        &mut self,
        path: PathBuf,
        title: String,
        language: String,
        release: String,
        reference: Option<(PathBuf, String)>,
        cue: usize,
    ) -> Result<(), String> {
        if !self.can_load_downloads() {
            return Err(
                "Finish your current tool or save the open subtitle before editing another file."
                    .into(),
            );
        }
        Format::from_path(&path)?;
        self.editor_reference = reference
            .as_ref()
            .map(|(p, _)| p.clone())
            .filter(|p| p != &path);
        self.secondary_encoding = Encoding::Auto;
        self.clear_preview();
        self.page = 3;
        self.primary = Some(path.clone());
        self.encoding = Encoding::Auto;
        self.library_edit = true;
        self.editor_back = false;
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(load(
                &path,
                Encoding::Auto,
                title,
                language,
                release,
                reference,
                cue,
            ));
        });
        Ok(())
    }

    pub(crate) fn editor_active(&self) -> bool {
        self.library_edit || self.editor.loaded()
    }
    pub(crate) fn editor_location(&self) -> Option<(&Path, usize)> {
        if !self.library_edit || !self.editor.loaded() {
            return None;
        }
        Some((self.primary.as_deref()?, self.editor.selected()))
    }
    pub(crate) fn take_editor_back(&mut self) -> bool {
        std::mem::take(&mut self.editor_back)
    }
    pub(crate) fn take_saved_copy(&mut self) -> Option<PathBuf> {
        self.saved_copy.take()
    }

    fn save_editor_at(&mut self, path: PathBuf) -> Result<(), String> {
        if path
            .extension()
            .and_then(|e| e.to_str())
            .is_none_or(|e| !e.eq_ignore_ascii_case("srt"))
        {
            return Err("Choose a filename ending in .srt.".into());
        }
        let text = write_srt(self.editor.for_save()?);
        save_new(&path, text.as_bytes()).map_err(|e| {
            format!("Could not save a new copy. Existing files are never overwritten. {e}")
        })?;
        self.editor.mark_saved();
        self.primary = Some(path.clone());
        self.encoding = Encoding::Auto;
        self.status = format!(
            "Copy saved · {}",
            path.file_name().unwrap_or_default().to_string_lossy()
        );
        self.saved_copy = Some(path);
        Ok(())
    }

    pub(crate) fn save_editor_copy(&mut self) -> bool {
        if let Err(error) = self.editor.for_save() {
            self.status = error;
            return false;
        }
        let Some(source) = self.primary.as_deref() else {
            return false;
        };
        let dialog = rfd::FileDialog::new()
            .add_filter("SubRip", &["srt"])
            .set_file_name(copy_filename(source));
        let dialog = if let Some(dir) = source.parent() {
            dialog.set_directory(dir)
        } else {
            dialog
        };
        let Some(path) = dialog.save_file() else {
            return false;
        };
        match self.save_editor_at(path) {
            Ok(()) => true,
            Err(error) => {
                self.status = error;
                false
            }
        }
    }

    fn leave_editor(&mut self) {
        self.editor_back = self.library_edit;
        self.library_edit = false;
        self.editor_reference = None;
        self.clear_preview();
    }

    fn can_change_track(&self) -> Result<(), String> {
        if self.pending.is_some() {
            Err("Wait for the current file to finish opening.".into())
        } else if self.has_unsaved_edits() {
            Err("Save your edits as a copy before changing tracks.".into())
        } else {
            Ok(())
        }
    }

    fn open_local(&mut self, path: PathBuf, language: String) -> Result<(), String> {
        self.can_change_track()?;
        // Do not release an existing document, its preview or its reference
        // until the new subtitle has been decoded and validated in full.
        let Preview::Editor(editor, message) = load(
            &path,
            self.encoding,
            filename(&path),
            language,
            String::new(),
            None,
            0,
        )?
        else {
            return Err("Could not open this subtitle.".into());
        };
        self.editor = *editor;
        self.primary = Some(path);
        self.editor_reference = None;
        self.library_edit = false;
        self.editor_back = false;
        self.status = message;
        Ok(())
    }

    fn replace_editable(&mut self, path: PathBuf, language: String) -> Result<(), String> {
        self.can_change_track()?;
        if self
            .editor_reference
            .as_ref()
            .is_some_and(|p| same_file(p, &path))
        {
            return Err("Choose a different editable track or use Swap.".into());
        }
        let Preview::Editor(next, message) = load(
            &path,
            self.encoding,
            filename(&path),
            language,
            String::new(),
            None,
            0,
        )?
        else {
            return Err("Unable to open the editable subtitle.".into());
        };
        let mut next = *next;
        next.set_reference(self.editor.reference_snapshot());
        next.adopt_transport(&mut self.editor);
        self.editor = next;
        self.primary = Some(path);
        self.library_edit = false;
        self.editor_back = false;
        self.status = message;
        Ok(())
    }

    fn add_reference(&mut self, path: PathBuf, language: String) -> Result<(), String> {
        if self.primary.as_ref().is_some_and(|p| same_file(p, &path)) {
            return Err("Choose a different file for the locked reference.".into());
        }
        let cues = read_track(&path, self.secondary_encoding)?;
        if cues.is_empty() {
            return Err("The reference file has no cues.".into());
        }
        self.editor.for_save()?;
        self.editor.set_reference(Some((language, cues)));
        self.status = format!("Locked reference · {}", filename(&path));
        self.editor_reference = Some(path);
        Ok(())
    }

    fn swap_tracks(&mut self) -> Result<(), String> {
        self.can_change_track()?;
        let path = self
            .editor_reference
            .clone()
            .ok_or("Open a reference before swapping tracks.")?;
        let primary = self.primary.clone().ok_or("Open a subtitle first.")?;
        let (language, cues) = self
            .editor
            .reference_snapshot()
            .ok_or("No reference track is loaded.")?;
        let old = self.editor.snapshot()?;
        let position = old.1.get(self.editor.selected()).map_or(0, |c| c.start_ms);
        let selected = cues
            .iter()
            .enumerate()
            .min_by_key(|(_, c)| c.start_ms.abs_diff(position))
            .map_or(0, |(i, _)| i);
        let mut next = Editor::new(
            cues,
            filename(&path),
            language,
            String::new(),
            Some(old),
            selected,
        )?;
        next.swapped_from(&mut self.editor);
        self.editor = next;
        self.editor_reference = Some(primary);
        self.primary = Some(path);
        std::mem::swap(&mut self.encoding, &mut self.secondary_encoding);
        // The editable file is no longer the original library selection.
        self.library_edit = false;
        self.status = "Tracks swapped. Your previous subtitle is now the locked reference.".into();
        Ok(())
    }

    fn navigate(&mut self, target: Destination, recent: &RecentTracks) -> Result<(), String> {
        match target {
            Destination::Open | Destination::Reference | Destination::Secondary => {
                if target != Destination::Reference {
                    self.can_change_track()?;
                }
                let is_reference = matches!(target, Destination::Reference);
                let Some(path) = pick_subtitle(if is_reference {
                    "Open a locked reference"
                } else {
                    "Open subtitle"
                }) else {
                    return Ok(());
                };
                let language = recent.language(&path).unwrap_or_default().to_owned();
                if is_reference {
                    self.add_reference(path, language)?
                } else if target == Destination::Secondary {
                    self.replace_editable(path, language)?
                } else {
                    self.open_local(path, language)?
                }
            }
            Destination::Swap => self.swap_tracks()?,
            Destination::RemoveReference => {
                self.editor.set_reference(None);
                self.editor_reference = None;
                self.status = "Reference removed. The original file is unchanged.".into();
            }
            Destination::Translate => {
                // Refuse to leave a malformed draft behind with no usable snapshot.
                self.editor.for_save()?;
                self.destination = Some(Destination::Translate);
            }
            other => self.destination = Some(other),
        }
        Ok(())
    }

    fn landing(&mut self, ui: &mut egui::Ui, recent: &RecentTracks) {
        crate::theme::page_heading(ui, "Subtitle Studio");
        egui::ScrollArea::vertical()
            .id_salt("studio_start")
            .show(ui, |ui| self.opening_controls(ui, recent));
    }

    fn opening_controls(&mut self, ui: &mut egui::Ui, recent: &RecentTracks) {
        if self.library_edit
            && icons::action(
                ui,
                Icon::ChevronLeft,
                Some("Library"),
                "Back to Library",
                0.,
                true,
            )
            .clicked()
        {
            self.pending = None;
            self.leave_editor();
            return;
        }
        if self.pending.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Opening subtitle…");
            });
            return;
        }
        let mut selected = None;
        crate::theme::surface(ui, |ui| {
            ui.heading("Open a subtitle");
            ui.label("Start with the track you want to edit. You can add a locked reference and local media next.");
            ui.add_space(8.);
            ui.horizontal_wrapped(|ui| {
                if icons::primary(ui, Icon::FolderOpen, "Open subtitle…", true, 0.).clicked() {
                    selected = pick_subtitle("Open subtitle");
                }
                ui.weak("SRT · VTT · ASS · SSA");
            });
            if recent.count() > 0 {
                recent.picker(ui, true, &mut selected);
            }
            super::encoding_picker(ui, "studio_main_encoding", &mut self.encoding);
            ui.collapsing("Reference encoding", |ui| {
                super::named_encoding_picker(
                    ui,
                    "studio_ref_encoding",
                    &mut self.secondary_encoding,
                    "Locked track",
                );
            });
            if !self.status.is_empty() {
                ui.colored_label(ui.visuals().error_fg_color, &self.status);
            }
        });
        if let Some(path) = selected {
            let code = recent.language(&path).unwrap_or_default().to_owned();
            if let Err(e) = self.open_local(path, code) {
                self.status = e;
            }
            ui.ctx().request_repaint();
            return;
        }
        ui.add_space(12.);
        ui.horizontal_wrapped(|ui| {
            for (title, icon, dest) in [
                ("Translation", Icon::Translate, Destination::Translate),
                ("Dual subtitles", Icon::Merge, Destination::Review),
                ("File utilities", Icon::Toolbox, Destination::Files),
            ] {
                if ui.add(icons::button(ui, icon, title)).clicked() {
                    self.destination = Some(dest);
                }
            }
        });
    }

    pub(super) fn show_editor(&mut self, ui: &mut egui::Ui, recent: &mut RecentTracks) {
        if !self.editor.loaded() {
            self.landing(ui, recent);
            return;
        }
        let action = self
            .editor
            .show(ui, self.library_edit, &mut self.status, recent);
        if !matches!(action, Action::Stay) {
            self.editor.suspend(ui.ctx());
        }
        match action {
            Action::Leave => self.leave_editor(),
            Action::Save { leave } => {
                if self.save_editor_copy() && leave {
                    self.leave_editor();
                }
            }
            Action::ReferenceDownload(path) => {
                let code = recent.language(&path).unwrap_or_default().to_owned();
                if let Err(e) = self.add_reference(path, code) {
                    self.status = e;
                }
            }
            Action::Navigate(dest) => {
                if let Err(error) = self.navigate(dest, recent) {
                    self.status = error;
                }
                ui.ctx().request_repaint();
            }
            Action::Stay => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_formats_swap_and_failed_import_preserve_the_other_track() {
        use std::fs;
        let dir =
            std::env::temp_dir().join(format!("subloader-studio-formats-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let working = dir.join("Episode.de.vtt");
        let locked = dir.join("Episode.ar.ass");
        let broken = dir.join("Broken.srt");
        fs::write(
            &working,
            "WEBVTT\n\n00:01.000 --> 00:02.000\nGuten Morgen\n",
        )
        .unwrap();
        fs::write(
            &locked,
            "[Events]\nFormat: Start, End, Text\nDialogue: 0:00:01.00,0:00:02.00,صباح الخير\n",
        )
        .unwrap();
        fs::write(&broken, "malformed").unwrap();
        let mut tools = Tools::studio();
        assert_eq!(tools.page, 3);
        assert!(tools.translation_snapshot().is_none());
        tools.open_local(working.clone(), "DE".into()).unwrap();
        assert!(tools.editor_active());
        assert!(tools.add_reference(working.clone(), "DE".into()).is_err());
        tools.add_reference(locked.clone(), "AR".into()).unwrap();
        assert!(tools.replace_editable(locked.clone(), "AR".into()).is_err());
        assert!(tools.replace_editable(broken.clone(), "DE".into()).is_err());
        tools
            .replace_editable(working.clone(), "DE".into())
            .unwrap();
        assert_eq!(
            tools.editor.reference_snapshot().unwrap().1[0].text,
            "صباح الخير"
        );
        assert!(tools.open_local(broken.clone(), String::new()).is_err());
        assert!(tools.add_reference(broken, String::new()).is_err());
        assert_eq!(tools.primary.as_ref(), Some(&working));
        assert_eq!(tools.editor_reference.as_ref(), Some(&locked));
        tools.swap_tracks().unwrap();
        let (lang, track, path) = tools.translation_snapshot().unwrap();
        assert_eq!(lang, "AR");
        assert_eq!(path, locked);
        assert_eq!(track[0].text, "صباح الخير");
        assert_eq!(tools.editor_reference.as_ref(), Some(&working));
        let (_, previous) = tools.editor.reference_snapshot().unwrap();
        assert_eq!(previous[0].text, "Guten Morgen");
        tools.swap_tracks().unwrap();
        assert_eq!(tools.primary.as_ref(), Some(&working));
        tools
            .navigate(Destination::RemoveReference, &RecentTracks::default())
            .unwrap();
        assert!(tools.editor.reference_snapshot().is_none());
        assert!(tools.editor_reference.is_none());
        assert!(tools.swap_tracks().is_err());
        tools
            .navigate(Destination::Review, &RecentTracks::default())
            .unwrap();
        assert!(matches!(
            tools.take_destination(),
            Some(Destination::Review)
        ));
        assert!(tools.take_destination().is_none());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn studio_home_fits_with_recent_downloads() {
        let ctx = egui::Context::default();
        crate::theme::apply_theme(&ctx, true, false, true);
        let mut studio = Tools::studio();
        let mut recent = RecentTracks::default();
        recent.remember(1, "DE".into(), vec![PathBuf::from("Episode.de.srt")]);
        for width in [320., 380., 560., 960.] {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 580.),
                )),
                ..Default::default()
            };
            let _ = ctx.run_ui(input, |ui| {
                studio.show_editor(ui, &mut recent);
                assert!(ui.min_rect().width() <= width + 1.);
            });
        }
    }
    #[test]
    fn copied_titles_keep_the_language() {
        assert_eq!(
            copy_filename(Path::new("Film.de.srt")),
            "Film.edited.de.srt"
        );
        assert_eq!(
            copy_filename(Path::new("Film.S01E01.srt")),
            "Film.S01E01.edited.srt"
        );
    }
    #[test]
    fn saving_never_overwrites_the_source_and_updates_resume_on_success() {
        use std::fs;
        let dir = std::env::temp_dir().join(format!("subloader-editor-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let original = dir.join("Episode.de.srt");
        let copy = dir.join("Episode.edited.de.srt");
        let contents = "1\n00:00:00,000 --> 00:00:01,000\nGuten Morgen\n";
        fs::write(&original, contents).unwrap();
        let mut tools = Tools {
            primary: Some(original.clone()),
            library_edit: true,
            ..Tools::default()
        };
        let Preview::Editor(editor, _) = standalone(&original, Encoding::Auto, None).unwrap()
        else {
            panic!()
        };
        tools.editor = *editor;
        assert!(tools.save_editor_at(original.clone()).is_err());
        assert_eq!(fs::read_to_string(&original).unwrap(), contents);
        assert!(tools.take_saved_copy().is_none());
        tools.save_editor_at(copy.clone()).unwrap();
        assert_eq!(tools.editor_location(), Some((copy.as_path(), 0)));
        assert_eq!(tools.take_saved_copy(), Some(copy));
        tools.leave_editor();
        assert!(tools.take_editor_back() && !tools.editor_active());
        assert!(!tools.take_editor_back());
        fs::remove_dir_all(dir).unwrap();
    }
}
