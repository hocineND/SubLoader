//! Dialogue-blind synchronization of two ordered cue lists. Milliseconds throughout.
//! User anchors refer to positions in the parsed files, starting at one.
use crate::subtitle_text::Cue;

#[derive(Debug)]
pub struct Correction {
    pub cues: Vec<Cue>,
    pub note: String,
    pub factor: f64,
    pub offset: f64,
    pub cut_indices: Vec<usize>,
}

#[derive(Clone, Copy, Debug)]
struct Point {
    x: f64,
    y: f64,
}

#[derive(Clone, Copy, Debug)]
struct Line {
    k: f64,
    b: f64,
}
impl Line {
    fn at(self, x: f64) -> f64 {
        self.k * x + self.b
    }
    fn through(a: Point, b: Point) -> Self {
        let k = (b.y - a.y) / (b.x - a.x);
        Self {
            k,
            b: a.y - k * a.x,
        }
    }
    fn residual(self, p: Point) -> f64 {
        (self.at(p.x) - p.y).abs()
    }
}
const BAD_PINS:&str="Use increasing reference=translation cue numbers with distinct start times, e.g. 12=15, 30=34.";
fn anchors(reference: &[Cue], source: &[Cue], pins: &str) -> Result<Vec<Point>, String> {
    let mut points = Vec::<Point>::new();
    if pins.trim().is_empty() {
        return Ok(points);
    }
    for pair in pins.split(',') {
        let (r, s) = pair.trim().split_once('=').ok_or(BAD_PINS)?;
        let time = |track: &[Cue], label: &str| {
            let value = label.trim();
            if !value.bytes().all(|c| c.is_ascii_digit()) {
                return Err(BAD_PINS);
            }
            let n = value.parse::<usize>().map_err(|_| BAD_PINS)?;
            let cue = track
                .get(n.checked_sub(1).ok_or(BAD_PINS)?)
                .ok_or(BAD_PINS)?;
            Ok(cue.start_ms as f64)
        };
        let p = Point {
            x: time(source, s)?,
            y: time(reference, r)?,
        };
        if points
            .last()
            .is_some_and(|last| last.x >= p.x || last.y >= p.y)
        {
            return Err(BAD_PINS.into());
        }
        points.push(p)
    }
    Ok(points)
}
fn median(mut values: Vec<f64>) -> f64 {
    values.sort_unstable_by(f64::total_cmp);
    (values[(values.len() - 1) / 2] + values[values.len() / 2]) * 0.5
}

// Compare local rhythm, independently of text, encoding, or a common time origin.
// Sample over the entire input, capping work even when files have many cues.
fn fingerprints(reference: &[Cue], source: &[Cue]) -> Result<Vec<Point>, String> {
    fingerprints_with_rate(reference, source, None)
}
fn fingerprints_with_rate(
    reference: &[Cue],
    source: &[Cue],
    expected: Option<f64>,
) -> Result<Vec<Point>, String> {
    let short="Automatic sync needs at least five cues in each track. Add matching cue numbers or use manual timing.";
    if reference.len() < 5 || source.len() < 5 {
        return Err(short.into());
    }
    let fingerprint = |w: &[Cue]| {
        let dt = |i: usize| (w[i + 1].start_ms - w[i].start_ms) as f64;
        (
            [dt(0), dt(1), dt(2), dt(3)],
            (w[4].start_ms - w[0].start_ms) as f64,
        )
    };
    let refs: Vec<_> = reference.windows(5).map(fingerprint).collect();
    let mut anchors = vec![];
    let n = (source.len() - 4).min(160);
    for j in 0..n {
        let i = (j * (source.len() - 5) + (n - 1) / 2) / (n - 1).max(1);
        let (gaps, span) = fingerprint(&source[i..i + 5]);
        if span <= 0.0 {
            continue;
        }
        let mut best = f64::INFINITY;
        let mut second = f64::INFINITY;
        let mut ri = 0;
        for (index, (r, s)) in refs.iter().enumerate() {
            let rate = s / span;
            if !(0.85..=1.18).contains(&rate) || expected.is_some_and(|k| (rate - k).abs() > 0.015)
            {
                continue;
            }
            let mut err = 0.;
            for k in 0..4 {
                err += (r[k] - gaps[k] * rate).abs();
            }
            if err < best {
                second = best;
                best = err;
                ri = index
            } else if err < second {
                second = err
            }
        }
        if best <= 1000.0 && second >= best + 180.0 {
            anchors.push(Point {
                x: source[i + 2].start_ms as f64,
                y: reference[ri + 2].start_ms as f64,
            });
        }
    }
    // A spurious local rhythm can match an unrelated scene. Retain each
    // fingerprint only if one nearby pair supports a plausible rate, allowing
    // up to a second of aggregate timing variation between two captions.
    if anchors.len() >= 5 {
        anchors = anchors
            .iter()
            .enumerate()
            .filter_map(|(i, &p)| {
                let from = i.saturating_sub(4);
                let to = (i + 5).min(anchors.len());
                anchors[from..to]
                    .iter()
                    .any(|q| {
                        let dx = q.x - p.x;
                        let dy = q.y - p.y;
                        dx * dy > 0.0
                            && dy.abs() >= 0.85 * dx.abs() - 1000.0
                            && dy.abs() <= 1.18 * dx.abs() + 1000.0
                    })
                    .then_some(p)
            })
            .collect()
    }
    let ambiguous="No reliable timing pattern. Pin matching cue numbers near the beginning and end, or use manual timing.";
    let span = (source[source.len() - 1].start_ms - source[0].start_ms) as f64;
    if source.len() <= 6 && source.len() == reference.len() && !anchors.is_empty() && span > 0.0 {
        return Ok([0, source.len() - 1]
            .into_iter()
            .map(|j| Point {
                x: source[j].start_ms as f64,
                y: reference[j].start_ms as f64,
            })
            .collect());
    }
    if anchors.len() < 3
        || span <= 0.0
        || source.len() >= 10 && anchors.last().unwrap().x - anchors[0].x < span * 0.4
    {
        return Err(ambiguous.into());
    }
    Ok(anchors)
}

// Theil–Sen slope and median intercept resist isolated incorrect pairs. Using
// long baselines for a global line reduces sensitivity to sub-second jitter.
fn slope(points: &[Point], near: bool) -> Option<f64> {
    let w = points.last()?.x - points[0].x;
    let mut rates = Vec::new();
    for (i, &p) in points.iter().enumerate() {
        for &q in &points[i + 1..] {
            let d = q.x - p.x;
            if d > 0.0
                && if near {
                    d >= w * 0.05 && d <= w * 0.3
                } else {
                    d >= w * 0.2
                }
            {
                rates.push((q.y - p.y) / d)
            }
        }
    }
    (!rates.is_empty()).then(|| median(rates))
}
fn estimate(points: &[Point], mode: &str) -> Result<Line, String> {
    let k = if mode == "auto_speed" {
        let rates: Vec<_> = points
            .iter()
            .filter(|p| p.x > 0.)
            .map(|p| p.y / p.x)
            .collect();
        if rates.is_empty() {
            return Err("Pin a cue after zero to estimate speed.".into());
        }
        median(rates)
    } else if mode == "auto_offset" || points.len() == 1 {
        1.0
    } else {
        slope(points, false).ok_or("Anchor cues need different start times.")?
    };
    let b = if mode == "auto_speed" {
        0.
    } else {
        median(points.iter().map(|p| p.y - k * p.x).collect())
    };
    Ok(Line { k, b })
}

fn fit(points: &[Point], mode: &str, automatic: bool) -> Result<(Line, usize), String> {
    let mut line = estimate(points, mode)?;
    let min_count = if !automatic && points.len() == 3 {
        2
    } else {
        (points.len() * 7).div_ceil(10)
    };
    let inconsistent="Timing differs too much for this mode. Check the pins or try adaptive timing with pins around each cut.";
    let keep = |l: Line| {
        points
            .iter()
            .copied()
            .filter(|p| l.residual(*p) <= 600.)
            .collect::<Vec<_>>()
    };
    let good = keep(line);
    if good.len() < min_count {
        return Err(inconsistent.into());
    }
    if good.len() < points.len() {
        line = estimate(&good, mode)?;
    }
    let count = keep(line).len();
    if count < min_count {
        return Err(inconsistent.into());
    }
    if automatic && !(0.85..=1.18).contains(&line.k) || !(0.1..=10.).contains(&line.k) {
        return Err("Implausible speed factor. Check the reference and cue numbers.".into());
    }
    Ok((line, points.len() - count))
}

// A persistent step in the residuals suggests a different cut. Demand three
// stable windows on both sides, so a single fuzzy match cannot move a scene.
fn cuts(points: &[Point]) -> Vec<usize> {
    let rate = slope(points, true)
        .filter(|k| (0.85..=1.18).contains(k))
        .unwrap_or(1.0);
    let b: Vec<_> = points.iter().map(|p| p.y - rate * p.x).collect();
    let mut indices = vec![0];
    for i in 3..=points.len().saturating_sub(3) {
        if i - indices.last().unwrap() < 3 {
            continue;
        }
        let stable = |v: &[f64]| {
            let m = median(v.to_vec());
            v.iter().all(|n| (n - m).abs() <= 400.).then_some(m)
        };
        if let (Some(a), Some(b)) = (stable(&b[i - 3..i]), stable(&b[i..i + 3])) {
            if (a - b).abs() > 800. {
                indices.push(i)
            }
        }
    }
    indices.push(points.len());
    indices
}

type Pieces = Vec<(f64, Line)>;
fn interpolation(p: &[Point]) -> Result<Pieces, String> {
    if p.len() < 2 {
        return Err(
            "Adaptive correction needs two or more pins. Add pairs around each cut.".into(),
        );
    }
    let outer = |a: Point, k: f64| {
        if (0.85..=1.18).contains(&k) {
            Line {
                k,
                b: a.y - k * a.x,
            }
        } else {
            Line {
                k: 1.,
                b: a.y - a.x,
            }
        }
    };
    let mut segments = vec![(0., outer(p[0], Line::through(p[0], p[1]).k))];
    for w in p.windows(2) {
        segments.push((w[0].x, Line::through(w[0], w[1])))
    }
    let last = *p.last().unwrap();
    segments.push((last.x, outer(last, segments.last().unwrap().1.k)));
    Ok(segments)
}

// The fingerprint windows span several cues. Place the actual switch where
// the two models best explain nearby starts, not halfway through the gap.
fn refine_cut(
    reference: &[Cue],
    source: &[Cue],
    left: f64,
    right: f64,
    old: Line,
    new: Line,
) -> f64 {
    let distance = |x: f64| {
        let i = reference.partition_point(|c| (c.start_ms as f64) < x);
        let mut d = 1000_f64;
        if i > 0 {
            d = d.min(x - reference[i - 1].start_ms as f64)
        }
        if i < reference.len() {
            d = d.min(reference[i].start_ms as f64 - x)
        }
        d
    };
    let mid = (left + right) * 0.5;
    let mut best = right;
    let mut score = f64::INFINITY;
    let mut running = 0.;
    let start = source.partition_point(|c| (c.start_ms as f64) <= left);
    let mut prev = None;
    for c in &source[start..] {
        let t = c.start_ms as f64;
        if t > right {
            break;
        }
        if prev != Some(t)
            && (running < score || running == score && (t - mid).abs() < (best - mid).abs())
        {
            best = t;
            score = running;
        }
        prev = Some(t);
        running += distance(old.at(t)) - distance(new.at(t));
    }
    best
}

fn automatic_fit(
    points: &[Point],
    mode: &str,
    pinned: bool,
    reference: &[Cue],
    source: &[Cue],
) -> Result<(Pieces, usize), String> {
    if mode == "adaptive" && pinned {
        return Ok((interpolation(points)?, 0));
    }
    let indices = if mode == "adaptive" {
        cuts(points)
    } else {
        vec![0, points.len()]
    };
    let mut segments: Pieces = vec![];
    let mut rejected = 0;
    for w in indices.windows(2) {
        let section = &points[w[0]..w[1]];
        let (line, missed) = fit(section, mode, !pinned)?;
        let from = if w[0] == 0 {
            0.
        } else {
            refine_cut(
                reference,
                source,
                points[w[0] - 1].x,
                section[0].x,
                segments.last().unwrap().1,
                line,
            )
        };
        segments.push((from, line));
        rejected += missed;
    }
    Ok((segments, rejected))
}

fn manual(mode: &str, factor: &str, offset: &str) -> Result<Line, String> {
    let mut line = Line { k: 1., b: 0. };
    if mode != "offset" {
        let err = "Choose a speed factor from 0.1 to 10, e.g. 0.97 or 0,97.";
        let value = factor.trim().replace(',', ".");
        if !value.bytes().all(|c| c == b'.' || c.is_ascii_digit()) {
            return Err(err.into());
        }
        line.k = value.parse::<f64>().map_err(|_| err)?;
        if !(0.1..=10.).contains(&line.k) {
            return Err(err.into());
        }
    }
    if mode != "speed" {
        line.b = offset
            .trim()
            .parse::<i64>()
            .map_err(|_| "Enter the signed offset in whole milliseconds, e.g. -350.")?
            as f64;
    }
    Ok(line)
}

fn count_near(reference: &[Cue], out: &[Cue]) -> usize {
    let (mut i, mut j, mut matched) = (0, 0, 0);
    while i < reference.len() && j < out.len() {
        let x = reference[i].start_ms;
        let y = out[j].start_ms;
        if x.abs_diff(y) <= 500 {
            i += 1;
            j += 1;
            matched += 1
        } else if x < y {
            i += 1
        } else {
            j += 1
        }
    }
    matched
}

// Compare ordered starts, consuming each match once even when several
// captions begin at the same instant. Allow a few genuine extra lines.
fn matching_starts(reference: &[Cue], source: &[Cue]) -> bool {
    let (short, long) = if reference.len() <= source.len() {
        (reference, source)
    } else {
        (source, reference)
    };
    if short.len() < 2
        || (short.len() != long.len() && (short.len() < 3 || short.len() * 4 < long.len() * 3))
    {
        return false;
    }
    let mut remaining = long.iter();
    short
        .iter()
        .all(|c| remaining.any(|other| other.start_ms == c.start_ms))
}

fn validate(reference: &[Cue], source: &[Cue]) -> Result<(), String> {
    for track in [reference, source] {
        if track.is_empty() {
            return Err("Select two nonempty subtitle files.".into());
        }
        if track.windows(2).any(|p| p[1].start_ms < p[0].start_ms) {
            return Err("Sort both tracks by start time first.".into());
        }
        if track
            .iter()
            .any(|c| c.end_ms <= c.start_ms || c.end_ms >= 3_600_000_000)
        {
            return Err("A cue has an invalid or unsupported time.".into());
        }
    }

    Ok(())
}

pub fn correct(
    reference: &[Cue],
    source: &[Cue],
    mode: &str,
    pins: &str,
    factor: &str,
    offset: &str,
) -> Result<Correction, String> {
    validate(reference, source)?;
    compute(reference, source, mode, pins, factor, offset, false)
}

/// Never contact a model for user-entered timings, manual anchors, or a
/// reliable result. All automatically inferred anchors pass the same timing
/// safety checks as the initial timing-only estimate.
#[allow(clippy::too_many_arguments)]
pub fn cascade(
    reference: &[Cue],
    source: &[Cue],
    mode: &str,
    pins: &str,
    factor: &str,
    offset: &str,
    ai: bool,
    match_endings: bool,
) -> Result<Correction, String> {
    route(
        reference,
        source,
        mode,
        pins,
        factor,
        offset,
        ai,
        match_endings,
        crate::local_qwen::qwen_pins,
    )
}

/// A release FPS ratio is only a search prior. Ordinary timing/dictionary
/// evidence wins. The fallback still requires distinct, distributed matches.
#[allow(clippy::too_many_arguments)]
pub fn cascade_release(
    reference: &[Cue],
    source: &[Cue],
    mode: &str,
    pins: &str,
    factor: &str,
    offset: &str,
    ai: bool,
    match_endings: bool,
    expected: Option<f64>,
) -> Result<Correction, String> {
    let Some(rate) = expected.filter(|k| (0.85..=1.18).contains(k)) else {
        return cascade(
            reference,
            source,
            mode,
            pins,
            factor,
            offset,
            ai,
            match_endings,
        );
    };
    if mode != "auto" || !pins.trim().is_empty() {
        return cascade(
            reference,
            source,
            mode,
            pins,
            factor,
            offset,
            ai,
            match_endings,
        );
    }
    let failure = match cascade(
        reference,
        source,
        mode,
        pins,
        factor,
        offset,
        false,
        match_endings,
    ) {
        Ok(mut c) => {
            if (c.factor - rate).abs() <= 0.001 {
                c.note
                    .push_str(&format!(" · FPS ratio ×{rate:.7} agrees with timing"));
            } else {
                c.note.push_str(&format!(
                    " · FPS ratio ×{rate:.7} not confirmed; timing evidence used"
                ));
            }
            return Ok(c);
        }
        Err(e) => e,
    };
    if let Ok(c) = rate_candidate(reference, source, rate, match_endings) {
        return Ok(c);
    }
    if ai {
        cascade(
            reference,
            source,
            mode,
            pins,
            factor,
            offset,
            true,
            match_endings,
        )
    } else {
        Err(failure)
    }
}

fn rate_candidate(
    reference: &[Cue],
    source: &[Cue],
    rate: f64,
    match_endings: bool,
) -> Result<Correction, String> {
    validate(reference, source)?;
    let points = fingerprints_with_rate(reference, source, Some(rate))?;
    if points.len() < 5 {
        return Err("Not enough distinct FPS-guided matches".into());
    }
    let (line, missed) = fit(&points, "auto", true)?;
    if (line.k - rate).abs() > 0.001 || points.len() - missed < 5 {
        return Err("FPS ratio not independently confirmed".into());
    }
    let mut pins = Vec::new();
    let mut last = None;
    for p in points.iter().filter(|p| line.residual(**p) <= 400.) {
        let i = source.partition_point(|c| (c.start_ms as f64) < p.x);
        let j = reference.partition_point(|c| (c.start_ms as f64) < p.y);
        if last.is_none_or(|(a, b)| i > a && j > b) {
            pins.push(format!("{}={}", j + 1, i + 1));
            last = Some((i, j));
        }
    }
    if pins.len() < 5 {
        return Err("Not enough ordered FPS-guided matches".into());
    }
    let mut c = compute(reference, source, "auto", &pins.join(","), "", "", true)?;
    if (c.factor - rate).abs() > 0.001 {
        return Err("FPS ratio not independently confirmed".into());
    }
    c.note = format!("FPS-guided timing · {} · expected ×{rate:.7}", c.note);
    if match_endings {
        let changed = crate::endings::adjust(reference, &mut c.cues);
        if changed > 0 {
            c.note
                .push_str(&format!(" · {changed} recurring end times corrected"));
        }
    }
    Ok(c)
}
#[allow(clippy::too_many_arguments)]
fn route(
    reference: &[Cue],
    source: &[Cue],
    mode: &str,
    pins: &str,
    factor: &str,
    offset: &str,
    ai: bool,
    match_endings: bool,
    model: impl FnOnce(&[Cue], &[Cue]) -> Result<String, String>,
) -> Result<Correction, String> {
    if !matches!(mode, "auto" | "auto_offset" | "auto_speed" | "adaptive")
        || !pins.trim().is_empty()
    {
        return correct(reference, source, mode, pins, factor, offset);
    }
    validate(reference, source)?;
    if reference.len() == source.len()
        && source
            .iter()
            .zip(reference)
            .all(|(s, r)| s.start_ms == r.start_ms && s.end_ms == r.end_ms)
    {
        let mut c = compute(reference, source, "combined", "", "1", "0", false)?;
        c.note = "Timing · identical intervals. No correction needed.".into();
        return Ok(c);
    }
    let fix_endings = |c: &mut Correction| {
        if !match_endings {
            return 0;
        }
        let changed = crate::endings::adjust(reference, &mut c.cues);
        if changed != 0 {
            c.note += &format!(" · {changed} recurring end times corrected");
        }
        changed
    };
    let first = match compute(reference, source, mode, "", "", "", false) {
        Ok(mut c) => {
            c.note = format!("Timing · {}", c.note);
            fix_endings(&mut c);
            return Ok(c);
        }
        Err(e) => e,
    };
    if reference.len().min(source.len()) < 2 {
        return Err(first);
    }
    // Short or rhythmically repetitive tracks may lack enough distinct
    // windows for a global fit. Exact starts need no retiming. For starts
    // that are merely close, require supporting evidence from repeated ends.
    let exact = matching_starts(reference, source);
    if exact
        || (match_endings
            && reference.len() == source.len()
            && source
                .iter()
                .zip(reference)
                .all(|(s, r)| s.start_ms.abs_diff(r.start_ms) <= 120))
    {
        let mut c = compute(reference, source, "combined", "", "1", "0", false)?;
        c.note = "Timing · matching starts".into();
        if fix_endings(&mut c) > 0 || exact {
            return Ok(c);
        }
    }
    let verify = |anchors: &str, label: &str| -> Result<Correction, String> {
        if anchors.is_empty() {
            return Err("No anchors.".into());
        }
        let mut c = compute(reference, source, mode, anchors, "", "", true)?;
        c.note = format!("{label} · {}", c.note);
        fix_endings(&mut c);
        Ok(c)
    };
    if let Ok(c) = verify(
        &crate::lexical::lexical_pins(reference, source),
        "Dictionary",
    ) {
        return Ok(c);
    }
    if !ai {
        return Err(format!(
            "{first} Dictionary matches were inconclusive. Pin lines or opt into local Qwen3."
        ));
    }
    let anchors = model(reference, source)?;
    verify(&anchors, "Local Qwen3").map_err(|_| {
        "Local Qwen3 found no reliable timing map. Pin matching lines or use Manual.".into()
    })
}

fn compute(
    reference: &[Cue],
    source: &[Cue],
    mode: &str,
    pins: &str,
    factor: &str,
    offset: &str,
    inferred: bool,
) -> Result<Correction, String> {
    let mut automatic = false;
    let mut interpolate = false;
    let (pieces, mut note) = match mode {
        "offset" | "speed" | "combined" => (
            vec![(0., manual(mode, factor, offset)?)],
            "Manual".to_string(),
        ),
        "auto" | "auto_offset" | "auto_speed" | "adaptive" => {
            let mut points = anchors(reference, source, pins)?;
            if points.len() > 500 {
                return Err("Use at most 500 matching cue pairs.".into());
            }
            automatic = points.is_empty() || inferred;
            if inferred {
                let min = if reference.len().max(source.len()) > 10 {
                    3
                } else {
                    2
                };
                let span = |t: &[Cue]| (t[t.len() - 1].start_ms - t[0].start_ms) as f64;
                if points.len() < min
                    || points[points.len() - 1].x - points[0].x < span(source) * 0.35
                    || points[points.len() - 1].y - points[0].y < span(reference) * 0.35
                {
                    return Err("Not enough well-spaced matches.".into());
                }
            } else if automatic {
                points = fingerprints(reference, source)?;
                if mode == "adaptive" {
                    points = points
                        .iter()
                        .enumerate()
                        .filter_map(|(i, &p)| {
                            if i > 0 && i + 1 < points.len() {
                                let (before, after) = (points[i - 1].y, points[i + 1].y);
                                if before < after && (p.y <= before || p.y >= after) {
                                    return None;
                                }
                            }
                            Some(p)
                        })
                        .collect();
                }
            }
            interpolate = mode == "adaptive" && !automatic;
            let (lines, rejected) = automatic_fit(&points, mode, !automatic, reference, source)?;
            let method = if inferred {
                "dialogue matches"
            } else if automatic {
                "timing matches"
            } else {
                "pins"
            };
            let mut note = format!("{}/{} {method} used", points.len() - rejected, points.len());
            if mode != "adaptive" {
                let residuals = points
                    .iter()
                    .map(|&p| lines[0].1.residual(p))
                    .filter(|&e| e <= 600.)
                    .collect();
                note += &format!(" · median error {:.0} ms", median(residuals));
            }
            if rejected > 0 {
                note += &format!(" · {rejected} inconsistent, check preview")
            }
            if interpolate {
                note += " · interpolated between pins"
            } else if lines.len() > 1 {
                note += &format!(" · {} inferred cuts, check boundaries", lines.len() - 1)
            }
            (lines, note)
        }
        _ => return Err("Unknown timing mode.".into()),
    };
    let map = |t: f64| pieces[pieces.partition_point(|(x, _)| *x <= t) - 1].1;
    let mut cues = Vec::<Cue>::with_capacity(source.len());
    let mut clipped = 0;
    for c in source {
        let line = map(c.start_ms as f64);
        let end_line = if interpolate {
            map(c.end_ms as f64)
        } else {
            line
        };
        let start = line.at(c.start_ms as f64).round();
        let end = end_line.at(c.end_ms as f64).round();
        if start < 0. {
            clipped += 1
        }
        if !start.is_finite() || !end.is_finite() || end <= start.max(0.) || end >= 3_600_000_000. {
            return Err(format!(
                "Correction would erase or invalidate cue {}. Check the offset, factor and pins.",
                cues.len() + 1
            ));
        }
        let start_ms = start.max(0.) as u64;
        if cues.last().is_some_and(|prev| start_ms < prev.start_ms) {
            return Err(
                "A cut would reorder cues. Add matching cue numbers before and after each cut."
                    .into(),
            );
        }
        cues.push(Cue {
            start_ms,
            end_ms: end as u64,
            text: c.text.clone(),
        })
    }
    let matched = count_near(reference, &cues);
    note += &format!(" · {matched} starts within 500 ms");
    if automatic && matched * 100 < 55 * reference.len().min(cues.len()) {
        return Err("Too few corrected cues agree with the reference. Add matching cue numbers or use adaptive correction.".into());
    }
    let Line {
        k: factor,
        b: offset,
    } = pieces[0].1;
    if pieces.len() == 1 {
        note += &format!(" · ×{factor:.7} · {offset:+.1} ms")
    }
    if clipped > 0 {
        note += &format!(" · {clipped} cue starts clipped at zero")
    }
    let cut_indices = if interpolate {
        Vec::new()
    } else {
        pieces
            .iter()
            .skip(1)
            .map(|(from, _)| source.partition_point(|c| (c.start_ms as f64) < *from))
            .collect()
    };
    Ok(Correction {
        cut_indices,
        cues,
        note,
        factor,
        offset,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn original(n: usize) -> Vec<Cue> {
        let mut t = 1000;
        let mut rng = 43u64;
        (0..n)
            .map(|i| {
                rng = rng.wrapping_mul(48271) % 2147483647;
                t += 1300 + rng % 5800;
                Cue {
                    start_ms: t,
                    end_ms: t + 850,
                    text: format!("Hallo {i}"),
                }
            })
            .collect()
    }
    fn timed(source: &[Cue], rate: f64, offset: i32) -> Vec<Cue> {
        let map = |t: u64| (t as f64 * rate + offset as f64).round() as u64;
        source
            .iter()
            .map(|c| Cue {
                start_ms: map(c.start_ms),
                end_ms: map(c.end_ms),
                text: "مرحبا".into(),
            })
            .collect()
    }
    #[test]
    fn manual_modes() {
        let a = original(20);
        for (m, k, b) in [
            ("speed", 0.97, 0),
            ("combined", 0.97, -350),
            ("offset", 1., -350),
        ] {
            let result = correct(&a, &a, m, "", "0,97", "-350").unwrap();
            let expected = timed(&a, k, b);
            for (i, c) in result.cues.iter().enumerate() {
                assert_eq!(c.text, a[i].text);
                assert_eq!(
                    (c.start_ms, c.end_ms),
                    (expected[i].start_ms, expected[i].end_ms)
                );
            }
        }
        let s = [Cue {
            start_ms: 100,
            end_ms: 900,
            text: "un".into(),
        }];
        let r = correct(&s, &s, "offset", "", "", "-350").unwrap();
        assert_eq!(r.cues[0].start_ms, 0);
        assert!(r.note.contains("clipped"));
        for k in ["", "nan", "1e-1", "1,0,2", "0", "-1", "11"] {
            assert!(correct(&a, &a, "speed", "", k, "").is_err());
        }
        for off in ["-10000", "-0.7", "99999999999"] {
            assert!(correct(&a, &a, "offset", "", "", off).is_err());
        }
    }
    #[test]
    fn automatic_estimates_with_missing_dialogue() {
        let source = original(400);
        for (mode, k, b) in [
            ("auto", 0.97, 350),
            ("auto", 25. / 23.976, -350),
            ("auto", 1., -1000),
            ("auto_speed", 0.97, 0),
            ("auto_offset", 1., 74000),
        ] {
            let mut r = timed(&source, k, b);
            r.drain(350..);
            r.drain(110..120);
            r.drain(..17);
            let result = correct(&r, &source, mode, "", "", "").unwrap();
            assert!((result.factor - k).abs() < 0.00001);
            assert!((result.offset - b as f64).abs() < 1.0);
            assert_eq!(result.cues.len(), source.len());
            assert_eq!(result.cues.last().unwrap().text, "Hallo 399");
        }
    }
    #[test]
    fn estimated_rate_with_jitter_and_missing_lines() {
        let mut rng = 73u64;
        let mut next = || {
            rng = rng * 48271 % 2147483647;
            rng
        };
        let (mut source, mut reference) = (vec![], vec![]);
        let mut t = 10000;
        for i in 0..1200 {
            t += 1200 + next() % 5300;
            let r = (t as f64 * 0.97).round() as u64 + 750 + next() % 401 - 200;
            source.push(Cue {
                start_ms: t,
                end_ms: t + 850,
                text: "Hallo".into(),
            });
            if i % 7 != 4 {
                reference.push(Cue {
                    start_ms: r,
                    end_ms: r + 820,
                    text: "مرحبا".into(),
                })
            }
        }
        let result = correct(&reference, &source, "auto", "", "", "").unwrap();
        assert_eq!(result.cues.len(), source.len());
        assert!((result.factor - 0.97).abs() < 0.0001);
        assert!((result.offset - 750.).abs() < 200.);
    }
    #[test]
    fn anchor_fit_and_outliers() {
        let source = original(50);
        let mut r = timed(&source, 0.97, 350);
        let single = correct(&r, &source, "auto", "1=1", "", "").unwrap();
        assert_eq!(single.factor, 1.);
        assert_eq!(single.cues[0].start_ms, r[0].start_ms);
        let two = correct(&r, &source, "auto", "1=1, 50=50", "", "").unwrap();
        assert_eq!(
            two.cues.last().unwrap().start_ms,
            r.last().unwrap().start_ms
        );
        assert!((two.factor - 0.97).abs() < 0.00001);
        let bad = correct(&r, &source, "auto", "1=1, 8=8, 24=20, 38=38, 50=50", "", "").unwrap();
        assert!(bad.note.contains("1 inconsistent"));
        assert!((bad.factor - 0.97).abs() < 0.00001);
        for pins in [
            "1=1, 2=3, 5=2",
            "1=0",
            "0=0",
            "1=1,",
            ",",
            "1=51",
            "1=1=1",
            "-2=-2",
            "1=3,1=4",
        ] {
            assert!(correct(&r, &source, "auto", pins, "", "").is_err())
        }
        r[1].start_ms = r[0].start_ms;
        assert!(correct(&r, &source, "auto", "1=1,2=2", "", "").is_err());
    }
    #[test]
    fn ambiguous_timing_requires_context() {
        let uniform: Vec<_> = (1..30)
            .map(|i| Cue {
                start_ms: i * 2000,
                end_ms: i * 2000 + 800,
                text: "?".into(),
            })
            .collect();
        assert!(correct(&uniform, &uniform, "auto", "", "", "").is_err());
        assert!(correct(&uniform[..3], &uniform, "auto", "", "", "").is_err());
        assert!(correct(&uniform, &uniform, "adaptive", "1=1", "", "").is_err());
        assert!(correct(
            &timed(&original(200), 0.97, 200),
            &original(200),
            "auto_offset",
            "",
            "",
            ""
        )
        .is_err());
    }
    #[test]
    fn adaptive_cut_and_manual_interpolation() {
        let source = original(100);
        let mut r = timed(&source, 1., 2000);
        r[50..].clone_from_slice(&timed(&source[50..], 1., 6500));
        let result = correct(&r, &source, "adaptive", "", "", "").unwrap();
        assert!(result.note.contains("1 inferred"));
        assert_eq!(result.cut_indices, vec![50]);
        assert_eq!(result.cues[10].start_ms, r[10].start_ms);
        assert_eq!(result.cues[90].start_ms, r[90].start_ms);
        assert!(result
            .cues
            .iter()
            .zip(&r)
            .all(|(a, b)| a.start_ms == b.start_ms));
        let p = correct(&r, &source, "adaptive", "1=1,50=50,51=51,100=100", "", "").unwrap();
        assert!(p.cues.iter().zip(&r).all(|(a, b)| a.start_ms == b.start_ms));
    }
}

#[cfg(test)]
mod routing_tests {
    use super::*;
    fn track(lines: &[&str], delay: u64) -> Vec<Cue> {
        lines
            .iter()
            .enumerate()
            .map(|(i, s)| Cue {
                start_ms: delay + 1000 + i as u64 * 3000,
                end_ms: delay + 2000 + i as u64 * 3000,
                text: s.to_string(),
            })
            .collect()
    }
    fn forbidden(_: &[Cue], _: &[Cue]) -> Result<String, String> {
        panic!("unexpected model call")
    }
    #[test]
    fn dictionary_before_qwen() {
        let a = track(&["برلين ٥٠٠", "باريس ٣٢٧", "المطار ٩٣٣", "لندن ٧٤٠"], 2000);
        let b = track(
            &["Berlin 500", "Paris 327", "Flughafen 933", "London 740"],
            0,
        );
        let c = route(&a, &b, "auto", "", "", "", true, true, forbidden).unwrap();
        assert!(c.note.starts_with("Dictionary"));
        for i in 0..b.len() {
            assert_eq!(c.cues[i].start_ms, a[i].start_ms);
            assert_eq!(c.cues[i].text, b[i].text);
        }
    }
    #[test]
    fn opt_in_only_and_explicit_controls_win() {
        let a = track(&["نعم", "نعم", "نعم"], 2000);
        let b = track(&["Ja", "Ja", "Ja"], 0);
        assert!(route(&a, &b, "auto", "", "", "", false, true, forbidden).is_err());
        assert!(route(&a, &b, "auto", "1=1", "", "", true, true, forbidden).is_ok());
        assert!(route(&a, &b, "auto", "9=1", "", "", true, true, forbidden).is_err());
        assert!(route(&a, &b, "combined", "", "1", "350", true, true, forbidden).is_ok());
        let c = route(&a, &b, "auto", "", "", "", true, true, |_, _| {
            Ok("1=1,3=3".into())
        })
        .unwrap();
        assert!(c.note.starts_with("Local Qwen3"));
        assert_eq!(c.cues[1].start_ms, 6000);
        assert!(route(&a, &b, "auto", "", "", "", true, true, |_, _| Ok(
            "1=1,2=3".into()
        ))
        .is_err());
    }
    #[test]
    fn short_matching_starts_fix_only_repeated_endings() {
        let a = track(&["نعم"; 4], 0);
        let mut b = track(&["Ja"; 4], 0);
        b[1].end_ms += 334;
        b[3].end_ms += 333;
        let c = route(&a, &b, "auto", "", "", "", true, true, forbidden).unwrap();
        assert!(c.note.contains("2 recurring end times"));
        assert_eq!((c.factor, c.offset), (1., 0.));
        assert_eq!(c.cues, track(&["Ja"; 4], 0));
        for (mode, pins) in [("combined", ""), ("auto", "1=1,4=4")] {
            let literal = route(&a, &b, mode, pins, "1", "0", true, true, forbidden).unwrap();
            assert_eq!(literal.cues, b);
        }
        let disabled = route(&a, &b, "auto", "", "", "", true, false, forbidden).unwrap();
        assert_eq!(disabled.cues, b);
        b[3].end_ms -= 333;
        let single = route(&a, &b, "auto", "", "", "", true, true, forbidden).unwrap();
        assert_eq!(single.cues, b);
        b[0].start_ms += 25;
        assert!(route(&a, &b, "auto", "", "", "", false, true, forbidden).is_err());
    }

    #[test]
    fn extra_subtitle_preserved_in_both_directions() {
        use crate::subtitle_text::parse_srt;
        let ar = parse_srt(include_str!("../docs/samples/endings.ar.srt")).unwrap();
        let de = parse_srt(include_str!("../docs/samples/endings.de.srt")).unwrap();
        for (reference, source) in [(&ar, &de), (&de, &ar)] {
            let c = route(reference, source, "auto", "", "", "", true, true, forbidden).unwrap();
            assert!(c.note.contains("2 recurring end times"));
            let mut expected = source.clone();
            for (s, r) in expected.iter_mut().zip(reference) {
                s.end_ms = r.end_ms;
            }
            assert_eq!(c.cues, expected);
            let disabled = route(
                reference, source, "auto", "", "", "", true, false, forbidden,
            )
            .unwrap();
            assert_eq!(&disabled.cues, source);
        }
    }

    #[test]
    fn unequal_lengths_require_exact_ordered_coverage() {
        let long = track(&["x"; 5], 0);
        let mut short = long[..4].to_vec();
        short.remove(1);
        assert!(matching_starts(&short, &long[..4]));
        assert!(!matching_starts(&short, &long));
        assert!(!matching_starts(&long[..2], &long[..3]));
        short[1].start_ms += 1;
        assert!(!matching_starts(&short, &long[..4]));
        short[1] = short[0].clone();
        assert!(!matching_starts(&short, &long[..4]));
    }

    #[test]
    fn endings_follow_dictionary_and_local_timing_maps() {
        let a = track(&["برلين ٥٠٠", "باريس ٣٢٧", "المطار ٩٣٣", "لندن ٧٤٠"], 2000);
        for use_model in [false, true] {
            let words = if use_model {
                ["Ja"; 4]
            } else {
                ["Berlin 500", "Paris 327", "Flughafen 933", "London 740"]
            };
            let mut b = track(&words, 0);
            b[0].end_ms += 250;
            b[2].end_ms += 260;
            let c = route(&a, &b, "auto", "", "", "", true, true, |_, _| {
                assert!(use_model);
                Ok("1=1,4=4".into())
            })
            .unwrap();
            assert!(c.note.starts_with(if use_model {
                "Local Qwen3"
            } else {
                "Dictionary"
            }));
            assert!(c.note.contains("2 recurring end times"));
            assert_eq!(c.cues, track(&words, 2000));
        }
    }

    #[test]
    fn math_preempts_fallback() {
        let mut b = track(&["?"; 20], 0);
        for (i, c) in b.iter_mut().enumerate() {
            c.start_ms += (i * i * 127 % 1900) as u64;
            c.end_ms = c.start_ms + 900;
        }
        let c = route(&b, &b, "auto", "", "", "", true, true, forbidden).unwrap();
        assert!(c.note.starts_with("Timing"));
        let mut rng = 43_u64;
        let mut t = 5000;
        for cue in &mut b {
            rng = rng * 48271 % 2147483647;
            t += 1300 + rng % 5800;
            cue.start_ms = t;
            cue.end_ms = t + 900;
        }
        let mut shifted = b.clone();
        for cue in &mut shifted {
            cue.start_ms += 650;
            cue.end_ms += 650;
        }
        shifted[2].end_ms += 175;
        shifted[4].end_ms += 190;
        let c = route(&b, &shifted, "auto", "", "", "", true, true, forbidden).unwrap();
        assert!(c.note.starts_with("Timing"));
        assert!(c.note.contains("2 recurring end times"));
        assert_eq!(c.cues, b);
        let literal = route(&b, &shifted, "auto", "", "", "", true, false, forbidden).unwrap();
        assert_eq!(literal.cues[2].start_ms, b[2].start_ms);
        assert_eq!(literal.cues[2].end_ms, b[2].end_ms + 175);
    }
}

#[cfg(test)]
mod metadata_tests {
    use super::*;
    fn tracks() -> (Vec<Cue>, Vec<Cue>) {
        let mut t = 1000u64;
        let a = (0..60)
            .map(|i| {
                t += 1000 + (i * i * 137 % 3100) as u64;
                Cue {
                    start_ms: t,
                    end_ms: t + 700,
                    text: format!("Line {i}"),
                }
            })
            .collect::<Vec<_>>();
        let rate = 25. / 23.976;
        let b = a
            .iter()
            .map(|c| Cue {
                start_ms: (c.start_ms as f64 * rate + 1100.).round() as u64,
                end_ms: (c.end_ms as f64 * rate + 1100.).round() as u64,
                text: c.text.clone(),
            })
            .collect();
        (a, b)
    }
    #[test]
    fn release_hint_cannot_override_verified_rate_or_manual_settings() {
        let (source, reference) = tracks();
        let correct = cascade_release(
            &reference,
            &source,
            "auto",
            "",
            "1",
            "0",
            false,
            false,
            Some(25. / 23.976),
        )
        .unwrap();
        assert!((correct.factor - 25. / 23.976).abs() < 0.001);
        assert!(correct.note.contains("agrees with timing"));
        let wrong = cascade_release(
            &reference,
            &source,
            "auto",
            "",
            "1",
            "0",
            false,
            false,
            Some(0.96),
        )
        .unwrap();
        assert!((wrong.factor - correct.factor).abs() < 1e-8);
        assert!(wrong.note.contains("not confirmed"));
        let manual = cascade_release(
            &reference,
            &source,
            "combined",
            "",
            "1",
            "100",
            false,
            false,
            Some(25. / 23.976),
        )
        .unwrap();
        assert_eq!(manual.cues[0].start_ms, source[0].start_ms + 100);
        assert!(rate_candidate(&reference, &source, 0.96, false).is_err());
    }
}
