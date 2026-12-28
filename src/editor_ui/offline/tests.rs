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
