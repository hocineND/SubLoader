//! A manual link owns a closed group of cues in both files. Only the open
//! gaps between groups are candidates for inferred timing. In particular,
//! the optional embedding service is never given a manually linked cue.
use super::{links::Link, Cue};
use std::{collections::HashMap, ops::Range};

const LIMIT: u64 = 3_600_000_000;
const INVALID: &str =
    "Check manual matches. Select consecutive cues in both tracks, in dialogue order.";

struct Gap {
    main: Range<usize>,
    other: Range<usize>,
    after_split: bool,
}

fn range(indices: &[usize], length: usize) -> Result<Range<usize>, String> {
    let &start = indices.first().ok_or(INVALID)?;
    if start >= length
        || indices.len() > length - start
        || !indices.iter().copied().eq(start..start + indices.len())
    {
        return Err(INVALID.into());
    }
    Ok(start..start + indices.len())
}

// Equal groups can use the individual reference boundaries. For a different
// segmentation, project the original speech and pauses onto the full span.
// Never concatenate dialogue, fill a gap with copied text, or drop a line.
fn place(group: &mut [Cue], reference: &[Cue]) {
    if group.len() == reference.len() {
        for (c, r) in group.iter_mut().zip(reference) {
            (c.start_ms, c.end_ms) = (r.start_ms, r.end_ms);
        }
        return;
    }
    let span = |track: &[Cue]| {
        let start = track[0].start_ms;
        (start, track.iter().map(|c| c.end_ms).max().unwrap() - start)
    };
    let (a, width) = span(group);
    let (b, target) = span(reference);
    // Each operand is below LIMIT. Their product plus the rounding term fits u64.
    let map = |t: u64| b + ((t - a) * target + width / 2) / width;
    for c in group {
        (c.start_ms, c.end_ms) = (map(c.start_ms), map(c.end_ms));
    }
}

// One anchor fixes delay. Two surrounding starts define a local slope. At
// the outer edges extrapolate only a plausible speed, never an abrupt cut.
fn project(gap: &Gap, input: &[Cue], out: &mut [Cue], outer_rate: f64) -> Result<(), String> {
    let left = gap.main.start.checked_sub(1);
    let right = (gap.main.end < input.len()).then_some(gap.main.end);
    let i = left.or(right).ok_or(INVALID)?;
    let (mut x, mut y) = (input[i].start_ms, out[i].start_ms);
    // A group with a different segmentation may have absorbed several
    // reference intervals. Continue from its end if the next cue is clear.
    if gap.after_split
        && input[i].end_ms <= input[gap.main.start].start_ms
        && right.is_none_or(|j| out[i].end_ms < out[j].start_ms)
    {
        x = input[i].end_ms;
        y = out[i].end_ms;
    }
    let rate = if let (Some(_), Some(j)) = (left, right) {
        if input[j].start_ms <= x || out[j].start_ms <= y {
            return Err("Manual anchors need distinct, increasing starts around a gap.".into());
        }
        (out[j].start_ms - y) as f64 / (input[j].start_ms - x) as f64
    } else {
        outer_rate
    };
    let map = |t: u64| (y as f64 + (t as f64 - x as f64) * rate).round() as u64;
    for c in &mut out[gap.main.clone()] {
        (c.start_ms, c.end_ms) = (map(c.start_ms), map(c.end_ms));
    }
    Ok(())
}

// Use only dialogue and explicitly linked cues as timing evidence. Put the
// skipped sound descriptions back on their own intervals using the same
// projection as unlinked dialogue between confirmed anchors.
pub(super) fn dialogue_fit(
    source: &[Cue],
    reference: &[Cue],
    main: &[usize],
    other: &[usize],
    mut links: Vec<Link>,
    fit: impl FnOnce(&[Cue], &[Cue], &[Link]) -> Result<(Vec<Cue>, String), String>,
) -> Result<(Vec<Cue>, String), String> {
    if main.is_empty() || other.is_empty() {
        return Err(
            "No dialogue to match. Check SDH detection or turn off dialogue-only sync.".into(),
        );
    }
    for link in &mut links {
        for (indices, kept) in [(&mut link.main, main), (&mut link.other, other)] {
            for i in indices {
                *i = kept.binary_search(i).map_err(|_| INVALID)?;
            }
        }
    }
    let subset = |track: &[Cue], indices: &[usize]| {
        indices
            .iter()
            .map(|&i| track[i].clone())
            .collect::<Vec<_>>()
    };
    let (corrected, summary) = fit(&subset(reference, other), &subset(source, main), &links)?;
    if corrected.len() != main.len() {
        return Err(INVALID.into());
    }
    let mut out = source.to_vec();
    let mut start = 0;
    for (&i, c) in main.iter().zip(corrected) {
        out[i] = c;
        if i > start {
            project(
                &Gap {
                    main: start..i,
                    other: 0..0,
                    after_split: false,
                },
                source,
                &mut out,
                1.,
            )?;
        }
        start = i + 1;
    }
    if start < out.len() {
        project(
            &Gap {
                main: start..out.len(),
                other: 0..0,
                after_split: false,
            },
            source,
            &mut out,
            1.,
        )?;
    }
    if out
        .iter()
        .any(|c| c.start_ms >= c.end_ms || c.end_ms >= LIMIT)
        || out.windows(2).any(|p| p[0].start_ms > p[1].start_ms)
    {
        return Err(
            "The correction would invalidate or reorder a sound cue. Check the nearest matches."
                .into(),
        );
    }
    Ok((
        out,
        format!(
            "{summary} · SDH preserved · {} non-dialogue cues excluded from matching",
            source.len() - main.len() + reference.len() - other.len()
        ),
    ))
}

fn near(reference: &[Cue], source: &[Cue]) -> usize {
    let (mut j, mut count) = (0, 0);
    for c in source {
        while j < reference.len() && reference[j].start_ms < c.start_ms.saturating_sub(500) {
            j += 1;
        }
        if reference
            .get(j)
            .is_some_and(|r| r.start_ms.abs_diff(c.start_ms) <= 500)
        {
            count += 1;
            j += 1;
        }
    }
    count
}

// A confirmed expression is an episode-local hint, not a global translation.
// Ignore competing meanings, repeated candidates in a gap and brief replies.
fn phrase(c: &Cue) -> String {
    c.text
        .chars()
        .filter(|ch| ch.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}
fn unique(track: &[Cue]) -> HashMap<String, Option<usize>> {
    let mut index = HashMap::new();
    for (i, c) in track.iter().enumerate() {
        index
            .entry(phrase(c))
            .and_modify(|v| *v = None)
            .or_insert(Some(i));
    }
    index
}

type Phrases = HashMap<String, Option<String>>;
fn reuse(phrases: &Phrases, reference: &[Cue], out: &mut [Cue]) -> usize {
    if phrases.is_empty() || reference.is_empty() {
        return 0;
    }
    let targets = unique(reference);
    let lines = unique(out);
    let mut count = 0;
    for i in 0..out.len() {
        let key = phrase(&out[i]);
        if lines[&key] != Some(i) {
            continue;
        }
        let Some(Some(target)) = phrases.get(&key) else {
            continue;
        };
        let Some(&Some(j)) = targets.get(target) else {
            continue;
        };
        let r = &reference[j];
        // Do not jump to the same words in a different scene, create an
        // overlap, or reuse one interval for two non-overlapping lines.
        if r.start_ms.abs_diff(out[i].start_ms) <= 1500
            && (i == 0 || out[i - 1].end_ms <= r.start_ms)
            && out.get(i + 1).is_none_or(|next| r.end_ms <= next.start_ms)
            && (out[i].start_ms, out[i].end_ms) != (r.start_ms, r.end_ms)
        {
            (out[i].start_ms, out[i].end_ms) = (r.start_ms, r.end_ms);
            count += 1;
        }
    }
    count
}

fn seed(
    reference: &[Cue],
    source: &[Cue],
    links: &[Link],
    out: &mut [Cue],
) -> Result<(Vec<Gap>, Phrases), String> {
    let mut ordered: Vec<_> = links.iter().collect();
    ordered.sort_by_key(|link| link.main.first().copied());
    let mut phrases = Phrases::new();
    let mut gaps = vec![];
    let (mut a, mut b) = (0, 0);
    let mut after_split = false;
    for link in &ordered {
        let main = range(&link.main, source.len())?;
        let other = range(&link.other, reference.len())?;
        if a > main.start || b > other.start {
            return Err(INVALID.into());
        }
        if a < main.start {
            gaps.push(Gap {
                main: a..main.start,
                other: b..other.start,
                after_split,
            });
        }
        (a, b) = (main.end, other.end);
        after_split = main.len() != other.len();
        if main.len() == 1 && other.len() == 1 {
            let from = phrase(&source[main.start]);
            let to = phrase(&reference[other.start]);
            if from.chars().count() >= 5 && to.chars().count() >= 5 {
                phrases
                    .entry(from)
                    .and_modify(|p| {
                        if p.as_ref() != Some(&to) {
                            *p = None;
                        }
                    })
                    .or_insert(Some(to));
            }
        }
        place(&mut out[main], &reference[other]);
    }
    if a < source.len() {
        gaps.push(Gap {
            main: a..source.len(),
            other: b..reference.len(),
            after_split,
        });
    }

    let first = ordered[0].main[0];
    let last = ordered.last().unwrap().main[0];
    let dx = source[last].start_ms - source[first].start_ms;
    let dy = out[last].start_ms - out[first].start_ms;
    let rate = if dx == 0 { 1. } else { dy as f64 / dx as f64 };
    let outer = if (0.85..=1.18).contains(&rate) {
        rate
    } else {
        1.
    };
    for gap in &gaps {
        project(gap, source, out, outer)?;
    }

    gaps.sort_by_key(|g| std::cmp::Reverse(g.main.len().min(g.other.len())));
    Ok((gaps, phrases))
}

fn refine(
    reference: &[Cue],
    source: &[Cue],
    gaps: &[Gap],
    phrases: &Phrases,
    out: &mut [Cue],
    ai: bool,
    cuts: bool,
) -> Vec<String> {
    let mut learned = 0;
    let mut methods = Vec::new();
    // Bound the optional local model to one unresolved gap and one sample
    // budget per preview, even if a document contains thousands of links.
    let mut may_use_ai = ai;
    let mode = if cuts { "adaptive" } else { "auto" };
    for gap in gaps {
        let r = &reference[gap.other.clone()];
        let s = &source[gap.main.clone()];
        let overlap = s.len().min(r.len());
        let mut reused = reuse(phrases, r, &mut out[gap.main.clone()]);
        let matched = near(r, &out[gap.main.clone()]);
        if overlap >= 2 && matched * 5 < overlap * 4 {
            // The existing cascade checks rhythm, dictionary and finally the
            // opted-in model. A failed fallback leaves manual timing usable.
            let attempt =
                |allow_ai| crate::time_fit::cascade(r, s, mode, "", "", "", allow_ai, false);
            let result = attempt(false).or_else(|error| {
                if std::mem::take(&mut may_use_ai) {
                    attempt(true)
                        .inspect_err(|_| methods.push("Local fallback inconclusive".to_owned()))
                } else {
                    Err(error)
                }
            });
            if let Ok(candidate) = result {
                let left = gap.main.start.checked_sub(1).map(|i| out[i].start_ms);
                let right = out.get(gap.main.end).map(|c| c.start_ms);
                if candidate.cues.len() == s.len()
                    && near(r, &candidate.cues) > matched
                    && left.is_none_or(|t| t <= candidate.cues[0].start_ms)
                    && right.is_none_or(|t| candidate.cues[s.len() - 1].start_ms <= t)
                {
                    out[gap.main.clone()].clone_from_slice(&candidate.cues);
                    reused = reuse(phrases, r, &mut out[gap.main.clone()]);
                    let name = candidate
                        .note
                        .split(" · ")
                        .next()
                        .unwrap_or("Timing")
                        .to_owned();
                    if !methods.contains(&name) {
                        methods.push(name);
                    }
                }
            }
        }
        learned += reused;
    }
    if learned > 0 {
        let noun = if learned == 1 { "phrase" } else { "phrases" };
        methods.push(format!("{learned} repeated {noun}"));
    }
    methods
}

pub(super) fn fit(
    reference: &[Cue],
    source: &[Cue],
    links: &[Link],
    ai: bool,
    ends: bool,
    cuts: bool,
) -> Result<(Vec<Cue>, String), String> {
    for track in [reference, source] {
        if track
            .iter()
            .any(|c| c.start_ms >= c.end_ms || c.end_ms >= LIMIT)
            || track.windows(2).any(|p| p[0].start_ms > p[1].start_ms)
        {
            return Err("Check both tracks for invalid or unsorted cue times.".into());
        }
    }
    if links.is_empty() {
        return Err("Match a pair first.".into());
    }
    let mut out = source.to_vec();
    let (gaps, phrases) = seed(reference, source, links, &mut out)?;
    let mut summary = if links.len() == 1 {
        "1 manual match".to_string()
    } else {
        format!("{} manual matches", links.len())
    };
    for method in refine(reference, source, &gaps, &phrases, &mut out, ai, cuts) {
        summary += &format!(" · {method}");
    }
    if ends && !gaps.is_empty() {
        // Recurring ends can use evidence from the whole episode, but
        // explicit user links always own their complete reference interval.
        let previous: Vec<_> = out.iter().map(|c| c.end_ms).collect();
        crate::endings::adjust(reference, &mut out);
        for link in links {
            for &i in &link.main {
                out[i].end_ms = previous[i];
            }
        }
    }
    for (i, c) in out.iter().enumerate() {
        if c.start_ms >= c.end_ms || c.end_ms >= LIMIT || i > 0 && out[i - 1].start_ms > c.start_ms
        {
            return Err(format!("Correction would erase, reorder or invalidate cue {}. Check the nearest manual matches.", i + 1));
        }
    }
    summary += &format!(" · {} starts within 500 ms", near(reference, &out));
    Ok((out, summary))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn line(start_ms: u64, end_ms: u64, text: &str) -> Cue {
        Cue {
            start_ms,
            end_ms,
            text: text.into(),
        }
    }
    fn track(starts: &[u64]) -> Vec<Cue> {
        starts.iter().map(|&s| line(s, s + 600, "…")).collect()
    }
    fn pair(main: &[usize], other: &[usize]) -> Link {
        Link {
            shared_reference: false,
            main: main.to_vec(),
            other: other.to_vec(),
            before: None,
        }
    }
    fn starts(track: &[Cue]) -> Vec<u64> {
        track.iter().map(|c| c.start_ms).collect()
    }
    #[test]
    fn one_anchor_preserves_unmatched_lines_and_corrects_delay() {
        let src = vec![
            line(1000, 1570, "<i>Vorher</i>"),
            line(3100, 3970, "Warte kurz."),
            line(5100, 6100, "Nachher\nNoch etwas."),
        ];
        let reference = vec![line(4200, 5450, "انتظر لحظة")];
        let saved = reference.clone();
        let (out, _) = fit(&reference, &src, &[pair(&[1], &[0])], false, true, false).unwrap();
        assert_eq!(starts(&out), [2100, 4200, 6200]);
        assert_eq!(out[1].end_ms, 5450);
        assert!(out.iter().zip(&src).all(|(a, b)| a.text == b.text));
        assert_eq!(reference, saved);
        assert_eq!(starts(&src), [1000, 3100, 5100]);
    }

    #[test]
    fn interpolates_separately_between_unsorted_manual_links() {
        let src = track(&[1000, 3000, 5000, 7000, 9000]);
        let r = track(&[2000, 6000, 12000]);
        let links = [pair(&[4], &[2]), pair(&[0], &[0]), pair(&[2], &[1])];
        let (out, _) = fit(&r, &src, &links, false, false, true).unwrap();
        assert_eq!(starts(&out), [2000, 4000, 6000, 9000, 12000]);
        assert_eq!(fit(&r, &out, &links, false, false, true).unwrap().0, out);
    }

    #[test]
    fn split_groups_preserve_speech_boundaries_and_original_text() {
        let src = vec![
            line(0, 1000, "a"),
            line(1200, 2400, "b"),
            line(2800, 3500, "c"),
        ];
        let r = vec![
            line(300, 900, "1"),
            line(1200, 1600, "2"),
            line(1800, 3000, "3"),
        ];
        let (out, _) = fit(
            &r,
            &src,
            &[pair(&[0], &[0, 1]), pair(&[1, 2], &[2])],
            false,
            true,
            false,
        )
        .unwrap();
        assert_eq!(
            out,
            [
                line(300, 1600, "a"),
                line(1800, 2426, "b"),
                line(2635, 3000, "c")
            ]
        );
        let (out, _) = fit(
            &r,
            &src[..2],
            &[pair(&[0, 1], &[0, 1, 2])],
            false,
            true,
            false,
        )
        .unwrap();
        assert_eq!(out, [line(300, 1425, "a"), line(1650, 3000, "b")]);
        let (out, _) = fit(
            &r,
            &src,
            &[pair(&[0, 1, 2], &[0, 1, 2])],
            false,
            true,
            false,
        )
        .unwrap();
        assert_eq!(starts(&out), starts(&r));
        assert!(out.iter().zip(&r).all(|(s, t)| s.end_ms == t.end_ms));
    }

    #[test]
    fn one_confirmed_phrase_helps_a_nearby_repeat_only_when_unique() {
        let src = vec![
            line(1000, 1600, "Warte kurz."),
            line(3000, 3800, "WARTE kurz!"),
        ];
        let mut r = vec![
            line(1400, 2000, "انتظر لحظة"),
            line(4120, 4870, "انتظر لحظة!"),
        ];
        let links = [pair(&[0], &[0])];
        let (out, note) = fit(&r, &src, &links, false, true, false).unwrap();
        assert_eq!(out[1], line(4120, 4870, "WARTE kurz!"));
        assert!(note.contains("repeated"));
        r.push(line(5300, 5900, "انتظر لحظة"));
        let (out, _) = fit(&r, &src, &links, false, false, false).unwrap();
        assert_eq!(out[1].start_ms, 3400);
    }

    #[test]
    fn a_cut_can_use_the_dictionary_without_displacing_a_manual_pair() {
        let src = vec![
            line(1000, 1800, "Warte kurz."),
            line(5000, 5800, "Berlin 500"),
            line(8000, 8800, "Paris 327"),
            line(11000, 11800, "Flughafen 933"),
            line(14000, 14800, "London 740"),
        ];
        let r = vec![
            line(2000, 2620, "انتظر لحظة"),
            line(10500, 11300, "برلين ٥٠٠"),
            line(13500, 14300, "باريس ٣٢٧"),
            line(16500, 17300, "المطار ٩٣٣"),
            line(19500, 20300, "لندن ٧٤٠"),
        ];
        let (out, note) = fit(&r, &src, &[pair(&[0], &[0])], false, true, true).unwrap();
        assert!(note.contains("Dictionary"));
        assert_eq!(starts(&out), starts(&r));
        assert_eq!(out[0], line(2000, 2620, "Warte kurz."));
    }

    #[test]
    fn bad_links_or_impossible_corrections_never_erase_a_cue() {
        let t = track(&[1000, 4000, 7000]);
        for links in [
            vec![],
            vec![pair(&[], &[1])],
            vec![pair(&[0, 2], &[1])],
            vec![pair(&[usize::MAX], &[0])],
            vec![pair(&[0], &[0]), pair(&[1], &[0])],
            vec![pair(&[0], &[1]), pair(&[1], &[0])],
            vec![pair(&[0, 1], &[0]), pair(&[1], &[1])],
            vec![pair(&[2], &[0])],
        ] {
            assert!(fit(&t, &t, &links, false, false, false).is_err());
        }
        let tiny = [line(20, 21, "too short")];
        assert!(fit(&tiny, &t, &[pair(&[0, 1, 2], &[0])], false, true, false).is_err());
        let mut reversed = t.clone();
        reversed.reverse();
        assert!(fit(&reversed, &t, &[pair(&[0], &[0])], false, true, false).is_err());
    }
}
