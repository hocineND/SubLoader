//! Correct repeated end-time discrepancies only on isolated, aligned cue pairs.
//! Measure all candidates on the original timeline before changing any end.
use crate::subtitle_text::Cue;

const START_TOLERANCE: u64 = 120;
const NEIGHBORS: usize = 30;

fn prefix_ends(track: &[Cue]) -> Vec<u64> {
    let mut ends = Vec::with_capacity(track.len() + 1);
    ends.push(0);
    for c in track {
        ends.push(c.end_ms.max(*ends.last().unwrap()));
    }
    ends
}

fn unique_near(track: &[Cue], i: usize, t: u64) -> bool {
    let nearby = |c: &Cue| c.start_ms.abs_diff(t) <= START_TOLERANCE;
    nearby(&track[i]) && (i == 0 || !nearby(&track[i - 1])) && !track.get(i + 1).is_some_and(nearby)
}

fn isolated(track: &[Cue], prior: &[u64], i: usize, start: u64, end: u64) -> bool {
    // All earlier cues must have ended. Looking only at cue i - 1 would
    // miss a long, overlapping annotation behind a short caption.
    prior[i] <= start && track.get(i + 1).is_none_or(|next| next.start_ms >= end)
}

pub(crate) fn adjust(reference: &[Cue], source: &mut [Cue]) -> usize {
    for track in [reference, &*source] {
        if track.len() < 2
            || track.iter().any(|c| c.start_ms >= c.end_ms)
            || track.windows(2).any(|p| p[0].start_ms > p[1].start_ms)
        {
            return 0;
        }
    }
    let prior_r = prefix_ends(reference);
    let prior_s = prefix_ends(source);
    let mut candidates = vec![None; source.len()];
    let mut j = 0;
    for (i, s) in source.iter().enumerate() {
        while j < reference.len()
            && reference[j].start_ms < s.start_ms.saturating_sub(START_TOLERANCE)
        {
            j += 1
        }
        let Some(r) = reference.get(j) else { break };
        let delta = r.end_ms.abs_diff(s.end_ms);
        if !(1..=500).contains(&delta)
            || !unique_near(reference, j, s.start_ms)
            || !unique_near(source, i, r.start_ms)
        {
            continue;
        }
        let shared = r
            .end_ms
            .min(s.end_ms)
            .saturating_sub(r.start_ms.max(s.start_ms));
        let longer = (r.end_ms - r.start_ms).max(s.end_ms - s.start_ms);
        if shared < 600 || u128::from(shared) * 10 < u128::from(longer) * 7 {
            continue;
        }
        let start = r.start_ms.min(s.start_ms);
        let end = r.end_ms.max(s.end_ms);
        if !isolated(reference, &prior_r, j, start, end)
            || !isolated(source, &prior_s, i, start, end)
        {
            continue;
        }
        candidates[i] = Some((r.end_ms, r.end_ms > s.end_ms, delta));
    }
    let mut changed = 0;
    for (i, c) in source.iter_mut().enumerate() {
        let Some((end, later, delta)) = candidates[i] else {
            continue;
        };
        let first = i.saturating_sub(NEIGHBORS);
        let last = (i + NEIGHBORS + 1).min(candidates.len());
        let repeats = (first..last).any(|j| {
            j != i
                && candidates[j].is_some_and(|(_, direction, distance)| {
                    direction == later && delta.abs_diff(distance) <= 40
                })
        });
        if repeats {
            c.end_ms = end;
            changed += 1;
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cue(start_ms: u64, end_ms: u64) -> Cue {
        Cue {
            start_ms,
            end_ms,
            text: format!("Line {start_ms}"),
        }
    }
    fn track(n: usize) -> Vec<Cue> {
        (1..=n as u64)
            .map(|k| cue(k * 3000, k * 3000 + 1500))
            .collect()
    }

    #[test]
    fn both_directions_preserve_starts_text_and_reference() {
        let starts = [18060, 20229, 22856, 24816];
        let tracks = [[20062, 21813, 24650, 26652], [20062, 22147, 24650, 26985]];
        for i in [0, 1] {
            let reference: Vec<_> = starts
                .iter()
                .zip(tracks[i])
                .map(|(&s, e)| cue(s, e))
                .collect();
            let original = reference.clone();
            let mut source: Vec<_> = starts
                .iter()
                .zip(tracks[1 - i])
                .map(|(&s, e)| Cue {
                    text: "Other".into(),
                    ..cue(s, e)
                })
                .collect();
            assert_eq!(adjust(&reference, &mut source), 2);
            assert_eq!(reference, original);
            assert!(source
                .iter()
                .zip(&reference)
                .all(|(s, r)| s.start_ms == r.start_ms
                    && s.end_ms == r.end_ms
                    && s.text == "Other"));
            assert_eq!(adjust(&reference, &mut source), 0);
        }
    }

    #[test]
    fn signed_deltas_need_a_local_partner() {
        let r = track(70);
        let mut s = r.clone();
        s[0].end_ms += 250;
        s[1].end_ms -= 250;
        s[2].end_ms += 331;
        s[30].end_ms += 290;
        s[61].end_ms += 290;
        s[62].end_ms += 501;
        s[63].end_ms += 501;
        let mut expected = s.clone();
        expected[0] = r[0].clone();
        expected[30] = r[30].clone();
        assert_eq!(adjust(&r, &mut s), 2);
        assert_eq!(s, expected);
    }

    #[test]
    fn overlap_split_or_extra_line_disqualifies_a_pair() {
        for extra in [
            cue(3100, 3500),
            cue(4500, 4610),
            cue(7501, 7502),
            cue(100, 8200),
        ] {
            for in_reference in [false, true] {
                let mut r = track(2);
                let mut s = r.clone();
                for c in &mut s {
                    c.end_ms += 300
                }
                let t = if in_reference { &mut r } else { &mut s };
                t.push(extra.clone());
                t.sort_by_key(|c| c.start_ms);
                let original = s.clone();
                assert_eq!(adjust(&r, &mut s), 0);
                assert_eq!(s, original);
            }
        }
        let r = vec![
            cue(2500, 10000),
            cue(2700, 2800),
            cue(3000, 4500),
            cue(6000, 7500),
        ];
        let mut s = track(2);
        for c in &mut s {
            c.end_ms += 100
        }
        assert_eq!(adjust(&r, &mut s), 0);
    }

    #[test]
    fn minimum_duration_overlap_and_start_tolerance() {
        let r = vec![cue(1000, 1800), cue(3000, 3800)];
        for (start, end, changes) in [
            (1000, 2100, 2),
            (1120, 1900, 2),
            (1121, 1900, 0),
            (1000, 2200, 0),
            (1000, 1599, 0),
            (1000, 1600, 2),
        ] {
            let mut s = vec![cue(start, end), cue(start + 2000, end + 2000)];
            let prior = s.clone();
            assert_eq!(adjust(&r, &mut s), changes);
            assert!(s.iter().zip(&prior).all(|(c, d)| c.start_ms == d.start_ms));
            if changes == 0 {
                assert_eq!(s, prior)
            }
        }
        let mut s = vec![cue(1000, 1950), cue(3000, 3950)];
        s.swap(0, 1);
        assert_eq!(adjust(&r, &mut s), 0);
    }
}
