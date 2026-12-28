//! Align each interval between confirmed pairs independently. The coarse clock
//! estimates where to search. Only the locked track supplies exact boundaries.
mod align;
mod reflow;
#[cfg(test)]
mod tests;

use super::{links::Link, sdh::Kind, session::Proposal, Cue, Editor};
use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Status {
    Manual,
    High,
    Review,
    Unmatched,
}

pub(super) struct ReviewRow {
    pub main: Range<usize>,
    pub other: Range<usize>,
    pub after: Vec<Cue>,
    pub state: Status,
    pub accept: bool,
}

pub(super) struct Review {
    pub rows: Vec<ReviewRow>,
}

fn extent(cues: &[Cue]) -> (u64, u64) {
    (
        cues[0].start_ms,
        cues.iter().map(|c| c.end_ms).max().unwrap(),
    )
}

fn coverage(indices: &[usize]) -> Range<usize> {
    indices[0]..indices[0] + indices.len()
}

// Working cues have already snapped to their reference. For this fit only,
// undo that projection so a +2 s gesture still supplies a +2 s delay.
// Clear the saved spans when the full fit is applied, preventing double shifts.
pub(super) fn restore_clock(clock: &mut [Cue], links: &[Link]) {
    for link in links {
        let Some((start, end)) = link.before else {
            continue;
        };
        let group = &mut clock[coverage(&link.main)];
        let (x, y) = extent(group);
        let width = y - x;
        let map = |t: u64| start + ((t - x) * (end - start) + width / 2) / width;
        if group
            .iter()
            .all(|c| c.start_ms >= x && map(c.start_ms) < map(c.end_ms))
        {
            for c in group {
                (c.start_ms, c.end_ms) = (map(c.start_ms), map(c.end_ms));
            }
        }
    }
}

fn same_words(before: &[Cue], after: &[Cue]) -> bool {
    before
        .iter()
        .flat_map(|c| c.text.split_whitespace())
        .eq(after.iter().flat_map(|c| c.text.split_whitespace()))
}

fn exact(a: &[Cue], b: &[Cue], manual: bool) -> Option<Vec<Cue>> {
    let texts = if a.len() == b.len() && (manual || a.len() == 1) {
        a.iter().map(|c| c.text.clone()).collect()
    } else {
        reflow::repartition(a, b, manual)?
    };
    let rows: Vec<_> = texts
        .into_iter()
        .zip(b)
        .map(|(text, r)| Cue {
            text,
            start_ms: r.start_ms,
            end_ms: r.end_ms,
        })
        .collect();
    (rows.len() == b.len() && same_words(a, &rows)).then_some(rows)
}

// Splitting duplicates the original annotation. A merge of different speakers
// would erase information, so leave those groups for manual editing.
pub(super) struct Metadata {
    kinds: Vec<u8>,
    speakers: Vec<Option<usize>>,
}

impl Metadata {
    fn can_join(&self, range: Range<usize>) -> bool {
        self.kinds[range.clone()].iter().all(|&k| k == 0)
            && self.speakers[range].windows(2).all(|p| p[0] == p[1])
    }
}

impl Editor {
    pub(super) fn metadata(&self, main: bool, range: Range<usize>) -> Metadata {
        let dialogue_only = self.sdh.open && self.sdh.dialogue_sync;
        Metadata {
            kinds: range
                .clone()
                .map(|i| match self.sdh_kind(main, i) {
                    None => 0,
                    Some(_) if dialogue_only => 3,
                    Some(Kind::Sound) => 1,
                    Some(Kind::Music) => 2,
                    Some(Kind::Dialogue) => 0,
                })
                .collect(),
            speakers: range.map(|i| self.speaker_id(main, i)).collect(),
        }
    }

    pub(super) fn snap_match(&mut self, mut links: Vec<Link>, pos: usize) -> Result<(), String> {
        let group = &mut links[pos];
        let main = coverage(&group.main);
        let other = coverage(&group.other);
        let a = &self.cues[main.clone()];
        let b = &self.reference.as_ref().unwrap().1[other.clone()];
        let focus = main.start;
        if b.windows(2).any(|p| p[0].start_ms > p[1].start_ms) {
            return Err("Sort the reference by start time before matching a group.".into());
        }
        let allowed = main.len() == other.len()
            || self.metadata(true, main.clone()).can_join(0..a.len())
                && self.metadata(false, other.clone()).can_join(0..b.len());
        let Some(rows) = allowed.then(|| exact(a, b, true)).flatten() else {
            // The link is still useful as a manual anchor, but do not guess
            // how to split a word, strip styles or combine a sound with speech.
            if self.links != links {
                self.edit_links(links);
            }
            self.select(focus);
            self.book.warning = Some("Group linked without changing timing. Check word boundaries, speaker changes and formatting.".into());
            return Ok(());
        };
        if rows != a && group.before.is_none() {
            group.before = Some(extent(a));
        }
        let origins: Vec<_> = (0..rows.len())
            .map(|i| focus + i * a.len() / rows.len())
            .collect();
        group.main = (focus..focus + rows.len()).collect();
        for next in &mut links[pos + 1..] {
            for i in &mut next.main {
                *i = *i - main.len() + rows.len();
            }
        }
        self.commit_matches(main, rows, &origins, links, focus)
    }

    pub(super) fn apply_offline(&mut self, review: &Review) -> Result<(), String> {
        let mut output = Vec::new();
        let mut origins = Vec::new();
        let mut links = self.links.clone();
        let mut cursor = 0;
        let mut focus = 0;
        for row in &review.rows {
            if row.main.is_empty() {
                continue;
            }
            let chosen = row.output(&self.cues);
            let first = output.len();
            if row.main.contains(&self.selected) {
                focus = first + (self.selected - row.main.start) * chosen.len() / row.main.len();
            }
            if let Some(link) = links
                .get_mut(cursor)
                .filter(|l| l.main[0] == row.main.start)
            {
                if coverage(&link.main) != row.main || coverage(&link.other) != row.other {
                    return Err("Matches changed. Preview Smart Sync again.".into());
                }
                link.main = (first..first + chosen.len()).collect();
                link.before = None;
                cursor += 1;
            }
            origins.extend(
                (0..chosen.len()).map(|j| row.main.start + j * row.main.len() / chosen.len()),
            );
            output.extend_from_slice(chosen);
        }
        if cursor != links.len() || !same_words(&self.cues, &output) {
            return Err("The operation would change the wording or lose a manual match.".into());
        }
        if let Some(i) = output
            .windows(2)
            .position(|w| w[0].start_ms > w[1].start_ms)
        {
            return Err(format!(
                "Check the match near cue {}. These choices would reorder dialogue.",
                i + 1
            ));
        }
        self.commit_matches(0..self.cues.len(), output, &origins, links, focus)
    }
}

impl ReviewRow {
    pub(super) fn output<'a>(&'a self, original: &'a [Cue]) -> &'a [Cue] {
        if self.state == Status::Review && !self.accept || self.after.is_empty() {
            &original[self.main.clone()]
        } else {
            &self.after
        }
    }
}

struct Builder<'a> {
    a: &'a [Cue],
    b: &'a [Cue],
    projected: &'a [Cue],
    left: Metadata,
    right: Metadata,
    rows: Vec<ReviewRow>,
    i: usize,
    j: usize,
}

impl Builder<'_> {
    fn unpaired(&mut self, end: usize, other: usize) {
        while self.i < end || self.j < other {
            let (i, j) = (self.i, self.j);
            let mut after = Vec::new();
            if j == other || (i < end && self.projected[i].start_ms <= self.b[j].start_ms) {
                after.push(self.projected[i].clone());
                self.i += 1;
            } else {
                self.j += 1;
            }
            self.rows.push(ReviewRow {
                main: i..self.i,
                other: j..self.j,
                after,
                state: Status::Unmatched,
                accept: true,
            });
        }
    }

    fn pair(&mut self, main: Range<usize>, other: Range<usize>, mut state: Status) {
        self.unpaired(main.start, other.start);
        let a = &self.a[main.clone()];
        let b = &self.b[other.clone()];
        let mut after = None;
        if (a.len() == b.len() && (a.len() == 1 || state == Status::Manual))
            || self.left.can_join(main.clone()) && self.right.can_join(other.clone())
        {
            after = exact(a, b, state == Status::Manual);
            if after.is_none() && state != Status::Manual {
                // A plausible word boundary without a sentence ending always
                // needs an explicit check, even when timing evidence is strong.
                state = Status::Review;
                after = exact(a, b, true);
            }
        }
        if after.is_none() {
            state = Status::Review;
        }
        self.i = main.end;
        self.j = other.end;
        self.rows.push(ReviewRow {
            main,
            other,
            after: after.unwrap_or_default(),
            state,
            accept: state != Status::Review,
        });
    }

    fn gap(&mut self, end: usize, other: usize) {
        let (i, j) = (self.i, self.j);
        if i < end && j < other {
            for pair in align::groups(
                &self.projected[i..end],
                &self.b[j..other],
                &self.left.kinds[i..end],
                &self.right.kinds[j..other],
            ) {
                let state = if pair.confident {
                    Status::High
                } else {
                    Status::Review
                };
                self.pair(
                    i + pair.a.start..i + pair.a.end,
                    j + pair.b.start..j + pair.b.end,
                    state,
                );
            }
        }
        self.unpaired(end, other);
    }
}

pub(super) fn propose(
    a: &[Cue],
    b: &[Cue],
    projected: &[Cue],
    links: &[Link],
    metadata: (Metadata, Metadata),
    summary: String,
) -> Result<Proposal, String> {
    super::links::check_all(links, a.len(), b.len())?;
    if projected.len() != a.len() || projected.iter().zip(a).any(|(x, y)| x.text != y.text) {
        return Err("Timing changed the editable dialogue.".into());
    }
    let mut builder = Builder {
        a,
        b,
        projected,
        left: metadata.0,
        right: metadata.1,
        rows: Vec::new(),
        i: 0,
        j: 0,
    };
    for link in links {
        let main = coverage(&link.main);
        let other = coverage(&link.other);
        builder.gap(main.start, other.start);
        builder.pair(main, other, Status::Manual);
    }
    builder.gap(a.len(), b.len());
    let rows = builder.rows;
    let cues: Vec<_> = rows.iter().flat_map(|r| r.output(a)).cloned().collect();
    let changed = rows
        .iter()
        .enumerate()
        .filter_map(|(i, r)| (r.output(a) != &a[r.main.clone()]).then_some(i))
        .collect::<Vec<_>>();
    if changed.is_empty()
        && !rows
            .iter()
            .any(|r| r.state == Status::Review || r.state == Status::Unmatched)
    {
        return Err("All matched starts and ends already agree with the reference.".into());
    }
    Ok(Proposal {
        removed: a.len().saturating_sub(cues.len()),
        cues,
        summary,
        changed,
        timing: true,
        retained: None,
        speaker_styles: false,
        offline: Some(Review { rows }),
    })
}
