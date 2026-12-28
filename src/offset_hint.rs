//! Offline timing evidence for two languages. No dialogue is read or changed.
use crate::subtitle_text::Cue;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Suggestion {
    /// Add this signed offset to all bottom timestamps.
    pub shift_ms: i64,
    pub anchors: usize,
}

const MIN_ANCHORS: usize = 8;
const MIN_SPAN: i64 = 60_000;
const LIMIT: i64 = 30_000;
const ERROR: i64 = 180; // Both ends of a match must agree within this many ms.
const RADIUS: i64 = LIMIT + ERROR;

type Interval = (i64, i64);

fn landmarks(track: &[Cue]) -> Option<Vec<Interval>> {
    let mut cues = Vec::with_capacity(track.len());
    for c in track {
        // Reserve headroom for signed window arithmetic.
        if c.start_ms >= c.end_ms || c.end_ms > (i64::MAX - 2 * RADIUS) as u64 {
            return None;
        }
        cues.push((c.start_ms as i64, c.end_ms as i64));
    }
    cues.sort_unstable();
    // Exclude crowded starts on BOTH tracks. No shift can count a cue twice,
    // and even a hostile 50k-cue file has <170 candidates per search window.
    Some(
        cues.iter()
            .copied()
            .enumerate()
            .filter_map(|(i, (s, e))| {
                let isolated = (i == 0 || s - cues[i - 1].0 > 2 * ERROR)
                    && (i + 1 == cues.len() || cues[i + 1].0 - s > 2 * ERROR);
                (isolated && (400..=15_000).contains(&(e - s))).then_some((s, e))
            })
            .collect(),
    )
}

// A pair votes for the interval of shifts which fit both edges. A difference
// array lets each pair vote in O(1), without binning around arbitrary cutoffs.
fn support(a: &[Interval], b: &[Interval]) -> Vec<i32> {
    let mut votes = vec![0; (2 * LIMIT + 2) as usize];
    for &(s, e) in a {
        let first = b.partition_point(|c| c.0 < s - RADIUS);
        for &(x, y) in &b[first..] {
            if x > s + RADIUS {
                break;
            }
            let lo = ((s - x).max(e - y) - ERROR).max(-LIMIT);
            let hi = ((s - x).min(e - y) + ERROR).min(LIMIT);
            if lo <= hi {
                votes[(lo + LIMIT) as usize] += 1;
                votes[(hi + LIMIT + 1) as usize] -= 1;
            }
        }
    }
    votes.pop();
    for i in 1..votes.len() {
        votes[i] += votes[i - 1];
    }
    votes
}

struct Anchor {
    top: i64,
    bottom: i64,
    delta: i64,
}

fn matches(a: &[Interval], b: &[Interval], shift: i64) -> Vec<Anchor> {
    a.iter()
        .filter_map(|&(s, e)| {
            let j = b.partition_point(|c| c.0 < s - shift - ERROR);
            let &(x, y) = b.get(j)?;
            if (s - x - shift).abs() > ERROR || (e - y - shift).abs() > ERROR {
                return None;
            }
            Some(Anchor {
                top: s,
                bottom: x,
                delta: ((s - x) + (e - y)) / 2,
            })
        })
        .collect()
}

fn median(mut values: Vec<i64>) -> i64 {
    values.sort_unstable();
    let n = values.len();
    (values[(n - 1) / 2] + values[n / 2]) / 2
}

// A metronomic pattern can have its next equally good peak outside our
// search window. Require variation in at least one of cadence or duration.
fn varied(cues: &[Interval]) -> bool {
    let gap = cues[1].0 - cues[0].0;
    let length = cues[0].1 - cues[0].0;
    cues.windows(2).any(|pair| {
        let (start, end) = pair[1];
        (start - pair[0].0 - gap).abs() > 2 * ERROR || (end - start - length).abs() > 2 * ERROR
    })
}

// An offset in only one scene cannot justify moving the whole movie. Look for
// consistent local offsets in all thirds, including the ends of each track.
fn consistent(track: &[Cue], anchors: &[Anchor], time: fn(&Anchor) -> i64) -> bool {
    let first = track.iter().map(|c| c.start_ms).min().unwrap() as i64;
    let last = track.iter().map(|c| c.start_ms).max().unwrap() as i64;
    let span = last - first;
    let start = time(&anchors[0]);
    let end = time(anchors.last().unwrap());
    if end - start < MIN_SPAN || start - first > span / 6 || last - end > span / 6 {
        return false;
    }
    // A long run without support can be an inserted scene or a late cut,
    // even if the remaining anchors give the same median in every third.
    let mut unmatched = vec![0; anchors.len() + 1];
    for cue in track {
        let t = cue.start_ms as i64;
        let next = anchors.partition_point(|m| time(m) < t);
        if next == anchors.len() || time(&anchors[next]) != t {
            unmatched[next] += 1;
            if unmatched[next] > (track.len() / 12).max(2) {
                return false;
            }
        }
    }
    let mut thirds = [Vec::new(), Vec::new(), Vec::new()];
    for anchor in anchors {
        let part = ((time(anchor) - first) as i128 * 3 / span as i128).min(2);
        thirds[part as usize].push(anchor.delta);
    }
    if thirds.iter().any(|v| v.len() < 2) {
        return false;
    }
    let mut medians = thirds.map(median);
    medians.sort_unstable();
    medians[2] - medians[0] <= 120
}

pub(crate) fn suggest(top: &[Cue], bottom: &[Cue]) -> Option<Suggestion> {
    if top.len().min(bottom.len()) < MIN_ANCHORS || top.len().max(bottom.len()) > 50_000 {
        return None;
    }
    let a = landmarks(top)?;
    let b = landmarks(bottom)?;
    let required = MIN_ANCHORS.max((top.len().max(bottom.len()) * 3).div_ceil(5));
    if a.len().min(b.len()) < required || !varied(&a) || !varied(&b) {
        return None;
    }
    let votes = support(&a, &b);
    let (index, &peak) = votes.iter().enumerate().max_by_key(|(_, n)| **n)?;
    if peak < required as i32 {
        return None;
    }

    // Refit from observations instead of using the edge of a voting plateau.
    let initial = matches(&a, &b, index as i64 - LIMIT);
    let shift_ms = median(initial.iter().map(|m| m.delta).collect());
    if !(350..=LIMIT).contains(&shift_ms.abs())
        || bottom.iter().any(|c| {
            c.start_ms.checked_add_signed(shift_ms).is_none()
                || c.end_ms.checked_add_signed(shift_ms).is_none()
        })
    {
        return None;
    }
    let fitted = matches(&a, &b, shift_ms);
    let anchors = fitted.len();
    if anchors < required || votes[LIMIT as usize] * 2 >= anchors as i32 {
        return None;
    }
    // A competing alignment with comparable support often indicates a
    // periodic pattern. Ignore the shoulders of the same peak.
    if votes
        .iter()
        .enumerate()
        .any(|(i, &n)| (i as i64 - LIMIT - shift_ms).abs() > 2 * ERROR && n * 4 >= anchors as i32 * 3)
    {
        return None;
    }
    if !consistent(top, &fitted, |m| m.top) || !consistent(bottom, &fitted, |m| m.bottom) {
        return None;
    }
    Some(Suggestion { shift_ms, anchors })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cue(start_ms: u64, duration: u64) -> Cue {
        Cue {
            start_ms,
            end_ms: start_ms + duration,
            text: "Hallo".into(),
        }
    }

    fn track(delay: u64) -> Vec<Cue> {
        [0, 5, 14, 22, 29, 39, 49, 56, 62, 70, 83, 91]
            .into_iter()
            .enumerate()
            .map(|(i, s)| cue(40_000 + delay + 1_000 * s, 1_000 + i as u64 * 142))
            .collect()
    }

    #[test]
    fn finds_signed_offset_in_both_directions_including_limits() {
        let top = track(0);
        for delay in [350, 2_500, 30_000] {
            let mut bottom = track(delay);
            bottom.reverse();
            for c in &mut bottom {
                c.text = "مرحبا".into();
            }
            assert_eq!(
                suggest(&top, &bottom),
                Some(Suggestion {
                    shift_ms: -(delay as i64),
                    anchors: 12
                })
            );
            assert_eq!(
                suggest(&bottom, &top),
                Some(Suggestion {
                    shift_ms: delay as i64,
                    anchors: 12
                })
            );
        }
        for delay in [0, 349, 30_001, 90_000] {
            assert!(suggest(&top, &track(delay)).is_none());
        }
    }

    #[test]
    fn tolerates_missing_split_and_jittered_cues() {
        let top = track(0);
        let mut bottom = track(1_723);
        bottom[2].start_ms += 80;
        bottom[3].end_ms -= 90;
        let split = bottom[5].clone();
        bottom[5].end_ms = split.start_ms + 900;
        bottom[8] = cue(split.start_ms + 900, split.end_ms - split.start_ms - 900);
        assert_eq!(
            suggest(&top, &bottom),
            Some(Suggestion {
                shift_ms: -1_723,
                anchors: 10
            })
        );
    }

    #[test]
    fn refuses_sparse_periodic_or_duplicate_timing() {
        assert!(suggest(&track(0)[..7], &track(4000)[..7]).is_none());
        assert!(suggest(&track(0)[..8], &track(4000)[..8]).is_none());
        for period in [5_000, 40_000] {
            let beats = |delay: u64| {
                (0..20)
                    .map(|i| cue(i * period + delay, 1_000))
                    .collect::<Vec<_>>()
            };
            assert!(suggest(&beats(0), &beats(2400)).is_none());
        }
        let dense = vec![cue(1000, 2000); 50_000];
        assert!(suggest(&dense, &dense).is_none());
    }

    #[test]
    fn refuses_two_competing_peaks_even_with_varied_cadence() {
        let repeats = |delay: u64| {
            (0..24)
                .map(|i| cue(i * 5000 + (i % 2) * 1000 + delay, 1800))
                .collect::<Vec<_>>()
        };
        assert!(suggest(&repeats(0), &repeats(2_000)).is_none());
    }

    #[test]
    fn rejects_drift_scene_changes_and_partial_timeline() {
        let top = track(0);
        let mut drift = track(2_000);
        for (i, c) in drift.iter_mut().enumerate() {
            c.start_ms += 25 * i as u64;
            c.end_ms += 25 * i as u64;
        }
        assert!(suggest(&top, &drift).is_none());
        let mut cut = track(2_000);
        cut[8..].clone_from_slice(&track(6_000)[8..]);
        assert!(suggest(&top, &cut).is_none());
        let mut missing = track(2_000);
        missing.drain(5..9);
        assert!(suggest(&top, &missing).is_none());
        let mut later = track(2_000);
        later.push(cue(300_000, 1_000));
        assert!(suggest(&top, &later).is_none());
    }

    #[test]
    fn refuses_a_late_cut_even_with_high_overall_agreement() {
        let top = [0, 120_000, 240_000]
            .into_iter()
            .flat_map(track)
            .collect::<Vec<_>>();
        let mut bottom = top.clone();
        for (i, c) in bottom.iter_mut().enumerate() {
            let delay = if i < 32 { 2_500 } else { 6_000 };
            c.start_ms += delay;
            c.end_ms += delay;
        }
        assert!(suggest(&top, &bottom).is_none());
    }

    #[test]
    fn refuses_if_any_cue_would_be_clipped_or_overflow() {
        let mut later = track(2_000);
        later.push(cue(0, 100));
        assert!(suggest(&track(0), &later).is_none());
        let mut earlier = track(0);
        earlier.push(cue(u64::MAX - 500, 500));
        assert!(suggest(&track(2_000), &earlier).is_none());
    }
}
