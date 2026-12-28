//! Multilingual anchors are hints only. Reuse the timeline checks before offering any changes.
use crate::{
    extension_worker::Cancel,
    matching::{self, Fit},
    neural::{Local, Progress, MATCH},
    subtitle_text::Cue,
};
use std::collections::HashMap;
use std::sync::atomic::Ordering;

struct Passage {
    first: usize,
    last: usize,
    start: u64,
    end: u64,
    vector: Vec<f32>,
}
fn passages(
    cues: &[Cue],
    max_lines: usize,
    encode: impl FnOnce(&[String]) -> Result<Vec<Vec<f32>>, String>,
) -> Result<Vec<Passage>, String> {
    if !(8..=5000).contains(&cues.len())
        || cues.iter().any(|c| c.text.len() > 4096)
        || cues.windows(2).any(|p| p[0].start_ms > p[1].start_ms)
    {
        return Err(
            "Choose sorted tracks with 8–5,000 cues and at most 4,096 bytes per cue.".into(),
        );
    }
    let mut groups = Vec::new();
    let mut counts = HashMap::new();
    for (i, c) in cues.iter().enumerate() {
        let mut text = String::new();
        for j in i..(i + max_lines).min(cues.len()) {
            if j > i && cues[j].start_ms.saturating_sub(c.end_ms) > 1500 {
                break;
            }
            if j > i {
                text.push(' ');
            }
            text.push_str(cues[j].text.trim());
            let key = text
                .chars()
                .filter(|x| x.is_alphanumeric())
                .flat_map(char::to_lowercase)
                .collect::<String>();
            if key.chars().count() < 6 {
                continue;
            }
            *counts.entry(key.clone()).or_insert(0usize) += 1;
            groups.push((i, j, text.clone(), key));
        }
    }
    let mut texts = vec![];
    let mut result = vec![];
    for (first, last, text, key) in groups {
        if counts[&key] != 1 {
            continue;
        }
        texts.push(text);
        result.push(Passage {
            first,
            last,
            start: cues[first].start_ms,
            end: cues[last].end_ms,
            vector: Vec::new(),
        });
    }
    if result.len() < 8 {
        return Err("Too few unique passages for dialogue comparison.".into());
    }
    let vectors = encode(&texts)?;
    if vectors.len() != result.len() {
        return Err("Missing passage embeddings".into());
    }
    for (p, v) in result.iter_mut().zip(vectors) {
        p.vector = v;
    }
    Ok(result)
}
fn cosine(a: &Passage, b: &Passage) -> f32 {
    a.vector.iter().zip(&b.vector).map(|(x, y)| x * y).sum()
}
fn similarity(a: &Passage, b: &Passage) -> Option<f32> {
    let delta = a.start.abs_diff(b.start);
    let duration = a
        .end
        .saturating_sub(a.start)
        .abs_diff(b.end.saturating_sub(b.start));
    if delta > 60000 || duration > 1800 {
        return None;
    }
    let sim = cosine(a, b);
    if sim < 0.73 {
        return None;
    }
    Some(sim - 0.025 * (delta as f32 / 60000.) - 0.04 * (duration as f32 / 1800.))
}
fn anchor_indices(
    a: &[Passage],
    b: &[Passage],
    cancel: &Cancel,
) -> Result<Vec<(usize, usize)>, String> {
    let mut options = vec![];
    for (i, x) in a.iter().enumerate() {
        if cancel.load(Ordering::Acquire) {
            return Err("Cancelled".into());
        }
        let start = b.partition_point(|p| p.start < x.start.saturating_sub(60000));
        let end = b.partition_point(|p| p.start <= x.start.saturating_add(60000));
        if end - start > 180 {
            continue;
        }
        let mut hits = Vec::new();
        for (k, y) in b[start..end].iter().enumerate() {
            if let Some(score) = similarity(x, y) {
                hits.push((start + k, score))
            }
        }
        let Some(&(j, best)) = hits.iter().max_by(|a, b| a.1.total_cmp(&b.1)) else {
            continue;
        };
        let y = &b[j];
        // Competing non-overlapping passages cannot establish a unique scene.
        if hits
            .iter()
            .any(|&(k, s)| (b[k].last < y.first || b[k].first > y.last) && best - s < 0.045)
        {
            continue;
        }
        options.push((i, j, best));
    }
    // Highest-scoring non-overlapping chain. Reward consistent offsets in nearby dialogue.
    let mut chain: Vec<(f32, Option<usize>)> = Vec::new();
    for (n, &(i, j, score)) in options.iter().enumerate() {
        if cancel.load(Ordering::Acquire) {
            return Err("Cancelled".into());
        }
        let mut prior = (0., None);
        for (k, &(u, v, _)) in options[..n].iter().enumerate() {
            if a[u].last >= a[i].first || b[v].last >= b[j].first {
                continue;
            }
            let left = a[i].start - a[u].start;
            let right = b[j].start - b[v].start;
            let bonus = if left < 20000 && left.abs_diff(right) < 500 {
                0.12
            } else {
                0.
            };
            let value = chain[k].0 + bonus;
            if value > prior.0 {
                prior = (value, Some(k))
            }
        }
        chain.push((prior.0 + score, prior.1));
    }
    let mut cursor = chain
        .iter()
        .enumerate()
        .max_by(|(_, x), (_, y)| x.0.total_cmp(&y.0))
        .map(|(i, _)| i);
    let mut result = vec![];
    while let Some(k) = cursor {
        let (i, j, _) = options[k];
        result.push((i, j));
        cursor = chain[k].1;
    }
    result.reverse();
    Ok(result)
}

fn anchors(a: &[Passage], b: &[Passage], cancel: &Cancel) -> Result<Vec<(usize, usize)>, String> {
    Ok(anchor_indices(a, b, cancel)?
        .into_iter()
        .map(|(i, j)| (a[i].first, b[j].first))
        .collect())
}

// A review pin ties one complete cue to one other cue. Never pin the
// beginning of a split passage, which would force an incorrect boundary.
pub(crate) fn review_pins(
    timing: &[Cue],
    wording: &[Cue],
    progress: &Progress,
    cancel: &Cancel,
) -> Result<Vec<(usize, usize)>, String> {
    let local = Local::new(cancel.clone())?;
    local.require(MATCH)?;
    let encode = |texts: &[String]| local.embed(texts, progress);
    let a = passages(timing, 1, encode)?;
    let b = passages(wording, 1, encode)?;
    mutual_pins(&a, &b, cancel)
}

fn mutual_pins(
    a: &[Passage],
    b: &[Passage],
    cancel: &Cancel,
) -> Result<Vec<(usize, usize)>, String> {
    let reverse = anchor_indices(b, a, cancel)?;
    let mut candidates = Vec::new();
    for (i, j) in anchor_indices(a, b, cancel)? {
        if reverse.binary_search(&(j, i)).is_err() {
            continue;
        }
        if cosine(&a[i], &b[j]) >= 0.80 {
            candidates.push((&a[i], &b[j]));
        }
    }

    // Require corroboration by another line nearby. Leave space between
    // suggested pins for different line breaks, credits and missing scenes.
    let mut pins = Vec::new();
    let mut last = None;
    for (k, &(x, y)) in candidates.iter().enumerate() {
        let supported = candidates[k.saturating_sub(1)..(k + 2).min(candidates.len())]
            .iter()
            .any(|&(u, v)| {
                let elapsed = u.start.abs_diff(x.start);
                u.first != x.first
                    && elapsed < 90_000
                    && elapsed.abs_diff(v.start.abs_diff(y.start)) <= 1_000 + elapsed / 20
            });
        if supported && last.is_none_or(|t| x.start.saturating_sub(t) >= 15_000) {
            pins.push((x.first, y.first));
            last = Some(x.start);
        }
    }
    Ok(pins)
}

pub struct Comparison {
    local: Local,
    upper: Vec<Passage>,
    progress: Progress,
    cancel: Cancel,
}
impl Comparison {
    pub fn start(top: &[Cue], progress: Progress, cancel: Cancel) -> Result<Self, String> {
        let local = Local::new(cancel.clone())?;
        local.require(MATCH)?;
        let upper = passages(top, 2, |texts| local.embed(texts, &progress))?;
        Ok(Self {
            local,
            upper,
            progress,
            cancel,
        })
    }
    pub fn compare(&self, top: &[Cue], bottom: &[Cue]) -> Result<Fit, String> {
        let lower = passages(bottom, 2, |texts| self.local.embed(texts, &self.progress))?;
        let pairs = anchors(&self.upper, &lower, &self.cancel)?;
        matching::fit(top, bottom, pairs, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn line(i: u64, text: &str) -> Cue {
        Cue {
            start_ms: 2000 + i * 10000,
            end_ms: 4000 + i * 10000,
            text: text.into(),
        }
    }
    #[test]
    fn split_and_missing_lines_keep_source_text() {
        let top: Vec<_> = (0..14)
            .map(|i| line(i, &format!("Deutscher Satz {i}")))
            .collect();
        let mut bottom: Vec<_> = (0..14)
            .map(|i| line(i, &format!("الجملة العربية {i}")))
            .collect();
        bottom.remove(9);
        let mut second = bottom[4].clone();
        bottom[4].text = "انتظر هنا".into();
        bottom[4].end_ms -= 1000;
        second.start_ms += 1000;
        second.text = "سأحضر المفتاح".into();
        bottom.insert(5, second);
        for c in &mut bottom {
            c.start_ms += 1500;
            c.end_ms += 1500;
        }
        // Controlled vectors isolate matching from model quality.
        let encode = |texts: &[String]| {
            Ok(texts
                .iter()
                .map(|t| {
                    let mut v = vec![0.; 16];
                    let i = if t == "انتظر هنا سأحضر المفتاح" {
                        4
                    } else {
                        t.split_whitespace().last().unwrap().parse().unwrap_or(15)
                    };
                    v[i] = 1.;
                    v
                })
                .collect())
        };
        let a = passages(&top, 2, encode).unwrap();
        let b = passages(&bottom, 2, encode).unwrap();
        let pairs = anchors(&a, &b, &Cancel::default()).unwrap();
        assert!(pairs.contains(&(4, 4)));
        assert!(!pairs.iter().any(|p| p.0 == 9));
        let r = matching::fit(&top, &bottom, pairs, true).unwrap();
        assert_eq!(r.corrected[4].start_ms, top[4].start_ms);
        assert_eq!(r.corrected[5].text, "سأحضر المفتاح");
    }
    #[test]
    fn review_pins_keep_cue_indices_and_skip_unsupported_or_repeated_lines() {
        let mut a: Vec<_> = (0..15).map(|i| line(i, &format!("Deutsch {i}"))).collect();
        let mut b = a.clone();
        a[0].text = "Ja".into();
        b.remove(3);
        b[4].text = "Repeated".into();
        b[5].text = "Repeated".into();
        for cue in &mut b {
            cue.start_ms += 6000;
            cue.end_ms += 6000;
        }
        let encode = |texts: &[String]| {
            Ok(texts
                .iter()
                .map(|text| {
                    let i = text
                        .split_whitespace()
                        .last()
                        .unwrap()
                        .parse::<usize>()
                        .unwrap();
                    let mut v = vec![0.; 15];
                    v[i] = 1.;
                    v
                })
                .collect())
        };
        let left = passages(&a, 1, encode).unwrap();
        let right = passages(&b, 1, encode).unwrap();
        let matches = mutual_pins(&left, &right, &Cancel::default()).unwrap();
        assert_eq!(matches.first(), Some(&(1, 1)));
        assert!(matches.iter().any(|&(i, j)| i >= 7 && j == i - 1));
        assert!(matches.iter().all(|&(i, j)| a[i].text == b[j].text));
        assert!(matches.windows(2).all(|pair| pair[0].0 + 1 < pair[1].0));
        assert!(mutual_pins(&left[..1], &right, &Cancel::default())
            .unwrap()
            .is_empty());
    }
    #[test]
    fn refuses_repeated_or_ambiguous_dialogue() {
        let repeated: Vec<_> = (0..14).map(|i| line(i, "Sure, fine.")).collect();
        assert!(passages(&repeated, 2, |_| panic!()).is_err());
        let p: Vec<_> = (0..12)
            .map(|i| Passage {
                first: i,
                last: i,
                start: i as u64 * 1000,
                end: i as u64 * 1000 + 500,
                vector: vec![1.],
            })
            .collect();
        assert!(anchors(&p, &p, &Cancel::default()).unwrap().is_empty());
        let cancelled = Cancel::default();
        cancelled.store(true, Ordering::Release);
        assert!(anchors(&p, &p, &cancelled).is_err());
    }
}
