//! Contextual tools for the editable file and the locked timing reference.
use super::{session::{Tray, ToolGroup}, Action, Destination, Editor};
use crate::{
    icons::{self, Icon},
    theme,
};
use eframe::egui::{self, vec2, Align, Layout, RichText, Ui};

impl Editor {
    pub(crate) fn dual_open(&self) -> bool {
        self.session.dual_open
    }
    pub(crate) fn busy(&self) -> bool {
        self.confirm_leave || self.session.pending.is_some() || self.session.proposal.is_some()
    }
    pub(crate) fn set_dual(&mut self, open: bool) -> Result<(), String> {
        self.commit()?;
        self.session.dual_open = open;
        self.session.tools = ToolGroup::Auto;
        self.session.additive_selection = false;
        self.list_open = !open;
        self.session.list_only = !open;
        self.session.tray = Tray::Closed;
        self.session.dual = false;
        self.session.fullscreen = false;
        self.grid = Default::default();
        self.reveal = true;
        self.reindex();
        Ok(())
    }

    pub(super) fn dual_bar(&mut self, ui: &mut Ui, status: &mut String, action: &mut Action) {
        let w = ui.available_width();
        let ready = self.reference.is_some();
        let small = w < 530.;
        let full = w >= 770.;
        let side = if small { 28. } else { 32. };
        let code = |lang: &str| crate::language::code(lang).unwrap_or("CC");
        let main = if full {
            format!("Editable  ·  {}", code(&self.language))
        } else {
            code(&self.language).to_string()
        };
        let reference = match &self.reference {
            Some((lang, _)) if full => format!("Reference  ·  {}", code(lang)),
            Some((lang, _)) => code(lang).to_owned(),
            None if full => "Choose reference".to_owned(),
            None => "Add".to_owned(),
        };
        let track = |ui: &mut Ui, text: &str, name: &str, tip: &str, locked: bool| {
            let color = match (locked, ui.visuals().dark_mode) {
                (true, true) => egui::Color32::from_rgb(89, 227, 196),
                (true, false) => egui::Color32::from_rgb(0, 115, 98),
                _ => theme::accent(ui.visuals().dark_mode),
            };
            let button = egui::Button::new(RichText::new(text).strong().color(color));
            let response = ui.add(button.min_size(vec2(side, 30.)));
            icons::named(ui, &response, name);
            response.on_hover_text(tip).clicked()
        };
        let main_tip = self.properties[0]
            .as_ref()
            .map(|p| format!("Choose the subtitle to retime\n{}", p.technical()))
            .unwrap_or("Choose the subtitle to retime".into());
        let ref_tip = self.properties[1]
            .as_ref()
            .map(|p| format!("Choose the locked timing reference\n{}", p.technical()))
            .unwrap_or("Choose the locked timing reference".into());
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = if small { 3. } else { 6. };
            ui.spacing_mut().button_padding = vec2(if small { 3. } else { 7. }, 3.);
            if track(ui, &main, "Editable track", &main_tip, false) {
                *action = Action::Navigate(Destination::Secondary);
            }
            if icons::action(ui, Icon::ArrowSwap, None, "Swap tracks", side, ready).clicked() {
                *action = Action::Navigate(Destination::Swap);
            }
            if track(ui, &reference, "Reference track", &ref_tip, true) {
                *action = Action::Navigate(Destination::Reference);
            }
            if !small {
                ui.separator();
            }
            if w >= 770. {
                ui.menu_button("SDH", |ui| {
                    for (main, label) in
                        [(true, "Editable SDH / CC"), (false, "Reference SDH / CC")]
                    {
                        let mut enabled = self.is_sdh(main);
                        if ui
                            .add_enabled(main || ready, egui::Checkbox::new(&mut enabled, label))
                            .changed()
                        {
                            self.set_sdh_track(main, enabled);
                        }
                    }
                });
            }
            if w >= 1000.
                && self.properties[0].is_some()
                && icons::action(
                    ui,
                    Icon::DocumentText,
                    None,
                    "Compare subtitle properties",
                    side,
                    true,
                )
                .clicked()
            {
                self.session.tray = Tray::Properties;
            }
            self.match_control(ui, status, w, ready);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let prepared = self.session.automatic.is_some() && !self.dirty;
                let sync = if small {
                    icons::action(ui, Icon::ArrowSync, None, "Smart Sync", side, ready)
                } else {
                    icons::primary(ui, Icon::ArrowSync, if prepared { "Review" } else { "Smart Sync" }, ready, 0.)
                };
                icons::named(ui, &sync, "Smart Sync");
                if sync
                    .on_hover_text(
                        if prepared { "Inspect the converted cues and remaining gaps" } else { "Copy reference times automatically, including splits and merges. Undo reverses this batch." },
                    )
                    .on_disabled_hover_text("Choose a reference first")
                    .clicked()
                {
                    self.pause();
                    self.session.tray = Tray::Closed;
                    status.clear();
                    if prepared {
                        if let Some(proposal) = self.session.automatic.take() {
                            self.stage_review(proposal);
                        }
                    } else if let Err(e) = self.convert(ui.ctx()) {
                        *status = e;
                    }
                }
                if icons::action(ui, Icon::Options, None, "Sync settings", side, true).clicked() {
                    self.refresh_alignment();
                    self.session.tray = Tray::Manual;
                }
            });
        });
        if !matches!(action, Action::Stay) {
            self.suspend(ui.ctx());
        }
    }
    fn match_control(&mut self, ui: &mut Ui, status: &mut String, width: f32, ready: bool) {
        let matching = self.grid.matching;
        let button = egui::Button::new("Match")
            .selected(matching)
            .min_size(vec2(0., 30.));
        let response = ui.add_enabled(ready, button);
        icons::named(ui, &response, "Match");
        let hint = concat!(
            "Drag to copy both times. Ctrl-click consecutive cues and release Ctrl to split or merge. ",
            "Turn on Match to click two lines in succession."
        );
        if response.on_hover_text(hint).clicked() {
            if let Err(e) = self.commit() {
                *status = e;
            } else {
                self.pause();
                self.grid.reset_gesture();
                self.grid.matching = !matching;
                status.clear();
            }
        }
        if width >= 670. && ready {
            let msg = match self.links.len() {
                0 if width >= 1010. && self.grid.matching => "Click a cue on each side".into(),
                0 if width >= 1010. => "Drag across or Ctrl-click".into(),
                1 => "1 match".into(),
                n => format!("{n} matches"),
            };
            ui.add(egui::Label::new(RichText::new(msg).weak()).truncate())
                .on_hover_text(
                    "Matches are kept locally for this pair. Right-click a cue to unlink.",
                );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{accesskit::Role, Event, Pos2, RawInput, Rect};
    use std::collections::HashMap;

    struct TestUi {
        ctx: egui::Context,
        width: f32,
        editor: Editor,
        status: String,
    }

    impl TestUi {
        fn new(width: f32) -> Self {
            let ctx = egui::Context::default();
            crate::theme::apply_theme(&ctx, false, false, true);
            ctx.enable_accesskit();
            Self {
                ctx,
                width,
                editor: super::super::tests_for_studio(),
                status: String::new(),
            }
        }
        fn frame(&mut self, events: Vec<Event>) -> HashMap<String, Pos2> {
            let out = self.ctx.run_ui(
                RawInput {
                    events,
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(self.width, 800.))),
                    ..Default::default()
                },
                |ui| {
                    self.editor
                        .show(ui, false, &mut self.status, &Default::default());
                },
            );
            let mut buttons = HashMap::new();
            for (_, n) in out.platform_output.accesskit_update.unwrap().nodes {
                if !matches!(n.role(), Role::Button | Role::CheckBox) {
                    continue;
                }
                let (Some(name), Some(bounds)) = (n.label(), n.bounds()) else {
                    continue;
                };
                if name.is_empty() {
                    continue;
                }
                if [
                    "Dual",
                    "Reference track",
                    "Editable track",
                    "Swap tracks",
                    "Smart Sync",
                    "Match",
                    "Sync settings",
                    "Preview subtitles", "Edit", "Sync", "Text", "Split", "Merge",
                    "Link", "Unlink", "Select +", "Insert", "Delete",
                ]
                .contains(&name)
                {
                    assert!(
                        bounds.x0 >= -1. && bounds.x1 <= self.width as f64 + 1.,
                        "{} {name}: {bounds:?}",
                        self.width
                    );
                    assert!(!buttons.contains_key(name), "repeated {name}");
                }
                buttons.insert(
                    name.to_string(),
                    egui::pos2(
                        (bounds.x0 + bounds.x1) as f32 * 0.5,
                        (bounds.y0 + bounds.y1) as f32 * 0.5,
                    ),
                );
            }
            buttons
        }
        fn click(&mut self, label: &str) {
            self.frame(vec![]);
            self.frame(vec![]);
            let buttons = self.frame(vec![]);
            let pos = *buttons.get(label).unwrap_or_else(|| {
                panic!("{label} missing at {}: {:?}", self.width, buttons.keys())
            });
            for pressed in [true, false] {
                self.frame(vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]);
            }
        }
        fn load_reference(&mut self) {
            let mut other = self.editor.cues.clone();
            for c in &mut other {
                c.start_ms += 1400;
                c.end_ms += 1400;
            }
            self.editor.set_reference(Some(("AR".into(), other)));
        }
    }

    #[test]
    fn toggle_reveals_context_without_losing_matches_or_drafts() {
        for width in [295., 390., 530., 690., 790., 980., 1260.] {
            let mut ui = TestUi::new(width);
            let first = ui.frame(vec![]);
            assert!(!first.contains_key("Match"));
            ui.click("Dual");
            let buttons = ui.frame(vec![]);
            for name in [
                "Reference track",
                "Editable track",
                "Swap tracks",
                "Smart Sync",
                "Match",
                "Sync settings",
                "Preview subtitles",
            ] {
                assert!(buttons.contains_key(name), "{}: {name}", width);
            }
            ui.load_reference();
            ui.click("Match");
            assert!(ui.editor.grid.matching);
            ui.editor.link(vec![0], vec![0]).unwrap();
            ui.editor.draft.text = "Meine Änderung".to_owned();
            ui.editor.dirty = true;
            ui.click("Dual");
            assert!(!ui.frame(vec![]).contains_key("Match"));
            ui.click("Dual");
            assert!(ui.editor.session.dual_open);
            assert_eq!(ui.editor.cues[0].text, "Meine Änderung");
            assert_eq!(ui.editor.links.len(), 1);
        }
    }

    #[test]
    fn edit_and_sync_submenus_are_reachable_across_window_sizes() {
        for width in [295., 620., 980., 1260., 1550.] {
            let mut t = TestUi::new(width);
            t.load_reference();
            t.click("Edit");
            let controls = t.frame(vec![]);
            for name in ["Text", "Split", "Merge", "Link", "Unlink", "Select +", "Insert", "Delete"] {
                assert!(controls.contains_key(name), "{width}: missing {name}");
            }
            assert!(!controls.contains_key("Smart Sync"));
            assert!(!controls.contains_key("Encoding") && !controls.contains_key("Format"));
            t.click("Sync");
            let controls = t.frame(vec![]);
            assert!(controls.contains_key("Smart Sync") && controls.contains_key("Match"));
            assert!(!controls.contains_key("Select +"));
            assert!(t.editor.dual_open());
        }
    }

    #[test]
    fn smart_sync_converts_around_manual_anchor_and_review_is_optional() {
        let mut ui = TestUi::new(1150.);
        ui.load_reference();
        ui.editor.link(vec![0], vec![0]).unwrap();
        let before = ui.editor.cues.clone();
        let reference = ui.editor.reference.clone();
        ui.click("Smart Sync");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while ui.editor.session.analysis.is_some() {
            ui.frame(vec![]);
            assert!(std::time::Instant::now() < deadline);
        }
        assert!(ui.editor.session.proposal.is_none());
        assert!(ui.editor.session.automatic.is_some(), "{}", ui.status);
        assert_ne!(ui.editor.cues, before);
        assert_eq!(ui.editor.cues, reference.as_ref().unwrap().1);
        assert_eq!(ui.editor.links.len(), 1);
        ui.click("Smart Sync");
        assert!(ui.editor.session.proposal.is_some());
        ui.click("Discard");
        assert!(ui.editor.session.proposal.is_none());
        assert_eq!(ui.editor.cues, reference.as_ref().unwrap().1);
        ui.click("Undo");
        assert_eq!(ui.editor.cues, before);
        assert_eq!(ui.editor.reference, reference);
        assert_eq!(ui.editor.links.len(), 1);
    }
}
