//! Conservative bilingual timing. Use local, translated dialogue only on explicit request.
use crate::{
    subtitle_sync::{self, Estimate},
    subtitle_text::Cue,
};
use std::collections::HashMap;

fn normalized(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}
fn groups(cues: &[Cue]) -> Vec<(String, usize, usize)> {
    let words: Vec<_> = cues.iter().map(|c| normalized(&c.text)).collect();
    let mut out = vec![];
    for i in 0..words.len() {
        let mut key = String::new();
        for j in i..(i + 2).min(words.len()) {
            if words[j].is_empty() || (j > i && cues[j].start_ms.saturating_sub(cues[i].end_ms) > 1500) {
                break;
            }
            key.push_str(&words[j]);
            if key.chars().count() >= 8 {
                out.push((key.clone(), i, j))
            }
        }
    }
    out
}

// Anchor a split or joined passage only once. Repeated lines cannot identify a scene.
fn dialogue(a: &[Cue], b: &[Cue]) -> Vec<(usize, usize)> {
    let mut index = HashMap::new();
    for (k, i, j) in groups(b) {
        index.entry(k).and_modify(|v| *v = None).or_insert(Some((i, j)));
    }
    let src = groups(a);
    let mut counts = HashMap::new();
    for (k, _, _) in &src {
        *counts.entry(k).or_insert(0usize) += 1;
    }
    let (mut x, mut y) = (0, 0);
    let mut pairs = vec![];
    for (k, i, j) in &src {
        if *i < x || counts[k] != 1 {
            continue;
        }
        if let Some(Some((u, v))) = index.get(k) {
            if *u < y || a[*i].start_ms.abs_diff(b[*u].start_ms) > 60_000 {
                continue;
            }
            let left = a[*j].end_ms.saturating_sub(a[*i].start_ms);
            let right = b[*v].end_ms.saturating_sub(b[*u].start_ms);
            if left.abs_diff(right) > 1500 {
                continue;
            }
            pairs.push((*i, *u));
            x = *j + 1;
            y = *v + 1;
        }
    }
    pairs
}

pub struct Fit {
    pub corrected: Vec<Cue>,
    pub estimate: Estimate,
}
pub fn estimate(top: &[Cue], bottom: &[Cue], reference: Option<&[Cue]>) -> Result<Fit, String> {
    if top.len().min(bottom.len()) < 8 || top.len().max(bottom.len()) > 50_000 {
        return Err("Need 8–50,000 cues per track.".into());
    }
    let pairs = if let Some(r) = reference {
        if top.len() != r.len()
            || top
                .iter()
                .zip(r)
                .any(|(a, b)| a.start_ms != b.start_ms || a.end_ms != b.end_ms)
        {
            return Err("Use a translation of the top track with unchanged timings.".into());
        }
        dialogue(r, bottom)
    } else {
        // Without translated text, accept only a shared sequence of cue intervals.
        if top.len() != bottom.len() {
            return Err("Different cue counts.".into());
        }
        (0..top.len()).map(|i| (i, i)).collect()
    };
    fit(top, bottom, pairs, reference.is_some())
}
pub(super) fn fit(
    top: &[Cue],
    bottom: &[Cue],
    pairs: Vec<(usize, usize)>,
    dialogue: bool,
) -> Result<Fit, String> {
    let n = pairs.len();
    if n < 8 || n * 4 < top.len().max(bottom.len()) {
        return Err(format!(
            "Only {n} reliable anchors. Check missing dialogue or another edition."
        ));
    }
    let mut source = bottom.to_vec();
    for c in &mut source {
        c.text.clear();
    }
    let mut target = vec![];
    for &(i, j) in &pairs {
        let id = format!("anchor-{i}");
        source[j].text = id.clone();
        target.push(Cue {
            text: id,
            ..top[i].clone()
        });
    }
    let first = pairs[0].0;
    let last = pairs[n - 1].0;
    if first > top.len() / 5 || last < top.len() * 4 / 5 {
        return Err("Matches do not span the full track.".into());
    }
    if dialogue
        && !pairs.iter().any(|&(i, j)| {
            (top.len() / 3..=top.len() * 2 / 3).contains(&i)
                && (bottom.len() / 3..=bottom.len() * 2 / 3).contains(&j)
        })
    {
        return Err("Missing middle-scene evidence. Check for different cuts.".into());
    }
    let delta = |(i, j): (usize, usize)| top[i].start_ms as f64 - bottom[j].start_ms as f64;
    let jump = pairs.windows(2).any(|w| {
        let elapsed = bottom[w[1].1].start_ms.saturating_sub(bottom[w[0].1].start_ms);
        (delta(w[1]) - delta(w[0])).abs() > 700. + elapsed as f64 * 0.06
    });
    if jump {
        return Err(
            "Abrupt timing change. Check for an inserted or missing scene before adjusting.".into(),
        );
    }
    let (mut corrected, estimate) = subtitle_sync::synchronize(&source, &target, true)
        .or_else(|_| subtitle_sync::synchronize(&source, &target, false))?;
    if estimate.anchors * 10 < n * 9 || estimate.residual_ms > 160. {
        return Err("Inconsistent timing across scenes. Keep the original timestamps.".into());
    }
    if !dialogue {
        let good = pairs
            .iter()
            .filter(|&&(i, j)| {
                corrected[j].start_ms.abs_diff(top[i].start_ms) <= 200
                    && corrected[j].end_ms.abs_diff(top[i].end_ms) <= 250
            })
            .count();
        let span = bottom.last().unwrap().start_ms.saturating_sub(bottom[0].start_ms);
        if good * 10 < n * 9
            || (estimate.scale - 1.).abs() * (span as f64) < 500.
            || (estimate.scale - 1.).abs() > 0.05
        {
            return Err("No reliable gradual drift.".into());
        }
        let mut gaps = bottom
            .windows(2)
            .map(|w| w[1].start_ms.saturating_sub(w[0].start_ms) / 200)
            .collect::<Vec<_>>();
        gaps.sort_unstable();
        gaps.dedup();
        if gaps.len() < 4 {
            return Err("Repeated cadence.".into());
        }
    }
    for (c, original) in corrected.iter_mut().zip(bottom) {
        c.text.clone_from(&original.text);
    }
    Ok(Fit { corrected, estimate })
}
#[cfg(test)]
mod tests {
    use super::*;
    pub(super) fn sample() -> Vec<Cue> {
        (0..18)
            .map(|i| {
                let t = 5000 + i * 12000 + (i * i % 11) * 450;
                Cue {
                    start_ms: t,
                    end_ms: t + 1500,
                    text: format!("Unique phrase {i}"),
                }
            })
            .collect()
    }
    #[test]
    fn distinguishes_drift_from_cut() {
        let top = sample();
        let mut b = top.clone();
        for c in &mut b {
            c.start_ms = c.start_ms * 101 / 100;
            c.end_ms = c.end_ms * 101 / 100;
        }
        assert_eq!(estimate(&top, &b, None).unwrap().corrected, top);
        for c in &mut b[9..] {
            c.start_ms += 6000;
            c.end_ms += 6000;
        }
        assert!(estimate(&top, &b, None).err().unwrap().contains("Abrupt"));
    }
    #[test]
    fn translation_handles_split_preserves_original() {
        let mut top = sample();
        let translated = top.clone();
        for c in &mut top {
            c.text = "Original".into()
        }
        let mut b = translated.clone();
        let mut extra = b[4].clone();
        extra.text = "phrase 4".into();
        extra.start_ms += 700;
        b[4].text = "Unique".into();
        b[4].end_ms -= 800;
        b.insert(5, extra);
        for c in &mut b {
            c.start_ms += 2000;
            c.end_ms += 2000;
        }
        let fit = estimate(&top, &b, Some(&translated)).unwrap();
        assert_eq!(fit.corrected[5].text, "phrase 4");
        assert_eq!(fit.corrected[4].start_ms, top[4].start_ms);
        assert!(estimate(&top, &b, Some(&b)).is_err());
    }
}

#[test]
fn arabic_split_with_repeated_replies_and_missing_line() {
    let mut translated = tests::sample();
    for (i, c) in translated.iter_mut().enumerate() {
        c.text = format!("العبارة المميزة رقم {i}");
    }
    translated[1].text = "نعم".into();
    translated[15].text = "نعم".into();
    translated[5].text = "انتظر هنا. سأحضر المفتاح.".into();
    let mut top = translated.clone();
    for c in &mut top {
        c.text = "Deutscher Originaltext".into();
    }
    let mut bottom = translated.clone();
    bottom.remove(12);
    let mut second = bottom[5].clone();
    second.start_ms += 700;
    second.text = "سأحضر المفتاح.".into();
    bottom[5].end_ms -= 800;
    bottom[5].text = "انتظر هنا.".into();
    bottom.insert(6, second);
    for c in &mut bottom {
        c.start_ms += 2500;
        c.end_ms += 2500;
    }
    let fit = estimate(&top, &bottom, Some(&translated)).unwrap();
    assert_eq!(fit.corrected[5].start_ms, top[5].start_ms);
    assert_eq!(fit.corrected[6].text, "سأحضر المفتاح.");
    for c in &mut bottom {
        c.text = "نعم".into();
    }
    assert!(estimate(&top, &bottom, Some(&translated)).is_err());
}

#[test]
fn no_correction_without_middle_scene_evidence() {
    let top = tests::sample();
    let pairs = (0..top.len())
        .filter(|i| !(6..=12).contains(i))
        .map(|i| (i, i))
        .collect();
    assert!(fit(&top, &top, pairs, true).err().unwrap().contains("middle"));
}
