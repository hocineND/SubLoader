//! Align each interval between confirmed pairs independently. The coarse clock
//! estimates where to search. Only the locked track supplies exact boundaries.
mod align;
mod reflow;
#[cfg(test)]
mod tests;

use super::{
    links::Link,
    sdh::{Kind, ReviewClass},
    session::Proposal,
    Cue, Editor,
};
use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Status {
    Manual,
    High,
    Converted,
    Review,
    Unmatched,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Concern {
    Overlap,
    Speakers,
    Question,
    Repeated,
    Lines,
    Pace,
}

pub(super) struct ReviewRow {
    pub main: Range<usize>,
    pub other: Range<usize>,
    pub after: Vec<Cue>,
    // Consistent fitted clock, independent of optional text resegmentation.
    pub baseline: Vec<Cue>,
    pub state: Status,
    pub accept: bool,
    pub decided: bool,
    pub classification: Option<ReviewClass>,
    pub concern: Option<Concern>,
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
    if before
        .iter()
        .flat_map(|c| c.text.split_whitespace())
        .eq(after.iter().flat_map(|c| c.text.split_whitespace()))
    {
        return true;
    }
    fn words(c: &Cue) -> impl Iterator<Item = &str> {
        c.text.split_whitespace().map(|w| {
            let w = w.trim_matches(['\u{202b}', '\u{202c}']);
            let w = w.strip_prefix("<i>").unwrap_or(w);
            w.strip_suffix("</i>").unwrap_or(w)
        })
    }
    before
        .iter()
        .flat_map(words)
        .eq(after.iter().flat_map(words))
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

// Some Arabic SRTs put an RTL embedding at every line start but
// terminate it only at the end of the cue. Rebuild only this known
// convention. Nested or mixed-direction markup still needs review.
fn wrapped_exact(a: &[Cue], b: &[Cue]) -> Option<Vec<Cue>> {
    // An italic span covering the entire cue can safely be reopened
    // on each piece. Do not extend an inline style to adjacent words.
    if let [cue] = a {
        if let Some(inner) = cue
            .text
            .trim()
            .strip_prefix("<i>")
            .and_then(|t| t.strip_suffix("</i>"))
        {
            let plain = Cue {
                text: inner.to_owned(),
                ..cue.clone()
            };
            let mut parts = exact(&[plain], b, true)?;
            for part in &mut parts {
                part.text = format!("<i>{}</i>", part.text);
            }
            return same_words(a, &parts).then_some(parts);
        }
    }
    let mut plain = a.to_vec();
    for cue in &mut plain {
        let body = cue.text.trim().strip_suffix('\u{202c}')?;
        let lines = body
            .lines()
            .map(|line| line.trim().strip_prefix('\u{202b}'))
            .collect::<Option<Vec<_>>>()?;
        if lines.is_empty()
            || lines
                .iter()
                .any(|l| l.is_empty() || l.contains(['\u{202b}', '\u{202c}']))
        {
            return None;
        }
        cue.text = lines.join("\n");
    }
    let mut parts = exact(&plain, b, true)?;
    for part in &mut parts {
        part.text = format!("\u{202b}{}\u{202c}", part.text);
    }
    same_words(a, &parts).then_some(parts)
}

fn shared_time(a: &[Cue], reference: &Cue) -> Option<Vec<Cue>> {
    let (lo, hi) = extent(a);
    let span = hi.checked_sub(lo)?;
    let target = reference.end_ms.checked_sub(reference.start_ms)?;
    if span == 0 || target == 0 {
        return None;
    }
    let map = |t: u64| {
        reference.start_ms
            + ((t.saturating_sub(lo) as u128 * target as u128 + span as u128 / 2) / span as u128)
                as u64
    };
    let rows = a
        .iter()
        .map(|c| Cue {
            start_ms: map(c.start_ms),
            end_ms: map(c.end_ms),
            text: c.text.clone(),
        })
        .collect::<Vec<_>>();
    (rows.iter().all(|c| c.start_ms < c.end_ms)
        && rows.windows(2).all(|p| p[0].start_ms <= p[1].start_ms))
    .then_some(rows)
}

// Splitting duplicates the original annotation. A merge of different speakers
// would erase information, so leave those groups for manual editing.
pub(super) struct Metadata {
    kinds: Vec<u8>,
    speakers: Vec<Option<usize>>,
    fragments: Vec<bool>,
}

impl Metadata {
    fn can_join(&self, range: Range<usize>) -> bool {
        self.kinds[range.clone()].iter().all(|&k| k == 0)
            && self.speakers[range].windows(2).all(|p| p[0] == p[1])
    }
}

impl Editor {
    pub(super) fn metadata(&self, main: bool, range: Range<usize>) -> Metadata {
        let dialogue_only = self.sdh_dialogue_only(main);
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
            fragments: range
                .clone()
                .map(|i| !main && self.session.reference_fragments.contains_key(&i))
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
        let logical_split = other.len() == 1
            && main.len() > 1
            && (group.shared_reference
                || self.session.reference_fragments.contains_key(&other.start));
        let proposed = if logical_split {
            shared_time(a, &b[0])
        } else {
            allowed.then(|| exact(a, b, true)).flatten()
        };
        let Some(rows) = proposed else {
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
        let reference = &self
            .reference
            .as_ref()
            .ok_or("Choose a reference first.")?
            .1;
        if let Some((l, r)) = new_overlap(&review.rows, &self.cues, reference) {
            return Err(format!("These choices overlap at editable cues {} and {}. Review the adjacent groups together.",l+1,r+1));
        }
        let mut output = Vec::new();
        let mut origins = Vec::new();
        let mut links = self.links.clone();
        let mut cursor = 0;
        let mut confirmed = Vec::new();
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
            } else if row.decided && row.accept && !row.after.is_empty() && !row.other.is_empty() {
                confirmed.push(Link {
                    main: (first..first + chosen.len()).collect(),
                    other: row.other.clone().collect(),
                    before: None,
                    shared_reference: false,
                });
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
        links.extend(confirmed);
        links.sort_by_key(|l| l.main[0]);
        let classifications: Vec<_> = review
            .rows
            .iter()
            .filter_map(|row| row.classification.map(|kind| (row.main.clone(), kind)))
            .collect();
        if classifications.is_empty() {
            self.commit_matches(0..self.cues.len(), output, &origins, links, focus)
        } else {
            let mut annotations = self.sdh.retained(&origins, &output);
            for (i, old) in origins.into_iter().enumerate() {
                if let Some((_, class)) = classifications.iter().find(|(r, _)| r.contains(&old)) {
                    annotations[i].classify(*class);
                }
            }
            self.commit_transfer(output, annotations, links, focus)
        }
    }
}

impl ReviewRow {
    pub(super) fn output<'a>(&'a self, original: &'a [Cue]) -> &'a [Cue] {
        if self.state == Status::Review && !self.accept || self.after.is_empty() {
            if self.baseline.is_empty() {
                &original[self.main.clone()]
            } else {
                &self.baseline
            }
        } else {
            &self.after
        }
    }
}

// Full reference intervals and original, unchecked times are independently
// valid. Mixing them can introduce an overlap that neither file contained.
// Check the boundary on the editable axis, skipping reference-only gaps.
// Existing overlapping dialogue on either track is intentional.
fn collides(l: &ReviewRow, r: &ReviewRow, a: &[Cue], b: &[Cue]) -> bool {
    let old_left = l.main.end - 1;
    let old_right = r.main.start;
    if l.output(a).last().unwrap().start_ms > r.output(a)[0].start_ms {
        return true;
    }
    if a[old_left].end_ms > a[old_right].start_ms {
        return false;
    }
    let left = l.output(a).last().unwrap();
    let right = &r.output(a)[0];
    if left.end_ms <= right.start_ms {
        return false;
    }
    if !l.other.is_empty()
        && !r.other.is_empty()
        && left.end_ms == b[l.other.end - 1].end_ms
        && right.start_ms == b[r.other.start].start_ms
    {
        return false;
    }
    true
}

fn new_overlap(rows: &[ReviewRow], a: &[Cue], b: &[Cue]) -> Option<(usize, usize)> {
    let mut active = rows.iter().filter(|r| !r.main.is_empty());
    let mut left = active.next()?;
    for right in active {
        if collides(left, right, a, b) {
            return Some((left.main.end - 1, right.main.start));
        }
        left = right;
    }
    None
}

// A small residual drift on an orphan should not displace a linked
// interval. Clip only its colliding edge, retaining at least half the cue.
// Leave intentional simultaneous captions and larger conflicts alone.
fn fit_orphans(rows: &mut [ReviewRow], a: &[Cue]) {
    let visible: Vec<_> = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| !r.main.is_empty())
        .map(|(i, _)| i)
        .collect();
    for (pos, &i) in visible.iter().enumerate() {
        let row = &rows[i];
        if row.state != Status::Unmatched || row.after.len() != 1 {
            continue;
        }
        let cue = &row.after[0];
        let (mut start, mut end) = (cue.start_ms, cue.end_ms);
        if pos > 0 {
            let prev = &rows[visible[pos - 1]];
            if a[prev.main.end - 1].end_ms <= a[row.main.start].start_ms && !prev.other.is_empty() {
                start = start.max(prev.output(a).last().unwrap().end_ms);
            }
        }
        if let Some(&next) = visible.get(pos + 1) {
            let next = &rows[next];
            if a[row.main.start].end_ms <= a[next.main.start].start_ms && !next.other.is_empty() {
                end = end.min(next.output(a)[0].start_ms);
            }
        }
        if start < end && end - start >= (cue.end_ms - cue.start_ms).div_ceil(2) {
            rows[i].after[0].start_ms = start;
            rows[i].after[0].end_ms = end;
        }
    }
}

fn guard_boundaries(rows: &mut [ReviewRow], a: &[Cue], b: &[Cue]) {
    let visible: Vec<_> = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| !r.main.is_empty())
        .map(|(i, _)| i)
        .collect();
    let mut j = 1;
    while j < visible.len() {
        let (left, right) = (visible[j - 1], visible[j]);
        if collides(&rows[left], &rows[right], a, b) {
            // Prefer a confirmed pair. Never trim a matched interval to fit.
            // Backtrack once per demotion, so long chains stay linear.
            let mut changed = false;
            for i in [left, right] {
                let row = &mut rows[i];
                if matches!(
                    row.state,
                    Status::High | Status::Converted | Status::Unmatched
                ) && row.output(a)
                    != if row.baseline.is_empty() {
                        &a[row.main.clone()]
                    } else {
                        &row.baseline
                    }
                {
                    row.state = Status::Review;
                    row.accept = false;
                    row.concern = Some(Concern::Overlap);
                    changed = true;
                }
            }
            if changed {
                j = j.saturating_sub(1).max(1);
                continue;
            }
        }
        j += 1;
    }
}

// A good timing fit can still move a question to the wrong speaker or
// turn two short captions into a hard-to-read block. Keep those as options.
fn check_parts(parts: &[Cue], reference: &[Cue]) -> Option<Concern> {
    let turns = |c: &Cue| {
        super::formatting::plain(&c.text)
            .lines()
            .filter(|line| {
                line.trim_start_matches(|c: char| {
                    c.is_whitespace() || matches!(c, '\u{202b}' | '\u{200f}' | '\u{2067}')
                })
                .starts_with(['-', '–', '—'])
            })
            .count()
            .max(1)
    };
    let mut fastest = 0_f64;
    let mut slowest = f64::INFINITY;
    for (x, y) in parts.iter().zip(reference) {
        if turns(x) != turns(y) {
            return Some(Concern::Speakers);
        }
        if question(x) != question(y) {
            return Some(Concern::Question);
        }
        let visible = super::formatting::plain(&x.text);
        if visible.lines().count() > 2 {
            return Some(Concern::Lines);
        }
        let length = visible.chars().filter(|ch| !ch.is_control()).count();
        let cps = length as f64 * 1000. / (x.end_ms - x.start_ms).max(1) as f64;
        fastest = fastest.max(cps);
        slowest = slowest.min(cps);
    }
    for (x, y) in parts.windows(2).zip(reference.windows(2)) {
        let repeated = |p: &[Cue]| {
            super::formatting::plain(&p[0].text)
                .split_whitespace()
                .eq(super::formatting::plain(&p[1].text).split_whitespace())
        };
        if repeated(x) != repeated(y) {
            return Some(Concern::Repeated);
        }
    }
    // Use the validator's reading-speed warning only in combination with
    // a large difference between parts, not as a hard limit on speech.
    (fastest > 20. && fastest > 2. * slowest).then_some(Concern::Pace)
}

fn question(c: &Cue) -> bool {
    super::formatting::plain(&c.text).contains(['?', '؟', '？'])
}

struct Builder<'a> {
    a: &'a [Cue],
    b: &'a [Cue],
    projected: &'a [Cue],
    left: Metadata,
    right: Metadata,
    rows: Vec<ReviewRow>,
    convert: bool,
    i: usize,
    j: usize,
}

impl Builder<'_> {
    fn unpaired(&mut self, end: usize, other: usize) {
        while self.i < end || self.j < other {
            let (i, j) = (self.i, self.j);
            let mut after = Vec::new();
            if j == other || (i < end && self.projected[i].start_ms <= self.b[j].start_ms) {
                // Do not mix the input and fitted clocks, even for an unmatched cue.
                after.push(self.projected[i].clone());
                self.i += 1;
            } else {
                self.j += 1;
            }
            self.rows.push(ReviewRow {
                main: i..self.i,
                other: j..self.j,
                baseline: after.clone(),
                after,
                state: Status::Unmatched,
                accept: true,
                decided: (i < self.i && self.left.kinds[i] != 0)
                    || (j < self.j && self.right.kinds[j] != 0),
                classification: None,
                concern: None,
            });
        }
    }

    fn pair(
        &mut self,
        main: Range<usize>,
        other: Range<usize>,
        mut state: Status,
        shared_reference: bool,
    ) {
        self.unpaired(main.start, other.start);
        let a = &self.a[main.clone()];
        let b = &self.b[other.clone()];
        let mut after = None;
        let logical_split = state == Status::Manual
            && a.len() > 1
            && b.len() == 1
            && (shared_reference || self.right.fragments[other.start]);
        if logical_split {
            after = shared_time(a, &b[0]);
        } else if (a.len() == b.len() && (a.len() == 1 || state == Status::Manual))
            || self.left.can_join(main.clone()) && self.right.can_join(other.clone())
        {
            after = exact(a, b, state == Status::Manual);
            if after.is_none() && state != Status::Manual {
                // A plausible word boundary without a sentence ending always
                // needs an explicit check, even when timing evidence is strong.
                state = Status::Review;
                after = exact(a, b, true);
                if self.convert && after.is_none() {
                    after = wrapped_exact(a, b);
                }
            }
        }
        if after.is_none() {
            state = Status::Review;
        }
        let concern = if state == Status::Manual {
            None
        } else if a.len() != b.len() || a.len() > 1 {
            after.as_deref().and_then(|parts| {
                let issue = check_parts(parts, b);
                if issue == Some(Concern::Speakers)
                    && a.len() > b.len()
                    && parts.iter().zip(b).all(|(x, y)| {
                        let turns = y
                            .text
                            .lines()
                            .filter(|l| l.trim_start().starts_with(['-', '–', '—']))
                            .count()
                            .max(1);
                        x.text.lines().count() == turns
                            && turns <= 2
                            && question(x) == question(y)
                            && x.text
                                .lines()
                                .all(|l| !l.trim_start().starts_with(['-', '–', '—', 'ـ']))
                    })
                    && !parts.windows(2).any(|p| p[0].text == p[1].text)
                {
                    None
                } else {
                    issue
                }
            })
        } else if a.len() == 1
            && question(&a[0]) != question(&b[0])
            && (self.projected[main.start].start_ms.abs_diff(b[0].start_ms) > 500
                || self.projected[main.start].end_ms.abs_diff(b[0].end_ms) > 500)
        {
            Some(Concern::Question)
        } else {
            None
        };
        if concern.is_some() {
            state = Status::Review;
        }
        self.i = main.end;
        self.j = other.end;
        self.rows.push(ReviewRow {
            baseline: self.projected[main.clone()].to_vec(),
            main,
            other,
            after: after.unwrap_or_default(),
            state,
            accept: state != Status::Review,
            decided: false,
            classification: None,
            concern,
        });
    }

    fn gap(&mut self, end: usize, other: usize) {
        let (i, j) = (self.i, self.j);
        if i < end && j < other {
            let reverse = if self.convert {
                align::groups(
                    &self.b[j..other],
                    &self.projected[i..end],
                    &self.right.kinds[j..other],
                    &self.left.kinds[i..end],
                )
            } else {
                Vec::new()
            };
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
                let reciprocal = reverse
                    .binary_search_by_key(&pair.b.start, |p| p.a.start)
                    .is_ok_and(|k| reverse[k].a == pair.b && reverse[k].b == pair.a);
                self.pair(
                    i + pair.a.start..i + pair.a.end,
                    j + pair.b.start..j + pair.b.end,
                    state,
                    false,
                );
                let row = self.rows.last_mut().unwrap();
                // Conversion uses the reference clock even when the text
                // validator questions the break, speaker count or pace.
                if self.convert
                    && row.state == Status::Review
                    && !row.after.is_empty()
                    && (pair.confident
                        || (reciprocal
                            && align::uncontested(self.projected, self.b, &row.main, &row.other)))
                {
                    row.state = Status::Converted;
                    row.accept = true;
                }
            }
        }
        self.unpaired(end, other);
    }
}

pub(super) fn match_rows(
    a: &[Cue],
    b: &[Cue],
    projected: &[Cue],
    links: &[Link],
    metadata: (Metadata, Metadata),
) -> Result<Vec<ReviewRow>, String> {
    match_rows_mode(a, b, projected, links, metadata, false)
}

pub(super) fn match_rows_mode(
    a: &[Cue],
    b: &[Cue],
    projected: &[Cue],
    links: &[Link],
    metadata: (Metadata, Metadata),
    convert: bool,
) -> Result<Vec<ReviewRow>, String> {
    super::links::check_all(links, a.len(), b.len())?;
    if projected.len() != a.len() {
        return Err("Invalid timing projection".into());
    }
    let mut builder = Builder {
        convert,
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
        builder.pair(main, other, Status::Manual, link.shared_reference);
    }
    builder.gap(a.len(), b.len());
    let mut rows = builder.rows;
    // A simultaneous sign may be omitted by the other release. Keep it
    // beside its dialogue rather than letting it invert the output order.
    for i in 0..rows.len() {
        if rows[i].state != Status::Unmatched || rows[i].main.len() != 1 {
            continue;
        }
        let cue = &a[rows[i].main.start];
        if !cue.text.contains(r"{\an") {
            continue;
        }
        for k in i.saturating_sub(2)..(i + 3).min(rows.len()) {
            let partner = &rows[k];
            if matches!(partner.state, Status::High | Status::Converted)
                && partner.main.len() == 1
                && partner.after.len() == 1
                && extent(&a[partner.main.clone()]) == (cue.start_ms, cue.end_ms)
            {
                let t = &partner.after[0];
                let sign = Cue {
                    start_ms: t.start_ms,
                    end_ms: t.end_ms,
                    text: cue.text.clone(),
                };
                rows[i].after = vec![sign];
                break;
            }
        }
    }
    if convert {
        fit_orphans(&mut rows, a);
    }
    guard_boundaries(&mut rows, a, b);
    Ok(rows)
}

#[cfg(test)]
pub(super) fn propose(
    a: &[Cue],
    b: &[Cue],
    projected: &[Cue],
    links: &[Link],
    metadata: (Metadata, Metadata),
    summary: String,
) -> Result<Proposal, String> {
    propose_mode(a, b, projected, links, metadata, summary, false)
}

pub(super) fn propose_mode(
    a: &[Cue],
    b: &[Cue],
    projected: &[Cue],
    links: &[Link],
    metadata: (Metadata, Metadata),
    summary: String,
    convert: bool,
) -> Result<Proposal, String> {
    super::links::check_all(links, a.len(), b.len())?;
    if projected.len() != a.len() || projected.iter().zip(a).any(|(x, y)| x.text != y.text) {
        return Err("Timing changed the editable dialogue.".into());
    }
    // A fitted end correction computed with dialogue alone can extend
    // through a restored sound. Constrain only the fallback clock. Never
    // trim a reference match, manual anchor or original overlapping cue.
    let mut baseline = std::borrow::Cow::Borrowed(projected);
    for i in 1..a.len() {
        if a[i - 1].end_ms <= a[i].start_ms
            && projected[i - 1].end_ms > projected[i].start_ms
            && projected[i - 1].start_ms < projected[i].start_ms
            && super::links::lookup(links, true, i - 1).is_none()
        {
            baseline.to_mut()[i - 1].end_ms = projected[i].start_ms;
        }
    }
    let rows = match_rows_mode(a, b, &baseline, links, metadata, convert)?;
    let automatic: usize = rows
        .iter()
        .filter(|r| matches!(r.state, Status::High | Status::Converted))
        .map(|r| r.main.len())
        .sum();
    let summary = format!(
        "Auto {automatic}/{} ({:.2}%) · {summary}",
        a.len(),
        100.0 * automatic as f64 / a.len().max(1) as f64
    );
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
