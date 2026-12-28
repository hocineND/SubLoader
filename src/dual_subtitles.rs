//! Full-file timing review. Every export uses the exact variant the user sees.
use crate::{
    offset_hint::{self, Suggestion},
    subtitle_formats::{self, Format},
    subtitle_ops::{self, Merged},
    subtitle_text::Cue,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Export {
    #[default]
    Srt,
    Vtt,
    Ass,
    Separate,
    Reversed,
}

impl Export {
    pub const ALL: [Self; 5] = [
        Self::Srt,
        Self::Vtt,
        Self::Ass,
        Self::Separate,
        Self::Reversed,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Srt => "SRT",
            Self::Vtt => "WebVTT",
            Self::Ass => "ASS · stacked",
            Self::Separate => "ASS · separate",
            Self::Reversed => "ASS · reversed",
        }
    }

    pub fn format(self) -> Format {
        match self {
            Self::Srt => Format::Srt,
            Self::Vtt => Format::Vtt,
            _ => Format::Ass,
        }
    }
}

/// Calculate in reference-first order, then restore display order for every output.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Timing {
    pub bottom_reference: bool,
    pub tolerance: u64,
    pub match_endings: bool,
}

impl Timing {
    pub fn order<T>(self, a: T, b: T) -> [T; 2] {
        if self.bottom_reference {
            [b, a]
        } else {
            [a, b]
        }
    }
}

pub(crate) struct Review {
    pub original_moving: Vec<Cue>,
    fixed: Vec<Cue>,
    pub timing: Timing,
    pub baseline: Variant,
    pub timing_note: String,
    pub drift: bool,
    pub alternative: Option<(Suggestion, Variant)>,
}

pub(crate) struct Variant {
    moving: Vec<Cue>,
    pub matched_endings: usize,
    pub merged: Merged,
    pub adjusted: usize,
    /// Indices into merged.cues (including intervals after the initial preview page).
    pub gaps: Vec<usize>,
    pub shared_ms: u64,
    pub active_ms: u64,
}

impl Variant {
    fn build(fixed: &[Cue], input: &[Cue], timing: Timing, shift: i64) -> Result<Self, String> {
        // Never clip or drop an opening line to make a suggestion work.
        let mut moving = input.to_vec();
        for cue in &mut moving {
            cue.start_ms = cue
                .start_ms
                .checked_add_signed(shift)
                .ok_or("Shift outside timeline")?;
            cue.end_ms = cue
                .end_ms
                .checked_add_signed(shift)
                .ok_or("Shift outside timeline")?;
        }
        subtitle_ops::align_bottom(fixed, &mut moving, timing.tolerance)?;
        // Zero tolerance is an explicit request to preserve exact boundaries.
        let matched_endings = if timing.match_endings && timing.tolerance != 0 {
            crate::endings::adjust(fixed, &mut moving)
        } else {
            0
        };
        let adjusted = moving
            .iter()
            .zip(input)
            .filter(|(new, old)| {
                Some(new.start_ms) != old.start_ms.checked_add_signed(shift)
                    || Some(new.end_ms) != old.end_ms.checked_add_signed(shift)
            })
            .count();
        let [top, bottom] = timing.order(fixed, moving.as_slice());
        let merged = subtitle_ops::merge_tracks(top, bottom)?;
        let mut gaps = Vec::new();
        // Sweep output is disjoint. A split line or a second speaker never double counts time.
        let (mut shared_ms, mut active_ms) = (0, 0);
        for (i, cue) in merged.cues.iter().enumerate() {
            let duration = cue.end_ms - cue.start_ms;
            active_ms += duration;
            let (a, b) = merged.lines(i);
            if a.is_empty() || b.is_empty() {
                gaps.push(i);
            } else {
                shared_ms += duration;
            }
        }
        Ok(Self {
            moving,
            merged,
            adjusted,
            matched_endings,
            gaps,
            shared_ms,
            active_ms,
        })
    }

    pub fn overlap(&self) -> f64 {
        100. * self.shared_ms as f64 / self.active_ms.max(1) as f64
    }

    pub fn count(&self, gaps_only: bool) -> usize {
        if gaps_only {
            self.gaps.len()
        } else {
            self.merged.cues.len()
        }
    }

    pub fn index(&self, visible: usize, gaps_only: bool) -> usize {
        if gaps_only {
            self.gaps[visible]
        } else {
            visible
        }
    }
}

impl Review {
    #[cfg(test)]
    pub fn build(top: Vec<Cue>, bottom: Vec<Cue>, tolerance: u64) -> Result<Self, String> {
        Self::evaluate(
            top,
            bottom,
            Timing {
                bottom_reference: false,
                tolerance,
                match_endings: true,
            },
            None,
            None,
        )
    }

    /// The first track always provides the clock, irrespective of placement.
    pub fn evaluate(
        fixed: Vec<Cue>,
        moving: Vec<Cue>,
        timing: Timing,
        translation: Option<&[Cue]>,
        semantic: Option<crate::matching::Fit>,
    ) -> Result<Self, String> {
        let multilingual = semantic.is_some();
        if fixed.is_empty() || moving.is_empty() {
            return Err("Both SRT files must contain dialogue.".into());
        }
        let baseline = Variant::build(&fixed, &moving, timing, 0)?;
        // A weak or unexportable alternative must never invalidate the working baseline.
        let mut alternative = if !multilingual && translation.is_none() && baseline.overlap() <= 90.
        {
            offset_hint::suggest(&fixed, &moving).and_then(|hint| {
                let shifted = Variant::build(&fixed, &moving, timing, hint.shift_ms).ok()?;
                (shifted.overlap() >= 60. && shifted.overlap() >= baseline.overlap() + 10.)
                    .then_some((hint, shifted))
            })
        } else {
            None
        };
        let mut timing_note = String::new();
        let mut drift = false;
        if multilingual || translation.is_some() || baseline.overlap() < 90. {
            match semantic
                .map(Ok)
                .unwrap_or_else(|| crate::matching::estimate(&fixed, &moving, translation))
            {
                Ok(fit) => {
                    let e = fit.estimate;
                    let adjusted = Variant::build(&fixed, &fit.corrected, timing, 0)?;
                    let kind = if multilingual {
                        "Multilingual model"
                    } else if translation.is_some() {
                        "Translated dialogue"
                    } else {
                        "Timing"
                    };
                    timing_note=format!("{kind} · {} anchors across {} reference cues · {:.1} ms residual · {:+.2}% drift · {:+.0} ms offset",e.anchors,fixed.len(),e.residual_ms,(e.scale-1.)*100.,e.offset_ms);
                    if adjusted.overlap() >= 60. && adjusted.overlap() >= baseline.overlap() + 5. {
                        drift = true;
                        alternative = Some((
                            Suggestion {
                                shift_ms: e.offset_ms.round() as i64,
                                anchors: e.anchors,
                            },
                            adjusted,
                        ));
                    } else {
                        timing_note.push_str(" · No substantial improvement");
                    }
                }
                Err(e) if translation.is_some() || e.starts_with("Abrupt") => {
                    timing_note = e;
                    alternative = None;
                }
                Err(_) => {}
            }
        }
        Ok(Self {
            original_moving: moving,
            drift,
            timing_note,
            fixed,
            timing,
            baseline,
            alternative,
        })
    }

    // A suggested correction is useful for manual review even when the evidence
    // is too weak to choose it as the initial preview of a video-matched pair.
    pub fn strong_correction(&self) -> bool {
        let Some((hint, corrected)) = &self.alternative else {
            return false;
        };
        let moving = &self.baseline.moving;
        let span = |track: &[Cue]| match (track.first(), track.last()) {
            (Some(first), Some(last)) => last.start_ms.saturating_sub(first.start_ms),
            _ => 0,
        };
        hint.anchors >= 8
            && hint.anchors * 5 >= self.fixed.len().max(moving.len()) * 3
            && span(&self.fixed).min(span(moving)) >= 60_000
            && hint.shift_ms.unsigned_abs() <= 30_000
            && corrected.overlap() >= 90.
            && corrected.overlap() >= self.baseline.overlap() + 10.
    }

    pub fn current(&self, shifted: bool) -> &Variant {
        match (shifted, &self.alternative) {
            (true, Some((_, alternative))) => alternative,
            _ => &self.baseline,
        }
    }

    pub fn tracks(&self, shifted: bool) -> [&[Cue]; 2] {
        self.timing
            .order(&self.fixed, &self.current(shifted).moving)
    }

    pub fn untranslated(&self, shifted: bool) -> Vec<Cue> {
        let [top, bottom] = self.tracks(shifted);
        let mut spans: Vec<_> = bottom.iter().map(|c| (c.start_ms, c.end_ms)).collect();
        let mut end = 0;
        for span in &mut spans {
            end = end.max(span.1);
            span.1 = end;
        }
        top.iter()
            .filter(|c| {
                let i = spans.partition_point(|s| s.0 < c.end_ms);
                i == 0 || spans[i - 1].1 <= c.start_ms
            })
            .cloned()
            .collect()
    }
    #[cfg(test)]
    pub fn export(&self, kind: Export, shifted: bool) -> Result<String, String> {
        self.player_export(kind, shifted, false)
    }
    pub fn player_export(
        &self,
        kind: Export,
        shifted: bool,
        marks: bool,
    ) -> Result<String, String> {
        let view = self.current(shifted);
        if matches!(kind, Export::Separate | Export::Reversed) {
            let [top, bottom] = self.tracks(shifted);
            let top = crate::rtl::protect(top, marks)?;
            let bottom = crate::rtl::protect(bottom, marks)?;
            return if kind == Export::Separate {
                subtitle_formats::positioned_ass(&top, &bottom)
            } else {
                subtitle_formats::positioned_ass(&bottom, &top)
            };
        }
        let cues = crate::rtl::protect(&view.merged.cues, marks)?;
        if kind == Export::Srt {
            return Ok(crate::subtitle_text::write_srt(&cues));
        }
        subtitle_formats::write(&cues, kind.format())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cue(start_ms: u64, end_ms: u64, text: &str) -> Cue {
        Cue {
            start_ms,
            end_ms,
            text: text.into(),
        }
    }

    #[test]
    fn gaps_exclude_partially_covered_dialogue() {
        let r = Review::build(
            vec![
                cue(0, 1000, "a"),
                cue(1000, 2000, "b"),
                cue(2000, 3000, "c"),
            ],
            vec![cue(500, 1200, "ab")],
            0,
        )
        .unwrap();
        assert_eq!(r.untranslated(false), vec![cue(2000, 3000, "c")]);
    }
    #[test]
    fn coverage_excludes_silence_and_overlapping_speakers_count_once() {
        let top = vec![cue(100, 300, "Eins\nZwei"), cue(150, 200, "Drei")];
        let bottom = vec![cue(100, 300, "واحد\nاثنان"), cue(10_000, 10_100, "ثلاثة")];
        let review = Review::build(top, bottom, 0).unwrap();
        let view = review.current(false);
        assert_eq!((view.active_ms, view.shared_ms), (300, 200));
        assert_eq!(view.merged.lines(1), ("Eins\nZwei\nDrei", "واحد\nاثنان"));
        assert_eq!(view.gaps, vec![3]);
        assert!(review.alternative.is_none());
    }

    #[test]
    fn identical_adjacent_text_switching_track_does_not_invent_a_pair() {
        let review = Review::build(vec![cue(0, 100, "OK")], vec![cue(100, 200, "OK")], 0).unwrap();
        let v = review.current(false);
        assert_eq!(v.merged.lines(0), ("OK", ""));
        assert_eq!(v.merged.lines(1), ("", "OK"));
        assert_eq!(v.overlap(), 0.);
        assert_eq!(v.count(true), 2);
    }

    #[test]
    fn late_unmatched_dialogue_is_visible_and_exported() {
        let top: Vec<_> = (0..603)
            .map(|i| cue(i * 5000, i * 5000 + 1000, "Hallo"))
            .collect();
        let mut bottom = top.clone();
        bottom.remove(579);
        let review = Review::build(top, bottom, 200).unwrap();
        let v = review.current(false);
        assert_eq!(v.count(true), 1);
        assert_eq!(v.index(0, true), 579);
        assert_eq!(v.merged.lines(579), ("Hallo", ""));
        assert_eq!(
            crate::subtitle_text::parse_srt(&review.export(Export::Srt, false).unwrap())
                .unwrap()
                .len(),
            603
        );
    }

    #[test]
    fn combined_srt_can_exceed_the_single_file_cue_limit() {
        let top = (0..25_001).map(|i| cue(i * 10, i * 10 + 4, "A")).collect();
        let bottom = (0..25_001)
            .map(|i| cue(i * 10 + 5, i * 10 + 9, "B"))
            .collect();
        let review = Review::build(top, bottom, 0).unwrap();
        let output = review.export(Export::Srt, false).unwrap();
        assert_eq!(output.matches(" --> ").count(), 50_002);
    }

    #[test]
    fn handbook_samples_preserve_the_unmatched_farewell_and_placement() {
        let load = |t: &str| crate::subtitle_text::parse_srt(t).unwrap();
        let top = load(include_str!("../docs/samples/morning.de.srt"));
        let bottom = load(include_str!("../docs/samples/morning.ar.srt"));
        let exact = Review::build(top.clone(), bottom.clone(), 0).unwrap();
        assert_eq!(exact.baseline.count(true), 3);
        let review = Review::build(top, bottom, 200).unwrap();
        let v = review.current(false);
        assert_eq!((v.count(false), v.count(true), v.adjusted), (2, 1, 1));
        assert_eq!(v.merged.lines(v.gaps[0]), ("", "إلى اللقاء."));
        let normal = review.export(Export::Separate, false).unwrap();
        let reversed = review.export(Export::Reversed, false).unwrap();
        assert!(normal.contains("0:00:01.10,0:00:03.10,Top,,0,0,0,,Guten Morgen!"));
        assert!(reversed.contains("0:00:01.10,0:00:03.10,Bottom,,0,0,0,,Guten Morgen!"));
        assert!(reversed.contains(",Top,,0,0,0,,إلى اللقاء."));
        for kind in [Export::Srt, Export::Vtt] {
            assert!(review
                .export(kind, false)
                .unwrap()
                .contains("Guten Morgen!\nصباح الخير!"));
        }
    }

    #[test]
    fn preview_shift_is_reversible_and_all_exporters_follow_it() {
        let mut start = 6500;
        let mut top = Vec::new();
        let mut bottom = Vec::new();
        for k in 0..40 {
            let end = start + 950 + (k * 751 + k * k * 17 + k * k * k * 5) % 1470;
            top.push(cue(start, end, "Guten Tag!"));
            bottom.push(cue(start + 2500, end + 2500, "مرحبًا"));
            start += 4020 + (k * 659 + k * k * 141 + k * k * k * 13) % 1710;
        }
        let review = Review::build(top, bottom, 200).unwrap();
        let (hint, shifted) = review.alternative.as_ref().unwrap();
        assert!(review.strong_correction());
        assert_eq!(hint.shift_ms, -2500);
        assert_eq!(shifted.overlap(), 100.);
        assert_eq!(shifted.adjusted, 0);
        for kind in Export::ALL {
            let original = review.export(kind, false).unwrap();
            let changed = review.export(kind, true).unwrap();
            assert_ne!(original, changed);
            assert_eq!(original, review.export(kind, false).unwrap());
            let cues = subtitle_formats::parse(&changed, kind.format()).unwrap();
            assert!(cues
                .iter()
                .any(|c| c.start_ms == 6500 && c.text.contains("مرحبًا")));
        }
    }

    #[test]
    fn video_preview_accepts_gradual_drift_and_stops_at_an_inserted_scene() {
        let top: Vec<_> = (0..18)
            .map(|i| {
                let t = 5000 + i * 12000 + (i * i % 11) * 450;
                cue(t, t + 1500, "Hallo")
            })
            .collect();
        let mut bottom = top.clone();
        for c in &mut bottom {
            c.start_ms = c.start_ms * 101 / 100;
            c.end_ms = c.end_ms * 101 / 100;
        }
        let review = Review::build(top.clone(), bottom.clone(), 200).unwrap();
        assert!(review.drift && review.strong_correction());
        for cue in &mut bottom[9..] {
            cue.start_ms += 6000;
            cue.end_ms += 6000;
        }
        let cut = Review::build(top, bottom, 200).unwrap();
        assert!(!cut.strong_correction());
        assert!(cut.alternative.is_none());
    }

    #[test]
    fn bottom_clock_keeps_placement_and_fixes_only_repeated_tails() {
        let arabic = vec![
            cue(18060, 20062, "أ"),
            cue(20229, 21813, "ب"),
            cue(22856, 24650, "ج"),
            cue(24816, 26652, "د"),
        ];
        let german = vec![
            cue(18060, 20062, "A"),
            cue(20229, 22147, "B"),
            cue(22856, 24650, "C"),
            cue(24816, 26985, "D"),
            cue(30000, 31000, "E"),
        ];
        let run = |tolerance, match_endings| {
            Review::evaluate(
                arabic.clone(),
                german.clone(),
                Timing {
                    bottom_reference: true,
                    tolerance,
                    match_endings,
                },
                None,
                None,
            )
            .unwrap()
        };
        let r = run(200, true);
        let v = r.current(false);
        assert_eq!(
            (v.count(false), v.count(true), v.matched_endings, v.adjusted),
            (5, 1, 2, 2)
        );
        assert_eq!(r.tracks(false)[1], arabic);
        assert_eq!(v.merged.lines(1), ("B", "ب"));
        assert_eq!(r.untranslated(false), vec![german[4].clone()]);
        let srt = crate::subtitle_text::parse_srt(&r.export(Export::Srt, false).unwrap()).unwrap();
        assert_eq!(srt[1], cue(20229, 21813, "B\nب"));
        assert_eq!(srt[3], cue(24816, 26652, "D\nد"));
        let ass = r.export(Export::Separate, false).unwrap();
        assert!(ass.contains("0:00:21.82,Top,,0,0,0,,B"));
        assert!(ass.contains("0:00:21.82,Bottom,,0,0,0,,ب"));
        for exact in [run(0, true), run(200, false)] {
            assert_eq!(exact.tracks(false)[0], german);
            assert_eq!(exact.baseline.count(true), 3);
        }
        let other = Review::build(german.clone(), arabic, 200).unwrap();
        assert_eq!(other.tracks(false)[0], german);
        assert_eq!(other.tracks(false)[1][1].end_ms, 22147);
    }

    #[test]
    fn no_shift_may_discard_a_cue_or_wrap_a_timestamp() {
        let exact = Timing {
            bottom_reference: false,
            tolerance: 0,
            match_endings: true,
        };
        assert!(Variant::build(&[], &[cue(1, 2, "A")], exact, -2).is_err());
        assert!(Variant::build(&[], &[cue(u64::MAX - 2, u64::MAX, "B")], exact, 1).is_err());
        assert!(Review::build(vec![], vec![cue(1, 2, "B")], 0).is_err());
    }
}
