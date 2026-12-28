//! Cached view of the two files. No generated row, including a manual
//! one, is ever inserted into the source cues, history or export.
use super::super::{links::Link, sdh::Kind};
use super::{Cell, Cue, Editor};
use std::ops::Range;

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Row {
    pub main: Option<usize>,
    pub other: Option<usize>,
}

#[derive(Default)]
pub(super) struct Alignment {
    pub rows: Vec<Row>,
    main: Vec<usize>,
    other: Vec<usize>,
    // Entirely disjoint files remain easy to match by hand. Only explicit
    // links in this layout are evidence that two cues belong together.
    pub parallel: bool,
}

impl Alignment {
    pub fn row(&self, cell: Cell) -> Option<usize> {
        (if cell.main { &self.main } else { &self.other })
            .get(cell.index)
            .copied()
    }

    pub fn build<'a>(
        main: &'a [Cue],
        other: &'a [Cue],
        links: &[Link],
        kind: impl Fn(bool, usize) -> Option<Kind>,
    ) -> Self {
        let before = |a: &[Cue], b: &[Cue]| {
            a.iter()
                .map(|c| c.end_ms)
                .max()
                .zip(b.iter().map(|c| c.start_ms).min())
                .is_some_and(|(end, start)| end < start)
        };
        let parallel = before(main, other) || before(other, main);
        let mut rows = Vec::with_capacity(main.len().max(other.len()));

        // Reuse scratch space across gaps. Sort by category first so a
        // missing sound cannot consume an overlapping line of dialogue.
        let mut left = Vec::new();
        let mut right = Vec::new();
        let mut gap = |rows: &mut Vec<Row>, a: Range<usize>, b: Range<usize>| {
            if a.is_empty() && b.is_empty() {
                return;
            }
            let order =
                |out: &mut Vec<Entry<'a>>, indices: Range<usize>, track: &'a [Cue], side| {
                    out.clear();
                    out.extend(indices.map(|i| {
                        let class = if parallel {
                            0
                        } else {
                            match kind(side, i) {
                                Some(Kind::Sound) => 1,
                                Some(Kind::Music) => 2,
                                _ => 0,
                            }
                        };
                        Entry {
                            class,
                            cue: &track[i],
                            index: i,
                        }
                    }));
                    out.sort_unstable_by_key(|e| (e.class, e.cue.start_ms, e.index));
                };
            order(&mut left, a, main, true);
            order(&mut right, b, other, false);
            let start = rows.len();
            let (mut a, mut b) = (left.as_slice(), right.as_slice());
            while !a.is_empty() && !b.is_empty() {
                let (take_a, take_b) = if parallel {
                    (true, true)
                } else {
                    next_pair(a, b)
                };
                rows.push(Row {
                    main: take_a.then_some(a[0].index),
                    other: take_b.then_some(b[0].index),
                });
                a = &a[usize::from(take_a)..];
                b = &b[usize::from(take_b)..];
            }
            rows.extend(a.iter().map(|e| Row {
                main: Some(e.index),
                other: None,
            }));
            rows.extend(b.iter().map(|e| Row {
                main: None,
                other: Some(e.index),
            }));
            if !parallel {
                rows[start..].sort_by_key(|r| {
                    r.main
                        .map_or(u64::MAX, |i| main[i].start_ms)
                        .min(r.other.map_or(u64::MAX, |j| other[j].start_ms))
                });
            }
        };

        // Manual groups are ordered, disjoint, consecutive file ranges.
        // Match only inside the gaps between them, never across an anchor.
        let (mut a, mut b) = (0, 0);
        for link in links {
            gap(&mut rows, a..link.main[0], b..link.other[0]);
            rows.extend((0..link.main.len().max(link.other.len())).map(|i| Row {
                main: link.main.get(i).copied(),
                other: link.other.get(i).copied(),
            }));
            a = link.main.last().unwrap() + 1;
            b = link.other.last().unwrap() + 1;
        }
        gap(&mut rows, a..main.len(), b..other.len());

        let mut main = vec![0; main.len()];
        let mut other = vec![0; other.len()];
        for (row, pair) in rows.iter().enumerate() {
            if let Some(i) = pair.main {
                main[i] = row;
            }
            if let Some(j) = pair.other {
                other[j] = row;
            }
        }
        Self {
            rows,
            main,
            other,
            parallel,
        }
    }
}

struct Entry<'a> {
    class: u8,
    cue: &'a Cue,
    index: usize,
}

// Each step consumes at least one cue. One-step lookahead keeps a trailing
// sliver of overlap from stealing the next, better match. Include the next
// pair's weight too for simultaneous speakers. This stays linear after sorting
// even if every line in both input tracks has the same timestamp.
fn next_pair(left: &[Entry<'_>], right: &[Entry<'_>]) -> (bool, bool) {
    let (a, b) = (&left[0], &right[0]);
    if a.class != b.class {
        return (a.class < b.class, b.class < a.class);
    }
    let score = overlap(a.cue, b.cue);
    if score == 0. {
        let earlier = a.cue.start_ms <= b.cue.start_ms;
        return (earlier, !earlier);
    }
    let x = left.get(1).filter(|x| x.class == a.class);
    let y = right.get(1).filter(|y| y.class == b.class);
    let both = score + x.zip(y).map_or(0., |(x, y)| overlap(x.cue, y.cue));
    let skip_a = x.map_or(0., |x| overlap(x.cue, b.cue));
    let skip_b = y.map_or(0., |y| overlap(a.cue, y.cue));
    if both >= skip_a.max(skip_b) {
        (true, true)
    } else {
        (skip_a >= skip_b, skip_b > skip_a)
    }
}

fn overlap(a: &Cue, b: &Cue) -> f64 {
    let shared = a
        .end_ms
        .min(b.end_ms)
        .saturating_sub(a.start_ms.max(b.start_ms));
    let union = a
        .end_ms
        .max(b.end_ms)
        .saturating_sub(a.start_ms.min(b.start_ms));
    shared as f64 / union.max(1) as f64
}

impl Editor {
    pub(in crate::editor_ui) fn refresh_alignment(&mut self) {
        self.session.analysis = None;
        self.session.automatic = None;
        self.grid.filter = None;
        if !self.session.dual_open && self.reference.is_none() {
            self.grid.alignment = Alignment::default();
            return;
        }
        self.grid.alignment = Alignment::build(
            &self.cues,
            self.reference
                .as_ref()
                .map_or(&[], |(_, cues)| cues.as_slice()),
            &self.links,
            |main, i| self.sdh_kind(main, i),
        );
    }

    // Visual links are provisional. Only explicit user decisions become
    // persistent anchors, so a later clock fit remains independent.
    pub(in crate::editor_ui) fn show_auto_groups(
        &mut self,
        review: &super::super::offline::Review,
    ) {
        let Some((_, reference)) = &self.reference else {
            return;
        };
        let links = review
            .rows
            .iter()
            .filter(|r| {
                matches!(
                    r.state,
                    super::super::offline::Status::High
                        | super::super::offline::Status::Converted
                        | super::super::offline::Status::Manual
                )
            })
            .map(|r| Link {
                main: r.main.clone().collect(),
                other: r.other.clone().collect(),
                before: None,
                shared_reference: false,
            })
            .collect::<Vec<_>>();
        self.grid.filter = None;
        self.grid.alignment = Alignment::build(&self.cues, reference, &links, |main, i| {
            self.sdh_kind(main, i)
        });
    }

    pub(in crate::editor_ui) fn aligned_partner(&self, main: bool, index: usize) -> Option<usize> {
        let alignment = &self.grid.alignment;
        let row = &alignment.rows[alignment.row(Cell { main, index })?];
        if !alignment.parallel {
            if let Some(i) = if main { row.other } else { row.main } {
                return Some(i);
            }
        }
        // Extra members of a many-to-one group also have a partner, even
        // though its text should only appear once in the actual table.
        let g = super::lookup(&self.links, main, index)?;
        let (from, to) = if main {
            (&g.main, &g.other)
        } else {
            (&g.other, &g.main)
        };
        to.get((index - from[0]).min(to.len() - 1)).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn line(start_ms: u64) -> Cue {
        Cue {
            start_ms,
            end_ms: start_ms + 1000,
            text: "A".into(),
        }
    }

    #[test]
    fn unsorted_input_slivers_and_touching_edges_preserve_real_indices() {
        let a = [line(1000), line(0), line(3000)];
        let b = [line(4000), line(980)];
        let view = Alignment::build(&a, &b, &[], |_, _| None);
        let rows: Vec<_> = view.rows.iter().map(|r| (r.main, r.other)).collect();
        assert_eq!(
            rows,
            [
                (Some(1), None),
                (Some(0), Some(1)),
                (Some(2), None),
                (None, Some(0))
            ]
        );
        assert_eq!(view.main, [1, 0, 2]);
        assert_eq!(view.other, [3, 1]);
    }

    #[test]
    fn dense_overlaps_do_not_multiply_rows_or_drop_cues() {
        let data = vec![line(0); 50_000];
        let view = Alignment::build(&data, &data, &[], |_, _| None);
        assert_eq!(view.rows.len(), data.len());
        for (i, pair) in view.rows.iter().enumerate() {
            assert_eq!((pair.main, pair.other), (Some(i), Some(i)));
        }
    }
}
