//! Single-file SRT workspace. The current cue can have an incomplete draft,
//! but the working copy and every entry in the history are always valid.
use crate::subtitle_text::{format_time, timestamp, Cue};
use std::collections::VecDeque;

mod view;

#[derive(Default)]
pub(crate) struct Editor {
    title: String,
    language: String,
    release: String,
    cues: Vec<Cue>,
    baseline: Vec<Cue>,
    reference: Option<(String, Vec<Cue>)>,
    selected: usize,
    draft: Draft,
    dirty: bool,
    changes: usize,
    bytes: usize,
    undo: VecDeque<(usize, Cue)>,
    redo: Vec<(usize, Cue)>,
    filter: String,
    edits_only: bool,
    matches: Vec<usize>,
    reveal: bool,
    list_open: bool,
    confirm_leave: bool,
    reset_fields: bool,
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

// Use the largest actual time overlap. Reference files can be unsorted,
// contain gaps, or split one line across multiple intervals.
fn reference_at<'a>(cues: &'a [Cue], cue: &Cue) -> Option<&'a str> {
    cues.iter()
        .filter_map(|other| {
            let start = cue.start_ms.max(other.start_ms);
            let end = cue.end_ms.min(other.end_ms);
            (end > start).then(|| (end - start, other.text.as_str()))
        })
        .max_by_key(|(duration, _)| *duration)
        .map(|(_, text)| text)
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
        editor.select(cue.min(editor.cues.len() - 1));
        Ok(editor)
    }

    pub(crate) fn loaded(&self) -> bool {
        !self.cues.is_empty()
    }
    pub(crate) fn selected(&self) -> usize {
        self.selected
    }
    pub(crate) fn has_edits(&self) -> bool {
        self.dirty || self.changes > 0
    }
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn mark_saved(&mut self) {
        self.baseline.clone_from(&self.cues);
        self.changes = 0;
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
        self.selected = index;
        let cue = &self.cues[index];
        self.draft = Draft {
            start: format_time(cue.start_ms),
            end: format_time(cue.end_ms),
            text: cue.text.clone(),
        };
        self.dirty = false;
        self.reset_fields = true;
        self.reveal = true;
        self.list_open = false;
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
                if self.edits_only && c == &self.baseline[i] {
                    return None;
                }
                (query.is_empty() || c.text.to_lowercase().contains(&query)).then_some(i)
            }));
        self.reveal = true;
    }

    fn replace(&mut self, index: usize, new: Cue) -> Cue {
        let old = std::mem::replace(&mut self.cues[index], new);
        self.bytes = self.bytes - old.text.len() + self.cues[index].text.len();
        self.changes -= usize::from(old != self.baseline[index]);
        self.changes += usize::from(self.cues[index] != self.baseline[index]);
        if self.edits_only || !self.filter.is_empty() {
            self.refresh_matches();
        }
        old
    }

    fn record(&mut self, cue: Cue) {
        if self.cues[self.selected] != cue {
            let old = self.replace(self.selected, cue);
            // At most 128 × 64 KiB of historical text, regardless of track length.
            if self.undo.len() == 128 {
                self.undo.pop_front();
            }
            self.undo.push_back((self.selected, old));
            self.redo.clear();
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
        } else {
            // Keep the draft and bring its inline validation message into view.
            self.list_open = false;
        }
    }

    fn undo(&mut self) {
        if self.dirty && self.commit().is_err() {
            self.select(self.selected);
            return;
        }
        if let Some((index, prior)) = self.undo.pop_back() {
            let current = self.replace(index, prior);
            self.redo.push((index, current));
            self.select(index);
        }
    }

    fn redo(&mut self) {
        if self.dirty {
            return;
        }
        if let Some((index, next)) = self.redo.pop() {
            let prior = self.replace(index, next);
            self.undo.push_back((index, prior));
            self.select(index);
        }
    }

    fn revert(&mut self) {
        // Discard any partial typing on this cue only. A complete valid edit is
        // also recoverable via Undo even if the user hasn't left the cue yet.
        let _ = self.commit();
        self.record(self.baseline[self.selected].clone());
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
        assert_eq!(reference_at(&refs, &cue(2000, "Text")), Some("Exact"));
        assert_eq!(reference_at(&refs, &cue(3000, "Missing")), None);
    }
}
