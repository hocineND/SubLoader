//! Session-only SRT handoff. No directory scans or saved history.
use eframe::egui;
use std::path::PathBuf;

struct Batch {
    generation: u64,
    language: String,
    files: Vec<PathBuf>,
}

#[derive(Default)]
enum PairChoice {
    #[default]
    InferFromHistory,
    Incomplete,
    Selected(PathBuf, PathBuf),
}

#[derive(Default)]
pub(crate) struct RecentTracks {
    batches: Vec<Batch>,
    // A one-click pair must never borrow a missing track from an earlier download.
    choice: PairChoice,
}

impl RecentTracks {
    pub fn record(&mut self, generation: u64, tracks: Vec<(String, Vec<PathBuf>)>, pair: bool) {
        if !pair && tracks.iter().all(|(_, files)| files.is_empty()) {
            return;
        }
        let mut choice = PairChoice::InferFromHistory;
        if pair {
            choice = PairChoice::Incomplete;
            if let [(a, first), (b, second)] = tracks.as_slice() {
                if let ([top], [bottom]) = (first.as_slice(), second.as_slice()) {
                    if a != b && top != bottom && top.parent() == bottom.parent() {
                        choice = PairChoice::Selected(top.clone(), bottom.clone());
                    }
                }
            }
        }
        for (lang, files) in tracks {
            self.remember(generation, lang, files);
        }
        self.choice = choice;
    }

    pub(crate) fn remember(&mut self, generation: u64, language: String, files: Vec<PathBuf>) {
        if files.is_empty() {
            return;
        }
        self.batches.retain(|b| b.files != files);
        self.batches.insert(
            0,
            Batch {
                generation,
                language,
                files,
            },
        );
        self.batches.truncate(6);
    }

    // A user-picked pair can span download folders. Inferred pairs still require a shared folder.
    pub fn select_pair(
        &mut self,
        generation: u64,
        (a, top): (String, PathBuf),
        (b, bottom): (String, PathBuf),
    ) {
        self.remember(generation, a, vec![top.clone()]);
        self.remember(generation, b, vec![bottom.clone()]);
        self.choice = PairChoice::Selected(top, bottom);
    }

    pub fn count(&self) -> usize {
        self.batches.iter().map(|b| b.files.len()).sum()
    }

    pub fn has_pair(&self, generation: u64) -> bool {
        self.batches.first().is_some_and(|b| b.generation == generation) && self.suggestion().1.is_some()
    }

    pub fn clear(&mut self) {
        self.batches.clear();
        self.choice = PairChoice::InferFromHistory;
    }

    pub fn language(&self, file: &PathBuf) -> Option<&str> {
        self.batches
            .iter()
            .find(|b| b.files.contains(file))
            .map(|b| b.language.as_str())
            .filter(|s| !s.is_empty())
            .or_else(|| crate::language::file_code(file))
    }

    // Ignore intervening episodes. Never guess between competing releases or packs.
    pub fn suggestion(&self) -> (Option<PathBuf>, Option<PathBuf>) {
        match &self.choice {
            PairChoice::Selected(top, bottom) => return (Some(top.clone()), Some(bottom.clone())),
            PairChoice::Incomplete => return (None, None),
            PairChoice::InferFromHistory => (),
        }
        let Some((latest, older)) = self.batches.split_first() else {
            return (None, None);
        };
        let [file] = latest.files.as_slice() else {
            return (None, None);
        };
        let mut matches = older.iter().filter(|b| {
            b.generation == latest.generation
                && !b.language.is_empty()
                && !latest.language.is_empty()
                && !b.language.eq_ignore_ascii_case(&latest.language)
                && b.files.iter().any(|p| p != file && p.parent() == file.parent())
        });
        if let Some(other) = matches.next() {
            if let [first] = other.files.as_slice() {
                if matches.next().is_none() {
                    let swap = other.language.eq_ignore_ascii_case("AR")
                        && latest.language.eq_ignore_ascii_case("DE");
                    let (top, bottom) = if swap { (file, first) } else { (first, file) };
                    return (Some(top.clone()), Some(bottom.clone()));
                }
            }
        }
        (Some(file.clone()), None)
    }

    pub fn picker(&self, ui: &mut egui::Ui, top: bool, path: &mut Option<PathBuf>) -> bool {
        if self.batches.is_empty() {
            return false;
        }
        let mut changed = false;
        let width = (ui.available_width() - 20.0).clamp(90.0, 480.0);
        let recent = egui::ComboBox::from_id_salt(("recent_srt", top))
            .width(width)
            .selected_text("Choose from downloads")
            .show_ui(ui, |ui| {
                for batch in &self.batches {
                    let folder = batch.files[0]
                        .parent()
                        .and_then(|p| p.file_name())
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    ui.horizontal(|ui| {
                        crate::language_ui::badge(ui, &batch.language, 26.);
                        ui.add(egui::Label::new(egui::RichText::new(&folder).strong()).truncate())
                            .on_hover_text(&folder);
                    });
                    for file in &batch.files {
                        let name = file.file_name().unwrap_or_default().to_string_lossy();
                        let row = egui::Button::new(name.as_ref())
                            .selected(path.as_ref() == Some(file))
                            .truncate();
                        if ui.add(row).on_hover_text(file.display().to_string()).clicked() {
                            *path = Some(file.clone());
                            changed = true;
                            ui.close();
                        }
                    }
                }
            });
        crate::icons::named(
            ui,
            &recent.response,
            if top {
                "Choose top track from downloads"
            } else {
                "Choose bottom track from downloads"
            },
        );
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_pair_uses_only_this_download() {
        let mut recent = RecentTracks::default();
        let de = ("DE".to_owned(), vec!["E1/de.srt".into()]);
        let ar = ("AR".to_owned(), vec!["E1/ar.srt".into()]);
        recent.remember(1, "AR".into(), vec!["E1/old.srt".into()]);
        recent.record(1, vec![de.clone()], true);
        assert!(!recent.has_pair(1));
        recent.record(1, vec![], false);
        assert!(!recent.has_pair(1));
        recent.record(1, vec![de, ar], true);
        assert!(recent.has_pair(1));
        assert_eq!(
            recent.suggestion(),
            (Some("E1/de.srt".into()), Some("E1/ar.srt".into()))
        );
        recent.clear();
        assert_eq!(recent.suggestion(), (None, None));
    }
    #[test]
    fn pairs_across_intervening_episodes_and_avoids_ambiguous_editions() {
        let mut recent = RecentTracks::default();
        for (lang, path) in [("AR", "E1/ar.srt"), ("DE", "E2/de.srt"), ("DE", "E1/de.srt")] {
            recent.remember(1, lang.into(), vec![path.into()]);
        }
        assert_eq!(
            recent.suggestion(),
            (Some("E1/de.srt".into()), Some("E1/ar.srt".into()))
        );
        recent.remember(1, "DE".into(), vec!["E1/de2.srt".into()]);
        recent.remember(1, "AR".into(), vec!["E1/ar2.srt".into()]);
        assert!(recent.suggestion().1.is_none());
    }
    #[test]
    fn suggests_in_download_order_and_skips_archives() {
        let mut recent = RecentTracks::default();
        recent.remember(1, "DE".into(), vec!["Film/a.srt".into()]);
        recent.remember(1, "AR".into(), vec!["Film/b.srt".into()]);
        recent.remember(2, "EN".into(), vec![]);
        assert_eq!(
            recent.suggestion(),
            (Some("Film/a.srt".into()), Some("Film/b.srt".into()))
        );
        recent.remember(1, "EN".into(), vec!["Film/c.srt".into(), "Film/d.srt".into()]);
        assert_eq!(recent.suggestion(), (None, None));
        recent.clear();
        assert_eq!(recent.count(), 0);
    }
    #[test]
    fn never_suggest_cross_episode_or_cross_search_pairs() {
        for (generation, language, file) in [
            (1, "AR", "E02/b.srt"),
            (2, "AR", "E01/b.srt"),
            (1, "DE", "E01/b.srt"),
        ] {
            let mut recent = RecentTracks::default();
            recent.remember(1, "DE".into(), vec!["E01/a.srt".into()]);
            recent.remember(generation, language.into(), vec![file.into()]);
            assert!(recent.suggestion().1.is_none());
        }
    }
}
