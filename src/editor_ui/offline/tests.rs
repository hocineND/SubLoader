use super::*;
use eframe::egui::Context;

fn c(start_ms: u64, end_ms: u64, text: &str) -> Cue {
    Cue {
        start_ms,
        end_ms,
        text: text.to_owned(),
    }
}
fn fixture(a: Vec<Cue>, b: Vec<Cue>) -> Editor {
    Editor::new(
        a,
        "Film".into(),
        "DE".into(),
        String::new(),
        Some(("AR".into(), b)),
        0,
    )
    .unwrap()
}
fn preview(e: &mut Editor) -> Result<Proposal, String> {
    assert!(!e.session.ai);
    e.sync(&Context::default(), false)?;
    e.session
        .pending
        .take()
        .unwrap()
        .recv_timeout(std::time::Duration::from_secs(8))
        .unwrap()
}
fn time(c: &Cue) -> (u64, u64) {
    (c.start_ms, c.end_ms)
}
fn letter() -> Editor {
    fixture(
        vec![c(
            1_744_743,
            1_748_956,
            "Ich freue mich auf Ihre Antwort.\nMit besten Grüßen, Lena Berger.\"",
        )],
        vec![
            c(1_744_743, 1_746_119, "أتطلع إلى ردكم."),
            c(1_746_203, 1_748_163, "مع أطيب التحيات، لينا بيرغر."),
            c(1_748_247, 1_750_249, "كيف يمكننا مساعدتك؟"),
        ],
    )
}

#[test]
fn one_short_pair_snaps_both_boundaries_on_drag_and_smart_sync() {
    let mut e = fixture(
        vec![c(207290, 209917, "- Der Brief ist da.\n- Lies vor.")],
        vec![c(207332, 208875, "- وصلت الرسالة.\n- اقرأها.")],
    );
    let original = e.cues.clone();
    let reference = e.reference.clone();
    e.link(vec![0], vec![0]).unwrap();
    assert_eq!(time(&e.cues[0]), (207332, 208875));
    assert_eq!(e.session.play.position, 207332);
    assert_eq!(e.draft.text, original[0].text);
    e.undo();
    assert!(e.links.is_empty());
    assert_eq!(original, e.cues);
    let p = preview(&mut e).unwrap();
    assert_eq!(p.offline.as_ref().unwrap().rows[0].state, Status::High);
    assert_eq!(original, e.cues);
    e.session.proposal = Some(p);
    e.apply_proposal().unwrap();
    assert_eq!(time(&e.cues[0]), (207332, 208875));
    assert_eq!(e.reference, reference);
    assert!(e.links.is_empty());
    e.undo();
    assert_eq!(e.cues, original);
}

#[test]
fn split_preserves_the_reference_pause_and_unanswered_question() {
    let mut e = letter();
    let old = e.cues.clone();
    let reference = e.reference.clone();
    let p = preview(&mut e).unwrap();
    let rows = &p.offline.as_ref().unwrap().rows;
    assert_eq!(rows.len(), 2);
    assert_eq!((rows[0].state, rows[0].other.clone()), (Status::High, 0..2));
    assert!(rows[1].main.is_empty() && rows[1].state == Status::Unmatched);
    assert_eq!(e.cues, old);
    e.session.proposal = Some(p);
    e.apply_proposal().unwrap();
    assert_eq!(
        e.cues,
        [
            c(1744743, 1746119, "Ich freue mich auf Ihre Antwort."),
            c(1746203, 1748163, "Mit besten Grüßen, Lena Berger.\""),
        ]
    );
    assert_eq!(e.aligned_partner(false, 2), None);
    assert!(e
        .session
        .main
        .active(&e.cues, 1746150, 1746151)
        .next()
        .is_none());
    let saved = crate::subtitle_text::write_srt(&e.cues);
    assert_eq!(crate::subtitle_text::parse_srt(&saved).unwrap(), e.cues);
    e.undo();
    assert_eq!(e.cues, old);
    e.redo();
    assert_eq!(e.cues.len(), 2);
    assert_eq!(e.reference, reference);
}

#[test]
fn splitting_before_an_anchor_remaps_links_and_undo_restores_group_and_clock() {
    let mut e = letter();
    e.cues.push(c(1750500, 1752000, "Danke."));
    e.reference
        .as_mut()
        .unwrap()
        .1
        .push(c(1750500, 1752000, "شكرا."));
    let mut e = fixture(e.cues, e.reference.unwrap().1);
    let old = e.cues.clone();
    e.link(vec![1], vec![3]).unwrap();
    let links = e.links.clone();
    let p = preview(&mut e).unwrap();
    e.session.proposal = Some(p);
    e.apply_proposal().unwrap();
    assert_eq!(e.links[0].main, [2]);
    assert_eq!(e.links[0].other, [3]);
    assert_eq!(e.selected, 2);
    assert_eq!(e.cues[2].text, "Danke.");
    e.undo();
    assert_eq!(e.cues, old);
    assert_eq!(e.links, links);
    e.redo();
    assert_eq!(e.links[0].main, [2]);
}

#[test]
fn manual_split_is_a_single_undo_step_and_preserves_a_later_link() {
    let mut e = letter();
    e.cues.push(c(1751000, 1753000, "Hallo."));
    e.reference
        .as_mut()
        .unwrap()
        .1
        .push(c(1751005, 1753120, "مرحبا."));
    let mut e = fixture(e.cues, e.reference.unwrap().1);
    e.link(vec![1], vec![3]).unwrap();
    let original = e.cues.clone();
    let before = e.links.clone();
    e.link(vec![0], vec![1, 0]).unwrap();
    assert_eq!(e.links[1].main, [2]);
    assert_eq!(e.links[0].main, [0, 1]);
    assert_eq!(e.links[0].other, [0, 1]);
    assert_eq!(e.cues[1].start_ms, 1746203);
    assert_eq!(e.cues[1].end_ms, 1748163);
    e.undo();
    assert_eq!(e.cues, original);
    assert_eq!(e.links, before);
    e.redo();
    assert_eq!(e.links[1].main, [2]);
}

#[test]
fn uncertain_words_require_an_explicit_choice_and_protected_text_survives() {
    let mut e = fixture(
        vec![c(0, 3600, "Ein Satz\nmit unklaren Grenzen.")],
        vec![
            c(0, 1150, "مرحبا!"),
            c(1200, 2390, "انتظر."),
            c(2400, 3600, "شكرا."),
        ],
    );
    let mut p = preview(&mut e).unwrap();
    let row = &mut p.offline.as_mut().unwrap().rows[0];
    assert_eq!(row.state, Status::Review);
    assert!(!row.accept);
    assert_eq!(row.output(&e.cues), e.cues);
    row.accept = true;
    e.session.proposal = Some(p);
    e.apply_proposal().unwrap();
    assert_eq!(e.cues.len(), 3);
    e.undo();
    assert_eq!(e.cues.len(), 1);
    let mut styled = fixture(
        vec![c(0, 3000, "<i>Hallo. Danke.</i>")],
        vec![c(0, 1400, "مرحبا."), c(1500, 3000, "شكرا.")],
    );
    let p = preview(&mut styled).unwrap();
    let row = &p.offline.unwrap().rows[0];
    assert_eq!(row.state, Status::Review);
    assert!(row.after.is_empty());
    assert_eq!(p.cues, styled.cues);
}

#[test]
fn repeated_smart_sync_never_applies_anchor_offset_twice() {
    let mut e = fixture(
        vec![c(10, 1100, "Eins."), c(1600, 2500, "Zwei.")],
        vec![c(2010, 3100, "واحد."), c(3600, 4500, "اثنان.")],
    );
    e.link(vec![0], vec![0]).unwrap();
    let p = preview(&mut e).unwrap();
    e.session.proposal = Some(p);
    e.apply_proposal().unwrap();
    assert_eq!(time(&e.cues[1]), (3600, 4500));
    assert_eq!(e.links[0].before, None);
    assert!(preview(&mut e).is_err());
    e.undo();
    assert_eq!(e.links[0].before, Some((10, 1100)));
    let p = preview(&mut e).unwrap();
    assert_eq!(time(&p.cues[1]), (3600, 4500));
}

#[test]
fn zero_delay_can_have_an_isolated_mismatched_end() {
    let a: Vec<_> = (0..10)
        .map(|i| c(1000 + i * 3000, 2450 + i * 3000, "Los!"))
        .collect();
    let mut b = a.clone();
    b[4].end_ms -= 247;
    let mut e = fixture(a, b.clone());
    let p = preview(&mut e).unwrap();
    assert_eq!(p.cues, b);
    assert_eq!(p.changed.len(), 1);
}

#[test]
fn many_to_many_preserves_words_and_uses_each_exact_interval() {
    let mut e = fixture(
        vec![
            c(0, 1400, "Guten Tag. Du"),
            c(1500, 3000, "bist hier. Danke!"),
        ],
        vec![
            c(0, 950, "مرحبا."),
            c(1000, 1950, "أنت هنا."),
            c(2000, 3000, "شكرا."),
        ],
    );
    let p = preview(&mut e).unwrap();
    assert_eq!(p.cues.len(), 3);
    assert_eq!(p.cues[0].text, "Guten Tag.");
    assert_eq!(p.cues[1].text.replace('\n', " "), "Du bist hier.");
    assert_eq!(p.cues[2].text, "Danke!");
    assert!(p
        .cues
        .iter()
        .map(time)
        .eq(e.reference.as_ref().unwrap().1.iter().map(time)));
    assert!(same_words(&e.cues, &p.cues));
}

#[test]
fn a_turn_split_across_two_lines_requires_consent_to_move_the_break() {
    let mut e = fixture(
        vec![
            c(10374, 12710, "Ich bin wegen Ihrer Tochter hier."),
            c(12876, 15212, "- Lena.\n- Worum geht es?"),
        ],
        vec![
            c(10332, 14044, "أنا هنا بخصوص\nابنتكما، لينا."),
            c(14127, 15462, "ما الأمر بالضبط؟"),
        ],
    );
    let original = e.cues.clone();
    let mut p = preview(&mut e).unwrap();
    let row = &mut p.offline.as_mut().unwrap().rows[0];
    assert_eq!(row.state, Status::Review);
    assert_eq!(p.cues, original);
    assert_eq!(
        row.after[0].text,
        "Ich bin wegen Ihrer Tochter hier.\n- Lena."
    );
    assert_eq!(row.after[1].text, "- Worum geht es?");
    row.accept = true;
    e.session.proposal = Some(p);
    e.apply_proposal().unwrap();
    assert_eq!(time(&e.cues[0]), (10332, 14044));
    assert_eq!(time(&e.cues[1]), (14127, 15462));
    assert!(same_words(&original, &e.cues));
    e.undo();
    assert_eq!(e.cues, original);
}

#[test]
fn automatic_merge_retains_both_lines_and_can_be_reversed() {
    let mut e = fixture(
        vec![c(0, 950, "Los!"), c(1000, 2500, "Komm mit!")],
        vec![c(0, 2500, "هيا، تعال معي!")],
    );
    let old = e.cues.clone();
    let proposal = preview(&mut e).unwrap();
    assert_eq!(proposal.cues, [c(0, 2500, "Los!\nKomm mit!")]);
    e.session.proposal = Some(proposal);
    e.apply_proposal().unwrap();
    assert_eq!(e.cues.len(), 1);
    e.undo();
    assert_eq!(e.cues, old);
}

#[test]
fn sample_files_keep_ambiguous_text_and_export_only_the_selected_groups() {
    use crate::subtitle_text::{parse_srt, write_srt};
    let de = parse_srt(include_str!("../../../docs/samples/intervals.de.srt")).unwrap();
    let ar = parse_srt(include_str!("../../../docs/samples/intervals.ar.srt")).unwrap();
    let mut e = fixture(de.clone(), ar.clone());
    let p = preview(&mut e).unwrap();
    let rows = &p.offline.as_ref().unwrap().rows;
    assert_eq!(rows.iter().filter(|r| r.state == Status::Review).count(), 1);
    assert_eq!(
        rows.iter().filter(|r| r.state == Status::Unmatched).count(),
        1
    );
    assert_eq!(p.cues[4], de[3]);
    assert_eq!(p.cues[5].text, "Ja.\nDanke.");
    e.session.proposal = Some(p);
    e.apply_proposal().unwrap();
    assert_eq!(e.aligned_partner(false, 3), None);
    let parsed = parse_srt(&write_srt(e.for_save().unwrap())).unwrap();
    assert_eq!(parsed, e.cues);
    assert!(same_words(&de, &parsed));
    e.undo();
    assert_eq!(e.cues, de);
    let mut p = preview(&mut e).unwrap();
    for row in &mut p.offline.as_mut().unwrap().rows {
        if row.state == Status::Review {
            row.accept = true;
        }
    }
    e.session.proposal = Some(p);
    e.apply_proposal().unwrap();
    assert!(e.cues.iter().map(time).eq(ar
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != 3)
        .map(|(_, c)| time(c))));
    assert_eq!(e.reference.unwrap().1, ar);
}

#[test]
fn one_manual_pin_uses_reference_end_even_without_rhythm() {
    let mut e = fixture(vec![c(1540, 3220, "Hallo.")], vec![c(4500, 5100, "مرحبا.")]);
    e.session.pins = "1=1".into();
    let p = preview(&mut e).unwrap();
    assert_eq!(time(&p.cues[0]), (4500, 5100));
    assert_eq!(p.offline.as_ref().unwrap().rows[0].state, Status::Manual);
    e.session.proposal = Some(p);
    e.apply_proposal().unwrap();
    assert!(e.links.is_empty());
    assert_eq!(e.cues[0].text, "Hallo.");
}

#[test]
fn mixed_choices_check_the_boundary_across_a_reference_only_gap() {
    let a = vec![c(1000, 1900, "Hallo."), c(2100, 3200, "Danke.")];
    let b = vec![
        c(1000, 2350, "مرحبا."),
        c(2351, 2420, "آه!"),
        c(2421, 3150, "شكرا."),
    ];
    let mut rows = vec![
        ReviewRow {
            baseline: vec![],
            decided: false,
            classification: None,
            main: 0..1,
            other: 0..1,
            after: vec![c(1000, 2350, "Hallo.")],
            state: Status::High,
            accept: true,
            concern: None,
        },
        ReviewRow {
            baseline: vec![],
            decided: false,
            classification: None,
            main: 1..1,
            other: 1..2,
            after: vec![],
            state: Status::Unmatched,
            accept: true,
            concern: None,
        },
        ReviewRow {
            baseline: vec![],
            decided: false,
            classification: None,
            main: 1..2,
            other: 2..3,
            after: vec![c(2421, 3150, "Danke.")],
            state: Status::Review,
            accept: false,
            concern: None,
        },
    ];
    guard_boundaries(&mut rows, &a, &b);
    assert_eq!(rows[0].state, Status::Review);
    assert!(rows[0].concern == Some(Concern::Overlap) && !rows[0].accept);
    assert_eq!(new_overlap(&rows, &a, &b), None);
    rows[0].accept = true;
    assert_eq!(new_overlap(&rows, &a, &b), Some((0, 1)));
    let mut e = fixture(a.clone(), b.clone());
    let mut p = preview(&mut e).unwrap();
    p.offline = Some(Review { rows });
    e.session.proposal = Some(p);
    assert!(e.apply_proposal().unwrap_err().contains("overlap"));
    assert_eq!(e.cues, a);
    let review = e
        .session
        .proposal
        .as_mut()
        .unwrap()
        .offline
        .as_mut()
        .unwrap();
    review.rows[2].accept = true;
    assert_eq!(new_overlap(&review.rows, &a, &b), None);
    e.apply_proposal().unwrap();
    assert_eq!(time(&e.cues[0]), time(&b[0]));
    assert_eq!(time(&e.cues[1]), time(&b[2]));
    e.undo();
    assert_eq!(e.cues, a);
}

#[test]
fn simultaneous_dialogue_in_the_reference_is_allowed() {
    let mut e = fixture(
        vec![c(1000, 2090, "Hallo."), c(2100, 3200, "Danke.")],
        vec![c(1000, 2210, "مرحبا."), c(2110, 3150, "شكرا.")],
    );
    let p = preview(&mut e).unwrap();
    assert!(p
        .offline
        .as_ref()
        .unwrap()
        .rows
        .iter()
        .all(|r| r.state == Status::High));
    e.session.proposal = Some(p);
    e.apply_proposal().unwrap();
    assert_eq!(time(&e.cues[0]), (1000, 2210));
    assert_eq!(time(&e.cues[1]), (2110, 3150));
}

#[test]
fn two_short_replies_can_share_a_shorter_reference_interval() {
    let mut e = fixture(
        vec![c(0, 1376, "Nein!"), c(1543, 2919, "Nein!")],
        vec![c(0, 2377, "\u{202b}لا! لا!\u{202c}")],
    );
    let p = preview(&mut e).unwrap();
    assert_eq!(p.cues, [c(0, 2377, "Nein!\nNein!")]);
    assert_eq!(p.offline.unwrap().rows[0].state, Status::High);
}

#[test]
fn split_with_a_different_speaker_count_or_question_needs_review() {
    for line in [
        "\u{202b}- أهلاً.\u{202c}\n\u{202b}- نعم.\u{202c}",
        "\u{202b}مرحبا؟\u{202c}",
    ] {
        let mut e = fixture(
            vec![c(0, 3300, "Hallo. Geh!")],
            vec![c(0, 1600, line), c(1601, 3300, "اذهب!")],
        );
        let p = preview(&mut e).unwrap();
        assert_eq!(p.cues, e.cues);
        let row = &p.offline.unwrap().rows[0];
        assert_eq!(row.state, Status::Review);
        assert_eq!(row.after.len(), 2);
        assert!(!row.accept);
    }
}

#[test]
fn repetition_and_readability_are_checked_after_reflow() {
    let b = [c(0, 1000, "قف!"), c(1001, 3500, "اهدأ!")];
    let repeated = [c(0, 1000, "Halt!"), c(1001, 3500, "Halt!")];
    assert_eq!(check_parts(&repeated, &b), Some(Concern::Repeated));
    assert_eq!(check_parts(&repeated, &repeated), None);
    let rushed = [
        c(0, 1000, "Du musst jetzt unbedingt gehen."),
        c(1001, 3500, "Los!"),
    ];
    assert_eq!(check_parts(&rushed, &b), Some(Concern::Pace));
    let crowded = [c(0, 3500, "Auf\ndie Plätze,\nfertig!")];
    assert_eq!(check_parts(&crowded, &b[..1]), Some(Concern::Lines));
}

#[test]
fn a_question_that_moves_to_the_next_cue_is_a_suggestion() {
    let mut e = fixture(
        vec![
            c(1150, 3528, "Sie kommt. Wo bist du?"),
            c(3695, 5572, "Ich bin hier."),
        ],
        vec![
            c(1025, 2526, "إنها قادمة."),
            c(2527, 4946, "- أين أنت؟\n- أنا هنا."),
        ],
    );
    let p = preview(&mut e).unwrap();
    let row = &p.offline.as_ref().unwrap().rows[0];
    assert_eq!(row.state, Status::Review);
    assert_eq!(p.cues, e.cues);
    assert_eq!(row.after[0].text, "Sie kommt.");
    assert_eq!(row.after[1].text, "Wo bist du?\nIch bin hier.");
}

#[test]
fn unchecked_group_retains_the_fitted_clock_instead_of_cascading_overlap() {
    let a = vec![
        c(0, 900, "First."),
        c(1000, 1900, "Second?"),
        c(2000, 2900, "Third."),
    ];
    let b = vec![
        c(5000, 5900, "First."),
        c(6000, 6900, "Second."),
        c(7000, 7900, "Third."),
    ];
    let mut e = fixture(a.clone(), b.clone());
    let base: Vec<_> = a
        .iter()
        .map(|q| c(q.start_ms + 5000, q.end_ms + 5000, &q.text))
        .collect();
    let mut rows = match_rows(
        &a,
        &b,
        &base,
        &[],
        (e.metadata(true, 0..3), e.metadata(false, 0..3)),
    )
    .unwrap();
    rows[1].state = Status::Review;
    rows[1].accept = false;
    guard_boundaries(&mut rows, &a, &b);
    assert_eq!(rows[0].state, Status::High);
    assert_eq!(rows[2].state, Status::High);
    assert_eq!(rows[1].output(&a), &base[1..2]);
    assert!(new_overlap(&rows, &a, &b).is_none());
    e.apply_offline(&Review { rows }).unwrap();
    assert_eq!(e.cues, base);
    e.undo();
    assert_eq!(e.cues, a);
}

#[test]
fn text_only_reference_split_preserves_original_interval_and_two_editable_cues() {
    let a = vec![c(1000, 1800, "Bereit?"), c(1900, 3000, "Los!")];
    let b = vec![c(5000, 8000, "هل أنت مستعد؟\nهيا بنا!")];
    let mut e = fixture(a.clone(), b.clone());
    let split = super::super::session::ReferenceSplit::new(&b[0].text).unwrap();
    assert_eq!(split.parts(&b[0].text), ["هل أنت مستعد؟", "هيا بنا!"]);
    e.session.reference_fragments.insert(0, split);
    e.link(vec![0, 1], vec![0]).unwrap();
    assert!(e.links[0].shared_reference);
    assert_eq!(e.cues.len(), 2);
    assert_eq!((e.cues[0].start_ms, e.cues[1].end_ms), (5000, 8000));
    assert!(e.cues[0].end_ms < e.cues[1].start_ms);
    assert_eq!(e.reference.as_ref().unwrap().1, b);
    let aligned = e.cues.clone();
    if let Ok(p) = preview(&mut e) {
        e.session.proposal = Some(p);
        e.apply_proposal().unwrap();
    }
    assert_eq!(e.cues, aligned);
    assert_eq!(e.reference.as_ref().unwrap().1, b);
}

#[test]
fn reviewed_music_classification_is_undoable_without_changing_text() {
    use super::super::sdh::ReviewClass;
    let a = vec![c(1000, 2000, "Ruhige Musik")];
    let b = vec![c(1000, 2000, "Hallo.")];
    let mut e = fixture(a.clone(), b.clone());
    let rows = vec![ReviewRow {
        main: 0..1,
        other: 0..1,
        baseline: a.clone(),
        after: a.clone(),
        state: Status::Review,
        accept: false,
        decided: true,
        classification: Some(ReviewClass::Music),
        concern: None,
    }];
    let before = e.sdh_kind(true, 0);
    e.apply_offline(&Review { rows }).unwrap();
    assert_eq!(e.sdh_kind(true, 0), Some(Kind::Music));
    assert_eq!(e.cues, a);
    e.undo();
    assert_eq!(e.sdh_kind(true, 0), before);
    assert_eq!(e.cues, a);
}

#[test]
fn formatting_tags_do_not_inflate_reading_speed_or_speaker_count() {
    let source = [
        c(1000, 2000, r#"<font face="Arial">- Hallo.</font>"#),
        c(2000, 3000, "Danke."),
    ];
    let other = [c(1000, 2000, "- مرحبا."), c(2000, 3000, "شكرا.")];
    assert_eq!(check_parts(&source, &other), None);
    assert_eq!(source[0].text, r#"<font face="Arial">- Hallo.</font>"#);
}

#[test]
#[ignore = "set SUBLOADER_A and SUBLOADER_B to local SRT paths"]
fn benchmark_pair() {
    use crate::subtitle_text::{parse_srt, write_srt};
    let read = |key| {
        let path = std::path::PathBuf::from(std::env::var_os(key).unwrap());
        let (s, _) =
            crate::tools_ui::read_text(&path, crate::subtitle_encoding::Encoding::Auto).unwrap();
        (path, parse_srt(&s).unwrap())
    };
    let a = read("SUBLOADER_A");
    let b = read("SUBLOADER_B");
    for (left, right) in [(&a, &b), (&b, &a)] {
        let mut e = Editor::new(
            left.1.clone(),
            "benchmark".into(),
            String::new(),
            String::new(),
            Some((String::new(), right.1.clone())),
            0,
        )
        .unwrap();
        e.metadata_paths(Some(&left.0), Some(&right.0));
        let mut status = String::new();
        e.start_conversion(&Context::default(), &mut status);
        assert!(e.session.analysis.is_some(), "{status}");
        let p = e
            .session
            .analysis
            .take()
            .unwrap()
            .recv_timeout(std::time::Duration::from_secs(30))
            .unwrap()
            .unwrap();
        let sizes: Vec<_> = p
            .offline
            .as_ref()
            .unwrap()
            .rows
            .iter()
            .map(|r| r.main.len())
            .collect();
        e.finish_conversion(p, &mut String::new()).unwrap();
        let exported = parse_srt(&write_srt(e.for_save().unwrap())).unwrap();
        let p = e.session.automatic.as_ref().unwrap();
        let rows = &p.offline.as_ref().unwrap().rows;
        let mut stats = std::collections::BTreeMap::new();
        for r in rows {
            *stats
                .entry(format!(
                    "{:?} {}:{} {:?}",
                    r.state,
                    r.main.len(),
                    r.other.len(),
                    r.concern
                ))
                .or_insert(0usize) += 1;
        }
        let mut auto = 0;
        assert_eq!(sizes.len(), rows.len());
        let mut cursor = 0;
        for (r, n) in rows.iter().zip(sizes) {
            assert_eq!(cursor, r.main.start);
            cursor = r.main.end;
            if matches!(r.state, Status::High | Status::Converted) {
                assert!(!r.other.is_empty());
                assert!(exported[r.main.clone()]
                    .iter()
                    .map(time)
                    .eq(right.1[r.other.clone()].iter().map(time)));
                auto += n;
            }
        }
        assert_eq!(cursor, exported.len());
        println!("{} -> {}: {auto}/{} ({:.2}%) auto, {} review, {} unmatched editable, {} unmatched reference. {} {stats:?}",left.0.display(),right.0.display(),left.1.len(),100.*auto as f64/left.1.len() as f64,rows.iter().filter(|r|r.state==Status::Review).count(),rows.iter().filter(|r|r.state==Status::Unmatched&&!r.main.is_empty()).count(),rows.iter().filter(|r|r.state==Status::Unmatched&&r.main.is_empty()).count(),p.summary);
        assert_eq!(exported, e.cues);
        assert!(same_words(&left.1, &exported));
        assert_eq!(e.reference.as_ref().unwrap().1, right.1);
        assert!(exported.windows(2).all(|w| w[0].start_ms <= w[1].start_ms));
        e.undo();
        assert_eq!(e.cues, left.1);
    }
}

#[test]
fn dictionary_and_short_replies_work_in_context() {
    let d = crate::lexical::dictionary();
    for forms in [["nein", "no", "لا"], ["elefanten", "elephant", "فيل"]] {
        let id = crate::lexical::term(forms[0], d).unwrap();
        for word in forms {
            assert_eq!(crate::lexical::term(word, d), Some(id));
        }
    }
    let a = [c(339422, 340464, "Nein.")];
    let b = [c(339706, 340708, ".لا")];
    assert!(align::groups(&a, &b, &[0], &[0])[0].confident);
    assert!(align::groups(&b, &a, &[0], &[0])[0].confident);
}

#[test]
fn simultaneous_sign_stays_with_dialogue_and_does_not_take_its_place() {
    let a = vec![c(1300, 2700, r"{\an8}Sign"), c(1300, 2700, "Nein.")];
    let b = vec![c(1000, 2900, "لا")];
    let e = fixture(a.clone(), b.clone());
    let rows = match_rows(
        &a,
        &b,
        &a,
        &[],
        (e.metadata(true, 0..2), e.metadata(false, 0..1)),
    )
    .unwrap();
    assert_eq!(rows[0].state, Status::Unmatched);
    assert_eq!(rows[1].state, Status::High);
    assert_eq!(time(&rows[0].output(&a)[0]), time(&b[0]));
    assert_eq!(rows[0].output(&a)[0].text, a[0].text);
}

#[test]
fn rtl_merge_keeps_both_direction_scopes() {
    let a = [
        c(100, 1000, "\u{202b}نعم.\u{202c}"),
        c(1100, 1900, "\u{202b}شكرا.\u{202c}"),
    ];
    let b = [c(110, 2000, "Ja. Danke.")];
    let out = exact(&a, &b, false).unwrap();
    assert_eq!(out[0].text, format!("{}\n{}", a[0].text, a[1].text));
}

#[test]
fn automatic_analysis_is_nonblocking_and_invalidated_on_reference_change() {
    let mut e = letter();
    let mut status = String::new();
    e.start_conversion(&Context::default(), &mut status);
    assert!(!e.busy());
    assert!(e.session.analysis.is_some());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
    while e.session.analysis.is_some() && std::time::Instant::now() < deadline {
        e.poll(&mut status);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(e.session.automatic.is_some(), "{status}");
    assert!(e.links.is_empty());
    assert!(e.has_edits());
    assert_eq!(e.cues.len(), 2);
    assert_eq!(time(&e.cues[0]), time(&e.reference.as_ref().unwrap().1[0]));
    e.undo_auto_before_swap();
    assert_eq!(e.cues.len(), 1);
    assert!(!e.has_edits());
    e.set_reference(None);
    assert!(e.session.automatic.is_none());
}

#[test]
fn restored_sound_cannot_be_covered_by_a_fitted_dialogue_end() {
    let a = vec![c(100, 900, "Hallo."), c(1000, 1500, "[music]")];
    let b = vec![c(110, 1250, "Hello.")];
    let e = fixture(a.clone(), b.clone());
    let mut projected = a.clone();
    projected[0].end_ms = 1250;
    let p = propose(
        &a,
        &b,
        &projected,
        &[],
        (e.metadata(true, 0..2), e.metadata(false, 0..1)),
        String::new(),
    )
    .unwrap();
    assert_eq!(p.cues[0].end_ms, 1000);
    assert_eq!(p.cues[1], a[1]);
    assert!(new_overlap(&p.offline.unwrap().rows, &a, &b).is_none());
}

#[test]
fn isolated_reply_copies_both_reference_edges_without_accept() {
    let original = c(329801, 331553, "Du siehst müde aus.");
    let reference = c(330277, 331554, "تبدو مرهقًا.");
    let mut e = fixture(vec![original.clone()], vec![reference.clone()]);
    let p = preview(&mut e).unwrap();
    e.finish_conversion(p, &mut String::new()).unwrap();
    assert_eq!(time(&e.cues[0]), time(&reference));
    assert_eq!(e.cues[0].text, original.text);
    e.undo();
    assert_eq!(e.cues, [original]);
}

#[test]
fn converter_preserves_wrapped_splits_and_leaves_inline_styles_alone() {
    let target = [c(100, 950, "Yes."), c(1000, 1900, "No.")];
    for (text, expected) in [
        ("<i>Ja. Nein.</i>", ["<i>Ja.</i>", "<i>Nein.</i>"]),
        (
            "\u{202b}نعم.\n\u{202b}لا.\u{202c}",
            ["\u{202b}نعم.\u{202c}", "\u{202b}لا.\u{202c}"],
        ),
    ] {
        let input = [c(120, 1850, text)];
        let parts = wrapped_exact(&input, &target).unwrap();
        assert_eq!(
            parts.iter().map(|p| p.text.as_str()).collect::<Vec<_>>(),
            expected
        );
        assert!(parts.iter().map(time).eq(target.iter().map(time)));
    }
    assert!(wrapped_exact(&[c(120, 1850, "Ja. <i>Nein.</i>")], &target).is_none());
}

#[test]
fn converter_respects_conflicts_and_simultaneous_signs() {
    let a = [c(100, 950, "2027")];
    let b = [c(120, 930, "٢٠٢٦")];
    assert!(!align::uncontested(&a, &b, &(0..1), &(0..1)));
    let mut replies = [c(120, 930, "Nein."), c(120, 930, "Nein.")];
    assert!(!align::uncontested(&a, &replies, &(0..1), &(0..1)));
    replies[1].text = r"{\an8}Sign".into();
    assert!(align::uncontested(&a, &replies, &(0..1), &(0..1)));
}

#[test]
fn converter_keeps_exact_edges_next_to_an_unmatched_sound() {
    let a = vec![c(100, 900, "Hallo."), c(1000, 1800, "[music]")];
    let b = vec![c(110, 1150, "Hello.")];
    let mut e = fixture(a.clone(), b.clone());
    let p = propose_mode(
        &a,
        &b,
        &a,
        &[],
        (e.metadata(true, 0..2), e.metadata(false, 0..1)),
        String::new(),
        true,
    )
    .unwrap();
    e.finish_conversion(p, &mut String::new()).unwrap();
    assert_eq!(time(&e.cues[0]), time(&b[0]));
    assert_eq!(e.cues[1], c(1150, 1800, "[music]"));
    e.undo();
    assert_eq!(e.cues, a);
}
