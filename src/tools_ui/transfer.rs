//! Build a local review from both original tracks, independent of preview shifts.
use super::{read, save_new, Encoding, Preview, Tools};
use crate::{extension_worker::Cancel, neural::Progress, recent_tracks::RecentTracks};
use eframe::egui;
use std::{
    path::{Path, PathBuf},
    sync::{atomic::Ordering, mpsc},
};

#[derive(Default)]
pub(super) struct State {
    bottom_timing: Option<bool>,
    pub(super) saved: Option<String>,
}

fn prefer_bottom(top: Option<&str>, bottom: Option<&str>) -> bool {
    let arabic = |tag: &str| crate::language::code(tag) == Some("AR");
    bottom.is_some_and(arabic) && !top.is_some_and(arabic)
}

fn save(
    output: &Path,
    timing: &(PathBuf, Encoding),
    wording: &(PathBuf, Encoding),
    model: Option<(Progress, Cancel)>,
) -> Result<String, String> {
    if !output
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("html"))
    {
        return Err("Choose a new .html file.".into());
    }
    if output.exists() {
        return Err("File already exists. Choose a new name for the review.".into());
    }
    let source = read(&timing.0, timing.1).map_err(|e| format!("Timing track · {e}"))?;
    let text = read(&wording.0, wording.1).map_err(|e| format!("Text track · {e}"))?;
    let pins = if let Some((progress, cancel)) = &model {
        crate::semantic::review_pins(&source, &text, progress, cancel)?
    } else {
        Vec::new()
    };
    let html = crate::browser::timing_review(&source, &text, &pins)?;
    if model
        .as_ref()
        .is_some_and(|(_, cancel)| cancel.load(Ordering::Acquire))
    {
        return Err("Cancelled".into());
    }
    save_new(output, &html).map_err(|e| format!("Could not save a new timing review. {e}"))?;
    let note = if model.is_some() {
        format!("{} suggested dialogue matches. ", pins.len())
    } else {
        String::new()
    };
    Ok(format!(
        "{note}Open {} in your browser to check the matches and export the SRT.",
        output.display()
    ))
}

impl Tools {
    pub(super) fn timing_transfer(
        &mut self,
        ui: &mut egui::Ui,
        recent: &RecentTracks,
        top: &PathBuf,
        bottom: &PathBuf,
    ) {
        ui.collapsing("Match subtitle timing", |ui| {
            let languages = [recent.language(top), recent.language(bottom)];
            let from_bottom = self.transfer.bottom_timing.get_or_insert_with(|| {
                prefer_bottom(languages[0], languages[1])
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Use timing from");
                for (i, label) in ["Top", "Bottom"].iter().enumerate() {
                    let label = languages[i].map_or_else(
                        || label.to_string(),
                        |code| format!("{label} · {}", crate::language::name(code)),
                    );
                    if ui.radio_value(from_bottom, i == 1, label).changed() {
                        self.transfer.saved = None;
                    }
                }
            });
            let mut tracks = [(top, self.encoding), (bottom, self.secondary_encoding)];
            if *from_bottom {
                tracks.swap(0, 1);
            }
            for (role, (path, _)) in ["Timing", "Text"].into_iter().zip(tracks) {
                ui.horizontal(|ui| {
                    ui.strong(role);
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    ui.add(egui::Label::new(name.as_ref()).truncate()).on_hover_text(path.display().to_string());
                });
            }
            ui.label("Save a local HTML review containing both original tracks. Open it in your browser to match lines and export a new SRT. Preview shifts do not affect this file.");
            let simple = ui.button("Save review…").clicked();
            let with_model = ui.collapsing("Optional dialogue matching", |ui| {
                ui.label("Send both tracks to local Ollama on this PC. Qwen3 suggests matching lines without rewriting them. Install the matching model in Translate first.");
                ui.button("Save with Qwen3…").clicked()
            }).body_returned == Some(true);
            if simple || with_model {
                let Some(output) = rfd::FileDialog::new()
                    .add_filter("HTML review", &["html"])
                    .set_file_name("subtitle-timing.html")
                    .save_file()
                else { return };
                let [timing, wording] = tracks.map(|(path, encoding)| (path.clone(), encoding));
                let model = with_model.then(|| {
                    let cancel = Cancel::default();
                    self.model_progress = Progress::default();
                    self.model_cancel = Some(cancel.clone());
                    (self.model_progress.clone(), cancel)
                });
                self.transfer.saved = None;
                self.status.clear();
                let (tx, rx) = mpsc::channel();
                self.pending = Some(rx);
                let wake = ui.ctx().clone();
                std::thread::spawn(move || {
                    let result = save(&output, &timing, &wording, model).map(Preview::Transferred);
                    let _ = tx.send(result);
                    wake.request_repaint();
                });
            }
            if let Some(message) = &self.transfer.saved {
                ui.add(egui::Label::new(message).wrap());
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn timing_prefers_the_only_arabic_track_and_resets_for_a_new_pair() {
        assert!(prefer_bottom(Some("DE"), Some("AR")));
        assert!(prefer_bottom(None, Some("ara")));
        assert!(!prefer_bottom(Some("AR"), Some("DE")));
        assert!(!prefer_bottom(None, None));
        let mut tools = Tools::dual();
        tools.transfer.bottom_timing = Some(true);
        tools.transfer.saved = Some("old review".into());
        tools.clear_preview();
        assert!(tools.transfer.bottom_timing.is_none() && tools.transfer.saved.is_none());
    }

    #[test]
    fn review_uses_selected_encodings_and_never_overwrites_files() {
        let dir = std::env::temp_dir().join(format!("subloader-transfer-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let timing = (dir.join("film.ar.srt"), Encoding::Windows1256);
        let wording = (dir.join("film.de.srt"), Encoding::Windows1252);
        let a = b"1\n00:00:01,000 --> 00:00:02,000\n\xe3\xd1\xcd\xc8\xc7\n";
        let b = b"1\n00:00:09,000 --> 00:00:10,000\nGr\xfc\xdfe\n";
        fs::write(&timing.0, a).unwrap();
        fs::write(&wording.0, b).unwrap();
        let output = dir.join("review.html");
        assert!(save(&timing.0, &timing, &wording, None).is_err());
        assert!(save(&output, &timing, &wording, None).is_ok());
        let html = fs::read(&output).unwrap();
        assert!(!html.is_empty());
        assert!(save(&output, &wording, &timing, None).is_err());
        assert_eq!(fs::read(&output).unwrap(), html);
        assert_eq!(fs::read(&timing.0).unwrap(), a);
        assert_eq!(fs::read(&wording.0).unwrap(), b);
        fs::remove_dir_all(dir).unwrap();
    }
}
