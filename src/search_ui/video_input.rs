//! Video search is an explicit, editable alternative to the poster catalog.
//! Only the proposed search fields go to providers. Drop paths never enter app state.
use super::{
    clear_results, icons, languages, source_picker, start_search, theme, App, Icon, Media, Provider,
};
use crate::video::{self, Video};
use eframe::egui;

pub(crate) struct Draft {
    detected: Video,
    pub(super) year: String,
    season: String,
    episode: String,
}

fn number(n: Option<u32>) -> String {
    n.map(|v| v.to_string()).unwrap_or_default()
}

impl Draft {
    fn new(detected: Video) -> Self {
        Self {
            year: number(detected.year),
            season: number(detected.season),
            episode: number(detected.episode),
            detected,
        }
    }

    fn validate(&self, title: &str, media: Media) -> Result<(), &'static str> {
        if !(1..=160).contains(&title.trim().chars().count()) || title.chars().any(char::is_control)
        {
            return Err("Enter a title of up to 160 characters.");
        }
        let within = |s: &str, range: std::ops::RangeInclusive<u32>| {
            s.bytes().all(|c| c.is_ascii_digit()) && s.parse().is_ok_and(|n| range.contains(&n))
        };
        if !self.year.is_empty() && (self.year.len() != 4 || !within(&self.year, 1888..=2100)) {
            return Err("Enter a four-digit year or leave it blank.");
        }
        if media == Media::Series
            && (!within(&self.season, 0..=999) || !within(&self.episode, 1..=9999))
        {
            return Err("Enter a season (0–999) and an episode (1–9999).");
        }
        Ok(())
    }

    fn target(&self, media: Media) -> (String, String) {
        if media == Media::Series {
            (
                number(self.season.parse().ok()),
                number(self.episode.parse().ok()),
            )
        } else {
            Default::default()
        }
    }

    pub(super) fn original(
        &self,
        title: &str,
        media: Media,
        season: &str,
        episode: &str,
    ) -> Option<&Video> {
        let v = &self.detected;
        (title.trim() == v.title
            && media == v.media
            && self.year == number(v.year)
            && season == number(v.season)
            && episode == number(v.episode))
        .then_some(v)
    }
}

fn install(app: &mut App, source: Result<Video, String>) {
    match source {
        Ok(v) => {
            clear_results(app);
            app.posters = Default::default();
            app.title = v.title.clone();
            app.media = v.media;
            app.video = Some(Draft::new(v));
            app.focus_search = true;
        }
        Err(message) => app.video_error = message,
    }
}

fn choose(app: &mut App, ui: &egui::Ui) {
    if let Some(path) = rfd::FileDialog::new()
        .set_title("Choose one movie or episode")
        .add_filter("Video", video::EXTENSIONS)
        .pick_file()
    {
        install(app, video::identify(&path));
        ui.ctx().request_repaint();
    }
}

pub(super) fn receive(app: &mut App, ui: &mut egui::Ui) {
    // Consume a drop only once even if layout needs a second pass.
    let dropped = ui.input_mut(|i| std::mem::take(&mut i.raw.dropped_files));
    if !dropped.is_empty() {
        let source = match dropped.as_slice() {
            [file] => file
                .path
                .as_deref()
                .ok_or_else(|| "Choose a local video file.".to_owned())
                .and_then(video::identify),
            _ => Err("Drop one movie or episode at a time.".into()),
        };
        install(app, source);
    } else if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::O)) {
        choose(app, ui);
    }
    if !app.video_error.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(ui.visuals().error_fg_color, &app.video_error);
            if ui.link("Dismiss").clicked() {
                app.video_error.clear();
            }
        });
    }
    if (app.searched || app.video.is_some() || (!app.title.trim().is_empty() && app.posters.browsing()))
        && ui.input(|i| !i.raw.hovered_files.is_empty())
    {
        ui.strong("Drop one video to identify it by filename");
    }
}

pub(super) fn picker(app: &mut App, ui: &mut egui::Ui) {
    let hovering = ui.input(|i| !i.raw.hovered_files.is_empty());
    let color = if hovering {
        theme::accent(ui.visuals().dark_mode)
    } else {
        theme::secondary(ui.visuals().dark_mode)
    };
    let width = ui.available_width();
    let border = egui::Frame::new()
        .fill(if hovering { ui.visuals().selection.bg_fill } else { ui.visuals().panel_fill })
        .corner_radius(8)
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width((width - 24.).max(1.));
            ui.vertical_centered(|ui| {
                ui.add_space(18.);
                Icon::MoviesAndTv.mark(ui, color);
                ui.add_space(4.);
                ui.strong(if hovering { "Release to open video" } else { "Drop a video here" });
                ui.weak("Movie or episode");
                ui.add_space(6.);
                if icons::primary(ui, Icon::FolderOpen, "Open video", true, 0.)
                    .on_hover_text("Open a video (Ctrl+O)")
                    .clicked()
                {
                    choose(app, ui);
                }
                ui.weak("MKV · MP4 · AVI");
                ui.add_space(18.);
            });
        });
    // The global Search drop receiver still accepts drops anywhere on the page.
    // Paint the dashed affordance without turning the panel into a second button.
    let r = border.response.rect.shrink(1.);
    let points = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
    ui.painter().extend(egui::Shape::dashed_line(&points, egui::Stroke::new(1., color), 5., 4.));
}

fn field(ui: &mut egui::Ui, name: &str, value: &mut String, width: f32, limit: usize) -> bool {
    let label = ui.label(name);
    let response = ui
        .add_sized(
            [width, theme::height(ui)],
            egui::TextEdit::singleline(value)
                .char_limit(limit)
                .vertical_align(egui::Align::Center)
                .desired_width(width),
        )
        .labelled_by(label.id);
    response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
}

pub(super) fn form(app: &mut App, ui: &mut egui::Ui, choices: &[Provider]) {
    let Some(draft) = &mut app.video else { return };
    ui.set_max_width(ui.available_width().min(900.));
    let mut close = false;
    ui.horizontal(|ui| {
        close = icons::action(
            ui,
            Icon::ChevronLeft,
            None,
            "Back to title search",
            38.,
            true,
        )
        .clicked();
        ui.add(egui::Label::new(egui::RichText::new(&draft.detected.release).strong()).truncate())
            .on_hover_text(&draft.detected.release);
    });
    if close {
        app.video = None;
        app.video_error.clear();
        app.focus_search = true;
        ui.ctx().request_repaint();
        return;
    }
    let label = ui.label("Title");
    let title = ui
        .add_sized(
            [ui.available_width(), theme::height(ui).max(40.)],
            egui::TextEdit::singleline(&mut app.title)
                .char_limit(160)
                .vertical_align(egui::Align::Center),
        )
        .labelled_by(label.id);
    if std::mem::take(&mut app.focus_search) {
        title.request_focus();
        title.scroll_to_me(None);
    }
    let mut enter = title.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    ui.horizontal_wrapped(|ui| {
        for (kind, icon, name) in [
            (Media::Movie, Icon::MoviesAndTv, "Movie"),
            (Media::Series, Icon::Tv, "TV series"),
        ] {
            if icons::choice(ui, icon, name, app.media == kind).clicked() {
                app.media = kind;
            }
        }
        enter |= field(ui, "Year", &mut draft.year, 68., 4);
        if app.media == Media::Series {
            enter |= field(ui, "Season", &mut draft.season, 56., 3);
            enter |= field(ui, "Episode", &mut draft.episode, 62., 4);
        }
    });
    let valid = draft.validate(&app.title, app.media);
    let ready = valid.is_ok() && !choices.is_empty();
    let mut submit = false;
    ui.horizontal_wrapped(|ui| {
        languages(ui, &mut app.lang, false);
        source_picker(ui, &mut app.search_provider, choices);
        submit = icons::primary(ui, Icon::Search, "Find subtitles", ready, 0.).clicked();
    });
    if let Err(message) = valid {
        ui.colored_label(ui.visuals().error_fg_color, message);
    } else {
        let (season, episode) = draft.target(app.media);
        if draft
            .original(&app.title, app.media, &season, &episode)
            .is_none()
        {
            ui.weak("Edited details · Choose subtitles manually after searching.");
        } else {
            ui.weak(
                "Check the title before searching. Your video and its folder stay on this device.",
            );
        }
        if ready && (submit || enter) {
            start_search(app, ui, season, episode);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        time::{Duration, Instant},
    };

    #[test]
    fn edited_search_is_manual_and_movie_has_no_stale_episode() {
        let mut d = Draft::new(Video {
            title: "North".into(),
            media: Media::Series,
            year: Some(2022),
            season: Some(0),
            episode: Some(3),
            ..Default::default()
        });
        d.season = "00".into();
        d.episode = "03".into();
        assert_eq!(d.target(Media::Series), ("0".into(), "3".into()));
        assert_eq!(d.target(Media::Movie), Default::default());
        assert!(d.original("North", Media::Series, "0", "3").is_some());
        assert!(d.original("North", Media::Series, "0", "4").is_none());
        assert!(d.original("South", Media::Series, "0", "3").is_none());
        assert!(d.original("North", Media::Movie, "", "").is_none());
        d.year = "2024".into();
        assert!(d.original("North", Media::Series, "0", "3").is_none());
        d.episode = "0".into();
        assert!(d.validate("North", Media::Series).is_err());
        assert!(d.validate("North", Media::Movie).is_ok());
        d.year = "202x".into();
        assert!(d.validate("North", Media::Movie).is_err());
    }

    #[test]
    fn offline_drop_review_and_pair_follow_the_video_cut() {
        let root =
            std::env::temp_dir().join(format!("subloader-video-review-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        struct Clean(std::path::PathBuf);
        impl Drop for Clean {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Clean(root.clone());
        let release = "North.2024.1080p.WEB-DL.x264-Atlas";
        let path = root.join(format!("{release}.mkv"));
        fs::File::create_new(&path).unwrap();
        let track = |delay: u64, text: &str| {
            let cues = [0, 5, 14, 22, 29, 39, 49, 56, 62, 70, 83, 91]
                .into_iter()
                .enumerate()
                .map(|(i, s)| {
                    let start_ms = 40_000 + delay + s * 1_000;
                    crate::subtitle_text::Cue {
                        start_ms,
                        end_ms: start_ms + 1_000 + i as u64 * 142,
                        text: text.into(),
                    }
                })
                .collect::<Vec<_>>();
            crate::subtitle_text::write_srt(&cues)
        };
        let de = track(0, "Hallo");
        let ar = track(2500, "مرحبا");
        for stem in [release, "North.2024.Extended.1080p.WEB-DL.x264-Atlas"] {
            for (lang, text) in [("de", &de), ("ar", &ar)] {
                fs::write(root.join(format!("{stem}.{lang}.srt")), text).unwrap();
            }
        }
        // A failing assertion must never save the temporary test folder or languages.
        struct TestApp(App);
        impl Drop for TestApp {
            fn drop(&mut self) {
                self.0.prefs = self.0.saved_prefs.clone();
                self.0.lang = self.0.prefs.language.clone();
            }
        }
        let mut fixture = TestApp(App::default());
        let app = &mut fixture.0;
        app.prefs.online = false;
        app.downloads = Default::default();
        app.search_provider = Provider::Folder;
        app.prefs.local_folder = Some(root.clone());
        app.lang = "DE,AR".into();
        let ctx = egui::Context::default();
        let dropped = egui::DroppedFile {
            path: Some(path),
            ..Default::default()
        };
        let frame = |app: &mut App, dropped_files, events| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(690., 620.),
                )),
                dropped_files,
                events,
                ..Default::default()
            };
            ctx.run_ui(input, |ui| {
                app.poll_search(ui.ctx());
                if app.page == 0 {
                    super::super::show(app, ui);
                } else {
                    app.tools.show(ui, &mut app.recent);
                }
            })
        };
        frame(app, vec![dropped.clone(), dropped.clone()], vec![]);
        assert!(app.video.is_none() && !app.video_error.is_empty());
        frame(app, vec![dropped], vec![]);
        assert_eq!(app.title, "North");
        assert!(app.search_pending.is_none() && app.video_error.is_empty());
        frame(
            app,
            vec![],
            vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert_eq!(app.result_title, "North (2024)");
        let started = Instant::now();
        while app.search_pending.is_some() && started.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
            frame(app, vec![], vec![]);
        }
        assert_eq!(app.results.len(), 4);
        let output = frame(app, vec![], vec![]);
        let pos = output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "Review pair" => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
            .expect("Expected one pair matching the video cut");
        for pressed in [true, false] {
            frame(
                app,
                vec![],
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
        assert!(app.downloads.errors.is_empty());
        assert_eq!(
            app.recent.suggestion(),
            (
                Some(root.join(format!("{release}.de.srt"))),
                Some(root.join(format!("{release}.ar.srt")))
            )
        );
        let wait = Instant::now();
        loop {
            let output = frame(app, vec![], vec![]);
            if output.shapes.iter().any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().contains("Auto-aligned"))) { break; }
            assert!(
                wait.elapsed() < Duration::from_secs(3),
                "No matched pair preview"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(fs::read_dir(&root).unwrap().count(), 5);
        assert_eq!(
            fs::read_to_string(root.join(format!("{release}.de.srt"))).unwrap(),
            de
        );
        assert_eq!(
            fs::read_to_string(root.join(format!("{release}.ar.srt"))).unwrap(),
            ar
        );
    }
}
