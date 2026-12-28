//! Exercise the real egui drop path, including the transition from the empty
//! canvas. No mock picker, OS window, or persisted preferences are needed.
use super::Tools;
use eframe::egui::{self, pos2, vec2, Event, Key, Modifiers, PointerButton, Pos2, Rect};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

const DE: &str =
    "WEBVTT\n\n00:01.000 --> 00:02.500\nWarte kurz.\n\n00:07.250 --> 00:08.500\nBist du bereit?\n";
const AR:&str = "1\n00:00:02,000 --> 00:00:03,000\nانتظر لحظة.\n\n2\n00:00:08,100 --> 00:00:09,000\nهل أنت مستعد؟\n";

struct Studio {
    root: PathBuf,
    ctx: egui::Context,
    tools: Tools,
}

impl Drop for Studio {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

impl Studio {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("subloader-drop-{}-{id}", std::process::id()));
        fs::create_dir(&root).unwrap();
        for (name, data) in [
            ("episode.de.vtt", DE),
            ("episode.ar.srt", AR),
            ("broken.srt", "invalid"),
        ] {
            fs::write(root.join(name), data).unwrap();
        }
        let ctx = egui::Context::default();
        crate::theme::apply_theme(&ctx, false, false, false);
        ctx.enable_accesskit();
        Self {
            root,
            ctx,
            tools: Tools::studio(),
        }
    }
    fn frame(&mut self, names: &[&str], events: Vec<Event>) -> egui::FullOutput {
        let dropped_files = names
            .iter()
            .map(|name| egui::DroppedFile {
                path: Some(self.root.join(name)),
                ..Default::default()
            })
            .collect();
        self.ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1090., 780.))),
                dropped_files,
                events,
                ..Default::default()
            },
            |ui| self.tools.show_editor(ui, &Default::default()),
        )
    }
    fn pair(&mut self) {
        assert_eq!(
            self.tools.editor_tracks(),
            (
                Some(&self.root.join("episode.de.vtt")),
                Some(&self.root.join("episode.ar.srt"))
            )
        );
        let (lang, main) = self.tools.editor.snapshot().unwrap();
        let (locked, other) = self.tools.editor.reference_snapshot().unwrap();
        assert_eq!((lang.as_str(), locked.as_str()), ("DE", "AR"));
        assert_eq!(
            (main[0].text.as_str(), main[0].start_ms),
            ("Warte kurz.", 1000)
        );
        assert_eq!(
            (other[0].text.as_str(), other[0].start_ms),
            ("انتظر لحظة.", 2000)
        );
        assert!(self.tools.editor.dual_open());
        assert_eq!(
            fs::read_to_string(self.root.join("episode.de.vtt")).unwrap(),
            DE
        );
        assert_eq!(
            fs::read_to_string(self.root.join("episode.ar.srt")).unwrap(),
            AR
        );
    }
}

#[test]
fn second_drop_attaches_reference_without_resetting_playhead() {
    let mut s = Studio::new();
    let out = s.frame(&["episode.de.vtt"], vec![]);
    assert!(!s.tools.editor.dual_open());
    let tree = out.platform_output.accesskit_update.unwrap();
    let next = tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some("Next subtitle"))
        .and_then(|(_, n)| n.bounds())
        .expect("Next transport control");
    let pos = pos2(
        ((next.x0 + next.x1) / 2.) as f32,
        ((next.y0 + next.y1) / 2.) as f32,
    );
    for pressed in [true, false] {
        s.frame(
            &[],
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    pressed,
                    button: PointerButton::Primary,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
    }
    assert_eq!(s.tools.editor.selected(), 1);
    let at_second_cue = |out: egui::FullOutput| {
        // Check the transport readout, not the timestamp in a cue-list row.
        assert!(out
            .shapes
            .iter()
            .any(|clip| matches!(&clip.shape,egui::Shape::Text(t)
            if t.galley.text()=="00:07.250" && t.visual_bounding_rect().center().y>730.)));
    };
    at_second_cue(s.frame(&[], vec![]));
    at_second_cue(s.frame(&["episode.ar.srt"], vec![]));
    assert_eq!(s.tools.editor.selected(), 1);
    s.pair();
}

#[test]
fn unordered_drop_assigns_german_working_track_and_arabic_reference() {
    for names in [
        ["episode.ar.srt", "episode.de.vtt"],
        ["episode.de.vtt", "episode.ar.srt"],
    ] {
        let mut s = Studio::new();
        s.frame(&names, vec![]);
        s.pair();
    }
}

#[test]
fn invalid_drop_is_atomic_for_empty_single_and_paired_editors() {
    let mut s = Studio::new();
    s.frame(&["episode.de.vtt", "broken.srt"], vec![]);
    assert!(!s.tools.editor.loaded() && !s.tools.status.is_empty());
    assert_eq!(s.tools.editor_tracks(), (None, None));
    s.frame(&["episode.de.vtt"], vec![]);
    for name in ["broken.srt", "episode.de.vtt"] {
        s.tools.status.clear();
        s.frame(&[name], vec![]);
        assert!(!s.tools.status.is_empty());
        assert_eq!(
            s.tools.editor_tracks(),
            (Some(&s.root.join("episode.de.vtt")), None)
        );
        assert!(!s.tools.editor.dual_open());
    }
    s.frame(&["episode.ar.srt"], vec![]);
    for names in [
        vec!["broken.srt", "episode.ar.srt"],
        vec!["episode.ar.srt", "broken.srt"],
        vec!["episode.de.vtt", "episode.de.vtt"],
        vec!["episode.de.vtt", "episode.ar.srt", "broken.srt"],
        vec!["episode.de.vtt"],
    ] {
        s.tools.status.clear();
        s.frame(&names, vec![]);
        assert!(!s.tools.status.is_empty(), "{names:?}");
        s.pair();
    }
}

#[test]
fn ctrl_d_before_first_drop_keeps_dual_mode() {
    let mut s = Studio::new();
    s.frame(
        &[],
        vec![Event::Key {
            key: Key::D,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }],
    );
    assert!(s.tools.editor.dual_open());
    s.frame(&["episode.de.vtt"], vec![]);
    assert!(s.tools.editor.dual_open());
    assert!(s.tools.editor.reference_snapshot().is_none());
    s.frame(&["episode.ar.srt"], vec![]);
    s.pair();
}
