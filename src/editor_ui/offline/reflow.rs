//! Split only at word boundaries in the original UTF-8 text. Reference dialogue
//! contributes timing and punctuation evidence, never words for the output.
use super::Cue;

const MAX_GROUP: usize = 16;
const MAX_BREAKS: usize = 128;

fn letters(s: &str) -> usize {
    s.chars().filter(|c| c.is_alphanumeric()).count()
}

fn ending(s: &str) -> Option<char> {
    match s
        .trim_end_matches([
            '"', '”', '“', '’', '»', '«', '\'', '\u{200e}', '\u{200f}', '\u{202c}', '\u{2069}',
        ])
        .chars()
        .next_back()?
    {
        '؟' | '?' | '？' => Some('?'),
        '!' | '！' => Some('!'),
        '.' | '。' => Some('.'),
        _ => None,
    }
}

fn abbreviation(word: &str) -> bool {
    let stem = word.trim_matches(|c: char| !c.is_alphanumeric());
    stem.chars().count() == 1
        || stem.contains('.')
        || stem.chars().all(char::is_numeric)
        || matches!(
            stem.to_ascii_lowercase().as_str(),
            "dr" | "prof"
                | "hr"
                | "fr"
                | "bzw"
                | "ca"
                | "etc"
                | "vgl"
                | "nr"
                | "str"
                | "geb"
                | "usw"
                | "inkl"
                | "uhr"
                | "st"
                | "mr"
                | "mrs"
                | "ms"
                | "jr"
                | "sr"
                | "mme"
        )
}

struct Cut {
    at: usize,
    units: usize,
    penalty: f64,
    stop: Option<char>,
}

fn breaks(text: &str, joins: &[usize], manual: bool) -> Option<Vec<Cut>> {
    let mut cuts = vec![Cut {
        at: 0,
        units: 0,
        penalty: 0.,
        stop: None,
    }];
    let mut rest = text;
    let mut units = 0;
    while let Some(at) = rest.find(char::is_whitespace) {
        let (word, tail) = rest.split_at(at);
        units += letters(word);
        rest = tail.trim_start();
        let sep = &tail[..tail.len() - rest.len()];
        let at = text.len() - tail.len();
        // Never detach a dialogue dash, speaker label or title from its words.
        let stop = ending(word);
        if letters(word) == 0 || word.ends_with(':') || (stop == Some('.') && abbreviation(word)) {
            continue;
        }
        let line = sep.contains('\n');
        let speaker = line
            && rest
                .trim_start_matches(['.', '!', '؟'])
                .starts_with(['-', '–', '—', 'ـ']);
        let rtl_stop =
            word.starts_with(['.', '!', '؟']) && word.chars().any(|c| matches!(c, 'ء'..='ي'));
        let penalty = if speaker || (line && (stop.is_some() || rtl_stop)) {
            0.
        } else if stop.is_some() && !word.ends_with("...") {
            0.18
        } else if joins.contains(&at) {
            // An old wrap mid-sentence is weaker than a real full stop.
            0.85
        } else if word.ends_with([',', '،', ';', '؛']) && letters(rest) > 2 {
            1.15
        } else if !manual {
            // A wrapped line alone does not establish a sentence boundary.
            continue;
        } else if line || word.ends_with([',', '،', ';', '؛', '…']) {
            1.4
        } else {
            2.4
        };
        if cuts.len() >= MAX_BREAKS {
            return None;
        }
        cuts.push(Cut {
            at,
            units,
            penalty,
            stop,
        });
    }
    cuts.push(Cut {
        at: text.len(),
        units: units + letters(rest),
        penalty: 0.,
        stop: ending(rest),
    });
    Some(cuts)
}

/// Keep the best and runner-up paths so a tie between plausible splits can
/// be sent to review. A human-confirmed group may use softer whitespace breaks.
pub(super) fn repartition(source: &[Cue], target: &[Cue], manual: bool) -> Option<Vec<String>> {
    if source.is_empty()
        || target.is_empty()
        || source.len().max(target.len()) > MAX_GROUP
        || source
            .iter()
            .chain(target)
            .any(|c| c.text.len() > 65_536 || c.text.trim().is_empty() || c.start_ms >= c.end_ms)
    {
        return None;
    }
    if source.len() == 1 && target.len() == 1 {
        return Some(source.iter().map(|c| c.text.clone()).collect());
    }

    // When joining complete cues we can keep independently balanced
    // styles. Never split inside a formatting scope.
    if target.len() == 1
        && source.iter().all(|c| {
            let s = c.text.trim();
            let body = s
                .strip_prefix('\u{202b}')
                .and_then(|v| v.strip_suffix('\u{202c}'))
                .unwrap_or(s);
            let body = body
                .strip_prefix("<i>")
                .and_then(|v| v.strip_suffix("</i>"))
                .unwrap_or(body);
            !body.contains(['<', '>', '{', '}', '[', ']', '♪', '♫'])
                && !body
                    .chars()
                    .any(|ch| matches!(ch,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
                && !(body.starts_with('(') && body.ends_with(')'))
                && letters(body) > 0
        })
    {
        let parts = source
            .iter()
            .map(|c| {
                let t = c.text.trim();
                if t.lines()
                    .skip(1)
                    .any(|l| l.trim_start().starts_with(['-', '–', '—', 'ـ']))
                {
                    t.to_owned()
                } else {
                    t.split_whitespace().collect::<Vec<_>>().join(" ")
                }
            })
            .collect::<Vec<_>>();
        let joined = parts.join("\n");
        if joined.len() <= 65_536 {
            return Some(vec![joined]);
        }
    }
    let mut text = String::new();
    let mut joins = Vec::new();
    for cue in source {
        // Scope-changing markup, explicit direction spans and sound cues need
        // human editing. Even a merge could apply the first style to both.
        if cue.text.contains(['<', '>', '{', '}', '[', ']', '♪', '♫'])
            || cue
                .text
                .chars()
                .any(|c| matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
            || (cue.text.trim().starts_with('(') && cue.text.trim().ends_with(')'))
            || letters(&cue.text) == 0
        {
            return None;
        }
        if !text.is_empty() {
            joins.push(text.len());
            text.push('\n');
        }
        text.push_str(cue.text.trim());
        if text.len() > 65_536 {
            return None;
        }
    }
    if target.len() == 1 {
        return Some(vec![text]);
    }
    let cuts = breaks(&text, &joins, manual)?;
    let last = cuts.len() - 1;
    if last < target.len() {
        return None;
    }
    let duration = |c: &Cue| (c.end_ms - c.start_ms) as f64;
    let total_ms = target.iter().map(duration).sum::<f64>();
    let total_letters = target
        .iter()
        .map(|c| letters(&c.text))
        .sum::<usize>()
        .max(1);
    let mut paths = vec![[f64::INFINITY; 2]; cuts.len()];
    let mut parent = vec![vec![0; cuts.len()]; target.len()];
    paths[0][0] = 0.;
    for (row, cue) in target.iter().enumerate() {
        let desired = 0.75 * duration(cue) / total_ms
            + 0.25 * letters(&cue.text) as f64 / total_letters as f64;
        let punctuation = ending(cue.text.trim_end());
        let mut next = vec![[f64::INFINITY; 2]; cuts.len()];
        for end in row + 1..=last - (target.len() - row - 1) {
            let b = &cuts[end];
            let mismatch = if b.stop.is_some() && punctuation.is_some() && b.stop != punctuation {
                0.4
            } else {
                0.
            };
            for start in row..end {
                let a = &cuts[start];
                if b.units == a.units || !paths[start][0].is_finite() {
                    continue;
                }
                let actual = (b.units - a.units) as f64 / cuts[last].units as f64;
                let delta = (actual - desired).abs();
                if !manual && delta > 0.42 {
                    continue;
                }
                let cost = b.penalty + mismatch + 4. * delta;
                let best = paths[start][0] + cost;
                if best < next[end][0] {
                    next[end] = [best, next[end][0].min(paths[start][1] + cost)];
                    parent[row][end] = start;
                } else {
                    next[end][1] = next[end][1].min(best);
                }
            }
        }
        paths = next;
    }
    let [best, second] = paths[last];
    if !best.is_finite() || (!manual && second - best < 0.25) {
        return None;
    }
    let mut end = last;
    let mut out = Vec::with_capacity(target.len());
    for row in parent.iter().rev() {
        let start = row[end];
        out.push(text[cuts[start].at..cuts[end].at].trim().to_owned());
        end = start;
    }
    out.reverse();
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(lines: &[&str]) -> Vec<Cue> {
        lines
            .iter()
            .enumerate()
            .map(|(i, s)| Cue {
                start_ms: i as u64 * 1000,
                end_ms: i as u64 * 1000 + 900,
                text: (*s).into(),
            })
            .collect()
    }

    #[test]
    fn splits_letter_at_full_stop_and_rejoins_without_rewriting() {
        let line = "Ich freue mich auf Ihre Antwort.\nMit besten Grüßen, Lena Berger.\"";
        let a = track(&[line]);
        let mut b = track(&["أتطلع إلى ردكم.", "مع أطيب التحيات، لينا بيرغر."]);
        (b[0].start_ms, b[0].end_ms) = (1_744_743, 1_746_119);
        (b[1].start_ms, b[1].end_ms) = (1_746_203, 1_748_163);
        assert_eq!(
            repartition(&a, &b, false).unwrap(),
            line.lines().collect::<Vec<_>>()
        );
        let parts = track(&line.lines().collect::<Vec<_>>());
        assert_eq!(repartition(&parts, &a, false).unwrap(), [line]);
    }

    #[test]
    fn respects_speaker_turns_and_existing_boundaries_in_both_directions() {
        let source = track(&["– Warte kurz\n– Was ist?", "Hier, bitte."]);
        let target = track(&["انتظر لحظة", "ما الأمر؟", "تفضل."]);
        let parts = repartition(&source, &target, false).unwrap();
        assert_eq!(parts, ["– Warte kurz", "– Was ist?", "Hier, bitte."]);
        let target = track(&["انتظر لحظة. ما الأمر؟", "تفضل."]);
        let parts = track(&parts.iter().map(String::as_str).collect::<Vec<_>>());
        let back = repartition(&parts, &target, false).unwrap();
        assert_eq!(back, ["– Warte kurz\n– Was ist?", "Hier, bitte."]);
    }

    #[test]
    fn avoids_abbreviations_and_keeps_right_to_left_characters_with_words() {
        let target = track(&["Warte!", "Und jetzt?"]);
        for (text, expected) in [
            (
                "Dr. Weiß ist da! Wirklich?",
                ["Dr. Weiß ist da!", "Wirklich?"],
            ),
            ("J. K. kommt! Na und?", ["J. K. kommt!", "Na und?"]),
            ("أين أنت؟ ألم تأتِ بعد؟", ["أين أنت؟", "ألم تأتِ بعد؟"]),
            ("„Geh!“ Wieso?", ["„Geh!“", "Wieso?"]),
        ] {
            assert_eq!(
                repartition(&track(&[text]), &target, false).unwrap(),
                expected
            );
        }
        assert!(repartition(&track(&["Dr. Schneider"]), &target, true).is_none());
    }

    #[test]
    fn manual_can_use_wrapping_or_spaces_but_never_cut_words() {
        let target = track(&["Ja", "Da"]);
        for line in ["Gehen wir\nheute hin", "Gehen wir  heute hin"] {
            let input = track(&[line]);
            assert!(repartition(&input, &target, false).is_none());
            assert_eq!(
                repartition(&input, &target, true).unwrap(),
                ["Gehen wir", "heute hin"]
            );
        }
        assert!(repartition(&track(&["Einzelwort"]), &target, true).is_none());
    }

    #[test]
    fn ambiguous_boundaries_and_styled_or_non_dialogue_spans_need_review() {
        let target = track(&["Ein.", "Zwo."]);
        let source = track(&["Ein. Zwo. Los."]);
        assert!(repartition(&source, &target, false).is_none());
        let mut long_first = target.clone();
        long_first[0].end_ms = 1800;
        long_first[1].start_ms += 1000;
        long_first[1].end_ms += 1000;
        assert_eq!(
            repartition(&source, &long_first, false).unwrap(),
            ["Ein. Zwo.", "Los."]
        );
        for s in [
            "<i>Hallo. Danke.</i>",
            "{\\an3}Hallo. Danke.",
            "[lacht] Hallo!",
            "♪ Hallo. Danke. ♪",
            "\u{2067}Hier. Bitte.\u{2069}",
        ] {
            assert!(repartition(&track(&[s]), &target, true).is_none());
            assert_eq!(repartition(&track(&[s]), &target[..1], false).unwrap(), [s]);
        }
    }

    #[test]
    fn refuses_empty_or_unbounded_work() {
        let target = track(&["Ja", "Nein"]);
        assert!(repartition(&[], &target, false).is_none());
        assert!(repartition(&target, &[], false).is_none());
        assert!(repartition(&track(&["  "]), &target, true).is_none());
        assert!(repartition(&track(&["Ja. ".repeat(512).as_str()]), &target, true).is_none());
        assert!(repartition(
            &track(&[&"a".repeat(40_000), &"b".repeat(40_000)]),
            &target[..1],
            false
        )
        .is_none());
    }
}
