use super::*;

fn sample() -> Editor {
    let tracks = [
        (1000, 1750, "[Regen]", "صوت المطر"),
        (2000, 3100, "[Tür fällt zu]", ""),
        (3300, 4900, "LINA: Warte kurz!", "انتظر لحظة!"),
        (4200, 5100, "OMAR: Was ist?", "ما الأمر؟"),
        (5300, 6500, "LINA: Schau mal!", "انظر!"),
    ];
    let mut left = Vec::new();
    let mut right = Vec::new();
    for (start_ms, end_ms, de, ar) in tracks {
        let cue = |text: &str| Cue {
            start_ms,
            end_ms,
            text: text.to_owned(),
        };
        left.push(cue(de));
        if !ar.is_empty() {
            right.push(cue(ar));
        }
    }
    let mut editor = Editor::new(
        left,
        "Night".into(),
        "de".into(),
        String::new(),
        Some(("ar".into(), right)),
        2,
    )
    .unwrap();
    editor.sdh.open = true;
    editor
}

#[test]
fn paired_speakers_and_missing_cues_are_independent_of_row_number() {
    let mut editor = sample();
    let original = editor.reference_snapshot();
    assert_eq!(editor.sdh_kind(false, 0), Some(Kind::Sound));
    assert_eq!(editor.sdh_kind(true, 1), Some(Kind::Sound));
    assert_eq!(editor.aligned_partner(true, 1), None);
    assert_eq!(editor.sdh.speakers.len(), 2);
    for (i, p) in [(2, 1), (3, 3), (4, 1)] {
        let a = editor.caption(true, i, "A").unwrap();
        let b = editor.caption(false, i - 1, "B").unwrap();
        assert_eq!(a.position, Some(p));
        assert_eq!(b.position, a.position);
        assert!(a.color.is_some());
        assert_eq!(a.color, b.color);
    }
    editor.sdh.both = false;
    assert_eq!(editor.caption(false, 1, "B").unwrap().position, None);
    editor.sdh.sounds = Sounds::Hide;
    assert!(editor.caption(false, 0, "B").is_none());
    editor.sdh.sounds = Sounds::Dim;
    assert_eq!(
        editor.caption(false, 0, "B").unwrap().color,
        Some(Color32::from_gray(153))
    );
    assert_eq!(editor.reference_snapshot(), original);
    assert!(!editor.has_edits());
}

#[test]
fn reviewed_cleanup_reindexes_only_retained_rows_and_preserves_links_through_undo() {
    let mut editor = sample();
    let original = editor.cues.clone();
    let other = editor.reference_snapshot();
    editor.link(vec![2], vec![1]).unwrap();
    editor.sdh.remove_labels = true;
    editor.review_sdh().unwrap();
    assert_eq!(editor.cues, original);
    assert_eq!(editor.session.proposal.as_ref().unwrap().removed, 2);
    editor.apply_proposal().unwrap();
    assert_eq!(editor.cues[0].text, "Warte kurz!");
    assert_eq!(editor.links[0].main, [0]);
    assert_eq!(editor.caption(true, 0, "A").unwrap().position, Some(1));
    editor.undo();
    assert_eq!(editor.cues, original);
    assert_eq!(editor.links[0].main, [2]);
    assert_eq!(editor.sdh_kind(true, 1), Some(Kind::Sound));
    editor.redo();
    assert_eq!(editor.cues.len(), 3);
    assert_eq!(editor.reference_snapshot(), other);
}

#[test]
fn manual_classification_wins_and_matched_cues_are_protected() {
    let mut editor = sample();
    editor.link(vec![0], vec![0]).unwrap();
    assert!(editor.review_sdh().is_err());
    editor.sdh.main[0].correction = Some(Kind::Dialogue);
    editor.refresh_alignment();
    editor.review_sdh().unwrap();
    let result = editor.session.proposal.as_ref().unwrap();
    assert_eq!(result.changed, [1]);
    assert_eq!(result.cues[0].text, "[Regen]");
    assert_eq!(result.removed, 1);
}

#[test]
fn style_review_round_trip_keeps_original_srt_and_reference_intact() {
    let mut editor = sample();
    let before = editor.cues.clone();
    let other = editor.reference_snapshot();
    editor.sdh.speakers[0].position = 9;
    editor.review_speakers().unwrap();
    assert_eq!(editor.cues, before);
    editor.apply_proposal().unwrap();
    let text = &editor.cues[2].text;
    assert!(text.starts_with(r"{\an9}"));
    assert_eq!(formatting::plain(text), before[2].text);
    assert_eq!(editor.sdh.speakers.len(), 2);
    assert_eq!(editor.reference_snapshot(), other);
    editor.undo();
    assert_eq!(editor.cues, before);
}

#[test]
fn bilingual_ass_exports_two_independent_coloured_stacks_for_overlap() {
    let mut editor = sample();
    editor.sdh.sounds = Sounds::Hide;
    let original = editor.reference_snapshot();
    let text = editor.styled_ass(true).unwrap();
    assert!(text.contains("\u{200f}انتظر لحظة!\u{200f}"));
    let text = text.replace('\u{200f}', "");
    let rows: Vec<_> = text
        .lines()
        .filter(|l| l.starts_with("Dialogue:"))
        .collect();
    assert_eq!(rows.len(), 5);
    assert!(rows[0].contains("صوت المطر") && rows[1].contains("[Tür fällt zu]"));
    assert!(rows[2].contains(r"{\an1}{\1c&H00D7FF&}LINA: Warte kurz!\N{\1c&H00D7FF&}انتظر لحظة!"));
    assert!(rows[3].contains(r"{\an3}{\1c&HFAEB25&}OMAR: Was ist?\N{\1c&HFAEB25&}ما الأمر؟"));
    assert_eq!(editor.reference_snapshot(), original);
    assert!(!editor.has_edits());
    editor.cues[2].text = r"{\pos(1,1)}No".into();
    assert!(editor.styled_ass(false).is_err());
}

#[test]
fn sync_excludes_sounds_but_keeps_manual_pairs_and_every_original_cue() {
    let mut e = sample();
    let mut fixed = e.reference_snapshot().unwrap();
    for cue in &mut fixed.1 {
        cue.start_ms += 500;
        cue.end_ms += 500;
    }
    e.set_reference(Some(fixed.clone()));
    let before = e.cues.clone();
    e.link(vec![2], vec![1]).unwrap();
    e.sync(&eframe::egui::Context::default(), false).unwrap();
    let proposal = e
        .session
        .pending
        .take()
        .unwrap()
        .recv_timeout(std::time::Duration::from_secs(5))
        .unwrap()
        .unwrap();
    assert!(proposal.summary.contains("3 non-dialogue"));
    assert_eq!(proposal.cues.len(), e.cues.len());
    assert_eq!(e.cues[2].start_ms, before[2].start_ms + 500);
    for (old, new) in before.iter().zip(proposal.cues) {
        assert_eq!(old.text, new.text);
        assert_eq!(old.start_ms + 500, new.start_ms);
    }
    assert_eq!(e.reference_snapshot(), Some(fixed));
}
