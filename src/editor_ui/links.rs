//! Confirmed pairs are separate from speculative time overlaps. The two
//! ordered, disjoint axes let both the timeline and grid use binary search.
use super::{Cue, Editor};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Link {
    #[serde(default)]
    pub shared_reference: bool,
    pub main: Vec<usize>,
    pub other: Vec<usize>,
    // A gesture moves the editable cues immediately. Keep its old span long
    // enough to estimate drift for the intervening dialogue on Smart Sync.
    // Saved copies and reopened originals each supply their own clock.
    #[serde(skip)]
    pub before: Option<(u64, u64)>,
}

impl Link {
    fn contains(&self, main: bool, index: usize) -> bool {
        let v = if main { &self.main } else { &self.other };
        v.binary_search(&index).is_ok()
    }
    fn check(&self, n: usize, m: usize) -> Result<(), String> {
        for (v, limit) in [(&self.main, n), (&self.other, m)] {
            if v.is_empty() || v.iter().any(|&i| i >= limit) {
                return Err("Select at least one cue from each track.".into());
            }
            if v.windows(2).any(|p| p[0] + 1 != p[1]) {
                return Err("Choose consecutive cues on each side for a group match.".into());
            }
        }
        Ok(())
    }
}

pub(super) fn check_all(links: &[Link], n: usize, m: usize) -> Result<(), String> {
    let (mut a, mut b) = (0, 0);
    for l in links {
        l.check(n, m)?;
        if l.main[0] < a || l.other[0] < b {
            return Err(
                "This match would cross another match. Check the order or unlink it first.".into(),
            );
        }
        a = l.main.last().unwrap() + 1;
        b = l.other.last().unwrap() + 1;
    }
    Ok(())
}

pub(super) fn lookup(links: &[Link], main: bool, index: usize) -> Option<&Link> {
    let next = links.partition_point(|g| (if main { g.main[0] } else { g.other[0] }) <= index);
    links
        .get(next.checked_sub(1)?)
        .filter(|g| g.contains(main, index))
}

pub(super) fn partner_range(links: &[Link], main: bool, index: usize) -> std::ops::Range<usize> {
    let next = links.partition_point(|g| (if main { g.main[0] } else { g.other[0] }) <= index);
    let bounds = |g: &Link| {
        if main {
            (g.other[0], *g.other.last().unwrap())
        } else {
            (g.main[0], *g.main.last().unwrap())
        }
    };
    let lower = next.checked_sub(1).map_or(0, |i| bounds(&links[i]).1 + 1);
    let upper = links.get(next).map_or(usize::MAX, |l| bounds(l).0);
    lower..upper
}

/// Hints only. Avoid proposing a partner already claimed by a manual group.
pub(super) fn suggest(editor: &Editor, main: bool, index: usize) -> Option<(usize, bool)> {
    let other = &editor.reference.as_ref()?.1;
    let (c, targets, idx) = if main {
        (editor.cues.get(index)?, other, &editor.session.other)
    } else {
        (other.get(index)?, &editor.cues, &editor.session.main)
    };
    let range = partner_range(&editor.links, main, index);
    let mut best = None;
    let mut runner_up = 0.;
    let mut score = 0.;
    for i in idx.active(targets, c.start_ms, c.end_ms).filter(|&i| {
        range.contains(&i) && editor.sdh_kind(main, index) == editor.sdh_kind(!main, i)
    }) {
        let t = &targets[i];
        let overlap = c.end_ms.min(t.end_ms) - c.start_ms.max(t.start_ms);
        let union = c.end_ms.max(t.end_ms) - c.start_ms.min(t.start_ms);
        let fraction = overlap as f64 / union as f64;
        if fraction > score {
            runner_up = score;
            score = fraction;
            best = Some(i);
        } else if fraction > runner_up {
            runner_up = fraction;
        }
    }
    best.map(|i| (i, score >= 0.62 && score >= runner_up + 0.2))
}

// File names alone are unsafe (every episode might be called "de.srt").
// Hash the two parsed originals, never store filenames or dialogue. Key
// order is canonical so swapping tracks reuses exactly the same matches.
fn fingerprint(cues: &[Cue]) -> [u8; 32] {
    let mut h = Sha256::new();
    for c in cues {
        h.update(c.start_ms.to_le_bytes());
        h.update(c.end_ms.to_le_bytes());
        h.update((c.text.len() as u64).to_le_bytes());
        h.update(c.text.as_bytes());
    }
    h.finalize().into()
}

struct Pair {
    key: [u8; 64],
    reverse: bool,
}
impl Pair {
    fn new(main: &[Cue], other: &[Cue]) -> Self {
        let (a, b) = (fingerprint(main), fingerprint(other));
        let mut key = [0; 64];
        key[..32].copy_from_slice(&a.min(b));
        key[32..].copy_from_slice(&a.max(b));
        Self {
            key,
            reverse: a > b,
        }
    }
    fn orient(&self, links: &mut [Link]) {
        if self.reverse {
            for l in links {
                std::mem::swap(&mut l.main, &mut l.other);
            }
        }
    }
}

pub(super) struct Book {
    path: Option<PathBuf>,
    pair: Option<Pair>,
    pub warning: Option<String>,
    // A structural edit changes the meaning of cue indices. Its new
    // matches belong to the saved copy, never to the original source.
    pub layout: u64,
    pub saved_layout: u64,
}

impl Default for Book {
    fn default() -> Self {
        let path = if cfg!(test) {
            None
        } else {
            crate::preferences::path()
                .ok()
                .map(|p| p.with_file_name("cue-matches.sqlite3"))
        };
        Self {
            path,
            pair: None,
            warning: None,
            layout: 0,
            saved_layout: 0,
        }
    }
}

impl Book {
    pub(super) fn track_sdh(&self, cues: &[Cue]) -> Option<bool> {
        use rusqlite::{Connection, OpenFlags};
        let path = self.path.as_ref()?;
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
        db.query_row(
            "SELECT sdh FROM track_sdh WHERE fingerprint=?1",
            [fingerprint(cues).as_slice()],
            |r| r.get(0),
        )
        .ok()
    }
    pub(super) fn save_track_sdh(&self, cues: &[Cue], enabled: bool) -> Result<(), String> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        std::fs::create_dir_all(path.parent().ok_or("Missing preferences folder")?)
            .map_err(|e| e.to_string())?;
        let db = rusqlite::Connection::open(path).map_err(|e| e.to_string())?;
        db.busy_timeout(std::time::Duration::from_millis(150))
            .map_err(|e| e.to_string())?;
        db.execute_batch("CREATE TABLE IF NOT EXISTS track_sdh (fingerprint BLOB PRIMARY KEY, sdh INTEGER NOT NULL)").map_err(|e|e.to_string())?;
        db.execute(
            "INSERT OR REPLACE INTO track_sdh (fingerprint,sdh) VALUES (?1,?2)",
            rusqlite::params![fingerprint(cues).as_slice(), enabled],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }
    fn load(&self, n: usize, m: usize) -> Result<Vec<Link>, String> {
        use rusqlite::{Connection, OpenFlags, OptionalExtension};
        let (Some(path), Some(pair)) = (&self.path, &self.pair) else {
            return Ok(vec![]);
        };
        if !path.try_exists().map_err(|e| e.to_string())? {
            return Ok(vec![]);
        }
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| e.to_string())?;
        let data: Option<Vec<u8>> = db.query_row(
            "SELECT groups_json FROM matches WHERE pair = ?1 AND length(groups_json) <= 4194304",
            [pair.key.as_slice()], |r|r.get(0)
        ).optional().map_err(|e|e.to_string())?;
        let Some(data) = data else { return Ok(vec![]) };
        let mut groups: Vec<Link> = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
        pair.orient(&mut groups);
        check_all(&groups, n, m)?;
        Ok(groups)
    }

    fn store(&self, links: &[Link]) -> Result<(), String> {
        let Some(pair) = &self.pair else {
            return Ok(());
        };
        let Some(path) = self.path.as_ref() else {
            return if cfg!(test) {
                Ok(())
            } else {
                Err("No local configuration folder.".into())
            };
        };
        if links.is_empty() && !path.exists() {
            return Ok(());
        }
        std::fs::create_dir_all(path.parent().ok_or("Missing preferences folder")?)
            .map_err(|e| e.to_string())?;
        let db = rusqlite::Connection::open(path).map_err(|e| e.to_string())?;
        db.busy_timeout(std::time::Duration::from_millis(150))
            .map_err(|e| e.to_string())?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS matches (pair BLOB PRIMARY KEY, groups_json BLOB NOT NULL)",
        )
        .map_err(|e| e.to_string())?;
        if links.is_empty() {
            db.execute("DELETE FROM matches WHERE pair=?1", [pair.key.as_slice()])
        } else {
            let mut list = links.to_vec();
            pair.orient(&mut list);
            let data = serde_json::to_vec(&list).map_err(|e| e.to_string())?;
            db.execute(
                "INSERT OR REPLACE INTO matches (pair,groups_json) VALUES (?1,?2)",
                [pair.key.as_slice(), data.as_slice()],
            )
        }
        .map_err(|e| e.to_string())?;
        Ok(())
    }
}

impl Editor {
    pub(super) fn bind_links(&mut self, restore: bool) {
        self.book.pair = self
            .reference
            .as_ref()
            .map(|r| Pair::new(&self.baseline, &r.1));
        self.book.warning = None;
        if restore {
            self.links.clear();
            if let Some((_, track)) = &self.reference {
                if self.book.layout == self.book.saved_layout {
                    match self.book.load(self.baseline.len(), track.len()) {
                        Ok(links) => {
                            self.links = links;
                            for link in &self.links {
                                if link.shared_reference
                                    && link.main.len() == 2
                                    && link.other.len() == 1
                                {
                                    let i = link.other[0];
                                    if let Ok(mut split) =
                                        super::session::ReferenceSplit::new(&track[i].text)
                                    {
                                        split.targets = [Some(link.main[0]), Some(link.main[1])];
                                        self.session.reference_fragments.insert(i, split);
                                    }
                                }
                            }
                        }
                        Err(err) => {
                            self.book.warning =
                                Some(format!("Could not restore local matches. {err}"))
                        }
                    }
                }
            }
        } else {
            self.book.saved_layout = self.book.layout;
            self.persist_links();
        }
    }

    pub(super) fn persist_links(&mut self) {
        if self.book.layout != self.book.saved_layout {
            if !self.links.is_empty() {
                self.book.warning = Some(
                    "The cue order changed. Export a new SRT to keep matches with that copy."
                        .into(),
                );
            }
            return;
        }
        self.book.warning = self
            .book
            .store(&self.links)
            .err()
            .map(|e| format!("Matches are available in this session only. {e}"));
    }

    pub(super) fn link(
        &mut self,
        mut main: Vec<usize>,
        mut other: Vec<usize>,
    ) -> Result<(), String> {
        self.commit()?;
        let n = self.cues.len();
        let m = self
            .reference
            .as_ref()
            .ok_or("Choose a timing reference first.")?
            .1
            .len();
        for group in [&mut main, &mut other] {
            group.sort_unstable();
            group.dedup();
        }
        let link = Link {
            shared_reference: other.len() == 1
                && main.len() > 1
                && self.session.reference_fragments.contains_key(&other[0]),
            main,
            other,
            before: None,
        };
        link.check(n, m)?;
        if let Some(pos) = self
            .links
            .iter()
            .position(|g| g.main == link.main && g.other == link.other)
        {
            return self.snap_match(self.links.clone(), pos);
        }
        if link
            .main
            .iter()
            .any(|&i| lookup(&self.links, true, i).is_some())
            || link
                .other
                .iter()
                .any(|&i| lookup(&self.links, false, i).is_some())
        {
            return Err(
                "A cue is already matched. Right-click it and unlink before matching again.".into(),
            );
        }
        let mut next = self.links.clone();
        let pos = next.partition_point(|g| g.main[0] < link.main[0]);
        next.insert(pos, link);
        check_all(&next, n, m)?;
        self.snap_match(next, pos)
    }

    pub(super) fn unlink(&mut self, main: bool, index: usize) -> Result<(), String> {
        self.commit()?;
        let mut next = self.links.clone();
        next.retain(|l| !l.contains(main, index));
        if next.len() == self.links.len() {
            return Err("This cue has no manual match.".into());
        }
        self.edit_links(next);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::subtitle_text::parse_srt;

    fn sample() -> Editor {
        let working = parse_srt(include_str!("../../docs/samples/spark.de.srt")).unwrap();
        let other = parse_srt(include_str!("../../docs/samples/spark.ar.srt")).unwrap();
        Editor::new(
            working,
            "Spark".into(),
            "DE".into(),
            "".into(),
            Some(("AR".into(), other)),
            0,
        )
        .unwrap()
    }

    #[test]
    fn new_pair_and_reversed_order_use_the_right_local_matches() {
        let path =
            std::env::temp_dir().join(format!("subloader-matches-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut a = sample();
        a.book.path = Some(path.clone());
        // Simulate a book created before immediate timing was introduced.
        a.edit_links(vec![
            Link {
                shared_reference: false,
                main: vec![0],
                other: vec![1],
                before: None,
            },
            Link {
                shared_reference: false,
                main: vec![5, 6],
                other: vec![6],
                before: None,
            },
        ]);
        assert!(!a.has_edits());
        let data = std::fs::read(&path).unwrap();
        assert!(!String::from_utf8_lossy(&data).contains("Warte kurz"));
        let mut b = sample();
        b.book.path = Some(path.clone());
        b.bind_links(true);
        assert_eq!(a.links, b.links);
        let (_, other) = b.reference.take().unwrap();
        let mut reverse = Editor::new(
            other,
            "Spark".into(),
            "AR".into(),
            "".into(),
            Some(("DE".into(), b.cues)),
            0,
        )
        .unwrap();
        reverse.book.path = Some(path.clone());
        reverse.bind_links(true);
        assert_eq!(reverse.links[0].main, vec![1]);
        assert_eq!(reverse.links[1].other, vec![5, 6]);
        reverse.unlink(true, 1).unwrap();
        a.bind_links(true);
        assert_eq!(a.links.len(), 1);
        a.move_cue(1, 12810, 14300).unwrap();
        a.mark_saved();
        assert_eq!(a.book.load(8, 8).unwrap(), a.links);
        let mut changed = a.reference.clone().unwrap();
        changed.1[1].text.push('!');
        a.set_reference(Some(changed));
        assert!(a.links.is_empty());
        a.undo();
        assert!(a.links.is_empty());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn manual_groups_do_not_cross_or_silently_replace_a_confirmed_pair() {
        let mut e = sample();
        assert!(e.link(vec![2, 4], vec![1]).is_err());
        assert!(e.link(vec![0], vec![usize::MAX]).is_err());
        e.link(vec![3], vec![4]).unwrap();
        assert!(e.link(vec![0], vec![5]).is_err());
        assert!(e.link(vec![3], vec![2]).is_err());
        assert!(e.link(vec![1], vec![4]).is_err());
        assert!(e.link(vec![3], vec![4]).is_ok());
        assert_eq!(e.links.len(), 1);
        e.link(vec![0], vec![1]).unwrap();
        assert_eq!(lookup(&e.links, false, 1).unwrap().main, vec![0]);
        assert_eq!(partner_range(&e.links, true, 1), 2..4);
        e.set_dual(false).unwrap();
        assert!(!e.session.dual_open);
        assert!(e.has_edits());
        e.set_dual(true).unwrap();
        assert_eq!(e.links.len(), 2);
        e.undo();
        assert_eq!(e.links.len(), 1);
        e.redo();
        assert_eq!(e.links.len(), 2);
    }

    #[test]
    fn staged_sync_on_sample_is_reversible_and_cannot_rewrite_text_or_reference() {
        let mut e = sample();
        let before = e.cues.clone();
        let reference = e.reference.clone();
        e.link(vec![0], vec![1]).unwrap();
        e.link(vec![5, 6], vec![6]).unwrap();
        let snapped = e.cues.clone();
        assert_eq!(snapped[0].start_ms, 13_000);
        assert_eq!(snapped.len(), 7);
        assert_eq!(snapped[5].text, "Komm mal her!\nSchau mal!");
        e.session.pins = "3=1".into(); // old numerical pair cannot override the gesture
        e.sync(&eframe::egui::Context::default(), false).unwrap();
        let outcome = e
            .session
            .pending
            .take()
            .unwrap()
            .recv_timeout(std::time::Duration::from_secs(8))
            .unwrap()
            .unwrap();
        assert!(outcome.timing);
        assert_eq!(e.cues, snapped);
        e.session.proposal = Some(outcome);
        e.apply_proposal().unwrap();
        assert_eq!(e.cues[0].start_ms, 13000);
        assert_eq!(e.cues.len(), 7);
        assert!(e
            .cues
            .iter()
            .flat_map(|c| c.text.split_whitespace())
            .eq(before.iter().flat_map(|c| c.text.split_whitespace())));
        for (c, locked) in e.cues.iter().zip(&reference.as_ref().unwrap().1[1..]) {
            assert_eq!((c.start_ms, c.end_ms), (locked.start_ms, locked.end_ms));
        }
        let after = e.cues.clone();
        e.undo();
        assert_eq!(e.cues, snapped);
        assert_eq!(e.links.len(), 2);
        e.redo();
        assert_eq!(e.cues, after);
        assert_eq!(e.reference, reference);
    }

    #[test]
    fn structural_edits_shift_indices_and_unrelated_undo_cannot_revive_old_matches() {
        let mut e = sample();
        e.link(vec![3], vec![4]).unwrap();
        e.select(3);
        assert!(e.split(Some(4)).is_err());
        e.select(0);
        e.split(Some(5)).unwrap();
        assert_eq!(e.links[0].main, vec![4]);
        e.undo();
        assert_eq!(e.links[0].main, vec![3]);
        e.redo();
        e.set_reference(Some(("AR".into(), vec![e.cues[0].clone()])));
        e.undo();
        assert!(e.links.is_empty());
        e.redo();
        assert!(e.links.is_empty());
    }
}
