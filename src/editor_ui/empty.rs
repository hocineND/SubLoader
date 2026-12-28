//! The editor before the first subtitle is opened. Reuse the timeline and
//! editor pane geometry, but never manufacture a cue to populate the controls.
use super::{
    timeline::{Playback, Timeline, Tracks},
    view::{card, pane},
    Action, Destination, Editor,
};
use crate::{
    icons::{self, Icon},
    recent_tracks::RecentTracks,
    theme,
};
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, FontId, Key, Layout, Pos2, Rect, RichText, Shape,
    Stroke, Ui,
};

fn header(ui: &mut Ui) {
    let compact = ui.available_width() < 370.;
    ui.horizontal_centered(|ui| {
        ui.heading(
            RichText::new("Editor")
                .size(if compact { 21. } else { 24. })
                .strong(),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let export = ui.add_enabled(
                false,
                icons::button(ui, Icon::Save, if compact { "" } else { "Export" }),
            );
            icons::named(ui, &export, "Export");
            ui.separator();
            for (name, side) in [("Redo", -1.), ("Undo", 1.)] {
                let b = ui.add_enabled(
                    false,
                    egui::Button::new("").frame(false).min_size(vec2(31., 30.)),
                );
                icons::named(ui, &b, name);
                let center = b.rect.center();
                let p = |x: f32, y: f32| center + vec2(side * x, y);
                let ink = Stroke::new(1.45, ui.visuals().text_color().gamma_multiply(0.5));
                ui.painter()
                    .add(Shape::line(vec![p(-3., -9.), p(-8., -4.), p(-3., 1.)], ink));
                ui.painter().line_segment([p(-8., -4.), p(2., -4.)], ink);
                ui.painter()
                    .add(egui::epaint::CubicBezierShape::from_points_stroke(
                        [p(2., -4.), p(10., -4.), p(11., 8.), p(-1., 7.)],
                        false,
                        Color32::TRANSPARENT,
                        ink,
                    ));
            }
        });
    });
}

fn table_header(ui: &Ui, r: Rect, dual: bool) {
    let p = ui.painter();
    let dark = ui.visuals().dark_mode;
    let accent = theme::accent(dark);
    let muted = theme::secondary(dark);
    let edge = ui.visuals().widgets.noninteractive.bg_stroke;
    let time = (r.width() * 0.117).clamp(64., 134.).min(r.width() * 0.21);
    let mut x = r.left();
    let text = if !dual {
        "Subtitle text"
    } else if r.width() < 405. {
        "Editable"
    } else {
        "Editable text"
    };
    let start_end = if time >= 83. { "Start / End" } else { "Time" };
    let column = if dual {
        r.width() / 2. - time
    } else {
        r.width() - time
    };
    let mut cell = |width: f32, label: &str, color: Color32, bg: Color32, align: Align2| {
        let block = Rect::from_min_size(pos2(x, r.top()), vec2(width, r.height()));
        p.rect_filled(
            block,
            0.,
            ui.visuals()
                .panel_fill
                .lerp_to_gamma(bg, if dark { 0.11 } else { 0.075 }),
        );
        let pos = match align {
            Align2::LEFT_CENTER => block.left_center() + vec2(12., 0.),
            Align2::RIGHT_CENTER => block.right_center() - vec2(12., 0.),
            _ => block.center(),
        };
        p.with_clip_rect(block.intersect(ui.clip_rect())).text(
            pos,
            align,
            label,
            FontId::proportional(if r.width() < 440. { 12. } else { 14. }),
            color,
        );
        x += width;
        if x < r.right() - 0.5 {
            p.vline(x, r.y_range(), edge);
        }
    };
    let ink = ui.visuals().text_color();
    cell(time, start_end, muted, accent, Align2::CENTER_CENTER);
    cell(
        column,
        text,
        if dual { accent } else { ink },
        accent,
        Align2::LEFT_CENTER,
    );
    if dual {
        let teal = if dark {
            Color32::from_rgb(113, 222, 194)
        } else {
            Color32::from_rgb(0, 110, 93)
        };
        let name = if column >= 180. {
            "Reference · read-only"
        } else {
            "Reference"
        };
        cell(column, name, teal, teal, Align2::RIGHT_CENTER);
        cell(time, start_end, muted, teal, Align2::CENTER_CENTER);
    }
    p.hline(r.x_range(), r.bottom(), edge);
}

fn drop_border(ui: &Ui, r: Rect, hover: bool) {
    let accent = theme::accent(ui.visuals().dark_mode);
    let fill = ui.visuals().panel_fill;
    let radius = if r.height() < 110. { 8. } else { 13. };
    let p = ui.painter();
    p.rect_filled(
        r,
        radius,
        fill.lerp_to_gamma(accent, if hover { 0.15 } else { 0.055 }),
    );
    let mut outline = Vec::with_capacity(37);
    for (n, corner) in [
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
        r.left_top(),
    ]
    .into_iter()
    .enumerate()
    {
        let center = corner
            + vec2(
                (r.center().x - corner.x).signum(),
                (r.center().y - corner.y).signum(),
            ) * radius;
        for step in 0..=8 {
            let angle = (n as f32 - 1. + step as f32 / 8.) * std::f32::consts::FRAC_PI_2;
            outline.push(center + egui::Vec2::angled(angle) * radius);
        }
    }
    outline.push(outline[0]);
    let stroke = Stroke::new(
        if hover { 2. } else { 1.25 },
        fill.lerp_to_gamma(accent, if hover { 1. } else { 0.55 }),
    );
    p.extend(Shape::dashed_line(&outline, stroke, 6., 4.));
}

fn file_glyph(ui: &Ui, c: Pos2) {
    let color = theme::accent(ui.visuals().dark_mode);
    let pen = Stroke::new(2.7, color);
    let at = |x, y| c + vec2(x, y);
    let p = ui.painter();
    p.add(Shape::closed_line(
        vec![
            at(-15., -24.),
            at(5., -24.),
            at(19., -10.),
            at(19., 21.),
            at(18., 23.),
            at(16., 24.),
            at(-16., 24.),
            at(-18., 23.),
            at(-19., 21.),
            at(-19., -20.),
            at(-18., -23.),
        ],
        pen,
    ));
    p.add(Shape::line(
        vec![at(5., -24.), at(5., -12.), at(7., -10.), at(19., -10.)],
        pen,
    ));
    p.line_segment([at(0., -2.), at(0., 13.)], pen);
    p.add(Shape::line(vec![at(-7., 6.), at(0., 13.), at(7., 6.)], pen));
}

fn drop_area(ui: &mut Ui, mut r: Rect, loading: bool, recent: &RecentTracks, action: &mut Action) {
    // A ComboBox inside a MenuButton closes its parent before a file can be
    // selected. Place downloads directly below the drop target instead.
    if !loading && recent.count() > 0 {
        let w = (r.width() - 28.).min(255.);
        let y = r.center().y
            + (r.height() * 0.325)
                .clamp(122.5, 147.5)
                .min(r.height() * 0.5 - 22.);
        let picker = Rect::from_center_size(pos2(r.center().x + 10., y), vec2(w, 36.));
        pane(ui, "recent", picker, |ui| {
            let mut selected = None;
            if recent.picker(ui, true, &mut selected) {
                if let Some(path) = selected {
                    *action = Action::OpenRecent(path);
                }
            }
        });
        r.max.y -= 48.;
    }
    let hover = !loading && ui.input(|i| !i.raw.hovered_files.is_empty());
    let size = vec2(
        (r.width() * 0.67).clamp(390., 820.).min(r.width() - 24.),
        (r.height() * 0.65).clamp(245., 295.).min(r.height() - 18.),
    );
    let zone = Rect::from_center_size(r.center(), size);
    drop_border(ui, zone, hover);
    if loading {
        ui.place(
            Rect::from_center_size(zone.center() - vec2(0., 15.), vec2(26., 26.)),
            egui::Spinner::new(),
        );
        ui.painter().text(
            zone.center() + vec2(0., 16.),
            Align2::CENTER_CENTER,
            "Opening subtitle…",
            FontId::proportional(15.),
            ui.visuals().text_color(),
        );
        return;
    }
    let h = zone.height();
    let large = h >= 225.;
    let normal = h >= 142.;
    let title = h >= 85.;
    let glyph_h = if large { 64. } else { 0. };
    let title_h = if title {
        if large {
            35.
        } else {
            29.
        }
    } else {
        0.
    };
    let hint_h = if normal {
        if large {
            38.
        } else {
            30.
        }
    } else {
        0.
    };
    let foot_h = if normal { 34. } else { 0. };
    let center = zone.center();
    let mut y = center.y - (glyph_h + title_h + hint_h + 38. + foot_h) * 0.5;
    let muted = theme::secondary(ui.visuals().dark_mode);
    if large {
        file_glyph(ui, pos2(center.x, y + 27.));
        y += glyph_h;
    }
    if title {
        let rect = Rect::from_center_size(
            pos2(center.x, y + title_h * 0.43),
            vec2(zone.width() - 4., title_h),
        );
        let label = if hover {
            "Release to open"
        } else {
            "Drop subtitles here"
        };
        ui.place(
            rect,
            egui::Label::new(
                RichText::new(label)
                    .strong()
                    .size(if large { 23. } else { 18. }),
            )
            .truncate()
            .selectable(false),
        );
        y += title_h;
    }
    if normal {
        ui.painter().text(
            pos2(center.x, y + 10.),
            Align2::CENTER_CENTER,
            if zone.width() >= 309. {
                "Drop two files to start in Dual mode"
            } else {
                "Drop two files for Dual mode"
            },
            FontId::proportional(if large { 16. } else { 14. }),
            muted,
        );
        y += hint_h;
    }
    let button = Rect::from_center_size(
        pos2(center.x, y + 19.),
        vec2(185f32.min(zone.width() - 12.), 38.),
    );
    pane(ui, "drop-open", button, |ui| {
        ui.spacing_mut().interact_size.y = 38.;
        ui.spacing_mut().button_padding.x = ((button.width() - 120.) * 0.5).max(5.);
        let open = icons::primary(ui, Icon::FolderOpen, "Open subtitles", true, button.width());
        icons::named(ui, &open, "Open subtitles");
        if open.on_hover_text("Open subtitles (Ctrl+O)").clicked() {
            *action = Action::Navigate(Destination::Open);
        }
    });
    if normal {
        ui.painter().text(
            pos2(center.x, y + 61.),
            Align2::CENTER_CENTER,
            "SRT   ·   VTT   ·   ASS   ·   SSA",
            FontId::proportional(13.),
            muted,
        );
    }
}

pub(super) fn open_menu(ui: &mut Ui, compact: bool, action: &mut Action) {
    let button = icons::button(ui, Icon::FolderOpen, if compact { "" } else { "Open     " })
        .min_size(vec2(
            if compact { 27. } else { 89. },
            ui.spacing().interact_size.y,
        ))
        .frame_when_inactive(false);
    let (b, _) = egui::containers::menu::MenuButton::from_button(button).ui(ui, |ui| {
        ui.set_width((ui.ctx().content_rect().width() - 48.).clamp(185., 285.));
        for (icon, label, target) in [
            (Icon::FolderOpen, "Open subtitle file…", Destination::Open),
            (Icon::Search, "Find subtitles", Destination::Search),
            (
                Icon::Options,
                "Import settings",
                Destination::ImportSettings,
            ),
        ] {
            if ui.add(icons::button(ui, icon, label)).clicked() {
                *action = Action::Navigate(target);
                ui.close();
            }
        }
    });
    if !compact {
        let c = b.rect.right_center() - vec2(12., 0.);
        ui.painter().add(Shape::line(
            vec![c - vec2(4., 2.), c + vec2(0., 2.), c + vec2(4., -2.)],
            Stroke::new(1.45, ui.visuals().text_color()),
        ));
    }
    icons::named(ui, &b, "Open");
    b.on_hover_text("Open a file, find subtitles or adjust import settings");
}

impl Editor {
    pub(crate) fn empty(
        &mut self,
        ui: &mut Ui,
        status: &mut String,
        loading: bool,
        recent: &RecentTracks,
    ) -> Action {
        let mut action = Action::Stay;
        if !loading && ui.ctx().memory(|m| m.top_modal_layer().is_none()) {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::O)) {
                action = Action::Navigate(Destination::Open);
            }
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::D)) {
                self.session.dual_open = !self.session.dual_open;
                self.session.tools = super::session::ToolGroup::Auto;
            }
        }
        let area = ui.available_rect_before_wrap();
        let dual = self.session.dual_open;
        let mut timeline = Timeline::default();
        let timeline_h = timeline.height(dual, area.width());
        let contextual = self.session.tool_group() != super::session::ToolGroup::Closed
            && !self.session.inline_edit(area.width() - 10.);
        let header_h = if contextual { 92. } else { 46. };
        let alert_h = if status.is_empty() { 0. } else { 30. };
        let minimum = header_h
            + alert_h
            + 124.
            + 54.
            + timeline_h
            + if recent.count() > 0 && !loading {
                48.
            } else {
                0.
            };
        // A short split-screen window must still offer a reachable Open button.
        // On normal screens only the real cue list scrolls once a file is loaded.
        let mut draw = |ui: &mut Ui| {
            let mut r = ui.available_rect_before_wrap();
            r.max.y = r.top() + area.height().max(minimum);
            let mut table = r;
            table.min.y += 46.;
            let track = Rect::from_min_max(pos2(r.left(), r.bottom() - timeline_h), r.max);
            let dock = Rect::from_min_max(
                pos2(r.left(), track.top() - 48.),
                pos2(r.right(), track.top() - 3.),
            );
            table.max.y = dock.top() - 6.;
            pane(
                ui,
                "title",
                Rect::from_min_size(r.min, vec2(r.width(), 40.)),
                header,
            );
            if contextual {
                let bar = Rect::from_min_size(
                    pos2(table.left(), table.bottom() - 40.),
                    vec2(table.width(), 40.),
                );
                card(ui, bar);
                pane(ui, "dual-tools", bar.shrink2(vec2(5., 2.)), |ui| {
                    ui.disable();
                    self.context_bar(ui, status, &mut Action::Stay);
                });
                table.max.y -= 46.;
            }
            if !status.is_empty() {
                let notice = Rect::from_min_size(table.min, vec2(table.width(), 28.));
                pane(ui, "notice", notice, |ui| {
                    ui.horizontal_centered(|ui| {
                        if ui
                            .small_button("×")
                            .on_hover_text("Dismiss message")
                            .clicked()
                        {
                            status.clear();
                        }
                        ui.add(egui::Label::new(status.as_str()).truncate())
                            .on_hover_text(status.as_str());
                    });
                });
                table.min.y += 30.;
            }
            card(ui, table);
            let head = Rect::from_min_size(table.min + vec2(1., 1.), vec2(table.width() - 2., 34.));
            table_header(ui, head, dual);
            let body = Rect::from_min_max(pos2(table.left(), head.bottom()), table.max);
            pane(ui, "empty-drop", body, |ui| {
                drop_area(ui, body, loading, recent, &mut action)
            });
            card(ui, dock);
            pane(ui, "dock", dock.shrink2(vec2(5., 3.)), |ui| {
                if loading {
                    ui.disable();
                }
                self.dock(ui, status, &mut action, recent);
            });
            card(ui, track);
            pane(ui, "timeline", track, |ui| {
                ui.disable();
                timeline.show(
                    ui,
                    Tracks {
                        cues: &[],
                        reference: &[],
                        selected: 0,
                        other_selected: None,
                        links: &[],
                        language: "",
                        reference_language: if dual { "B" } else { "" },
                        waveform: &[],
                    },
                    // A local ruler viewport only. The shared transport
                    // displays 00:00 and stays disabled until cues arrive.
                    &mut Playback {
                        duration: 60_000,
                        ..Default::default()
                    },
                );
            });
            ui.advance_cursor_after_rect(r);
        };
        if area.height() < minimum {
            egui::ScrollArea::vertical()
                .id_salt("short-editor")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_min_height(minimum);
                    draw(ui);
                });
        } else {
            draw(ui);
        }
        if self.session.dual_open != dual || !matches!(action, Action::Stay) {
            ui.ctx().request_repaint();
        }
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Event, Modifiers, PointerButton, RawInput};
    use std::collections::HashMap;
    struct Screen {
        ctx: Context,
        editor: Editor,
        size: egui::Vec2,
        loading: bool,
        recent: RecentTracks,
    }
    impl Screen {
        fn new(width: f32, height: f32, dark: bool) -> Self {
            let ctx = Context::default();
            crate::theme::apply_theme(&ctx, dark, false, true);
            ctx.enable_accesskit();
            let mut recent = RecentTracks::default();
            recent.remember(1, "DE".into(), vec!["Episode.de.srt".into()]);
            Self {
                ctx,
                editor: Editor::default(),
                size: vec2(width, height),
                loading: false,
                recent,
            }
        }
        fn frame(&mut self, events: Vec<Event>) -> (Action, HashMap<String, Rect>) {
            let mut action = Action::Stay;
            let out = self.ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
                    events,
                    ..Default::default()
                },
                |ui| {
                    action = self
                        .editor
                        .empty(ui, &mut String::new(), self.loading, &self.recent);
                    assert!(ui.min_rect().width() <= self.size.x + 1.);
                },
            );
            let mut found = HashMap::new();
            for (_, n) in out.platform_output.accesskit_update.unwrap().nodes {
                if let (Some(label), Some(r)) = (n.label(), n.bounds()) {
                    if label.is_empty() {
                        continue;
                    }
                    let bounds = Rect::from_min_max(
                        pos2(r.x0 as f32, r.y0 as f32),
                        pos2(r.x1 as f32, r.y1 as f32),
                    );
                    if [
                        "Open subtitles",
                        "Open",
                        "Dual",
                        "Timing",
                        "Encoding",
                        "Format",
                        "Validate",
                        "Sync",
                        "Translate",
                        "More",
                        "Preview",
                        "Export",
                        "Play",
                    ]
                    .contains(&label)
                    {
                        assert!(
                            bounds.left() >= -1. && bounds.right() <= self.size.x + 1.,
                            "{:?} {label} {bounds:?}",
                            self.size
                        );
                    }
                    found.insert(label.to_owned(), bounds);
                }
            }
            (action, found)
        }

        fn click(&mut self, label: &str) -> Action {
            let controls = self.frame(vec![]).1;
            let pos = controls
                .get(label)
                .unwrap_or_else(|| panic!("Missing {label} in {controls:?}"))
                .center();
            let button = |pressed| {
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ]
            };
            self.frame(button(true));
            self.frame(button(false)).0
        }
    }

    #[test]
    fn empty_table_tools_and_transport_fit_in_both_modes() {
        for width in [
            295., 320., 375., 420., 560., 745., 930., 940., 975., 1035., 1100., 1320.,
        ] {
            let mut s = Screen::new(width, 702., width < 740.);
            for dual in [false, true] {
                s.editor.session.dual_open = dual;
                let (_, items) = s.frame(vec![]);
                assert!(items["Open subtitles"].bottom() < items["Dual"].top());
                assert!(items["Dual"].bottom() < items["Play"].top());
                for name in [
                    "Open",
                    "Dual",
                    "Edit",
                    "Validate",
                    "Sync",
                    "Translate",
                    "Preview",
                    "Export",
                    "Undo",
                    "Redo",
                ] {
                    assert!(items.contains_key(name), "{width} · missing {name}");
                }
            }
        }
        let mut s = Screen::new(320., 340., false);
        assert!(s.frame(vec![]).1["Open subtitles"].bottom() < 340.);
    }

    #[test]
    fn can_choose_a_download_before_loading_a_file() {
        let mut s = Screen::new(1090., 780., false);
        assert!(matches!(
            s.click("Choose top track from downloads"),
            Action::Stay
        ));
        s.frame(vec![]);
        match s.click("Episode.de.srt") {
            Action::OpenRecent(path) => assert_eq!(path.to_str(), Some("Episode.de.srt")),
            _ => panic!("Choosing a recent file should open it"),
        }
    }

    #[test]
    fn open_menu_routes_to_subtitle_search() {
        let mut s = Screen::new(1090., 780., false);
        assert!(matches!(s.click("Open"), Action::Stay));
        s.frame(vec![]);
        assert!(matches!(
            s.click("Find subtitles"),
            Action::Navigate(Destination::Search)
        ));
    }

    #[test]
    fn open_dual_translate_and_encoding_work_before_first_file() {
        let mut s = Screen::new(1240., 790., false);
        assert!(matches!(
            s.click("Open subtitles"),
            Action::Navigate(Destination::Open)
        ));
        assert!(matches!(s.click("Dual"), Action::Stay));
        assert!(s.editor.dual_open());
        assert!(matches!(
            s.click("Translate"),
            Action::Navigate(Destination::Translate)
        ));
        assert!(matches!(
            s.click("Open"),
            Action::Stay
        ));
        s.frame(vec![]);
        assert!(matches!(s.click("Import settings"), Action::Navigate(Destination::ImportSettings)));
        for name in ["Validate", "Sync", "Preview", "Play", "Export"] {
            assert!(matches!(s.click(name), Action::Stay));
        }
        assert!(!s.editor.loaded());
        s.loading = true;
        assert!(matches!(s.click("Dual"), Action::Stay));
        assert!(s.editor.dual_open());
    }
}
