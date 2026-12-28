//! Small edits store only the changed range. A complete synchronization or
//! cleanup is a single undo step, bounded by the same memory budget.
use super::{links::Link, sdh::Annotation, Cue, Editor};
pub(super) struct Change {
    at: usize,
    remove: usize,
    insert: Vec<Cue>,
    focus: usize,
    links: Option<Vec<Link>>,
    layout: Option<u64>,
    annotations: Option<Vec<Annotation>>,
}

impl Change {
    fn weight(&self) -> usize {
        self.insert.capacity() * std::mem::size_of::<Cue>()
            + self
                .annotations
                .as_ref()
                .map_or(0, |v| v.capacity() * std::mem::size_of::<Annotation>())
            + self.links.as_ref().map_or(0, |v| {
                v.capacity() * std::mem::size_of::<Link>()
                    + v.iter()
                        .map(|l| {
                            (l.main.capacity() + l.other.capacity()) * std::mem::size_of::<usize>()
                        })
                        .sum::<usize>()
            })
            + self.insert.iter().map(|c| c.text.capacity()).sum::<usize>()
    }
}

fn next_layout() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

fn divide(text: &str, caret: Option<usize>) -> Result<(String, String), String> {
    let center = text.chars().count() / 2;
    let at = caret
        .filter(|&n| n > 0 && n < text.chars().count())
        .or_else(|| {
            text.chars()
                .enumerate()
                .filter(|(_, c)| c.is_whitespace())
                .min_by_key(|(i, _)| i.abs_diff(center))
                .map(|(i, _)| i)
        })
        .ok_or("Place the text cursor where the line should split.")?;
    let (a, b) = text.split_at(text.char_indices().nth(at).unwrap().0);
    if a.trim().is_empty() || b.trim().is_empty() {
        return Err("Both parts need text.".into());
    }
    // Avoid creating broken markup across a cue boundary.
    let mut stack: Vec<(&str, &str)> = Vec::new();
    let mut rest = a;
    while let Some((_, tail)) = rest.split_once('<') {
        let (tag, left) = tail
            .split_once('>')
            .ok_or("Move the text cursor outside the formatting tag.")?;
        rest = left;
        let name = tag.split_whitespace().next().unwrap_or("");
        if let Some(close) = name.strip_prefix('/') {
            if stack
                .last()
                .is_some_and(|(key, _)| key.eq_ignore_ascii_case(close))
            {
                stack.pop();
            }
        } else if ["b", "i", "u", "font"]
            .iter()
            .any(|key| key.eq_ignore_ascii_case(name))
        {
            stack.push((name, tag));
        }
    }
    let mut first = a.trim_end().to_owned();
    for (name, _) in stack.iter().rev() {
        first.push_str(&format!("</{name}>"));
    }
    let mut second = String::new();
    for (_, tag) in stack {
        second.push_str(&format!("<{tag}>"));
    }
    second.push_str(b.trim_start());
    Ok((first, second))
}

impl Editor {
    pub(super) fn apply_change(&mut self, change: Change) -> Change {
        let Change {
            at,
            remove,
            insert,
            focus,
            links,
            layout,
            annotations,
        } = change;
        self.session.auto_only = false;
        self.session.pending = None;
        self.session.proposal = None;
        if layout.is_some() {
            self.grid.cancel_gesture();
            for split in self.session.reference_fragments.values_mut() {
                split.targets = [None, None];
            }
        }
        let old_layout = layout.map(|new| std::mem::replace(&mut self.book.layout, new));
        let old_links = links.map(|next| std::mem::replace(&mut self.links, next));
        let n = insert.len();
        // An index no longer identifies the saved cue after a split, join,
        // insertion or whole-file operation. Only history is safe then.
        self.structural_change |= remove != n || n > 1;

        let previous = self.sdh.splice(at, remove, &insert, annotations);
        let old = self.cues.splice(at..at + remove, insert).collect();
        let inverse = Change {
            at,
            remove: n,
            insert: old,
            focus: self.selected,
            links: old_links,
            layout: old_layout,
            annotations: layout.map(|_| previous),
        };
        if inverse.links.is_some() {
            self.persist_links();
        }
        if n == 0 && remove == 0 {
            self.refresh_alignment();
            return inverse;
        }
        self.bytes = self.cues.iter().map(|c| c.text.len()).sum();
        self.changes = self.cues.len().abs_diff(self.baseline.len())
            + self
                .cues
                .iter()
                .zip(&self.baseline)
                .filter(|(a, b)| a != b)
                .count();
        if self.changes == 0 {
            self.structural_change = false;
        }
        self.reindex();
        self.select(focus.min(self.cues.len() - 1));
        self.refresh_matches();
        inverse
    }

    pub(super) fn splice(&mut self, at: usize, remove: usize, insert: Vec<Cue>, focus: usize) {
        self.splice_with_retained(at, remove, insert, focus, None);
    }

    // Only the SDH cleanup path supplies a mapping from retained rows to
    // old file indices. Reject partial matches before changing any history.
    pub(super) fn apply_filtered(&mut self, rows: Vec<Cue>, kept: &[usize]) -> Result<(), String> {
        let n = self.cues.len();
        if rows.len() != kept.len()
            || rows.is_empty()
            || kept.windows(2).any(|p| p[0] >= p[1])
            || rows.iter().zip(kept).any(|(c, &i)| {
                self.cues.get(i).is_none_or(|old| {
                    old.start_ms != c.start_ms
                        || old.end_ms != c.end_ms
                        || c.text.trim().is_empty()
                        || c.text.len() > 65536
                        || c.text.lines().any(|l| l.trim().is_empty())
                })
            })
            || rows.iter().map(|c| c.text.len()).sum::<usize>() > 16 * 1024 * 1024
        {
            return Err("Invalid SDH cleanup. Check the preview.".into());
        }
        if self
            .links
            .iter()
            .flat_map(|l| &l.main)
            .any(|i| kept.binary_search(i).is_err())
        {
            return Err("Unlink the matched sound description before removing it.".into());
        }
        let focus = kept
            .partition_point(|&i| i < self.selected)
            .min(kept.len() - 1);
        self.splice_with_retained(0, n, rows, focus, Some(kept));
        Ok(())
    }

    fn splice_with_retained(
        &mut self,
        at: usize,
        remove: usize,
        insert: Vec<Cue>,
        focus: usize,
        kept: Option<&[usize]>,
    ) {
        let structural = remove != insert.len()
            || (remove > 1
                && self.cues[at..at + remove]
                    .iter()
                    .zip(&insert)
                    .any(|(a, b)| a.start_ms != b.start_ms && a.text != b.text));
        let layout = structural.then(next_layout);
        let links = structural.then(|| {
            let mut list = self.links.clone();
            for l in &mut list {
                for i in &mut l.main {
                    if let Some(indices) = kept {
                        *i = indices.binary_search(i).expect("validated retained match");
                    } else if *i >= at + remove {
                        *i = *i - remove + insert.len();
                    }
                }
            }
            list
        });
        let annotations = kept.map(|indices| self.sdh.retained(indices, &insert));
        self.remember(Change {
            at,
            remove,
            insert,
            focus,
            links,
            layout,
            annotations,
        });
    }

    // Keep the link update, timestamps, text boundaries and speaker assignments
    // in the same history entry. The mapping contains original file indices.
    pub(super) fn commit_matches(
        &mut self,
        old: std::ops::Range<usize>,
        rows: Vec<Cue>,
        origins: &[usize],
        links: Vec<Link>,
        focus: usize,
    ) -> Result<(), String> {
        let n = self.cues.len() - old.len() + rows.len();
        let other = self.reference.as_ref().ok_or("Choose a reference first.")?;
        super::links::check_all(&links, n, other.1.len())?;
        if rows.len() != origins.len() || !origins.iter().all(|i| old.contains(i)) {
            return Err("Invalid cue mapping. Review the selected group.".into());
        }
        self.validate_rows(old.start, old.len(), &rows)?;
        if self.cues[old.clone()] == rows {
            if self.links != links {
                self.edit_links(links);
            }
            self.select(focus);
        } else {
            let structural = rows.len() != old.len()
                || rows
                    .iter()
                    .zip(&self.cues[old.clone()])
                    .any(|(a, b)| a.text != b.text);
            let annotations = structural.then(|| self.sdh.retained(origins, &rows));
            self.remember(Change {
                at: old.start,
                remove: old.len(),
                insert: rows,
                links: Some(links),
                focus,
                layout: structural.then(next_layout),
                annotations,
            });
            if structural {
                self.session.pins.clear();
            }
        }
        self.pause();
        self.cue_seek();
        self.session.media.seek();
        Ok(())
    }

    pub(super) fn commit_transfer(
        &mut self,
        rows: Vec<Cue>,
        annotations: Vec<Annotation>,
        links: Vec<Link>,
        focus: usize,
    ) -> Result<(), String> {
        self.validate_rows(0, self.cues.len(), &rows)?;
        if annotations.len() != rows.len() {
            return Err("Invalid transfer mapping".into());
        }
        super::links::check_all(
            &links,
            rows.len(),
            self.reference
                .as_ref()
                .ok_or("Choose a reference first.")?
                .1
                .len(),
        )?;
        self.remember(Change {
            at: 0,
            remove: self.cues.len(),
            insert: rows,
            focus,
            links: Some(links),
            layout: Some(next_layout()),
            annotations: Some(annotations),
        });
        self.session.pins.clear();
        self.pause();
        self.cue_seek();
        self.session.media.seek();
        Ok(())
    }

    pub(super) fn forget_link_history(&mut self) {
        // Cue history belongs to the editable track. Link history belongs to
        // a particular pair, and must never leak into a replacement reference.
        let keep = |c: &mut Change| {
            c.links = c.layout.map(|_| vec![]);
            c.remove != 0 || !c.insert.is_empty()
        };
        self.undo.retain_mut(keep);
        self.redo.retain_mut(keep);
    }

    pub(super) fn edit_links(&mut self, links: Vec<Link>) {
        self.remember(Change {
            at: 0,
            remove: 0,
            insert: vec![],
            focus: self.selected,
            links: Some(links),
            layout: None,
            annotations: None,
        });
    }

    fn remember(&mut self, next: Change) {
        let change = self.apply_change(next);
        self.undo.push_back(change);
        self.redo.clear();
        let mut cost: usize = self.undo.iter().map(Change::weight).sum();
        while self.undo.len() > 128 || (self.undo.len() > 1 && cost > 32 * 1024 * 1024) {
            cost = cost.saturating_sub(self.undo.pop_front().unwrap().weight());
        }
    }

    pub(super) fn replace_range(
        &mut self,
        at: usize,
        n: usize,
        rows: Vec<Cue>,
        focus: usize,
    ) -> Result<(), String> {
        if rows.len() != n
            && self
                .links
                .iter()
                .any(|g| g.main[0] < at + n && *g.main.last().unwrap() >= at)
        {
            return Err("Unlink the affected match before splitting, merging, inserting inside it or deleting it.".into());
        }
        self.validate_rows(at, n, &rows)?;
        if self.cues[at..at + n] != rows {
            self.splice(at, n, rows, focus);
        }
        Ok(())
    }

    fn validate_rows(&self, at: usize, n: usize, rows: &[Cue]) -> Result<(), String> {
        if self.cues.len() + rows.len() - n == 0 {
            return Err("Keep at least one subtitle.".into());
        }
        if self.cues.len() + rows.len() - n > 50_000 {
            return Err("Up to 50,000 cues are supported.".into());
        }
        if rows.iter().any(|c| {
            c.start_ms >= c.end_ms
                || c.end_ms >= 3_600_000_000
                || c.text.trim().is_empty()
                || c.text.len() > 65536
                || c.text.lines().any(|l| l.trim().is_empty())
        }) {
            return Err("Check line length, blank lines and timestamps.".into());
        }
        let removed: usize = self.cues[at..at + n].iter().map(|c| c.text.len()).sum();
        if self.bytes - removed + rows.iter().map(|c| c.text.len()).sum::<usize>()
            > 16 * 1024 * 1024
        {
            return Err("Edited subtitle exceeds 16 MiB.".into());
        }
        Ok(())
    }

    pub(super) fn move_cue(&mut self, i: usize, l: u64, r: u64) -> Result<(), String> {
        self.commit()?;
        let mut cue = self.cues.get(i).ok_or("Select a line.")?.clone();
        if i > 0 && self.cues[i - 1].start_ms > l
            || self.cues.get(i + 1).is_some_and(|c| c.start_ms < l)
        {
            return Err("Drag inside the neighbouring start times.".into());
        }
        cue.start_ms = l;
        cue.end_ms = r;
        self.replace_range(i, 1, vec![cue], i)
    }

    pub(super) fn split(&mut self, caret: Option<usize>) -> Result<(), String> {
        self.commit()?;
        let i = self.selected;
        let c = &self.cues[i];
        let play = self.session.play.position;
        let cut = if c.start_ms < play && play < c.end_ms {
            play
        } else {
            c.start_ms + (c.end_ms - c.start_ms) / 2
        };
        if self.cues.get(i + 1).is_some_and(|n| n.start_ms < cut) {
            return Err("Split before the next cue starts.".into());
        }
        let (a, b) = divide(&c.text, caret)?;
        self.replace_range(
            i,
            1,
            vec![
                Cue {
                    start_ms: c.start_ms,
                    end_ms: cut,
                    text: a,
                },
                Cue {
                    start_ms: cut,
                    end_ms: c.end_ms,
                    text: b,
                },
            ],
            i + 1,
        )
    }

    pub(super) fn join(&mut self) -> Result<(), String> {
        self.commit()?;
        let i = self.selected;
        let c = &self.cues[i];
        let next = self
            .cues
            .get(i + 1)
            .ok_or("Select a cue with another line after it.")?;
        let merged = Cue {
            start_ms: c.start_ms.min(next.start_ms),
            end_ms: c.end_ms.max(next.end_ms),
            text: format!("{}\n{}", c.text, next.text),
        };
        self.replace_range(i, 2, vec![merged], i)
    }

    /// One ordered, consecutive selection becomes one undoable edit.
    pub(super) fn merge_selection(&mut self, indices: &[usize]) -> Result<(), String> {
        self.commit()?;
        if indices.len() < 2 || indices.last().is_some_and(|&i| i >= self.cues.len())
            || !indices.windows(2).all(|p| p[0].checked_add(1) == Some(p[1]))
        { return Err("Select consecutive editable cues to merge.".into()); }
        let first = indices[0];
        let rows = &self.cues[first..first + indices.len()];
        let merged = Cue {
            start_ms: rows.iter().map(|c| c.start_ms).min().unwrap(),
            end_ms: rows.iter().map(|c| c.end_ms).max().unwrap(),
            text: rows.iter().map(|c| c.text.as_str()).collect::<Vec<_>>().join("\n"),
        };
        self.replace_range(first, rows.len(), vec![merged], first)?;
        self.grid.cancel_gesture();
        Ok(())
    }

    pub(super) fn delete_selection(&mut self, indices: &[usize]) -> Result<(), String> {
        self.commit()?;
        if indices.is_empty() || indices.last().is_some_and(|&i| i >= self.cues.len())
            || !indices.windows(2).all(|p| p[0].checked_add(1) == Some(p[1]))
        { return Err("Select consecutive editable cues to delete.".into()); }
        let first = indices[0];
        self.replace_range(first, indices.len(), vec![], first.min(self.cues.len().saturating_sub(indices.len()+1)))?;
        self.grid.cancel_gesture();
        Ok(())
    }

    pub(super) fn insert_at_playhead(&mut self) -> Result<(), String> {
        self.commit()?;
        let start_ms = self.session.play.position;
        if self.cues.windows(2).any(|p| p[0].start_ms > p[1].start_ms) {
            return Err("Sort by start time in Clean before inserting.".into());
        }
        let at = self.cues.partition_point(|c| c.start_ms <= start_ms);
        if self.cues[..at].iter().any(|c| c.end_ms > start_ms) {
            return Err("Move the playhead to a gap or split the current cue.".into());
        }
        let end_ms = self
            .cues
            .get(at)
            .map_or(start_ms.saturating_add(2000), |c| {
                c.start_ms.min(start_ms.saturating_add(2000))
            });
        self.replace_range(
            at,
            0,
            vec![Cue {
                start_ms,
                end_ms,
                text: "New subtitle".into(),
            }],
            at,
        )
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn unicode_split_merge_and_full_history() {
        let mut e = super::super::tests_for_studio();
        e.draft.text = "<i>سابعا Berlin</i>".into();
        e.dirty = true;
        e.session.play.position = 550;
        e.split(Some(8)).unwrap();
        assert_eq!(e.cues[0].text, "<i>سابعا</i>");
        assert_eq!(e.cues[1].text, "<i>Berlin</i>");
        assert_eq!(e.cues[0].end_ms, 550);
        e.undo();
        assert_eq!(e.cues.len(), 2);
        e.redo();
        assert_eq!(e.cues.len(), 3);
        e.select(0);
        e.join().unwrap();
        assert_eq!(e.cues.len(), 2);
        e.mark_saved();
        assert!(!e.has_edits());
        e.undo();
        assert!(e.has_edits());
        e.redo();
        assert!(!e.has_edits());
    }
    #[test]
    fn cannot_discard_all_or_move_across_next_line() {
        let mut e = super::super::tests_for_studio();
        assert!(e.replace_range(0, 2, vec![], 0).is_err());
        assert!(e.move_cue(0, 5000, 6000).is_err());
        assert!(!e.has_edits());
    }
}
