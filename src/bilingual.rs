use crate::subtitle_text::Cue;
pub struct ResultSet {
    pub output: Vec<Cue>,
    pub rows: Vec<(String, String, String, bool)>,
    pub note: String,
    pub estimate: Option<(f64, f64)>,
}
pub fn align(a: &[Cue], b: &[Cue], pins: &str, dual: bool) -> Result<ResultSet, String> {
    if a.is_empty() || b.is_empty() || a.len().saturating_mul(b.len()) > 20_000_000 {
        return Err("Use two nonempty tracks under 20 million cue combinations. Split long films into parts.".into());
    }
    for t in [a, b] {
        if t.windows(2).any(|p| p[0].start_ms > p[1].start_ms) {
            return Err("Sort both tracks by start time first.".into());
        }
    }
    let mut steps = vec![];
    let (mut x, mut y) = (0, 0);
    for s in pins.split(',').filter(|s| !s.trim().is_empty()) {
        let err = "Use increasing reference=translation cue numbers, e.g. 12=15, 30=34.";
        let (l, r) = s.split_once('=').ok_or(err)?;
        let i = l.trim().parse::<usize>().map_err(|_| err)?;
        let j = r.trim().parse::<usize>().map_err(|_| err)?;
        if i <= x || j <= y || i > a.len() || j > b.len() {
            return Err(err.into());
        }
        block(&a[x..i - 1], &b[y..j - 1], &mut steps);
        steps.push((1, 1, false));
        x = i;
        y = j;
    }
    block(&a[x..], &b[y..], &mut steps);
    let (mut output, mut rows) = (vec![], vec![]);
    let (mut skipped, mut review) = (0, 0);
    x = 0;
    y = 0;
    for (p, q, flag) in steps {
        let aa = &a[x..x + p];
        let bb = &b[y..y + q];
        let join = |t: &[Cue]| {
            t.iter()
                .map(|c| c.text.as_str())
                .collect::<Vec<_>>()
                .join("\n")
        };
        let (l, r) = (join(aa), join(bb));
        if p == 0 {
            skipped += q
        } else if dual || q > 0 {
            let text = if dual && q > 0 {
                format!("{l}\n{r}")
            } else if dual {
                l.clone()
            } else {
                r.clone()
            };
            output.push(Cue {
                start_ms: aa[0].start_ms,
                end_ms: aa.iter().map(|c| c.end_ms).max().unwrap(),
                text,
            });
        }
        if flag {
            review += 1
        }
        let range = |i: usize, n| match n {
            0 => "—".into(),
            1 => (i + 1).to_string(),
            _ => format!("{}–{}", i + 1, i + n),
        };
        rows.push((
            format!(
                "{} ↔ {}  {}",
                range(x, p),
                range(y, q),
                aa.first().map_or(String::new(), |c| format!(
                    "{:.3} s",
                    c.start_ms as f64 / 1000.
                ))
            ),
            l,
            r,
            flag,
        ));
        x += p;
        y += q;
    }
    Ok(ResultSet{output,rows,estimate:None,note:format!("{review} rows to review · {skipped} unmatched translation cues excluded from export. Check the pairing before saving.")})
}
// Rolling scores and one byte per cell for traceback.
fn block(a: &[Cue], b: &[Cue], out: &mut Vec<(usize, usize, bool)>) {
    let w = b.len() + 1;
    let mut path = vec![0u8; w * (a.len() + 1)];
    let mut costs = vec![0.; 3 * w];
    let start = |t: &[Cue]| t.first().map_or(0, |c| c.start_ms);
    let span = |t: &[Cue]| t.last().map_or(0, |c| c.end_ms - start(t)) as f64;
    let rate = span(a) / span(b);
    let scale = if a.len() > 1 && b.len() > 1 && rate > 0.85 && rate < 1.18 {
        rate
    } else {
        1.
    };
    let delta = |i: usize, j: usize| {
        ((a[i].start_ms - start(a)) as f64 - (b[j].start_ms - start(b)) as f64 * scale).abs()
    };
    let gap = |t: &[Cue]| t.len() == 2 && t[1].start_ms.saturating_sub(t[0].end_ms) > 1500;
    for i in 0..=a.len() {
        for j in 0..w {
            let mut best = if i + j == 0 { 0. } else { f64::INFINITY };
            for code in [4usize, 5, 7, 3, 1] {
                let (p, q) = (code / 3, code % 3);
                if i < p || j < q {
                    continue;
                }
                let mut d = 2.4;
                if p * q > 0 {
                    let (l, r) = (&a[i - p..i], &b[j - q..j]);
                    d = (delta(i - p, j - q) / 1500.).min(3.)
                        + ((span(l) - span(r) * scale).abs() / 900.).min(2.)
                        + (p + q - 2) as f64 * 1.15;
                    if gap(l) || gap(r) {
                        d += 3.
                    }
                }
                let c = costs[(i - p) % 3 * w + j - q] + d;
                if c < best {
                    best = c;
                    path[i * w + j] = code as u8
                }
            }
            costs[i % 3 * w + j] = best;
        }
    }
    let (mut i, mut j) = (a.len(), b.len());
    let old = out.len();
    while i + j > 0 {
        let code = path[i * w + j] as usize;
        let (p, q) = (code / 3, code % 3);
        i -= p;
        j -= q;
        out.push((
            p,
            q,
            code != 4
                || delta(i, j) > 1000.
                || (span(&a[i..i + 1]) - span(&b[j..j + 1]) * scale).abs() > 900.,
        ));
    }
    out[old..].reverse();
}
#[cfg(test)]
mod tests {
    use super::*;
    fn c(t: u64, end: u64, s: &str) -> Cue {
        Cue {
            start_ms: t,
            end_ms: end,
            text: s.to_string(),
        }
    }
    #[test]
    fn offset_split_and_merge() {
        let a = [c(1000, 4000, "مرحبا")];
        let b = [c(6000, 7400, "Guten"), c(7500, 9000, "Tag")];
        assert_eq!(
            align(&a, &b, "", false).unwrap().output,
            [c(1000, 4000, "Guten\nTag")]
        );
        assert_eq!(
            align(&b, &a, "", true).unwrap().output,
            [c(6000, 9000, "Guten\nTag\nمرحبا")]
        );
    }
    #[test]
    fn pinned_gap_and_invalid_order() {
        let a = [c(0, 1000, "أ"), c(3000, 4000, "ب")];
        let b = [
            c(5000, 6000, "A"),
            c(7000, 7700, "extra"),
            c(8000, 9000, "B"),
        ];
        let r = align(&a, &b, "1=1,2=3", false).unwrap();
        assert_eq!(r.output, [c(0, 1000, "A"), c(3000, 4000, "B")]);
        assert!(r.rows[1].3);
        assert!(align(&a, &b, "2=2,1=3", false).is_err());
    }
}
