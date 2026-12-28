//! Local alignment after clock correction. Skipping either side is always free.
//! A pair describes an entire block of consecutive cues, never a partial line.
use super::Cue;
use crate::lexical;
use std::ops::Range;

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Pair {
    pub a: Range<usize>,
    pub b: Range<usize>,
    pub confident: bool,
}

#[derive(PartialEq)]
enum Token {
    Concept(usize),
    Name(String),
    Number(String),
}

struct Line {
    start: u64,
    end: u64,
    kind: u8,
    units: usize,
    words: usize,
    question: bool,
    keys: Vec<Token>,
    normalized: Vec<String>,
}

impl Line {
    fn new(c: &Cue, kind: u8) -> Self {
        let dict = lexical::dictionary();
        let mut keys = vec![];
        let mut words = 0;
        let mut units = 0;
        let mut question = false;
        // Limit feature extraction even on very large malformed lines. Ignore
        // markup and its numbers, e.g. font colours and alignment overrides.
        let mut closed_by = None;
        let mut spoken = false;
        let mut text = String::new();
        for ch in c.text.chars().take(1000) {
            if let Some(end) = closed_by {
                if end == ch {
                    closed_by = None;
                }
                continue;
            }
            if matches!(ch, '<' | '{') {
                closed_by = Some(if ch == '<' { '>' } else { '}' });
                continue;
            }
            if matches!(ch, 'ـ' | '\u{064b}'..='\u{065f}' | '\u{0670}') {
                continue;
            }
            question |= matches!(ch, '?' | '؟');
            if spoken && matches!(ch, '.' | '!' | '?' | '؟' | '。' | '…') {
                units += 1;
                spoken = false;
            }
            spoken |= ch.is_alphanumeric();
            text.push(ch);
        }
        let mut normalized = Vec::new();
        for word in text
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .take(100)
        {
            words += 1;
            normalized.push(lexical::normalize(word));
            if keys.len() == 12 {
                continue;
            }
            let term = normalized.last().unwrap().clone();
            let key = if term.bytes().all(|x| x.is_ascii_digit()) {
                Token::Number(term)
            } else if let Some(id) = lexical::term(&term, dict) {
                Token::Concept(id)
            } else if word.starts_with(char::is_uppercase) && word.chars().count() >= 4 {
                Token::Name(term)
            } else {
                continue;
            };
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
        // Multiword expressions and German compounds are supporting evidence.
        for n in 2..=4 {
            for part in normalized.windows(n) {
                if keys.len() >= 12 {
                    break;
                }
                if let Some(id) = dict.get(&part.join(" ")).filter(|&&id| id != usize::MAX) {
                    if !keys.contains(&Token::Concept(*id)) {
                        keys.push(Token::Concept(*id));
                    }
                }
            }
        }
        for word in normalized
            .iter()
            .filter(|w| w.is_ascii() && (9..=48).contains(&w.len()) && !dict.contains_key(*w))
        {
            if keys.len() >= 11 {
                break;
            }
            for cut in 4..=word.len() - 4 {
                let (l, r) = word.split_at(cut);
                if let Some((x, y)) = lexical::term(l, dict).zip(lexical::term(r, dict)) {
                    for k in [x, y] {
                        if !keys.contains(&Token::Concept(k)) {
                            keys.push(Token::Concept(k));
                        }
                    }
                    break;
                }
            }
        }
        Self {
            start: c.start_ms,
            end: c.end_ms,
            kind,
            units: units + usize::from(spoken),
            words,
            question,
            keys,
            normalized,
        }
    }
}

fn contiguous(lines: &[Line]) -> bool {
    lines.iter().all(|l| l.kind == 0)
        && lines
            .windows(2)
            .all(|p| p[0].end <= p[1].start && p[1].start - p[0].end <= 1100)
}

fn keys(lines: &[Line]) -> impl Iterator<Item = &Token> {
    lines.iter().flat_map(|l| &l.keys)
}

fn score(a: &[Line], b: &[Line]) -> Option<(f64, bool)> {
    let first = &a[0];
    let other = &b[0];
    if first.kind >= 3 || first.kind != other.kind {
        return None;
    }
    let grouped = a.len() + b.len() > 2;
    if grouped && (!contiguous(a) || !contiguous(b)) {
        return None;
    }
    let last = a.last()?;
    let tail = b.last()?;
    let shared = last
        .end
        .min(tail.end)
        .saturating_sub(first.start.max(other.start));
    let span = last.end.max(tail.end) - first.start.min(other.start);
    let coverage = shared as f64 / span as f64;
    let start = first.start.abs_diff(other.start);
    let end = last.end.abs_diff(tail.end);
    let edge_agreement = start.min(end) <= 220
        && shared >= 400
        && shared as f64 >= 0.80 * (last.end - first.start).min(tail.end - other.start) as f64;
    if (coverage < 0.32 && !(edge_agreement && coverage >= 0.21)) || (grouped && coverage < 0.64) {
        return None;
    }
    // A long block must not absorb a neighboring orphan on a sliver of overlap.
    if grouped {
        // The last of two short replies can extend beyond a single
        // combined translation. Use punctuation as additional evidence
        // before allowing a shorter overlap. A sliver alone is insufficient.
        let two_replies = a.len() == 2
            && b.len() == 1
            && start <= 175
            && end <= 1000
            && other.units >= 2
            && coverage >= 0.72;
        let covers = |group: &[Line], lo: u64, hi: u64| {
            group.iter().all(|l| {
                let part = l.end.min(hi).saturating_sub(l.start.max(lo));
                let threshold = if two_replies { 0.38 } else { 0.58 };
                part as f64 >= threshold * (l.end - l.start) as f64
            })
        };
        if !covers(a, other.start, tail.end) || !covers(b, first.start, last.end) {
            return None;
        }
        // Split a compound path at an already aligned inner boundary. This
        // favours exact independent matches over unnecessary resegmentation.
        if a[1..]
            .iter()
            .any(|x| b[1..].iter().any(|y| x.start.abs_diff(y.start) <= 200))
        {
            return None;
        }
    }
    let left_words: Vec<_> = a.iter().flat_map(|l| &l.normalized).collect();
    let right_words: Vec<_> = b.iter().flat_map(|l| &l.normalized).collect();
    let exact_words = left_words.len() >= 2 && left_words == right_words;
    let shared_words = left_words
        .iter()
        .filter(|x| right_words.contains(x))
        .count();
    let fuzzy = shared_words as f64 / left_words.len().max(right_words.len()).max(1) as f64;
    let hits = keys(a).filter(|x| keys(b).any(|y| *x == y)).take(2).count();
    let number = |x: &Token| matches!(x, Token::Number(_));
    let conflict = keys(a).any(number)
        && keys(b).any(number)
        && !keys(a).any(|x| number(x) && keys(b).any(|y| x == y));
    let questions = |lines: &[Line]| lines.iter().any(|l| l.question);
    let question = questions(a) == questions(b);
    let words = |lines: &[Line]| lines.iter().map(|l| l.words).sum::<usize>();
    let (na, nb) = (words(a), words(b));
    let ratio = na.min(nb) as f64 / na.max(nb).max(1) as f64;
    let units = |lines: &[Line]| lines.iter().map(|l| l.units).sum::<usize>();
    let shape = units(a) >= b.len() && units(b) >= a.len();
    let close = start <= 175 && end <= 250;
    // Sometimes both files have two cues but the speaker turn is inside
    // the wrong one. Only propose moving that boundary when the outer
    // times agree and the longer source cue has a second sentence.
    let shifted_turn = a.len() == 2 && b.len() == 2;
    if shifted_turn {
        let moving = if a[1].start < b[1].start {
            &a[1]
        } else {
            &a[0]
        };
        // A question that changes sides of the break is extra evidence
        // for moving it. This remains an opt-in suggestion.
        let moved_question = a[0].question != a[1].question
            && a[0].question == b[1].question
            && a[1].question == b[0].question;
        let (end_limit, min_coverage) = if moved_question {
            (700, 0.80)
        } else {
            (350, 0.85)
        };
        if start > 175
            || end > end_limit
            || coverage < min_coverage
            || a[1].start.abs_diff(b[1].start) < 550
            || moving.units < 2
        {
            return None;
        }
    }
    let reliable = if exact_words && coverage >= 0.60 {
        true
    } else if grouped {
        let boundary = close
            || (coverage >= 0.78 && start.min(end) <= 210 && start.max(end) <= 1000)
            || (a.len() == 2
                && b.len() == 1
                && other.units >= 2
                && start <= 175
                && end <= 1000
                && coverage >= 0.72)
            || (coverage >= 0.87 && start.max(end) <= 520);
        // A joined translation may be a single sentence. Dividing source
        // text instead requires evidence of a usable break in the source.
        let merge = b.len() == 1 && close && coverage >= 0.88;
        boundary
            && (shape || merge || (units(a) >= b.len() && hits != 0))
            && ratio >= 0.25
            && (question || hits != 0)
    } else {
        close
            || coverage >= 0.76
            || (question && coverage >= 0.68 && start.min(end) <= 80 && start.max(end) <= 600)
            || (question && coverage >= 0.55 && start <= 155 && end <= 1300)
            || (hits > 0 && coverage >= 0.47 && start <= 600)
    };
    // Quality rewards narrower timing residuals, lexical agreement and
    // plausible phrase lengths. A 2:3 block competes against two 1:1 edges.
    let mut quality = coverage * 2.0 + ratio * 0.25 + hits as f64 * 0.32;
    if exact_words {
        quality += 1.1;
    } else if left_words.len().min(right_words.len()) >= 3 && fuzzy >= 0.6 {
        quality += fuzzy * 0.7;
    }
    if close {
        quality += 0.35;
    }
    if !question {
        quality -= 0.25;
    }
    if conflict {
        quality -= 0.65;
    }
    if grouped {
        quality -= if shape { 0.08 } else { 0.28 };
    }
    let confident = reliable && !shifted_turn && !conflict && (ratio >= 0.18 || close || hits > 0);
    Some((quality.max(0.01) * a.len().min(b.len()) as f64, confident))
}

#[derive(Clone, Copy, Default)]
struct Best {
    total: f64,
    index: Option<usize>,
}

struct Step {
    pair: Pair,
    prev: Option<usize>,
    weight: f64,
}

// Keep the best two single-cue alternatives on each side before enforcing
// order. Simultaneous speakers, including non-neighbours, can be ambiguous.
#[derive(Clone, Copy, Default)]
struct Choices {
    best: f64,
    next: f64,
}
impl Choices {
    fn offer(&mut self, value: f64) {
        self.next = self.next.max(value.min(self.best));
        self.best = self.best.max(value);
    }
    fn clear(&self, value: f64) -> bool {
        value >= self.best && value > self.next + 0.14
    }
}

// Prefix maxima on the reference axis. A step is published only when we
// reach its editable end, so no cue is ever consumed twice.
fn prefix(tree: &[Best], mut end: usize) -> Best {
    let mut best = Best::default();
    while end != 0 {
        if tree[end].total > best.total {
            best = tree[end];
        }
        end &= end - 1;
    }
    best
}
fn publish(tree: &mut [Best], mut end: usize, best: Best) {
    while end < tree.len() {
        if tree[end].total < best.total {
            tree[end] = best;
        }
        end += end & end.wrapping_neg();
    }
}

fn supported(lines: &[Line], other: &[Line], range: Range<usize>) -> bool {
    lines.iter().all(|l| {
        let overlap = |t: &Line| l.end.min(t.end).saturating_sub(l.start.max(t.start));
        let shared = other[range.clone()].iter().map(overlap).sum::<u64>();
        let outside = other[range.start.saturating_sub(2)..range.start]
            .iter()
            .chain(&other[range.end..(range.end + 2).min(other.len())])
            .map(overlap)
            .max()
            .unwrap_or(0);
        shared as f64 >= 0.32 * (l.end - l.start) as f64 && shared > outside.saturating_mul(2)
    })
}

pub(super) fn groups(a: &[Cue], b: &[Cue], kinds_a: &[u8], kinds_b: &[u8]) -> Vec<Pair> {
    let valid = |cues: &[Cue], kinds: &[u8]| {
        !cues.is_empty()
            && cues.len() == kinds.len()
            && cues.iter().all(|c| c.start_ms < c.end_ms)
            && cues.windows(2).all(|w| w[0].start_ms <= w[1].start_ms)
    };
    if !valid(a, kinds_a) || !valid(b, kinds_b) {
        return vec![];
    }
    let analyze = |cues: &[Cue], kinds: &[u8]| {
        cues.iter()
            .zip(kinds)
            .map(|(c, &k)| Line::new(c, k))
            .collect::<Vec<_>>()
    };
    let separate_signs = |track: &[Cue], kinds: &[u8]| {
        let mut result = analyze(track, kinds);
        for (i, c) in track.iter().enumerate() {
            if c.text.contains(r"{\an8}")
                && track[i.saturating_sub(2)..(i + 3).min(track.len())]
                    .iter()
                    .any(|d| d.start_ms == c.start_ms && !d.text.contains(r"{\an8}"))
            {
                result[i].kind = 4;
            }
        }
        result
    };
    let a = separate_signs(a, kinds_a);
    let b = separate_signs(b, kinds_b);
    let mut path = vec![];
    let mut choices_a = vec![Choices::default(); a.len()];
    let mut choices_b = vec![Choices::default(); b.len()];
    let mut tree = vec![Best::default(); b.len() + 1];
    let mut pending = vec![vec![]; a.len() + 1];
    for i in 0..=a.len() {
        for (end, best) in pending[i].drain(..) {
            publish(&mut tree, end, best);
        }
        let Some(line) = a.get(i) else {
            break;
        };
        let lo = b.partition_point(|l| l.start < line.start.saturating_sub(2000));
        let hi = b.partition_point(|l| l.start <= line.start.saturating_add(2000));
        // Excessive simultaneous cues are ambiguous. Refuse to manufacture
        // an arbitrary order and keep work bounded on dense or corrupt tracks.
        if hi - lo > 12 {
            continue;
        }
        for j in lo..hi {
            let prev = prefix(&tree, j);
            for (p, q) in [
                (1, 1),
                (1, 2),
                (2, 1),
                (1, 3),
                (3, 1),
                (2, 2),
                (2, 3),
                (3, 2),
            ] {
                let (Some(left), Some(right)) = (a.get(i..i + p), b.get(j..j + q)) else {
                    continue;
                };
                let Some((weight, confident)) = score(left, right) else {
                    continue;
                };
                if p == 1 && q == 1 {
                    choices_a[i].offer(weight);
                    choices_b[j].offer(weight);
                }
                let total = prev.total + weight;
                if prefix(&tree, j + q).total >= total {
                    continue;
                }
                let best = Best {
                    total,
                    index: Some(path.len()),
                };
                pending[i + p].push((j + q, best));
                path.push(Step {
                    pair: Pair {
                        a: i..i + p,
                        b: j..j + q,
                        confident,
                    },
                    prev: prev.index,
                    weight,
                });
            }
        }
    }
    let mut pairs = vec![];
    let mut index = prefix(&tree, b.len()).index;
    while let Some(k) = index {
        let step = &path[k];
        let (left, right) = (&step.pair.a, &step.pair.b);
        let confident = step.pair.confident
            && (left.len() > 1
                || right.len() > 1
                || (choices_a[left.start].clear(step.weight)
                    && choices_b[right.start].clear(step.weight)));
        pairs.push(Pair {
            a: left.clone(),
            b: right.clone(),
            confident,
        });
        index = step.prev;
    }
    pairs.reverse();
    corroborate(&mut pairs, &a, &b);
    recover_gaps(&mut pairs, &a, &b);
    partition_blocks(pairs, &a, &b)
}

fn numbers(lines: &[Line]) -> Vec<&str> {
    keys(lines)
        .filter_map(|t| match t {
            Token::Number(v) => Some(v.as_str()),
            _ => None,
        })
        .collect()
}

// Two searches can break a tie in exactly the same way. Reject
// simultaneous alternatives and explicit numeric contradictions.
pub(super) fn uncontested(a: &[Cue], b: &[Cue], x: &Range<usize>, y: &Range<usize>) -> bool {
    let unique = |c: &[Cue], r: &Range<usize>| {
        let competes = |x: &Cue, y: &Cue| {
            x.start_ms == y.start_ms && x.text.contains(r"{\an8}") == y.text.contains(r"{\an8}")
        };
        (r.start == 0 || !competes(&c[r.start - 1], &c[r.start]))
            && (r.end == c.len() || !competes(&c[r.end - 1], &c[r.end]))
    };
    if !unique(a, x) || !unique(b, y) {
        return false;
    }
    let lines = |c: &[Cue]| c.iter().map(|v| Line::new(v, 0)).collect::<Vec<_>>();
    let (left, right) = (lines(&a[x.clone()]), lines(&b[y.clone()]));
    let (n, m) = (numbers(&left), numbers(&right));
    n.is_empty() || m.is_empty() || n == m
}

fn corroborate(pairs: &mut [Pair], a: &[Line], b: &[Line]) {
    // Independent, reciprocal overlap evidence supplements the global path.
    // Only trust this on a sustained run with multiple confident anchors.
    if pairs.iter().filter(|p| p.confident).count() >= 8 {
        let trusted: Vec<_> = pairs.iter().map(|p| p.confident).collect();
        for i in 0..pairs.len() {
            let p = &pairs[i];
            if p.confident {
                continue;
            }
            let adjacent = |l: &Pair, r: &Pair| l.a.end == r.a.start && l.b.end == r.b.start;
            let nearby = (i > 0 && adjacent(&pairs[i - 1], p))
                || (i + 1 < pairs.len() && adjacent(p, &pairs[i + 1]));
            if !nearby
                || !trusted[i.saturating_sub(4)..(i + 5).min(trusted.len())]
                    .iter()
                    .any(|&v| v)
            {
                continue;
            }
            let x = &a[p.a.clone()];
            let y = &b[p.b.clone()];
            let (dx, dy) = (numbers(x), numbers(y));
            if (!dx.is_empty() && !dy.is_empty() && dx != dy)
                || x.iter().chain(y).any(|l| l.kind != 0 || l.words == 0)
            {
                continue;
            }
            if x.iter().any(|l| l.question) != y.iter().any(|l| l.question) {
                continue;
            }
            let start = x[0].start.abs_diff(y[0].start);
            let end = x.last().unwrap().end.abs_diff(y.last().unwrap().end);
            let enclosed = i > 0
                && i + 1 < pairs.len()
                && adjacent(&pairs[i - 1], p)
                && adjacent(p, &pairs[i + 1])
                && trusted[i - 1]
                && trusted[i + 1];
            if p.a.len() == 2 && p.b.len() == 2 {
                if enclosed
                    && start <= 250
                    && end <= 400
                    && x[0].question == y[0].question
                    && x[1].question == y[1].question
                    && supported(x, b, p.b.clone())
                    && supported(y, a, p.a.clone())
                {
                    pairs[i].confident = true;
                }
                continue;
            }
            if enclosed
                && p.a.len() == 1
                && p.b.len() == 1
                && start.min(end) <= 500
                && start.max(end) <= 2700
                && x[0].units == y[0].units
                && x[0].start.max(y[0].start).saturating_add(400) <= x[0].end.min(y[0].end)
                && a[p.a.start - 1].end <= x[0].start
                && b[p.b.start - 1].end <= y[0].start
                && a[p.a.end].start >= x[0].end
                && b[p.b.end].start >= y[0].end
            {
                pairs[i].confident = true;
                continue;
            }
            if (start > 1050 || end > 1800) && !(start.min(end) <= 450 && start.max(end) <= 2700) {
                continue;
            }
            if supported(x, b, p.b.clone()) && supported(y, a, p.a.clone()) {
                pairs[i].confident = true;
            }
        }
    }
}

fn recover_gaps(pairs: &mut Vec<Pair>, a: &[Line], b: &[Line]) {
    // A single isolated, short pause can leave a low-overlap pair outside
    // the search window. Recover only a unique hole bounded by matched speech.
    let mut filled = Vec::new();
    for (i, p) in pairs.iter().enumerate().skip(1) {
        let prev = &pairs[i - 1];
        if !prev.confident || !p.confident {
            continue;
        }
        let x = prev.a.end..p.a.start;
        let y = prev.b.end..p.b.start;
        if x.is_empty() || y.is_empty() || x.len().max(y.len()) > 2 || x.len().min(y.len()) > 1 {
            continue;
        }
        let (u, v) = (&a[x.clone()], &b[y.clone()]);
        let clean = |lines: &[Line]| {
            lines.iter().all(|l| l.kind == 0 && l.words > 0)
                && lines
                    .windows(2)
                    .all(|w| w[0].end <= w[1].start && w[1].start - w[0].end <= 1500)
        };
        if !clean(u) || !clean(v) || u.iter().any(|l| l.question) != v.iter().any(|l| l.question) {
            continue;
        }
        if numbers(u) != numbers(v) {
            continue;
        }
        let (s, t) = (u[0].start, v[0].start);
        let (e, f) = (u.last().unwrap().end, v.last().unwrap().end);
        let shared = e.min(f).saturating_sub(s.max(t));
        let isolated = a[x.start - 1].end.max(b[y.start - 1].end) <= s.min(t)
            && a[x.end].start.min(b[y.end].start) >= e.max(f);
        let (da, db) = (s.abs_diff(t), e.abs_diff(f));
        let same_shape =
            u.iter().map(|l| l.units).sum::<usize>() == v.iter().map(|l| l.units).sum::<usize>();
        if isolated
            && same_shape
            && shared >= 400
            && da.max(db) <= 2200
            && ((x.len() == y.len() && shared as f64 >= 0.30 * (e - s).min(f - t) as f64)
                || (da.max(db) <= 650 && shared as f64 >= 0.76 * (e.max(f) - s.min(t)) as f64))
        {
            filled.push(Pair {
                a: x,
                b: y,
                confident: true,
            });
        }
    }
    if !filled.is_empty() {
        pairs.extend(filled);
        pairs.sort_by_key(|p| p.a.start);
    }
}

fn partition_blocks(pairs: Vec<Pair>, a: &[Line], b: &[Line]) -> Vec<Pair> {
    // Divide a compound block at a uniquely shared inner onset before
    // repartitioning words. This also preserves independently styled lines.
    let mut result = Vec::new();
    for p in pairs {
        if p.a.len().min(p.b.len()) >= 2 && p.a.len() != p.b.len() {
            let mut candidates = Vec::new();
            for x in p.a.start + 1..p.a.end {
                for y in p.b.start + 1..p.b.end {
                    if a[x].start.abs_diff(b[y].start) > 500 {
                        continue;
                    }
                    let first = (&a[p.a.start..x], &b[p.b.start..y]);
                    let second = (&a[x..p.a.end], &b[y..p.b.end]);
                    if let (Some((_, c1)), Some((_, c2))) =
                        (score(first.0, first.1), score(second.0, second.1))
                    {
                        if (c1
                            || (first.0.len() == 1
                                && first.1.len() == 1
                                && p.confident
                                && first.0[0].question == first.1[0].question))
                            && (c2
                                || (second.0.len() == 1
                                    && second.1.len() == 1
                                    && p.confident
                                    && second.0[0].question == second.1[0].question))
                        {
                            candidates.push((x, y));
                        }
                    }
                }
            }
            if let [(x, y)] = candidates.as_slice() {
                result.push(Pair {
                    a: p.a.start..*x,
                    b: p.b.start..*y,
                    confident: true,
                });
                result.push(Pair {
                    a: *x..p.a.end,
                    b: *y..p.b.end,
                    confident: true,
                });
                continue;
            }
        }
        result.push(p);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    fn c(start_ms: u64, end_ms: u64, text: &str) -> Cue {
        Cue {
            start_ms,
            end_ms,
            text: text.into(),
        }
    }
    fn dialogue(a: &[Cue], b: &[Cue]) -> Vec<Pair> {
        groups(a, b, &vec![0; a.len()], &vec![0; b.len()])
    }
    fn pair(a: Range<usize>, b: Range<usize>) -> Pair {
        Pair {
            a,
            b,
            confident: true,
        }
    }

    #[test]
    fn unrelated_tail_does_not_get_absorbed_by_long_source() {
        let a = [c(
            4743,
            8956,
            "Ich freue mich auf Ihre Antwort.\nMit besten Grüßen, Lena Berger.\"",
        )];
        let b = [
            c(4743, 6119, "أتطلع إلى ردكم."),
            c(6203, 8163, "مع أطيب التحيات، لينا بيرغر."),
            c(8247, 10249, "كيف يمكننا مساعدتك؟"),
        ];
        assert_eq!(dialogue(&a, &b), [pair(0..1, 0..2)]);
        assert_eq!(dialogue(&b, &a), [pair(0..2, 0..1)]);
    }

    #[test]
    fn exact_pairs_stay_independent_and_small_delays_can_have_different_ends() {
        let a = [
            c(25371, 27249, "Er hat Mama gesagt."),
            c(27290, 29917, "- Der Brief ist da.\n- Lies vor."),
            c(30084, 32420, "Sag Bohrer. Sag Bohrer."),
        ];
        let b = [
            c(25414, 27249, "لقد قال ماما."),
            c(27332, 28875, "وصلت الرسالة.\nاقرأها."),
            c(30085, 31795, "قل مثقاب. قل مثقاب."),
            c(31878, 33004, "هيا!"),
        ];
        assert_eq!(
            dialogue(&a, &b),
            [pair(0..1, 0..1), pair(1..2, 1..2), pair(2..3, 2..3)]
        );
    }

    #[test]
    fn three_sentences_split_or_merge_but_soft_breaks_need_review() {
        let a = [c(0, 3600, "Hallo! Warte. Danke.")];
        let b = [
            c(0, 1150, "مرحبا!"),
            c(1200, 2390, "انتظر."),
            c(2400, 3600, "شكرا."),
        ];
        assert_eq!(dialogue(&a, &b), [pair(0..1, 0..3)]);
        assert_eq!(dialogue(&b, &a), [pair(0..3, 0..1)]);
        let wrapped = [c(0, 3600, "Ein Satz\nmit unklaren Grenzen.")];
        assert_eq!(
            dialogue(&wrapped, &b),
            [Pair {
                a: 0..1,
                b: 0..3,
                confident: false
            }]
        );
    }

    #[test]
    fn many_to_many_when_inner_boundaries_disagree() {
        let a = [
            c(0, 1400, "Guten Tag. Du"),
            c(1500, 3000, "bist hier. Danke!"),
        ];
        let b = [
            c(0, 950, "مرحبا."),
            c(1000, 1950, "أنت هنا."),
            c(2000, 3000, "شكرا."),
        ];
        assert_eq!(dialogue(&a, &b), [pair(0..2, 0..3)]);
        assert_eq!(dialogue(&b, &a), [pair(0..3, 0..2)]);
    }

    #[test]
    fn lexicon_and_digits_resolve_simultaneous_candidates() {
        let a = [c(0, 900, "Die Wahrheit?"), c(950, 2300, "Paris 2027")];
        let b = [
            c(0, 900, "انتظر؟"),
            c(0, 900, "والحَقيقَة؟"),
            c(950, 2300, "Paris ٢٠٢٧"),
            c(950, 2300, "Paris ٢٠٢٦"),
        ];
        assert_eq!(dialogue(&a, &b), [pair(0..1, 1..2), pair(1..2, 2..3)]);
        let mut v = dialogue(&a[1..], &b[3..]);
        assert!(!v.pop().unwrap().confident);
        assert!(!dialogue(&a[..1], &[b[1].clone(), b[0].clone(), b[1].clone()])[0].confident);
    }

    #[test]
    fn omitted_sounds_and_skipped_kinds_do_not_steal_speech() {
        let a = [
            c(0, 1100, "[Regen]"),
            c(0, 1100, "Warte."),
            c(1500, 1800, "♪"),
        ];
        let b = [c(0, 1100, "انتظر."), c(1500, 1800, "♪")];
        assert_eq!(groups(&a, &b, &[1, 0, 2], &[0, 3]), [pair(1..2, 0..1)]);
        assert_eq!(
            groups(&a, &b, &[1, 0, 2], &[0, 2]),
            [pair(1..2, 0..1), pair(2..3, 1..2)]
        );
    }

    #[test]
    fn sparse_gaps_long_lists_and_overlap_bursts() {
        let a: Vec<_> = (0..2000)
            .map(|i| c(i * 2500, i * 2500 + 1900, "Hallo!"))
            .collect();
        let b: Vec<_> = a.iter().step_by(2).cloned().collect();
        let p = dialogue(&a, &b);
        assert_eq!(p.len(), 1000);
        assert_eq!(p.last().unwrap(), &pair(1998..1999, 999..1000));
        let simultaneous = vec![a[0].clone(); 200];
        assert!(dialogue(&a, &simultaneous).is_empty());
    }
}
