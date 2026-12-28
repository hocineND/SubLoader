//! File handoff and persistence for Tools → Editor and Library → Edit.
use crate::editor_ui::{Action, Editor};
use crate::{
    icons::{self, Icon},
    language,
    subtitle_encoding::Encoding,
    subtitle_text::write_srt,
    tools_ui::{read, save_new, Preview, Tools},
};
use eframe::egui;
use std::{
    path::{Path, PathBuf},
    sync::mpsc,
};

pub(super) fn load(
    source: &PathBuf,
    encoding: Encoding,
    title: String,
    language: String,
    release: String,
    reference: Option<(PathBuf, String)>,
    cue: usize,
) -> Result<Preview, String> {
    let cues = read(source, encoding)?;
    let mut warning = String::new();
    let reference = reference.and_then(|(path, lang)| {
        if path == *source {
            return None;
        }
        match read(&path, Encoding::Auto) {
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
pub(super) fn standalone(
    source: &PathBuf,
    encoding: Encoding,
    reference: Option<PathBuf>,
) -> Result<Preview, String> {
    let title = source
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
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
        if crate::subtitle_formats::Format::from_path(&path)?
            != crate::subtitle_formats::Format::Srt
        {
            return Err("The editor requires an SRT file.".into());
        }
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
        self.library_edit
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
        self.clear_preview();
    }

    pub(super) fn show_editor(&mut self, ui: &mut egui::Ui) {
        if !self.editor.loaded() {
            if icons::action(
                ui,
                Icon::ChevronLeft,
                Some("Library"),
                "Back to Library",
                0.,
                true,
            )
            .clicked()
            {
                // The worker is read-only. Dropping its receiver cancels the handoff.
                self.pending = None;
                self.leave_editor();
            } else if self.pending.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Opening subtitle…");
                });
            } else {
                ui.colored_label(ui.visuals().error_fg_color, &self.status);
                ui.label("Use Tools → Editor to choose a different encoding.");
            }
            return;
        }
        let action = self.editor.show(ui, self.library_edit, &mut self.status);
        match action {
            Action::Leave => self.leave_editor(),
            Action::Save { leave } => {
                if self.save_editor_copy() && leave {
                    self.leave_editor();
                }
            }
            Action::Stay => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
