use super::*;
use crate::model::Media;
use std::{
    fs,
    time::{Duration, Instant},
};

// The app saves preferences on drop. Never persist temporary fixture paths.
struct Fixture(App, PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        self.0.prefs = self.0.saved_prefs.clone();
        self.0.lang = self.0.prefs.language.clone();
        let _ = fs::remove_dir_all(&self.1);
    }
}

#[test]
fn resume_saved_episode_with_reference_and_handoff_to_dual() {
    let path = std::env::temp_dir().join(format!("subloader-saved-{}", std::process::id()));
    fs::create_dir(&path).unwrap();
    let mut fixture = Fixture(App::default(), path.clone());
    let dir = path.join("Northern Lights (2026)/Season 01/S01E01");
    fs::create_dir_all(&dir).unwrap();
    let release = "sub-Northern.Lights.S01E01.1080p.WEB-DL.x264-Atlas";
    let de = dir.join(format!("{release}.de.srt"));
    let ar = dir.join(format!("{release}.ar.srt"));
    let german = "1\n00:00:01,000 --> 00:00:02,000\nGuten Morgen!\n\n2\n00:00:03,000 --> 00:00:04,000\nAlles klar?\n";
    let arabic = "1\n00:00:00,500 --> 00:00:02,200\nصباح الخير!\n\n2\n00:00:02,800 --> 00:00:04,000\nهل أنت بخير؟\n";
    fs::write(&de, german).unwrap();
    fs::write(&ar, arabic).unwrap();
    let app = &mut fixture.0;
    app.prefs.online = false;
    app.prefs.destination = Some(path);
    app.downloads = Default::default();
    app.prefs.library = LibraryPrefs {
        resume: Some((de.clone(), 1)),
        ..Default::default()
    };
    app.page = 1;
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let frame = |app: &mut App, events| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1050., 850.),
            )),
            events,
            ..Default::default()
        };
        ctx.run_ui(input, |ui| match app.page {
            1 => show(app, ui),
            3 => show_tools(app, ui),
            _ => panic!("unexpected workspace"),
        })
    };
    let deadline = Instant::now() + Duration::from_secs(8);
    let pos = loop {
        let output = frame(app, vec![]);
        if app.saved.scan.is_none() {
            let tree = output.platform_output.accesskit_update.unwrap();
            let bounds = tree
                .nodes
                .iter()
                .find(|(_, n)| {
                    n.label()
                        .is_some_and(|s| s.starts_with("Resume editing Northern Lights"))
                })
                .and_then(|(_, n)| n.bounds())
                .expect("episode resume banner");
            break egui::pos2(
                (bounds.x0 + bounds.x1) as f32 * 0.5,
                (bounds.y0 + bounds.y1) as f32 * 0.5,
            );
        }
        assert!(Instant::now() < deadline, "scan timeout");
        std::thread::sleep(Duration::from_millis(2));
    };
    for pressed in [true, false] {
        frame(
            app,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
    }
    assert_eq!(app.page, 3);
    while app.tools.editor_location().is_none() {
        assert!(Instant::now() < deadline, "editor timeout");
        frame(app, vec![]);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(app.tools.editor_location(), Some((de.as_path(), 1)));
    let output = frame(app, vec![]);
    let visible = |s: &str| {
        output
            .shapes
            .iter()
            .any(|clip| matches!(&clip.shape,egui::Shape::Text(t) if t.galley.text()==s))
    };
    assert!(visible("Northern Lights  S01E01"));
    assert!(visible("Reference · read-only"));
    // A copy with no release information can reuse this exact reference,
    // but it must never be treated as a new release candidate.
    let edited = dir.join("My translation.srt");
    fs::write(&edited, german).unwrap();
    let mut prefs = app.prefs.library.clone();
    prefs.copy(app.saved.editing.clone().unwrap(), edited.clone());
    let restored: LibraryPrefs =
        serde_json::from_slice(&serde_json::to_vec(&prefs).unwrap()).unwrap();
    let data = collection::scan(
        restored.roots(app.prefs.destination.as_deref()),
        restored.copies.clone(),
    );
    let (title, track) = locate(&data, &edited).unwrap();
    assert!(track.signature.is_none());
    assert_eq!(reference(title, track, &restored).unwrap().path, ar);
    let mut missing = title.clone();
    missing.files.retain(|t| t.path != ar);
    assert!(reference(&missing, track, &restored).is_none());
    let mut saved = std::mem::take(&mut app.saved);
    saved.review(app, de.clone(), ar.clone()).unwrap();
    assert_eq!(app.page, 3);
    assert_eq!(app.tools.editor_tracks(), (Some(&de), Some(&ar)));
    assert_eq!(fs::read_to_string(de).unwrap(), german);
    assert_eq!(fs::read_to_string(ar).unwrap(), arabic);
}

#[test]
fn rematching_a_series_keeps_individual_episode_assignments_after_restart() {
    let raw = |name: &str| Title {
        media: Media::All,
        title: name.into(),
        files: vec![Track {
            path: PathBuf::from(name),
            ..Default::default()
        }],
        ..Default::default()
    };
    let a = raw("first.srt");
    let b = raw("second.srt");
    let mut prefs = LibraryPrefs::default();
    for (title, e) in [(&a, 1), (&b, 2)] {
        prefs.assign(
            title.key(),
            Identity {
                name: "Northern Lights".into(),
                series: true,
                episode: Some((1, e)),
                ..Default::default()
            },
        );
    }
    prefs.assign(
        Title::key_for("Northern Lights", None, Media::Series),
        Identity {
            name: "Northern Lights".into(),
            year: Some(2026),
            series: true,
            ..Default::default()
        },
    );
    let restored: LibraryPrefs =
        serde_json::from_slice(&serde_json::to_vec(&prefs).unwrap()).unwrap();
    let mut data = Collection {
        titles: vec![a, b],
        ..Default::default()
    };
    restored.apply_matches(&mut data);
    assert_eq!(data.titles.len(), 1);
    let t = &data.titles[0];
    assert_eq!((t.media, t.year), (Media::Series, Some(2026)));
    assert_eq!(
        t.files
            .iter()
            .map(|f| f.season.zip(f.episode))
            .collect::<Vec<_>>(),
        [Some((1, 1)), Some((1, 2))]
    );
}
