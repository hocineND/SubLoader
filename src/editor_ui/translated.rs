//! A translated working copy is evidence for timing only. Suggestions live
//! in this preview and never enter the editor's saved manual match book.
use super::{
    anchored, formatting,
    links::{lookup, partner_range, Link},
    session::Proposal,
    Cue, Editor,
};
use crate::{language, lexical};
use std::{collections::HashMap, sync::mpsc};

const PIN_ERROR: &str =
    "Check numbered pairs. Use increasing reference=editable numbers with distinct cue starts.";
const CONFLICT: &str =
    "A numbered pair conflicts with a manual match. Resolve the pair before syncing.";
const WEAK: &str =
    "Too few consistent translated phrases. Check the reference or match more cues manually.";

fn pair(i: usize, j: usize) -> Link {
    Link {
        shared_reference: false,
        main: vec![i],
        other: vec![j],
        before: None,
    }
}

// Unlike machine evidence, never drop or relocate a numbered pair silently.
pub(super) fn confirmed(
    main: &[Cue],
    other: &[Cue],
    manual: &[Link],
    pins: &str,
) -> Result<Vec<Link>, String> {
    let mut links = manual.to_vec();
    if pins.trim().is_empty() {
        return Ok(links);
    }
    let index = |s: &str, len: usize| {
        let n = s.trim();
        if !n.bytes().all(|c| c.is_ascii_digit()) {
            return Err(PIN_ERROR);
        }
        n.parse::<usize>()
            .ok()
            .filter(|n| (1..=len).contains(n))
            .map(|n| n - 1)
            .ok_or(PIN_ERROR)
    };
    let mut prev = None;
    for pin in pins.split(',') {
        let (r, s) = pin.split_once('=').ok_or(PIN_ERROR)?;
        let (i, j) = (index(s, main.len())?, index(r, other.len())?);
        if prev.is_some_and(|(a, b): (usize, usize)| {
            i <= a
                || j <= b
                || main[i].start_ms <= main[a].start_ms
                || other[j].start_ms <= other[b].start_ms
        }) {
            return Err(PIN_ERROR.into());
        }
        prev = Some((i, j));
        if let Some(group) = lookup(manual, true, i) {
            let at = i - group.main[0];
            // Only the first boundary is guaranteed for a split or join.
            if (at != 0 && group.main.len() != group.other.len()) || group.other.get(at) != Some(&j)
            {
                return Err(CONFLICT.into());
            }
        } else if partner_range(manual, true, i).contains(&j) {
            links.push(pair(i, j));
        } else {
            return Err(CONFLICT.into());
        }
    }
    links.sort_by_key(|l| l.main[0]);
    Ok(links)
}

fn phrase(cue: &Cue) -> String {
    // Very long descriptions and credit rolls are poor match evidence.
    if cue.text.len() > 4096 {
        return String::new();
    }
    lexical::normalize(&formatting::plain(&cue.text))
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split_whitespace()
        .filter(|word| word.chars().filter(|c| c.is_alphabetic()).count() >= 3)
}

type Unique<'a> = HashMap<&'a str, Option<usize>>;
struct Index<'a> {
    phrases: Unique<'a>,
    words: Unique<'a>,
}

impl<'a> Index<'a> {
    fn new(lines: &'a [String]) -> Self {
        let mut phrases = Unique::new();
        let mut tokens = Unique::new();
        for (i, text) in lines.iter().enumerate() {
            if text.is_empty() {
                continue;
            }
            phrases
                .entry(text)
                .and_modify(|v| *v = None)
                .or_insert(Some(i));
            for word in words(text) {
                tokens
                    .entry(word)
                    .and_modify(|v| *v = None)
                    .or_insert(Some(i));
            }
        }
        Self {
            phrases,
            words: tokens,
        }
    }

    fn candidate(
        &self,
        i: usize,
        text: &str,
        other: &Index<'_>,
        reference: &[String],
    ) -> Option<usize> {
        if self.phrases.get(text)? != &Some(i)
            || text.chars().filter(|c| c.is_alphabetic()).count() < 7
        {
            return None;
        }
        let mut tokens = text
            .split_whitespace()
            .filter(|w| w.chars().any(char::is_alphabetic));
        let first = tokens.next()?;
        if !tokens.any(|w| w != first) {
            return None;
        }
        if let Some(exact) = other.phrases.get(text) {
            return *exact;
        }
        // For a non-literal match require two independent words unique on
        // both sides, a single destination, and coverage of both phrases.
        let mut votes = words(text)
            .filter(|w| self.words.get(*w) == Some(&Some(i)))
            .filter_map(|w| other.words.get(w).copied().flatten());
        let target = votes.next()?;
        let mut support = 1;
        for j in votes {
            if j != target {
                return None;
            }
            support += 1;
        }
        let longest = words(text).count().max(words(&reference[target]).count());
        (support >= 2 && support * 3 >= longest * 2).then_some(target)
    }
}

fn infer(
    translated: &[Cue],
    other: &[Cue],
    known: &[Link],
    cuts: bool,
) -> Result<Vec<Link>, String> {
    let main: Vec<_> = translated.iter().map(phrase).collect();
    let reference: Vec<_> = other.iter().map(phrase).collect();
    let a = Index::new(&main);
    let b = Index::new(&reference);
    let mut candidates = Vec::new();
    for (i, text) in main.iter().enumerate() {
        if lookup(known, true, i).is_some() {
            continue;
        }
        if let Some(j) = a.candidate(i, text, &b, &reference) {
            if partner_range(known, true, i).contains(&j) {
                candidates.push((i, j));
            }
        }
    }
    // Reject both halves of any crossing, independent of which one came first.
    let mut ceiling = other.len();
    let mut ordered = vec![true; candidates.len()];
    for (k, &(_, j)) in candidates.iter().enumerate().rev() {
        ordered[k] = j < ceiling;
        ceiling = ceiling.min(j);
    }
    let mut floor = 0;
    let mut evidence: Vec<_> = known
        .iter()
        .map(|l| (l.main[0], l.other[0], true))
        .collect();
    for ((i, j), valid) in candidates.into_iter().zip(ordered) {
        if valid && j >= floor {
            evidence.push((i, j, false));
        }
        floor = floor.max(j + 1);
    }
    evidence.sort_by_key(|p| p.0);
    let agrees = |(i, j, _): (usize, usize, bool), (k, l, _): (usize, usize, bool)| {
        let dx = translated[k]
            .start_ms
            .saturating_sub(translated[i].start_ms);
        let dy = other[l].start_ms.saturating_sub(other[j].start_ms);
        dx > 0 && dy > 0 && dx.abs_diff(dy) <= 800 + dx / 8
    };
    // A phrase needs local corroboration. A real cut may separate two
    // independently supported runs but can't justify a lone outlier.
    let mut strongest = vec![];
    for (k, &current) in evidence.iter().enumerate() {
        let supported = k > 0 && agrees(evidence[k - 1], current)
            || k + 1 < evidence.len() && agrees(current, evidence[k + 1]);
        if current.2 || supported {
            strongest.push(current);
        }
    }
    if strongest.len() == known.len() {
        return Err(WEAK.into());
    }
    if known.is_empty() {
        let n = translated.len().min(other.len());
        let first = strongest[0];
        let last = *strongest.last().unwrap();
        if strongest.len() < if n < 10 { 2 } else { 3 }
            || (last.0 - first.0) * 4 < translated.len() - 1
            || (last.1 - first.1) * 4 < other.len() - 1
            || (!cuts && strongest.windows(2).any(|p| !agrees(p[0], p[1])))
        {
            return Err(WEAK.into());
        }
    }
    Ok(strongest
        .into_iter()
        .filter(|v| !v.2)
        .map(|(i, j, _)| pair(i, j))
        .collect())
}

impl Editor {
    pub(crate) fn sync_translation(
        &mut self,
        ctx: &eframe::egui::Context,
        target: &str,
        translated: Vec<Cue>,
    ) -> Result<(), String> {
        if self.session.pending.is_some() || self.session.proposal.is_some() {
            return Err("Finish the current preview first.".into());
        }
        self.commit()?;
        let (name, other) = self
            .reference
            .as_ref()
            .filter(|(_, r)| self.session.dual_open && !r.is_empty())
            .ok_or("Open the official timing reference in Dual first.")?;
        let language = language::code(target).ok_or("Select a supported target language.")?;
        // A local file need not have a language suffix. A missing label may
        // rely on matching dialogue, but never override a known language.
        if !name.trim().is_empty() && language::code(name) != Some(language) {
            return Err(format!(
                "Choose a locked {language} reference for this translation."
            ));
        }
        if translated.is_empty()
            || translated.len() != self.cues.len()
            || translated.iter().zip(&self.cues).any(|(t, c)| {
                (t.start_ms, t.end_ms) != (c.start_ms, c.end_ms) || t.text.trim().is_empty()
            })
        {
            return Err("The translation must correspond to the current editable cues.".into());
        }
        let source = self.cues.clone();
        let mut clock = source.clone();
        super::offline::restore_clock(&mut clock, &self.links);
        let mut links = confirmed(&clock, other, &self.links, &self.session.pins)?;
        let reference = other.clone();
        let (ends, cuts) = (!self.session.keep_ends, self.session.cuts);
        let (tx, rx) = mpsc::channel();
        let wake = ctx.clone();
        self.suspend(ctx);
        std::thread::spawn(move || {
            let result = (|| {
                let inferred = infer(&translated, &reference, &links, cuts)?;
                let heading = format!(
                    "Translation timing · {} suggested · {} confirmed",
                    inferred.len(),
                    links.len()
                );
                links.extend(inferred);
                // Only the original source and reference enter the timing engine.
                let (out, detail) = anchored::fit(&reference, &clock, &links, false, ends, cuts)?;
                if out.len() != source.len()
                    || out.iter().zip(&source).any(|(a, b)| a.text != b.text)
                {
                    return Err("Timing preview would change the original dialogue.".into());
                }
                let summary = detail.split_once(" · ").map_or_else(
                    || heading.clone(),
                    |(_, tail)| format!("{heading} · {tail}"),
                );
                let mut proposal = Proposal::new(&source, out, summary)?;
                proposal.timing = true;
                Ok(proposal)
            })();
            let _ = tx.send(result);
            wake.request_repaint();
        });
        self.session.pending = Some(rx);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::subtitle_text::parse_srt;
    use eframe::egui::Context;
    use std::time::Duration;

    fn sample() -> (Editor, Vec<Cue>) {
        let main = parse_srt(include_str!("../../docs/samples/spark.de.srt")).unwrap();
        let other = parse_srt(include_str!("../../docs/samples/spark.ar.srt")).unwrap();
        let mut translated = main.clone();
        let text = [
            "<b>إنتظِر لَحْظة!</b>",
            "هل أنت مستعد؟",
            "من يبدأ أولا؟",
            "اريد شمعة شرارة",
            "تفضل",
            "تعال هنا",
            "انظر هنا",
            "هذا جميل جدا",
        ];
        for (c, t) in translated.iter_mut().zip(text) {
            c.text = t.into();
        }
        let editor = Editor::new(
            main,
            "Spark".into(),
            "DE".into(),
            "".into(),
            Some(("AR".into(), other)),
            0,
        )
        .unwrap();
        (editor, translated)
    }

    fn result(editor: &mut Editor) -> Result<Proposal, String> {
        editor
            .session
            .pending
            .take()
            .unwrap()
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
    }

    #[test]
    fn translated_preview_changes_only_timing_and_preserves_a_manual_split() {
        let (mut e, mut translated) = sample();
        // A saved match from an older project can still be many-to-one.
        e.edit_links(vec![Link {
            shared_reference: false,
            main: vec![5, 6],
            other: vec![6],
            before: None,
        }]);
        translated[5].text = "هذا جميل جدا".into(); // conflicting suggestion inside the split
        let saved = e.cues.clone();
        let locked = e.reference.clone();
        let known = e.links.clone();
        let ctx = Context::default();
        e.sync_translation(&ctx, "Arabic", translated).unwrap();
        let p = result(&mut e).unwrap();
        assert!(p.timing && p.summary.contains("suggested"));
        assert_eq!(e.cues, saved);
        assert!(p.cues.iter().zip(&saved).all(|(p, c)| p.text == c.text));
        assert_eq!((p.cues[0].start_ms, p.cues[0].end_ms), (13000, 14600));
        assert_eq!((p.cues[5].start_ms, p.cues[6].end_ms), (22900, 26500));
        e.session.proposal = Some(p);
        e.apply_proposal().unwrap();
        assert_eq!(e.cues[0].start_ms, 13000);
        assert_eq!(e.reference, locked);
        assert_eq!(e.links, known);
        e.undo();
        assert_eq!(e.cues, saved);
        assert_eq!(e.reference, locked);
        assert_eq!(e.links, known);
    }

    #[test]
    fn typed_reference_equals_editable_pairs_must_agree_with_groups() {
        let (mut e, t) = sample();
        e.link(vec![2], vec![3]).unwrap();
        let r = &e.reference.as_ref().unwrap().1;
        let mut clock = e.cues.clone();
        super::super::offline::restore_clock(&mut clock, &e.links);
        let pins = confirmed(&clock, r, &e.links, "2=1, 4=3, 5=4").unwrap();
        assert_eq!(pins, [pair(0, 1), e.links[0].clone(), pair(3, 4)]);
        for wrong in ["0=1", "99=1", "2=3", "5=2", "3=1,2=2", "4=1", "1=x"] {
            e.session.pins = wrong.into();
            assert!(e
                .sync_translation(&Context::default(), "ar", t.clone())
                .is_err());
            assert!(e.session.pending.is_none());
        }
    }

    #[test]
    fn untagged_local_reference_still_requires_matching_dialogue() {
        let (mut e, mut t) = sample();
        let ctx = Context::default();
        e.reference.as_mut().unwrap().0.clear();
        e.sync_translation(&ctx, "AR", t.clone()).unwrap();
        let p = result(&mut e).unwrap();
        assert_eq!(p.cues[0].start_ms, 13_000);
        for cue in &mut t {
            cue.text = "لم يقل أحد ذلك".into();
        }
        e.sync_translation(&ctx, "AR", t).unwrap();
        assert!(result(&mut e).is_err());
    }

    #[test]
    fn wrong_target_stale_timings_or_missing_reference_never_launch_a_job() {
        let (mut e, mut t) = sample();
        let ctx = Context::default();
        assert!(e.sync_translation(&ctx, "FR", t.clone()).is_err());
        t[2].start_ms += 1;
        assert!(e.sync_translation(&ctx, "AR", t.clone()).is_err());
        t[2].start_ms -= 1;
        e.set_reference(None);
        assert!(e.sync_translation(&ctx, "AR", t).is_err());
        assert!(e.session.pending.is_none() && e.session.proposal.is_none());
    }

    #[test]
    fn repeated_brief_and_crossing_translations_do_not_infer_a_timeline() {
        let (mut e, mut t) = sample();
        let saved = e.cues.clone();
        let other = &e.reference.as_ref().unwrap().1;
        for (i, c) in t.iter_mut().enumerate() {
            c.text = other[other.len() - 1 - i].text.clone();
        }
        assert!(infer(&t, other, &[], false).is_err());
        for c in &mut t {
            c.text = "انتظر لحظة".into();
        }
        t[0].text = "تفضل".into();
        e.sync_translation(&Context::default(), "AR", t).unwrap();
        assert!(result(&mut e).err().unwrap().contains("Too few"));
        assert_eq!(e.cues, saved);
        assert!(e.links.is_empty());
    }

    #[test]
    fn distinct_rare_words_allow_a_small_change_in_a_phrase() {
        let strings = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let source = strings(&["heute beginnt die wintersaison", "vorne wartet anna"]);
        let official = strings(&["jetzt beginnt die wintersaison", "anna ist dort"]);
        let a = Index::new(&source);
        let b = Index::new(&official);
        assert_eq!(a.candidate(0, &source[0], &b, &official), Some(0));
        assert_eq!(a.candidate(1, &source[1], &b, &official), None);
    }
}
