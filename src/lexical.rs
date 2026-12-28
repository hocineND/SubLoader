//! Optional high-precision cross-language anchors. The compact lexicon is shared
//! with the browser. Text and embedding matches use the same ambiguity and
//! order checks. Empty output means the caller should fall back or ask for pins.
use crate::subtitle_text::Cue;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, Default)]
struct Rank {
    best: f64,
    runner_up: f64,
    index: usize,
}

impl Rank {
    fn offer(&mut self, score: f64, index: usize) {
        if score > self.best {
            self.runner_up = self.best;
            self.best = score;
            self.index = index
        } else if score > self.runner_up {
            self.runner_up = score
        }
    }
}
struct Candidates {
    left: Vec<Rank>,
    right: Vec<Rank>,
}
impl Candidates {
    fn new(n: usize, m: usize) -> Self {
        Self {
            left: vec![Rank::default(); n],
            right: vec![Rank::default(); m],
        }
    }
    fn offer(&mut self, i: usize, j: usize, score: f64) {
        self.left[i].offer(score, j);
        self.right[j].offer(score, i);
    }
    fn select(&self, threshold: f64, margin: f64, penalty: f64) -> Vec<(usize, usize)> {
        // Assess ambiguity before order can turn repeated dialogue into a
        // plausible-looking pair. Rank ties count as competing matches.
        let n = self.left.len() as f64;
        let m = self.right.len() as f64;
        let mut candidates = Vec::new();
        for (i, p) in self.left.iter().enumerate() {
            if p.best < threshold {
                continue;
            }
            let j = p.index;
            let q = self.right[j];
            if q.index != i {
                continue;
            }
            let distance = ((i as f64 + 0.5) / n - (j as f64 + 0.5) / m).abs();
            let weight = p.best - penalty * distance;
            if weight - p.runner_up.max(q.runner_up) >= margin {
                candidates.push((i, j, weight));
            }
        }
        // Maximum-weight increasing subsequence, O(k log m). Each tree
        // entry stores the best total score and its ending candidate index.
        let mut tree = vec![(0., usize::MAX); self.right.len() + 1];
        let mut prev = Vec::new();
        let mut best = (0., usize::MAX);
        let better = |a: (f64, usize), b: (f64, usize)| a.0 > b.0 || a.0 == b.0 && a.1 < b.1;
        for (id, &(_, j, score)) in candidates.iter().enumerate() {
            let mut k = j;
            let mut prefix = (0., usize::MAX);
            while k > 0 {
                if better(tree[k], prefix) {
                    prefix = tree[k]
                }
                k &= k - 1;
            }
            prev.push(prefix.1);
            let ending = (prefix.0 + score, id);
            if better(ending, best) {
                best = ending
            }
            k = j + 1;
            while k < tree.len() {
                if better(ending, tree[k]) {
                    tree[k] = ending
                }
                k += k & k.wrapping_neg();
            }
        }
        let mut result = vec![];
        let mut id = best.1;
        while id != usize::MAX {
            result.push((candidates[id].0, candidates[id].1));
            id = prev[id];
        }
        result.reverse();
        result
    }
}
fn encode(pairs: &[(usize, usize)]) -> String {
    if pairs.len() < 2 {
        return String::new();
    }
    let count = pairs.len().min(100);
    (0..count)
        .map(|k| {
            let index = (k * (pairs.len() - 1) + (count - 1) / 2) / (count - 1);
            let (i, j) = pairs[index];
            format!("{}={}", i + 1, j + 1)
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// The model provides one unit-length vector per sampled caption and separate
/// original positions. Invalid data must never yield a partial set of pins.
pub fn vector_pins(
    reference: &[Vec<f32>],
    source: &[Vec<f32>],
    ref_indices: &[usize],
    src_indices: &[usize],
) -> String {
    let dim = reference.first().map_or(0, Vec::len);
    if dim == 0 || dim > 4096 {
        return String::new();
    }
    for (track, indices) in [(reference, ref_indices), (source, src_indices)] {
        if track.len() != indices.len()
            || track.len() < 2
            || track.len() > 256
            || indices.last() == Some(&usize::MAX)
            || indices.windows(2).any(|p| p[1] <= p[0])
        {
            return String::new();
        }
        if track.iter().any(|v| {
            v.len() != dim
                || !((v.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>() - 1.).abs() < 0.02)
        }) {
            return String::new();
        }
    }
    let mut scores = Candidates::new(reference.len(), source.len());
    for (i, u) in reference.iter().enumerate() {
        for (j, v) in source.iter().enumerate() {
            let similarity = u
                .iter()
                .zip(v)
                .map(|(x, y)| f64::from(*x) * f64::from(*y))
                .sum::<f64>();
            scores.offer(i, j, similarity);
        }
    }
    encode(
        &scores
            .select(0.65, 0.05, 0.10)
            .iter()
            .map(|&(i, j)| (ref_indices[i], src_indices[j]))
            .collect::<Vec<_>>(),
    )
}

pub(crate) fn normalize(input: &str) -> String {
    let mut out = String::new();
    for c in input.chars().flat_map(char::to_lowercase) {
        match c {
            'ـ' | '\u{064b}'..='\u{065f}' | '\u{0670}' => {}
            'أ' | 'إ' | 'آ' | 'ٱ' => out.push('ا'),
            'ى' => out.push('ي'),
            'ة' => out.push('ه'),
            'ß' => out.push_str("ss"),
            'ä' => out.push_str("ae"),
            'ö' => out.push_str("oe"),
            'ü' => out.push_str("ue"),
            '٠'..='٩' => out.push((b'0' + (c as u32 - '٠' as u32) as u8) as char),
            '۰'..='۹' => out.push((b'0' + (c as u32 - '۰' as u32) as u8) as char),
            _ => out.push(c),
        }
    }
    out
}
pub(crate) type Lexicon = HashMap<String, usize>;
pub(crate) fn lexicon() -> Lexicon {
    let mut dict = HashMap::new();
    for (id, row) in include_str!("../browser/lexicon.mjs")
        .split('`')
        .nth(1)
        .unwrap_or_default()
        .lines()
        .enumerate()
    {
        for word in row.split_whitespace() {
            dict.entry(normalize(word))
                .and_modify(|previous| {
                    if *previous != id {
                        *previous = usize::MAX
                    }
                })
                .or_insert(id);
        }
    }
    // Keep curated anchors ahead of ambiguous dictionary senses.
    let mut extra = HashMap::new();
    let data = include_str!("../browser/concepts.mjs")
        .split('`')
        .nth(1)
        .unwrap();
    for (i, row) in data.lines().enumerate() {
        let id = 1_000_000 + i;
        for term in row.split('\t') {
            let key = normalize(term);
            if key.chars().count() < 2 {
                continue;
            }
            extra
                .entry(key)
                .and_modify(|prev| {
                    if *prev != id {
                        *prev = usize::MAX
                    }
                })
                .or_insert(id);
        }
    }
    for (key, id) in extra {
        dict.entry(key).or_insert(id);
    }
    dict
}

pub(crate) fn dictionary() -> &'static Lexicon {
    static PACK: std::sync::OnceLock<Lexicon> = std::sync::OnceLock::new();
    PACK.get_or_init(lexicon)
}

pub(crate) fn term(word: &str, dict: &Lexicon) -> Option<usize> {
    let valid = |id: &usize| (*id != usize::MAX).then_some(*id);
    if let Some(id) = dict.get(word) {
        return valid(id);
    }
    let stripped = |w: &str| {
        if w.chars().count() >= 3 {
            dict.get(w).and_then(valid)
        } else {
            None
        }
    };
    if let Some(found) = word.strip_prefix("ال").and_then(stripped) {
        return Some(found);
    }
    if let Some(tail) = word.strip_prefix(['و', 'ف', 'ب', 'ل', 'ك']) {
        return stripped(tail).or_else(|| tail.strip_prefix("ال").and_then(stripped));
    }
    None
}

#[derive(Hash, Eq, PartialEq, Clone, Debug)]
enum Key {
    Concept(usize),
    Literal(String),
}
#[derive(Default)]
struct Features {
    keys: Vec<Key>,
    words: usize,
    question: bool,
    numbers: HashSet<String>,
}

fn features(text: &str, dict: &Lexicon) -> Features {
    let mut f = Features::default();
    let mut seen = HashSet::new();
    let mut raw = String::new();
    let mut numeric = false;
    f.question = text.chars().take(1000).any(|c| matches!(c, '?' | '؟'));
    let clean = text
        .chars()
        .take(1000)
        .filter(|c| !matches!(c, 'ـ' | '\u{064b}'..='\u{065f}' | '\u{0670}'));
    for ch in clean.chain(std::iter::once(' ')) {
        let digit = matches!(ch,'0'..='9'|'٠'..='٩'|'۰'..='۹');
        let word = digit || ch.is_alphabetic();
        if !raw.is_empty() && (!word || digit != numeric) {
            f.words += 1;
            let name = raw
                .starts_with(|c: char| c.is_ascii_uppercase() || matches!(c, 'Ä' | 'Ö' | 'Ü'))
                && raw.chars().all(|c| {
                    c.is_ascii_alphabetic() || matches!(c, 'Ä' | 'Ö' | 'Ü' | 'ä' | 'ö' | 'ü' | 'ß')
                })
                && raw.chars().count() >= 4;
            let token = normalize(&raw);
            let key = if numeric {
                if token.len() >= 2 && f.keys.len() < 32 {
                    f.numbers.insert(token.clone());
                    Some(Key::Literal(token))
                } else {
                    None
                }
            } else {
                term(&token, dict)
                    .map(Key::Concept)
                    .or_else(|| (name && !dict.contains_key(&token)).then_some(Key::Literal(token)))
            };
            if let Some(k) = key {
                if f.keys.len() < 32 && seen.insert(k.clone()) {
                    f.keys.push(k)
                }
            }
            raw.clear();
            if f.words == 100 {
                break;
            }
        }
        if word {
            raw.push(ch);
            numeric = digit
        }
    }
    f
}

#[derive(Default, Copy, Clone)]
struct Overlap {
    hits: usize,
    weight: f64,
    unique: bool,
    literal: bool,
}

pub fn lexical_pins(reference: &[Cue], source: &[Cue]) -> String {
    if reference.len() < 2 || source.len() < 2 {
        return String::new();
    }
    let dict = dictionary();
    let analyze = |t: &[Cue]| {
        let mut counts = HashMap::<Key, usize>::new();
        let data = t
            .iter()
            .map(|cue| {
                let f = features(&cue.text, dict);
                for k in &f.keys {
                    *counts.entry(k.clone()).or_default() += 1
                }
                f
            })
            .collect::<Vec<_>>();
        (data, counts)
    };
    let (mut a, ca) = analyze(reference);
    let (mut b, cb) = analyze(source);
    let limit = |n: usize| (n * 12 / 100).clamp(3, 32);
    let relevant = |k: &Key| {
        ca.get(k).copied().unwrap_or_default() <= limit(reference.len())
            && cb.get(k).copied().unwrap_or_default() <= limit(source.len())
    };
    for x in a.iter_mut().chain(&mut b) {
        x.keys.retain(relevant)
    }
    let mut index: HashMap<&Key, Vec<usize>> = HashMap::new();
    for (j, f) in b.iter().enumerate() {
        for key in &f.keys {
            index.entry(key).or_default().push(j)
        }
    }
    let mut scores = Candidates::new(a.len(), b.len());
    let mut touched = Vec::new();
    let mut overlap = vec![Overlap::default(); b.len()];
    for (i, p) in a.iter().enumerate() {
        for key in &p.keys {
            let Some(indices) = index.get(key) else {
                continue;
            };
            let count = ca[key] + cb[key];
            let literal = matches!(key, Key::Literal(_));
            let amount = if literal { 3.0 } else { 2.0 } / count as f64;
            for &j in indices {
                let entry = &mut overlap[j];
                if entry.hits == 0 {
                    touched.push(j)
                }
                entry.hits += 1;
                entry.weight += amount;
                entry.unique = count == 2;
                entry.literal = literal;
            }
        }
        for j in touched.drain(..) {
            let hit = std::mem::take(&mut overlap[j]);
            let q = &b[j];
            let longest = p.words.max(q.words);
            if hit.hits < 2 && !(hit.unique && (hit.literal || longest <= 5)) {
                continue;
            }
            if !p.numbers.is_empty() && !q.numbers.is_empty() && p.numbers.is_disjoint(&q.numbers) {
                continue;
            }
            let dice_score = 0.8 * hit.hits as f64 / (p.keys.len() + q.keys.len()) as f64;
            let length_score = 0.15 * p.words.min(q.words) as f64 / longest as f64;
            scores.offer(
                i,
                j,
                hit.weight
                    + dice_score
                    + length_score
                    + if p.question && q.question { 0.1 } else { 0. },
            );
        }
    }
    let mut ordered = Vec::new();
    let mut previous = None;
    for (i, j) in scores.select(1.10, 0.14, 0.35) {
        let t = (reference[i].start_ms, source[j].start_ms);
        if previous.is_some_and(|(x, y)| t.0 <= x || t.1 <= y) {
            continue;
        }
        ordered.push((i, j));
        previous = Some(t)
    }
    encode(&ordered)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn track(lines: &[&str]) -> Vec<Cue> {
        lines
            .iter()
            .enumerate()
            .map(|(i, s)| Cue {
                start_ms: i as u64 * 3000,
                end_ms: i as u64 * 3000 + 2000,
                text: s.to_string(),
            })
            .collect()
    }
    #[test]
    fn arabic_german_concepts_in_order_with_omission() {
        let a = track(&["والحَقِيقَة؟", "أمس مساءً", "...", "في الشِّتَاء", "شُكراً"]);
        let b = track(&[
            "Vorspann",
            "Die Wahrheit?",
            "Gestern Abend",
            "Im Winter",
            "Danke!",
        ]);
        assert_eq!(lexical_pins(&a, &b), "1=2,2=3,4=4,5=5");
        assert_eq!(lexical_pins(&b, &a), "2=1,3=2,4=4,5=5");
    }
    #[test]
    fn named_anchors_and_digits() {
        let a = track(&["لقاء Simon", "...", "رقم ١٣٧", "ادخل ۴۲"]);
        let b = track(&["Intro", "Hallo Simon!", "Nummer 137", "Tür 42"]);
        assert_eq!(lexical_pins(&a, &b), "1=2,3=3,4=4");
        assert_eq!(lexical_pins(&b, &a), "2=1,3=3,4=4");
    }
    #[test]
    fn ambiguity_is_not_a_pin() {
        let a = track(&["١٢", "١٢", "Simon ٣١", "١٣"]);
        let b = track(&["12", "12", "Simon 44", "13"]);
        assert_eq!(lexical_pins(&a, &b), "");
    }
    #[test]
    fn normalized_vectors_and_original_indices() {
        let x = vec![1., 0., 0.];
        let y = vec![0., 1., 0.];
        let z = vec![0., 0., 1.];
        let a = [x.clone(), y.clone(), z.clone()];
        let b = [x.clone(), y.clone(), y.clone(), z.clone()];
        assert_eq!(vector_pins(&a, &b, &[0, 7, 9], &[1, 2, 3, 7]), "1=2,10=8");
        assert!(vector_pins(&a, &b, &[0, 7, 9], &[2, 1, 3, 7]).is_empty());
        assert!(vector_pins(&a, &b, &[0, 7], &[1, 2, 3, 7]).is_empty());
        let invalid = [vec![f32::NAN, 0., 0.], x, z];
        assert!(vector_pins(&invalid, &a, &[0, 7, 9], &[0, 7, 9]).is_empty());
    }
    #[test]
    fn monotone_and_bounded_selection() {
        let mut c = Candidates::new(4, 4);
        for (i, j, score) in [(0, 0, 1.), (1, 2, 1.), (2, 1, 2.), (3, 3, 1.)] {
            c.offer(i, j, score)
        }
        assert_eq!(c.select(0.65, 0.05, 0.1), [(0, 0), (2, 1), (3, 3)]);
        let pairs = (0..300).map(|k| (k, k)).collect::<Vec<_>>();
        let s = encode(&pairs);
        assert!(s.starts_with("1=1,") && s.ends_with(",300=300"));
        assert_eq!(s.split(',').count(), 100);
    }
}
