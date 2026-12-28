//! Exercise the real toolbar and SDH inspector with pointer and keyboard input.
use super::{Cue, Editor, Tab};
use crate::editor_ui::Action;
use eframe::egui::{self, pos2, vec2, Context, Event, Key, Modifiers, PointerButton, Pos2, Rect};

fn frame(ctx: &Context, e: &mut Editor, events: Vec<Event>) -> egui::FullOutput {
    let mut status = String::new();
    let output = ctx.run_ui(
        egui::RawInput {
            events,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 810.))),
            ..Default::default()
        },
        |ui| {
            assert!(matches!(
                e.show(ui, false, &mut status, &Default::default()),
                Action::Stay
            ));
        },
    );
    assert!(status.is_empty(), "{status}");
    output
}

fn click(ctx: &Context, e: &mut Editor, label: &str) {
    // Let panels added by the preceding click acquire bounds first.
    frame(ctx, e, vec![]);
    let tree = frame(ctx, e, vec![])
        .platform_output
        .accesskit_update
        .unwrap();
    let r = tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some(label))
        .and_then(|(_, n)| n.bounds())
        .unwrap_or_else(|| panic!("Missing {label}"));
    let pos = pos2(((r.x0 + r.x1) / 2.) as f32, ((r.y0 + r.y1) / 2.) as f32);
    for pressed in [true, false] {
        frame(
            ctx,
            e,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
    }
}

#[test]
fn assign_and_position_a_speaker_on_both_preview_tracks_without_edits() {
    let ctx = Context::default();
    crate::theme::apply_theme(&ctx, false, false, true);
    ctx.enable_accesskit();
    let cue = |start_ms, text: &str| Cue {
        start_ms,
        end_ms: start_ms + 1000,
        text: text.into(),
    };
    let main = vec![cue(0, "[Regen]"), cue(2000, "Warte kurz!")];
    let other = vec![cue(2000, "انتظر لحظة!")];
    let mut e = Editor::new(
        main.clone(),
        "Film".into(),
        "DE".into(),
        String::new(),
        Some(("AR".into(), other.clone())),
        1,
    )
    .unwrap();
    click(&ctx, &mut e, "SDH");
    assert!(e.sdh.open && e.sdh.tab == Tab::Speakers);
    click(&ctx, &mut e, "+ Add speaker");
    assert_eq!(e.speaker_id(true, 1), Some(0));
    frame(
        &ctx,
        &mut e,
        vec![
            Event::Key {
                key: Key::A,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::COMMAND,
            },
            Event::Text("Lina".into()),
        ],
    );
    assert_eq!(e.sdh.speakers[0].name, "Lina");
    click(&ctx, &mut e, "Lina · Top right");
    let out = frame(&ctx, &mut e, vec![]);
    assert!(out
        .shapes
        .iter()
        .any(|s| matches!(&s.shape,egui::Shape::Text(t)
        if t.galley.text()=="Subtitle preview")));
    let left = e.caption(true, 1, &main[1].text).unwrap();
    let right = e.caption(false, 0, &other[0].text).unwrap();
    assert_eq!(left.position, Some(9));
    assert_eq!(left.color, Some(e.sdh.speakers[0].color));
    assert_eq!((right.position, right.color), (left.position, left.color));
    click(&ctx, &mut e, "Detect");
    assert!(e.sdh.tab == Tab::Detect);
    click(&ctx, &mut e, "Cleanup");
    assert!(e.sdh.tab == Tab::Cleanup);
    assert_eq!(e.reference_snapshot(), Some(("AR".into(), other)));
    assert_eq!(e.cues, main);
    assert!(!e.has_edits());
}
