//! Single- and dual-track media workspace. The current cue can have an incomplete draft,
//! but the working copy and every entry in the history are always valid.
use crate::subtitle_text::{format_time, timestamp, Cue};
use std::collections::VecDeque;

mod anchored;
mod dock;
mod dual_bar;
mod edits;
mod empty;
mod formatting;
mod grid;
mod handoff;
mod links;
mod media;
mod offline;
mod sdh;
mod session;
mod timeline;
mod translated;
mod utility;
mod view;
use edits::Change;
pub(crate) use session::Destination;
use session::Session;

#[derive(Default)]
pub(crate) struct Editor {
    title: String,
    language: String,
    release: String,
    properties: [Option<crate::metadata::Properties>; 2],
    sync_history: Vec<String>,
    cues: Vec<Cue>,
    baseline: Vec<Cue>,
    reference: Option<(String, Vec<Cue>)>,
    selected: usize,
    draft: Draft,
    dirty: bool,
    unsaved_translation: bool,
    changes: usize,
    structural_change: bool,
    bytes: usize,
    undo: VecDeque<Change>,
    redo: Vec<Change>,
    session: Session,
    links: Vec<links::Link>,
    book: links::Book,
    grid: grid::Grid,
    sdh: sdh::State,
    filter: String,
    edits_only: bool,
    matches: Vec<usize>,
    reveal: bool,
    list_open: bool,
    confirm_leave: bool,
}

#[derive(Default)]
struct Draft {
    start: String,
    end: String,
    text: String,
}

pub(crate) enum Action {
    Stay,
    Leave,
    Save { leave: bool },
    Navigate(Destination),
    OpenRecent(std::path::PathBuf),
    ReferenceDownload(std::path::PathBuf),
}

fn validated(start: &str, end: &str, text: &str) -> Result<Cue, String> {
    let start_ms = timestamp(start.trim()).map_err(|_| "Enter a start time as HH:MM:SS,mmm.")?;
    let end_ms = timestamp(end.trim()).map_err(|_| "Enter an end time as HH:MM:SS,mmm.")?;
    if end_ms <= start_ms {
        return Err("End must be after start.".into());
    }
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    if text.len() > 64 * 1024 {
        return Err("A cue exceeds 64 KiB.".into());
    }
    if text.trim().is_empty()
        || text.lines().any(|line| line.trim().is_empty())
        || text.ends_with('\n')
        || text.contains('\0')
    {
        return Err("Use nonempty lines without blank lines or NUL characters.".into());
    }
    Ok(Cue {
        start_ms,
        end_ms,
        text,
    })
}

impl Editor {
    pub(crate) fn new(
        cues: Vec<Cue>,
        title: String,
        language: String,
        release: String,
        reference: Option<(String, Vec<Cue>)>,
        cue: usize,
    ) -> Result<Self, String> {
        if cues.is_empty() {
            return Err("This subtitle contains no cues.".into());
        }
        let mut editor = Self {
            title,
            language,
            release,
            reference,
            bytes: cues.iter().map(|c| c.text.len()).sum(),
            baseline: cues.clone(),
            matches: (0..cues.len()).collect(),
            cues,
            ..Self::default()
        };
        editor.session.dual_open = editor.reference.is_some();
        editor.session.auto_preview = editor.reference.is_some();
        editor.session.list_only = true;
        editor.list_open = true;
        editor.bind_links(true);
        editor.reindex();
        editor.load_sdh_overrides(true);
        editor.select(cue.min(editor.cues.len() - 1));
        editor.session.play.position = editor.cues[editor.selected].start_ms;
        Ok(editor)
    }

    pub(crate) fn metadata_paths(
        &mut self,
        a: Option<&std::path::Path>,
        b: Option<&std::path::Path>,
    ) {
        let mut changed = false;
        for (slot, path) in self.properties.iter_mut().zip([a, b]) {
            if slot.as_ref().map(|p| p.path.as_path()) != path {
                *slot = path.map(crate::inventory::properties);
                changed = true;
            }
        }
        // Only use inferred language when the user has not already chosen one.
        if self.language.is_empty()
            || self.properties[0]
                .as_ref()
                .and_then(|p| p.origin("Language"))
                == Some(crate::metadata::Evidence::User)
        {
            if let Some(lang) = self.properties[0].as_ref().and_then(|p| p.get("Language")) {
                self.language = lang.into();
            }
        }
        if let Some((lang, _)) = self.reference.as_mut().filter(|(l, _)| {
            l.is_empty()
                || self.properties[1]
                    .as_ref()
                    .and_then(|p| p.origin("Language"))
                    == Some(crate::metadata::Evidence::User)
        }) {
            if let Some(code) = self.properties[1].as_ref().and_then(|p| p.get("Language")) {
                *lang = code.into();
            }
        }
        if changed {
            self.refresh_alignment();
        }
    }
    pub(crate) fn inherit_export(
        &self,
        dest: &std::path::Path,
        bilingual: bool,
    ) -> Result<(), String> {
        let a = self.properties[0].as_ref().map(|p| p.path.as_path());
        let b = self.properties[1].as_ref().map(|p| p.path.as_path());
        let Some(source) = a.filter(|p| p.is_file()).or(b.filter(|p| p.is_file())) else {
            return Ok(());
        };
        crate::inventory::inherit(
            source,
            dest,
            b,
            &self.sync_history,
            bilingual,
            Some(&self.language),
        )
    }
    pub(crate) fn loaded(&self) -> bool {
        !self.cues.is_empty()
    }
    pub(crate) fn selected(&self) -> usize {
        self.selected
    }
    pub(crate) fn has_edits(&self) -> bool {
        self.unsaved_translation || self.dirty || self.changes > 0
    }
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn set_original(&mut self, original: Vec<Cue>) {
        if self.cues != original {
            let aligned = std::mem::replace(&mut self.cues, original);
            self.baseline.clone_from(&self.cues);
            self.sdh.reset_main(&self.cues);
            self.bind_links(true);
            self.splice(0, self.cues.len(), aligned, self.selected);
        }
    }

    pub(crate) fn mark_saved(&mut self) {
        self.session.auto_only = false;
        self.unsaved_translation = false;
        self.baseline.clone_from(&self.cues);
        self.save_sdh_override();
        self.bind_links(false);
        self.changes = 0;
        self.structural_change = false;
        self.refresh_matches();
    }

    pub(crate) fn for_save(&mut self) -> Result<&[Cue], String> {
        if !self.loaded() {
            return Err("Load a subtitle before saving.".into());
        }
        self.commit()?;
        Ok(&self.cues)
    }

    fn select(&mut self, index: usize) {
        self.grid.other_selected = None;
        self.selected = index;
        // Never reuse a text widget's selection or its native undo stack
        // for the next document, even at the same row number.
        static NEXT_FIELD: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        self.session.generation = NEXT_FIELD.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let cue = &self.cues[index];
        self.draft = Draft {
            start: format_time(cue.start_ms),
            end: format_time(cue.end_ms),
            text: cue.text.clone(),
        };
        self.dirty = false;
        self.reveal = true;
    }

    fn proposal(&self) -> Result<Cue, String> {
        let c = validated(&self.draft.start, &self.draft.end, &self.draft.text)?;
        if self.bytes - self.cues[self.selected].text.len() + c.text.len() > 16 * 1024 * 1024 {
            return Err("Edited subtitle exceeds 16 MiB.".into());
        }
        Ok(c)
    }

    fn refresh_matches(&mut self) {
        let query = self.filter.to_lowercase();
        self.matches.clear();
        self.matches
            .extend(self.cues.iter().enumerate().filter_map(|(i, c)| {
                if self.edits_only && self.baseline.get(i) == Some(c) {
                    return None;
                }
                (query.is_empty() || c.text.to_lowercase().contains(&query)).then_some(i)
            }));
        self.reveal = true;
    }

    fn record(&mut self, cue: Cue) {
        if self.cues[self.selected] != cue {
            self.splice(self.selected, 1, vec![cue], self.selected);
        }
        self.dirty = false;
    }

    fn commit(&mut self) -> Result<(), String> {
        if self.dirty {
            self.record(self.proposal()?);
        }
        Ok(())
    }

    fn go_to(&mut self, index: usize) {
        if self.commit().is_ok() {
            self.select(index);
        }
        self.list_open = false;
        self.session.detail = true;
    }

    fn undo(&mut self) {
        if self.dirty && self.commit().is_err() {
            self.select(self.selected);
            return;
        }
        if let Some(change) = self.undo.pop_back() {
            let inverse = self.apply_change(change);
            self.redo.push(inverse);
        }
    }

    fn redo(&mut self) {
        if self.dirty {
            return;
        }
        if let Some(change) = self.redo.pop() {
            let inverse = self.apply_change(change);
            self.undo.push_back(inverse);
        }
    }

    fn revert(&mut self) {
        if self.structural_change {
            return;
        }
        let _ = self.commit();
        if let Some(old) = self.baseline.get(self.selected).cloned() {
            self.record(old);
        }
        self.select(self.selected);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cue(t: u64, text: &str) -> Cue {
        Cue {
            start_ms: t,
            end_ms: t + 1000,
            text: text.into(),
        }
    }
    fn editor() -> Editor {
        Editor::new(
            vec![cue(0, "One"), cue(1000, "Two")],
            "Film".into(),
            "EN".into(),
            String::new(),
            None,
            0,
        )
        .unwrap()
    }
    fn draft(e: &mut Editor, text: &str) {
        e.draft.text = text.into();
        e.dirty = true;
    }
    #[test]
    fn validates_edits() {
        assert_eq!(
            validated("00:00:01,000", "00:00:02,000", "Hallo\nمرحبا")
                .unwrap()
                .end_ms,
            2000
        );
        assert!(validated("00:00:02,000", "00:00:01,000", "x").is_err());
        assert!(validated("00:00:01,000", "00:00:02,000", "a\n\nb").is_err());
        assert!(validated("00:00:01,000", "00:00:02,000", &"a".repeat(65537)).is_err());
    }
    #[test]
    fn invalid_draft_blocks_navigation_and_export_even_after_other_edits() {
        let mut e = editor();
        draft(&mut e, "Valid");
        e.go_to(1);
        draft(&mut e, "");
        e.go_to(0);
        assert_eq!(e.selected(), 1);
        assert!(e.for_save().is_err());
        assert_eq!(e.cues[1].text, "Two");
        assert_eq!(e.draft.text, "");
        e.revert();
        assert_eq!(e.for_save().unwrap()[0].text, "Valid");
        assert!(e.has_edits());
        e.mark_saved();
        assert!(!e.has_edits());
    }
    #[test]
    fn undo_redo_and_revert_track_the_last_save() {
        let mut e = editor();
        draft(&mut e, "A");
        e.go_to(1);
        draft(&mut e, "B");
        e.for_save().unwrap();
        e.mark_saved();
        e.undo();
        assert!(e.has_edits());
        assert_eq!(e.draft.text, "Two");
        e.redo();
        assert!(!e.has_edits());
        draft(&mut e, "C");
        e.go_to(0);
        draft(&mut e, "D");
        e.revert();
        assert_eq!(e.cues[0].text, "A");
        assert_eq!(e.cues[1].text, "C");
        e.undo();
        assert_eq!(e.cues[0].text, "D");
    }
    #[test]
    fn filter_preserves_indices_and_updates_after_commit() {
        let mut e = editor();
        e.filter = "TW".into();
        e.refresh_matches();
        assert_eq!(e.matches, vec![1]);
        e.go_to(1);
        draft(&mut e, "Other");
        e.go_to(0);
        assert!(e.matches.is_empty());
        e.filter.clear();
        e.edits_only = true;
        e.refresh_matches();
        assert_eq!(e.matches, vec![1]);
        e.undo();
        assert!(e.matches.is_empty());
    }
    #[test]
    fn pairs_by_time_and_ignores_touching_edges() {
        let refs = [
            cue(2000, "Exact"),
            cue(1600, "Less overlap"),
            cue(0, "Earlier"),
        ];
        let mut editor = editor();
        editor.cues = vec![cue(2000, "Text"), cue(3000, "Missing")];
        editor.set_reference(Some(("AR".into(), refs.to_vec())));
        assert_eq!(links::suggest(&editor, true, 0), Some((0, true)));
        assert_eq!(links::suggest(&editor, true, 1), None);
    }
}

#[cfg(test)]
fn tests_for_studio() -> Editor {
    let cues = ["Alpha beta", "Second line"]
        .into_iter()
        .enumerate()
        .map(|(i, text)| Cue {
            start_ms: i as u64 * 2000,
            end_ms: i as u64 * 2000 + 1000,
            text: text.into(),
        })
        .collect();
    Editor::new(cues, "Film".into(), "DE".into(), "".into(), None, 0).unwrap()
}

pub(crate) fn accessibility(text: &str) -> (u8, bool) {
    sdh::classify(text)
}
