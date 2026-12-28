//! Each exposed editor command has a single owner. Menu variants reuse that
//! owner, including the compact layout and the keyboard dispatch.
mod review;
use super::{format_time, session::{Tray, ToolGroup}, Action, Destination, Editor};
use crate::{
    icons::{self, Icon},
    subtitle_formats::Format,
    theme,
};
use eframe::egui::{self, vec2, Align, Key, Layout, RichText, Ui};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
enum Cmd {
    Close,
    Dual,
    Undo,
    Redo,
    Export,
    Open,
    Fetch,
    Timing,
    Encoding,
    EditTools,
    Review,
    Validate,
    Translate,
    Sdh,
    Watch,
    Sync,
    Clean,
    Split,
    Merge,
    More,
    Find,
}
use Cmd::*;
const HEADER: [Cmd; 5] = [Close, Find, Undo, Redo, Export];
const TOOLS: [Cmd; 9] = [
    Open, Dual, EditTools, Sync, Validate, Translate, Sdh, More, Watch,
];
const SECONDARY: [Cmd; 7] = [Fetch, Clean, Split, Merge, Timing, Encoding, Review];
impl Cmd {
    fn label(self) -> &'static str {
        match self {
            Close => "Close",
            Dual => "Dual",
            Undo => "Undo",
            Redo => "Redo",
            Export => "Export",
            Open => "Open",
            Fetch => "Find subtitles",
            Timing => "Timing",
            Encoding => "Encoding",
            EditTools => "Edit",
            Review => "Review",
            Validate => "Validate",
            Translate => "Translate",
            Sdh => "SDH",
            Watch => "Preview",
            Sync => "Sync",
            Clean => "Clean",
            Split => "Split",
            Merge => "Merge",
            More => "More",
            Find => "Find in cues",
        }
    }
    fn key(self) -> Option<Key> {
        Some(match self {
            Dual => Key::D,
            Open => Key::O,
            Find => Key::F,
            Undo => Key::Z,
            Redo => Key::Y,
            Export => Key::S,
            Split => Key::Enter,
            _ => return None,
        })
    }
    fn tray(self) -> Tray {
        match self {
            Open => Tray::Open,
            Timing => Tray::Timing,
            Validate => Tray::Validate,
            Clean => Tray::Clean,
            More => Tray::More,
            Export => Tray::Export,
            _ => Tray::Closed,
        }
    }
    fn icon(self) -> Icon {
        match self {
            Dual => Icon::Grid,
            Open => Icon::FolderOpen,
            Fetch => Icon::Search,
            Timing => Icon::Clock,
            Encoding => Icon::DocumentText,
            EditTools => Icon::Edit,
            Review => Icon::ShieldCheckmark,
            Validate => Icon::ShieldCheckmark,
            Translate => Icon::Translate,
            Sdh => Icon::Color,
            Watch => Icon::MoviesAndTv,
            Sync => Icon::ArrowSync,
            Clean => Icon::Broom,
            Split => Icon::Edit,
            Merge => Icon::Merge,
            More => Icon::Toolbox,
            Close => Icon::ChevronLeft,
            Export => Icon::Save,
            Find => Icon::DocumentSearch,
            Undo | Redo => unreachable!(),
        }
    }
}

impl Editor {
    pub(super) fn text_id(&self) -> egui::Id {
        egui::Id::new(("cue-editor", self.session.generation))
    }
    pub(super) fn toggle_find(&mut self) {
        self.session.find_open = !self.session.find_open;
        self.session.focus_find = self.session.find_open;
        if !self.session.find_open {
            self.filter.clear();
            self.edits_only = false;
            self.refresh_matches();
        } else {
            self.list_open = true;
        }
    }
    fn command(&mut self, cmd: Cmd, ui: &Ui, action: &mut Action, status: &mut String) {
        if cmd == Find {
            self.toggle_find();
            return;
        }
        if matches!(cmd, EditTools | Sync) {
            let group = if cmd == EditTools { ToolGroup::Edit } else { ToolGroup::Sync };
            let current = self.session.tool_group();
            self.session.tools = if current == group { ToolGroup::Closed } else { group };
            self.session.tray = Tray::Closed;
            self.session.additive_selection = false;
            self.grid.cancel_gesture();
            if group == ToolGroup::Edit {
                self.grid.matching = false;
            }
            ui.ctx().request_repaint();
            return;
        }
        if cmd == Review {
            if let Some(proposal) = self.session.automatic.take() {
                self.pause();
                self.stage_review(proposal);
            }
            return;
        }
        if cmd == Validate {
            self.session.validating = !self.session.validating || self.session.inspector_preview;
            self.session.inspector_preview = false;
            self.session.tray = Tray::Closed;
            self.sdh.open = false;
            return;
        }
        if cmd == Sdh {
            self.session.validating = false;
        }
        if cmd == Watch && self.session.validating {
            self.session.inspector_preview = !self.session.inspector_preview;
            return;
        }
        let target = cmd.tray();
        if target != Tray::Closed {
            self.session.tray = if self.session.tray == target {
                Tray::Closed
            } else {
                target
            };
            if target != Tray::Sync {
                self.suspend(ui.ctx());
            }
            return;
        }
        self.suspend(ui.ctx());
        match cmd {
            Dual => {
                if let Err(e) = self.set_dual(!self.session.dual_open) {
                    *status = e;
                } else {
                    status.clear();
                }
            }
            Close if self.has_edits() => self.confirm_leave = true,
            Close => *action = Action::Leave,
            Undo => {
                self.undo();
                self.cue_seek();
            }
            Redo => {
                self.redo();
                self.cue_seek();
            }
            Fetch => *action = Action::Navigate(Destination::Search),
            Translate => *action = Action::Navigate(Destination::Translate),
            Encoding => *action = Action::Navigate(Destination::ImportSettings),
            Sdh => {
                if let Err(e) = self.commit() {
                    *status = e;
                    return;
                }
                self.sdh.open = !self.sdh.open;
                self.reveal = true;
                self.grid.reset_gesture();
                status.clear();
            }
            Watch if self.sdh.open => self.session.fullscreen = true,
            Watch => {
                if self.session.dual_open {
                    if ui.available_width() >= 900. {
                        self.session.dual_preview = !self.session.dual_preview;
                    } else {
                        self.session.fullscreen = true;
                    }
                } else if ui.available_width() < 755. {
                    self.session.fullscreen = true;
                } else {
                    self.session.list_only = !self.session.list_only && !self.session.hide_preview;
                    self.session.hide_preview = false;
                    self.session.hide_text = false;
                    self.list_open = self.session.list_only;
                }
            }
            Split | Merge => {
                let indices = self.editable_selection();
                let result = if cmd == Split && indices.len() == 1 {
                    let i = indices[0];
                    let at = (i == self.selected).then(|| egui::TextEdit::load_state(ui.ctx(), self.text_id())
                        .and_then(|s| s.cursor.char_range()).map(|r| r.primary.index.0)).flatten();
                    self.commit().and_then(|_| {
                        if i != self.selected { self.select(i); }
                        self.split(at)
                    })
                } else if cmd == Merge && indices.len() > 1 {
                    self.merge_selection(&indices)
                } else {
                    Err("Select the editable cue or consecutive cues first.".into())
                };
                if let Err(e) = result {
                    *status = e;
                } else {
                    self.grid.cancel_gesture();
                    self.cue_seek();
                    status.clear();
                }
            }
            _ => {}
        }
    }

    pub(super) fn header(
        &mut self,
        ui: &mut Ui,
        library: bool,
        compact: Option<bool>,
        status: &mut String,
        action: &mut Action,
        busy: bool,
    ) {
        let width = ui.available_width();
        let mut clicked = None;
        if !busy && ui.ctx().memory(|m| m.top_modal_layer().is_none()) {
            for cmd in HEADER.into_iter().chain(TOOLS).chain(SECONDARY) {
                if let Some(key) = cmd.key() {
                    if matches!(cmd, Undo | Redo) && ui.ctx().egui_wants_keyboard_input() {
                        continue;
                    }
                    if cmd == Split && !ui.memory(|m| m.has_focus(self.text_id())) {
                        continue;
                    }
                    if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, key)) {
                        clicked = Some(cmd);
                    }
                }
            }
        }
        ui.horizontal_centered(|ui| {
            if width < 360. {
                ui.spacing_mut().button_padding.x = 4.;
            }
            ui.spacing_mut().item_spacing.x = if width < 515. { 3. } else { 7. };
            if width >= 705. {
                ui.heading(RichText::new("Editor").size(24.).strong());
            }
            if icons::action(
                ui,
                Close.icon(),
                (width >= 645.).then_some(if library { "Library" } else { "Close" }),
                "Close this subtitle",
                30.,
                true,
            )
            .clicked()
            {
                clicked = Some(Close);
            }
            if let Some(list) = compact {
                if icons::action(
                    ui,
                    if list { Icon::Edit } else { Icon::List },
                    None,
                    if list {
                        "Edit selected subtitle"
                    } else {
                        "Cue list"
                    },
                    30.,
                    true,
                )
                .clicked()
                {
                    self.session.list_only = false;
                    self.list_open = !list;
                    self.session.detail = list;
                }
            }
            if icons::action(ui, Find.icon(), None, "Find in cues (Ctrl+F)", 30., true).clicked() {
                clicked = Some(Find);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let export = icons::primary(
                    ui,
                    Export.icon(),
                    if width < 410. { "" } else { Export.label() },
                    true,
                    32.,
                );
                icons::named(ui, &export, Export.label());
                if export.on_hover_text("Export a new file (Ctrl+S)").clicked() {
                    clicked = Some(Export);
                }
                for cmd in [Redo, Undo] {
                    let enabled = if cmd == Undo {
                        self.dirty || !self.undo.is_empty()
                    } else {
                        !self.dirty && !self.redo.is_empty()
                    };
                    let label = cmd.label();
                    let b = ui.add_enabled(
                        enabled,
                        egui::Button::new(label)
                            .frame(false)
                            .min_size(vec2(29., 30.)),
                    );
                    icons::named(ui, &b, label);
                    if b.on_hover_text(label).clicked() {
                        clicked = Some(cmd);
                    }
                }
                if self.has_edits() && width > 555. {
                    ui.colored_label(ui.visuals().warn_fg_color, "Unsaved");
                }
                if ui.available_width() > 30. {
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(egui::Label::new(RichText::new(&self.title).strong()).truncate())
                            .on_hover_text(format!(
                                "{}  {}  ·  {} cues",
                                self.title,
                                self.release,
                                self.cues.len()
                            ));
                    });
                }
            });
        });
        if let Some(cmd) = clicked {
            self.command(cmd, ui, action, status);
        }
    }
    fn nudge(&mut self, delta: i64) -> Result<(), String> {
        self.commit()?;
        let c = &self.cues[self.selected];
        let l = c
            .start_ms
            .checked_add_signed(delta)
            .ok_or("This cue would start before zero.")?;
        let r = c
            .end_ms
            .checked_add_signed(delta)
            .ok_or("This cue would end before zero.")?;
        self.move_cue(self.selected, l, r)?;
        self.cue_seek();
        Ok(())
    }
    fn sync_tools(&mut self, ui: &mut Ui, status: &mut String) {
        for (d, name) in [(-100, "−100 ms"), (100, "+100 ms")] {
            if ui
                .button(name)
                .on_hover_text("Move just this cue")
                .clicked()
            {
                self.pause();
                if let Err(e) = self.nudge(d) {
                    *status = e;
                } else {
                    status.clear();
                }
            }
        }
    }
    pub(super) fn context_bar(&mut self, ui: &mut Ui, status: &mut String, action: &mut Action) {
        match self.session.tool_group() {
            ToolGroup::Edit => self.edit_bar(ui, status, ui.available_width()),
            ToolGroup::Sync if self.session.dual_open => self.dual_bar(ui, status, action),
            ToolGroup::Sync => {
                ui.horizontal_centered(|ui| {
                    let labels = ui.available_width() >= 455.;
                    if icons::action(ui, Icon::Clock, labels.then_some("Timing"), "Timing", 30., self.loaded()).clicked() {
                        self.command(Timing, ui, action, status);
                    }
                    if icons::action(ui, Icon::Merge, labels.then_some("Reference"), "Add timing reference", 30., self.loaded()).clicked() {
                        *action = Action::Navigate(Destination::Reference);
                    }
                    if self.loaded() { self.sync_tools(ui, status); }
                });
            }
            _ => (),
        }
    }

    fn edit_bar(&mut self, ui: &mut Ui, status: &mut String, width: f32) {
        let a = self.editable_selection();
        let b = self.reference_selection();
        let loaded = self.loaded();
        let dual = self.session.dual_open;
        let linked = self.links.iter().any(|g| g.main.iter().any(|i| a.contains(i)) || g.other.iter().any(|i| b.contains(i)));
        let contiguous = a.windows(2).all(|p| p[0].checked_add(1) == Some(p[1]));
        let labels = width >= 735.;
        let mut chosen = None;
        let count = if dual { 8. } else { 6. };
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = if width < 430. {1.} else {5.};
            ui.spacing_mut().button_padding.x = if width < 430. {1.} else {5.};
            for (id, icon, name, ready) in [
                (0, Icon::TextFont, "Text", a.len() == 1),
                (1, Icon::Edit, "Split", a.len() == 1),
                (2, Icon::Merge, "Merge", a.len() > 1 && contiguous),
                (3, Icon::ArrowSync, "Link", !a.is_empty() && !b.is_empty()),
                (4, Icon::DismissCircle, "Unlink", linked),
                (5, Icon::List, "Select +", true),
                (6, Icon::DocumentText, "Insert", true),
                (7, Icon::Dismiss, "Delete", !a.is_empty() && contiguous && a.len() < self.cues.len()),
            ] {
                if !dual && matches!(id, 3 | 4) { continue; }
                let size = ((width - count * ui.spacing().item_spacing.x) / count).clamp(24., 36.);
                let r = icons::action(ui, icon, labels.then_some(name), name, size, loaded && ready);
                if id == 5 && self.session.additive_selection {
                    ui.painter().rect_stroke(r.rect, 4., egui::Stroke::new(1.5, theme::accent(ui.visuals().dark_mode)), egui::StrokeKind::Inside);
                }
                if r.clicked() { chosen = Some(id); }
            }
            if width >= 980. {
                ui.weak(format!("{} selected", a.len() + b.len()));
            }
        });
        let Some(id) = chosen else { return };
        self.pause();
        let result = match id {
            0 => self.open_selected_text(ui),
            1 | 2 => {
                self.command(if id == 1 {Split} else {Merge}, ui, &mut Action::Stay, status);
                return;
            }
            3 => self.link_selection(),
            4 => self.commit().map(|_| {
                let mut next = self.links.clone();
                next.retain(|g| !g.main.iter().any(|i| a.contains(i)) && !g.other.iter().any(|i| b.contains(i)));
                self.edit_links(next);
                self.grid.cancel_gesture();
            }),
            5 => {
                self.session.additive_selection = !self.session.additive_selection;
                Ok(())
            }
            6 => self.insert_at_playhead(),
            7 => self.delete_selection(&a),
            _ => Ok(()),
        };
        match result {
            Ok(()) => status.clear(),
            Err(e) => *status = e,
        }
        ui.ctx().request_repaint();
    }

    pub(super) fn dock(
        &mut self,
        ui: &mut Ui,
        status: &mut String,
        action: &mut Action,
        recent: &crate::recent_tracks::RecentTracks,
    ) {
        let w = ui.available_width();
        let inline = self.session.inline_edit(w);
        let labels = w >= 1000. && !inline;
        let small = w < 430.;
        let loaded = self.loaded();
        let review_ready = loaded && self.session.dual_open
            && self.session.tool_group() != ToolGroup::Sync
            && self.session.automatic.is_some() && !self.dirty;
        let mut clicked = None;
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = if small { 1. } else { 5. };
            ui.spacing_mut().button_padding = vec2(if small { 1. } else { 5. }, 3.);
            let mut commands = TOOLS.to_vec();
            if review_ready { commands.insert(commands.len() - 1, Review); }
            for cmd in commands {
                let enabled = loaded || matches!(cmd, Dual | EditTools | Sync | Translate | Open);
                if cmd == Open && !loaded {
                    super::empty::open_menu(ui, !labels, action);
                    continue;
                }
                let active = match cmd {
                    Dual => self.session.dual_open,
                    EditTools => self.session.tool_group() == ToolGroup::Edit,
                    Sync => self.session.tool_group() == ToolGroup::Sync,
                    Sdh => self.sdh.open,
                    Validate => self.session.validating && !self.session.inspector_preview,
                    Watch if self.session.validating => self.session.inspector_preview,
                    Watch if self.sdh.open => true,
                    Watch => loaded && if self.session.dual_open { self.session.dual_preview }
                        else { !self.session.list_only && !self.session.hide_preview },
                    _ => cmd.tray() != Tray::Closed && self.session.tray == cmd.tray(),
                };
                let name = if cmd == Watch && loaded && self.session.dual_open { "Preview subtitles" } else { cmd.label() };
                let tip = match cmd {
                    Dual => "Toggle Dual subtitle editor (Ctrl+D)",
                    EditTools => "Show text, split, merge and manual selection tools",
                    Sync => "Show timing and reference tools",
                    Translate => "Translate a working copy or use translation to sync tracks",
                    Sdh => "Detect and style subtitles for deaf and hard-of-hearing viewers",
                    Watch => "Show or hide preview",
                    _ => name,
                };
                let draw = |ui: &mut Ui| {
                    let response = if labels && enabled {
                        icons::choice(ui, cmd.icon(), cmd.label(), active)
                    } else if labels {
                        ui.add_enabled(false, icons::button(ui, cmd.icon(), cmd.label()).frame_when_inactive(false))
                    } else {
                        let size = ((w - 20.) / 10.).clamp(23., 38.);
                        let r = icons::action(ui, cmd.icon(), None, name, size, enabled);
                        if active {
                            ui.painter().rect_stroke(r.rect, 4., egui::Stroke::new(1.5, theme::accent(ui.visuals().dark_mode)), egui::StrokeKind::Inside);
                        }
                        r
                    };
                    icons::named(ui, &response, name);
                    response.on_hover_text(tip).on_disabled_hover_text("Open a subtitle first").clicked()
                };
                let pressed = if cmd == Watch {
                    ui.with_layout(Layout::right_to_left(Align::Center), draw).inner
                } else { draw(ui) };
                if pressed { clicked = Some(cmd); }
                if cmd == EditTools && inline {
                    ui.separator();
                    // Wide screens place the edit submenu immediately beside its trigger.
                    self.edit_bar(ui, status, 775.);
                    ui.separator();
                }
            }
        });
        if let Some(cmd) = clicked {
            self.command(cmd, ui, action, status);
        }
        let tray = self.session.tray;
        if tray == Tray::Closed {
            return;
        }
        self.suspend(ui.ctx());
        let dialog = egui::Modal::new(egui::Id::new("studio-options")).show(ui.ctx(), |ui| {
            let width = (ui.ctx().content_rect().width() - 54.).clamp(205., 455.);
            ui.set_width(width);
            let name = match tray {
                Tray::Open => "Open",
                Tray::Clean => "Clean subtitles",
                Tray::Export => "Export a copy",
                Tray::More => "More tools",
                Tray::Properties => "Subtitle properties",
                Tray::Validate => "Validate working copy",
                Tray::Timing => "Timing",
                Tray::Manual => "Smart Sync settings",
                _ => "Sync timing",
            };
            ui.horizontal(|ui| {
                ui.heading(name);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icons::action(ui, Icon::Dismiss, None, "Close panel", 30., true).clicked() {
                        ui.close();
                    }
                });
            });
            ui.separator();
            egui::ScrollArea::vertical()
                .max_height((ui.ctx().content_rect().height() - 124.).max(125.))
                .show(ui, |ui| {
                    let result = self.options(ui, action, status, tray, recent);
                    if let Err(e) = result {
                        *status = e;
                        ui.close();
                    }
                });
        });
        if dialog.should_close()
            || !matches!(action, Action::Stay)
            || self.session.pending.is_some()
            || self.session.proposal.is_some()
        {
            self.session.tray = Tray::Closed;
        }
    }
    fn options(
        &mut self,
        ui: &mut Ui,
        action: &mut Action,
        status: &mut String,
        tray: Tray,
        recent: &crate::recent_tracks::RecentTracks,
    ) -> Result<(), String> {
        let navigate = |ui: &mut Ui, icon, label, target, action: &mut Action| {
            if ui.add(icons::button(ui, icon, label)).clicked() {
                *action = Action::Navigate(target);
            }
        };
        match tray {
            Tray::Open => {
                navigate(ui, Icon::Options, "Import settings · encoding", Destination::ImportSettings, action);
                navigate(
                    ui,
                    Icon::DocumentText,
                    "Replace subtitle…",
                    Destination::Open,
                    action,
                );
                if !self.session.dual_open {
                    navigate(
                        ui,
                        Icon::Clock,
                        if self.reference.is_some() {
                            "Replace timing reference…"
                        } else {
                            "Add timing reference…"
                        },
                        Destination::Reference,
                        action,
                    );
                }
                if self.reference.is_some() {
                    navigate(
                        ui,
                        Icon::Dismiss,
                        "Remove reference",
                        Destination::RemoveReference,
                        action,
                    );
                }
                if recent.count() > 0 {
                    ui.label("Use a downloaded track as reference");
                    let mut choice = None;
                    recent.picker(ui, false, &mut choice);
                    if let Some(path) = choice {
                        *action = Action::ReferenceDownload(path);
                    }
                }
                ui.separator();
                if ui
                    .add(icons::button(
                        ui,
                        Icon::MoviesAndTv,
                        "Attach video or audio…",
                    ))
                    .clicked()
                {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter(
                            "Media",
                            &[
                                "mp4", "mkv", "mov", "webm", "avi", "m4v", "mp3", "ogg", "wav",
                                "aac", "flac", "opus", "m4a",
                            ],
                        )
                        .pick_file()
                    {
                        self.session.media.open(path.clone());
                        self.session.media_path = Some(path);
                        ui.close();
                    }
                }
                if let Some(path) = &self.session.media_path {
                    ui.add(egui::Label::new(path.display().to_string()).wrap());
                    ui.label(self.session.media.status());
                    if ui.button("Detach media").clicked() {
                        self.session.media.close();
                        self.session.media_path = None;
                        self.reindex();
                        ui.close();
                    }
                }
                ui.weak("Local video and waveform use ffmpeg and ffprobe. Audio playback uses ffplay. You can edit and play captions without media.");
            }
            Tray::Validate => {}
            Tray::Properties => {
                if let (Some(a), Some(b)) = (&self.properties[0], &self.properties[1]) {
                    ui.strong("Release comparison");
                    let warnings = a.warnings(b);
                    if warnings.is_empty() {
                        ui.weak("No known release conflict; timing still needs verification.");
                    }
                    for warning in warnings {
                        ui.colored_label(ui.visuals().warn_fg_color, warning);
                    }
                    ui.separator();
                }
                for (i, p) in self.properties.iter_mut().enumerate() {
                    if let Some(p) = p {
                        ui.push_id(i, |ui| {
                            ui.heading(if i == 0 {
                                "Editable track"
                            } else {
                                "Locked reference"
                            });
                            if !p.technical().is_empty() {
                                ui.label(p.technical());
                            }
                            p.show(ui);
                            if p.correction_form(ui) {
                                *status = "Metadata corrections saved".into();
                            }
                        });
                        ui.separator();
                    }
                }
            }
            Tray::More => {
                if ui.button("Subtitle properties…").clicked() {
                    self.session.tray = Tray::Properties;
                }
                ui.horizontal_wrapped(|ui| {
                    for cmd in [Fetch, Clean] {
                        let enabled = cmd != Merge || self.selected + 1 < self.cues.len();
                        if ui
                            .add_enabled(enabled, icons::button(ui, cmd.icon(), cmd.label()))
                            .clicked()
                        {
                            self.command(cmd, ui, action, status);
                            if cmd != Clean {
                                ui.close();
                            }
                        }
                    }
                });
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    if !self.structural_change
                        && (self.dirty
                            || self.baseline.get(self.selected) != Some(&self.cues[self.selected]))
                        && ui.button("Revert cue").clicked()
                    {
                        self.revert();
                        self.cue_seek();
                        ui.close();
                    }
                    Ok::<(), String>(())
                })
                .inner?;
                ui.separator();
                navigate(
                    ui,
                    Icon::Merge,
                    "Advanced file comparison and export…",
                    Destination::Review,
                    action,
                );
                ui.weak("Compare saved files or export a timing report. Current edits stay in the grid.");
                if self.session.dual_open {
                    return Ok(());
                }
                ui.separator();
                if ui.ctx().content_rect().width() > 775. {
                    ui.checkbox(&mut self.session.list_only, "Show only the cue list");
                }
                if ui
                    .checkbox(&mut self.session.hide_preview, "Hide preview")
                    .changed()
                {
                    self.session.hide_text = false;
                    self.list_open = false;
                    self.session.detail = true;
                    self.session.list_only = false;
                }
                if ui
                    .checkbox(&mut self.session.hide_text, "Hide text editor")
                    .changed()
                {
                    self.session.hide_preview = false;
                    self.list_open = false;
                    self.session.detail = true;
                    self.session.list_only = false;
                }
            }
            Tray::Clean => {
                let s = &mut self.session;
                ui.checkbox(&mut s.clean.trim, "Trim trailing spaces");
                ui.checkbox(
                    &mut s.clean.duplicates,
                    "Remove exact duplicates at identical times",
                );
                ui.checkbox(&mut s.clean.sort, "Sort by start time");
                ui.checkbox(&mut s.strip, "Remove text styling");
                ui.checkbox(&mut s.hearing, "Remove whole [bracketed] lines");
                if icons::primary(ui, Icon::Broom, "Preview cleanup", true, 0.).clicked() {
                    self.clean()?;
                }
            }
            Tray::Sync | Tray::Manual | Tray::Timing => {
                if self.session.dual_open && self.reference.is_some() && tray == Tray::Manual {
                    ui.strong("Smart Sync · locked reference");
                    ui.label("Match start and end times offline. Review proposed splits and merges before applying.");
                    let s = &mut self.session;
                    ui.checkbox(&mut s.cuts, "Allow timing changes after cuts");
                    if self.links.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Cue pairs");
                            ui.add(
                                egui::TextEdit::singleline(&mut s.pins)
                                    .desired_width(210.)
                                    .hint_text("12=15, 30=34"),
                            );
                        });
                        ui.weak("Optional pairs use reference number = editable number.");
                    } else {
                        ui.weak("Manual matches take priority over numbered pairs.");
                    }
                    ui.add_enabled_ui(!self.links.is_empty() || s.pins.trim().is_empty(), |ui| {
                        ui.checkbox(
                            &mut s.keep_ends,
                            "Skip automatic end correction for unmatched cues",
                        );
                        ui.checkbox(&mut s.ai, "Allow local Qwen3 if other methods fail");
                        if s.ai {
                            ui.weak("Sends sample dialogue to Ollama on this computer.");
                        }
                    });
                    if icons::primary(ui, Icon::ArrowSync, "Preview Smart Sync", true, 0.).clicked()
                    {
                        self.sync(ui.ctx(), false)?;
                    }
                    return Ok(());
                } else {
                    if tray == Tray::Sync {
                        if self.reference.is_some() {
                            if ui.button("Show linked reference in Dual").clicked() {
                                self.set_dual(true)?;
                                ui.close();
                            }
                        } else {
                            navigate(
                                ui,
                                Icon::FolderOpen,
                                "Add timing reference…",
                                Destination::Reference,
                                action,
                            );
                        }
                    }
                }
                if self.reference.is_some() && self.session.dual_open {
                    navigate(
                        ui,
                        Icon::DocumentSearch,
                        "Advanced timing and SRT export…",
                        Destination::Inspect,
                        action,
                    );
                }
                ui.horizontal_wrapped(|ui| self.sync_tools(ui, status));
                if tray == Tray::Sync {
                    return Ok(());
                }
                ui.separator();
                ui.strong("Manual · entire working track");
                ui.horizontal_wrapped(|ui| {
                    ui.label("Speed factor");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.session.factor)
                            .hint_text("1.0")
                            .desired_width(75.),
                    );
                    ui.label("Delay");
                    ui.add(
                        egui::DragValue::new(&mut self.session.shift)
                            .suffix(" ms")
                            .speed(10.),
                    );
                });
                ui.horizontal_wrapped(|ui| {
                    for (n, title) in [(-500, "−500 ms"), (500, "+500 ms")] {
                        if ui.button(title).clicked() {
                            self.session.shift = self.session.shift.saturating_add(n);
                        }
                    }
                    ui.weak("Times are multiplied first, then shifted.");
                });
                if ui.button("Preview manual timing").clicked() {
                    self.sync(ui.ctx(), true)?;
                }
                if self.session.shift < 0 {
                    ui.weak(
                        "Delay only. Clip starts at zero and remove cues that end before playback.",
                    );
                    if ui.button("Preview delay with clipping").clicked() {
                        self.clip_shift()?;
                    }
                }
            }
            Tray::Export => {
                let s = &mut self.session;
                ui.horizontal_wrapped(|ui| {
                    for f in Format::ALL {
                        ui.selectable_value(&mut s.export_format, f, f.ext().to_uppercase());
                    }
                });
                if s.dual_open && self.reference.is_some() {
                    ui.radio_value(&mut s.dual, false, "Sync only · editable track");
                    ui.radio_value(&mut s.dual, true, "Dual · both languages in one file");
                    if s.dual && !(s.export_format == Format::Ass && self.sdh.export_styles) {
                        ui.horizontal(|ui| {
                            ui.label("Top line");
                            ui.radio_value(&mut s.reference_first, false, &self.language);
                            ui.radio_value(&mut s.reference_first, true,
                                &self.reference.as_ref().unwrap().0);
                        });
                    }
                }
                ui.horizontal(|ui| {
                    ui.label("Encoding");
                    ui.radio_value(&mut s.export_bom, false, "UTF-8");
                    ui.radio_value(&mut s.export_bom, true, "UTF-8 with BOM");
                });
                if s.export_format == Format::Ass {
                    ui.checkbox(
                        &mut self.sdh.export_styles,
                        "Include SDH speaker colours and positions",
                    );
                    ui.weak("ASS uses centiseconds. Sound preview filters do not remove cues.");
                } else if s.export_format != Format::Srt {
                    ui.weak("Exports plain text and timing. SSA uses centiseconds.");
                } else if self.sdh.open || self.sdh.export_styles {
                    ui.weak("SRT players may ignore colour and positioning. Use styled ASS to retain speaker placement.");
                }
                if s.dual || s.export_format != Format::Srt {
                    ui.weak("This export keeps the editable SRT open with its unsaved changes.");
                }
                if icons::primary(ui, Icon::Save, "Save a copy…", true, 0.).clicked() {
                    if !s.dual && s.export_format == Format::Srt {
                        *action = Action::Save { leave: false };
                    } else if let Some(p) = self.export_other()? {
                        *status = format!("Exported {}", p.display());
                        ui.close();
                    }
                }
            }
            Tray::Closed => {}
        }
        Ok(())
    }

    pub(super) fn dialogs(&mut self, ui: &Ui, status: &mut String, action: &mut Action) {
        if self.confirm_leave {
            let dialog = egui::Modal::new(egui::Id::new("editor-leave")).show(ui.ctx(), |ui| {
                ui.set_max_width(320.);
                ui.heading("Unsaved subtitle edits");
                ui.label("Save a new SRT copy before leaving?");
                ui.horizontal_wrapped(|ui| {
                    if icons::primary(ui, Icon::Save, "Save a copy", true, 0.).clicked() {
                        *action = Action::Save { leave: true };
                        ui.close();
                    }
                    if ui.button("Keep editing").clicked() {
                        ui.close();
                    }
                    if ui.button("Discard changes").clicked() {
                        *action = Action::Leave;
                        ui.close();
                    }
                });
            });
            if dialog.should_close() {
                self.confirm_leave = false;
            }
        } else if self.session.pending.is_some() {
            let wait = egui::Modal::new(egui::Id::new("sync-pending")).show(ui.ctx(), |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Matching subtitle timing…");
                });
                if ui.button("Stop waiting").clicked() {
                    ui.close();
                }
            });
            if wait.should_close() {
                self.session.pending = None;
            }
        } else if self
            .session
            .proposal
            .as_ref()
            .is_some_and(|p| p.offline.is_some())
        {
            // Offline review is part of the editor layout.
        } else if let Some(p) = &mut self.session.proposal {
            let mut accept = false;
            let response = egui::Modal::new(egui::Id::new("preview-edits")).show(ui.ctx(), |ui| {
                if let Some(offline) = &mut p.offline {
                    accept = review::show(
                        ui,
                        &p.summary,
                        &mut offline.rows,
                        &self.cues,
                        self.reference.as_ref().map_or(&[], |r| r.1.as_slice()),
                    );
                    return;
                }
                ui.set_width((ui.ctx().content_rect().width() - 55.).clamp(210., 680.));
                ui.heading(if p.timing {
                    "Review timing"
                } else if p.speaker_styles {
                    "Review speaker styles"
                } else {
                    "Review cleanup"
                });
                ui.label(&p.summary);
                ui.weak(format!(
                    "{} changes · {} fewer cues",
                    p.changed.len(),
                    p.removed
                ));
                ui.separator();
                egui::ScrollArea::vertical()
                    .max_height(ui.ctx().content_rect().height() * 0.43)
                    .show_rows(
                        ui,
                        50.,
                        p.changed.len() + if p.retained.is_some() { 0 } else { p.removed },
                        |ui, range| {
                            for j in range {
                                let i = p
                                    .changed
                                    .get(j)
                                    .copied()
                                    .unwrap_or_else(|| p.cues.len() + j - p.changed.len());
                                let after = p.retained.as_ref().map_or_else(
                                    || p.cues.get(i),
                                    |keep| keep.binary_search(&i).ok().and_then(|j| p.cues.get(j)),
                                );
                                let label = |cue: &super::Cue| {
                                    format!(
                                        "#{}    {} – {}    {}",
                                        i + 1,
                                        format_time(cue.start_ms),
                                        format_time(cue.end_ms),
                                        cue.text.replace('\n', " ")
                                    )
                                };
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(
                                            self.cues.get(i).map(label).unwrap_or_default(),
                                        )
                                        .weak(),
                                    )
                                    .truncate(),
                                );
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(
                                            after
                                                .map(label)
                                                .unwrap_or_else(|| "Remove this cue".into()),
                                        )
                                        .color(theme::accent(ui.visuals().dark_mode)),
                                    )
                                    .truncate(),
                                );
                            }
                        },
                    );
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    accept = icons::primary(
                        ui,
                        Icon::CheckmarkCircle,
                        if p.timing { "Apply Sync" } else { "Apply" },
                        true,
                        0.,
                    )
                    .clicked();
                    if ui.button("Discard").clicked() {
                        ui.close();
                    }
                });
            });
            if accept {
                if let Err(e) = self.apply_proposal() {
                    *status = e;
                } else {
                    *status = "Changes applied · Undo to restore.".into();
                }
            } else if response.should_close() {
                self.session.proposal = None;
            }
        }
    }
}

impl Editor {
    pub(super) fn focus_review(&mut self, index: usize) {
        let Some(row) = self
            .session
            .proposal
            .as_ref()
            .and_then(|p| p.offline.as_ref())
            .and_then(|r| r.rows.get(index))
        else {
            return;
        };
        let (main, other) = (row.main.clone(), row.other.clone());
        self.session.review_cursor = index;
        if !main.is_empty() {
            self.select(main.start);
            self.cue_seek();
        } else if !other.is_empty() {
            self.grid.other_selected = Some(other.start);
            self.session.play.position = self.reference.as_ref().unwrap().1[other.start].start_ms;
            self.reveal = true;
        }
    }

    pub(super) fn review_toolbar(&mut self, ui: &mut Ui, status: &mut String) {
        let Some(p) = self.session.proposal.as_ref() else {
            return;
        };
        let Some(review) = p.offline.as_ref() else {
            return;
        };
        let cursor = self
            .session
            .review_cursor
            .min(review.rows.len().saturating_sub(1));
        use super::offline::Status;
        let filter = self.session.review_filter;
        let waiting = |r: &super::offline::ReviewRow| match filter {
            1 => r.state == Status::Unmatched && !r.decided,
            2 => true,
            _ => r.state == Status::Review && !r.decided,
        };
        let count = review.rows.iter().filter(|r| waiting(r)).count();
        let changes = review.rows.iter().any(|r| {
            r.output(&self.cues) != &self.cues[r.main.clone()]
                || r.classification.is_some()
                || (r.decided && r.accept && !r.other.is_empty() && !r.after.is_empty())
        });
        let next = review
            .rows
            .iter()
            .enumerate()
            .skip(cursor + 1)
            .find(|(_, r)| waiting(r))
            .map(|(i, _)| i)
            .or_else(|| {
                review
                    .rows
                    .iter()
                    .enumerate()
                    .find(|(_, r)| waiting(r))
                    .map(|(i, _)| i)
            });
        let prev = review
            .rows
            .iter()
            .enumerate()
            .take(cursor)
            .rev()
            .find(|(_, r)| waiting(r))
            .map(|(i, _)| i);
        let mut focus = None;
        let mut apply = false;
        let mut discard = false;
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("review-filter")
                .selected_text(format!(
                    "{} {count}",
                    ["Review", "Unmatched", "All"][filter.min(2)]
                ))
                .width(106.)
                .show_ui(ui, |ui| {
                    for (i, label) in ["Review", "Unmatched", "All"].iter().enumerate() {
                        ui.selectable_value(&mut self.session.review_filter, i, *label);
                    }
                });
            if ui
                .add_enabled(prev.is_some(), egui::Button::new("‹"))
                .on_hover_text("Previous unresolved group")
                .clicked()
            {
                focus = prev;
            }
            if ui
                .add_enabled(next.is_some(), egui::Button::new("›"))
                .on_hover_text("Next unresolved group")
                .clicked()
            {
                focus = next;
            }
            apply = icons::primary(ui, Icon::CheckmarkCircle, "Apply Sync", changes, 0.).clicked();
            discard = ui.button("Discard").clicked();
        });
        if let Some(i) = focus {
            self.focus_review(i);
        }
        if discard {
            self.session.proposal = None;
            self.refresh_alignment();
        }
        if apply {
            *status = match self.apply_proposal() {
                Ok(()) => "Changes applied · Undo to restore.".into(),
                Err(e) => e,
            };
        }
    }

    pub(super) fn review_actions(&mut self, ui: &mut Ui, status: &mut String) {
        let Some(p) = self.session.proposal.as_mut() else {
            return;
        };
        let Some(review) = p.offline.as_mut() else {
            return;
        };
        let cursor = self
            .session
            .review_cursor
            .min(review.rows.len().saturating_sub(1));
        let Some(row) = review.rows.get_mut(cursor) else {
            return;
        };
        use super::{
            offline::Status,
            sdh::{Kind, ReviewClass},
        };
        let main = row.main.clone();
        let other = row.other.clone();
        let mut manual = false;
        let mut confirm_group = false;
        let mut manual_edit = 0;
        let mut advance = false;
        egui::ScrollArea::horizontal()
            .id_salt("review-actions")
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            !row.after.is_empty() && row.state != Status::Manual,
                            egui::Button::new(if main.len() > other.len() && !other.is_empty() {
                                "Accept merge"
                            } else if other.len() > main.len() && !main.is_empty() {
                                "Accept split"
                            } else {
                                "Accept"
                            }),
                        )
                        .clicked()
                    {
                        row.accept = true;
                        row.decided = true;
                        advance = true;
                    }
                    if ui
                        .add_enabled(row.state != Status::Manual, egui::Button::new("Reject"))
                        .clicked()
                    {
                        row.state = Status::Review;
                        row.accept = false;
                        row.decided = true;
                        advance = true;
                    }
                    if ui.button("Skip").clicked() {
                        advance = true;
                    }
                    if ui
                        .add_enabled(
                            !main.is_empty() && !other.is_empty(),
                            egui::Button::new("Link group"),
                        )
                        .on_hover_text("Discard preview and confirm this group as a manual anchor")
                        .clicked()
                    {
                        confirm_group = true;
                    }
                    if ui
                        .button("Match manually")
                        .on_hover_text(
                            "Discard this preview, keep the selected cue and enter manual matching",
                        )
                        .clicked()
                    {
                        manual = true;
                    }
                    if !main.is_empty() && row.state != Status::Manual {
                        ui.menu_button("Split / Merge",|ui| {
                            if ui.button("Split editable at estimated midpoint").on_hover_text("Discard preview and split the editable cue; check the estimated internal time").clicked() {manual_edit=1;ui.close();}
                            if ui.button("Merge editable with next").on_hover_text("Discard preview and merge the selected editable cue with the next").clicked() {manual_edit=2;ui.close();}
                        });
                        ui.menu_button(
                            row.classification.map_or("Classify", |c| c.label()),
                            |ui| {
                                for kind in [
                                    ReviewClass::Dialogue,
                                    ReviewClass::Sound,
                                    ReviewClass::Music,
                                    ReviewClass::Lyrics,
                                    ReviewClass::Speaker,
                                    ReviewClass::ScreenText,
                                    ReviewClass::OtherSdh,
                                ] {
                                    if ui
                                        .selectable_label(
                                            row.classification == Some(kind),
                                            kind.label(),
                                        )
                                        .clicked()
                                    {
                                        row.classification = Some(kind);
                                        if kind.kind() != Kind::Dialogue {
                                            row.state = Status::Review;
                                            row.accept = false;
                                            row.decided = true;
                                            advance = true;
                                        }
                                    }
                                }
                            },
                        );
                    }
                });
            });
        if manual_edit != 0 {
            self.session.proposal = None;
            self.select(main.start);
            self.cue_seek();
            *status = match if manual_edit == 1 {
                self.split(None)
            } else {
                self.join()
            } {
                Ok(()) => {
                    "Manual edit applied · Undo to restore; run Smart Sync to review the new group."
                        .into()
                }
                Err(e) => e,
            };
        } else if confirm_group {
            self.session.proposal = None;
            *status = match self.link(main.collect(), other.collect()) {
                Ok(()) => {
                    "Manual group linked · run Smart Sync again to review neighboring matches."
                        .into()
                }
                Err(e) => e,
            };
        } else if manual {
            self.session.proposal = None;
            self.grid.reset_gesture();
            self.grid.matching = true;
            *status =
                "Manual Match · select or drag the two cues, then run Smart Sync again.".into();
        } else if advance {
            if let Some(i) = review
                .rows
                .iter()
                .enumerate()
                .skip(cursor + 1)
                .find(|(_, r)| r.state == Status::Review && !r.decided)
                .map(|(i, _)| i)
            {
                self.focus_review(i);
            }
        }
    }
    pub(super) fn review_panel(&mut self, ui: &mut Ui) {
        let Some(p) = self.session.proposal.as_ref() else {
            return;
        };
        let Some(review) = p.offline.as_ref() else {
            return;
        };
        let cursor = self
            .session
            .review_cursor
            .min(review.rows.len().saturating_sub(1));
        let Some(row) = review.rows.get(cursor) else {
            return;
        };
        egui::ScrollArea::vertical()
            .id_salt("context-review")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.heading("Review Smart Sync");
                ui.weak(format!("Group {} / {}", cursor + 1, review.rows.len()));
                if let Some(reason) = row.concern {
                    ui.colored_label(ui.visuals().warn_fg_color, format!("{reason:?}"));
                }
                if row.decided {
                    ui.weak(if row.accept {
                        "Accepted"
                    } else {
                        "Keep fitted baseline"
                    });
                }
                if let Some(class) = row.classification {
                    ui.label(class.label());
                }
                ui.label(&p.summary);
                let changed=review.rows.iter().filter(|r| r.output(&self.cues)!=&self.cues[r.main.clone()]).count();
                let pending=review.rows.iter().filter(|r|r.state==super::offline::Status::Review&&!r.decided).count();
                ui.weak(format!("{changed} timing/text changes selected · {pending} uncertain matches to review"));
                for (name, cues) in [
                    ("Editable", &self.cues[row.main.clone()]),
                    (
                        "Reference",
                        &self.reference.as_ref().unwrap().1[row.other.clone()],
                    ),
                    (
                        "Proposed",
                        if row.after.is_empty() {
                            row.output(&self.cues)
                        } else {
                            &row.after
                        },
                    ),
                ] {
                    ui.separator();
                    ui.strong(name);
                    if name == "Proposed" && !row.accept && !row.after.is_empty() {
                        ui.weak("Not applied — Accept to use this proposal.");
                    } else if name == "Proposed" && row.after.is_empty() {
                        ui.weak("No safe automatic change. The fitted timing is kept.");
                    }
                    if cues.is_empty() {
                        ui.weak("—");
                    }
                    for c in cues.iter().take(6) {
                        ui.weak(format!(
                            "{} – {}",
                            format_time(c.start_ms),
                            format_time(c.end_ms)
                        ));
                        crate::subtitle_display::show(
                            ui,
                            &super::formatting::plain(&c.text),
                            false,
                        );
                    }
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::accesskit::Role;
    use std::collections::HashSet;

    #[test]
    fn button_map_and_shortcuts_have_one_owner() {
        let map = include_str!("../../docs/editor-buttons.md");
        let (mut commands, mut labels, mut keys) = (HashSet::new(), HashSet::new(), HashSet::new());
        for cmd in HEADER.into_iter().chain(TOOLS).chain(SECONDARY) {
            assert!(commands.insert(cmd), "Repeated command {cmd:?}");
            assert!(labels.insert(cmd.label()), "Repeated label {cmd:?}");
            let entry = format!("| {} |", cmd.label());
            let lines: Vec<_> = map.lines().filter(|l| l.starts_with(&entry)).collect();
            assert_eq!(lines.len(), 1, "Missing or repeated map entry for {cmd:?}");
            if let Some(key) = cmd.key() {
                assert!(keys.insert(key), "Repeated shortcut {key:?}");
                assert!(
                    lines[0].contains(&format!("Ctrl+{key:?}")),
                    "Wrong key for {cmd:?}"
                );
            }
        }
        assert_eq!(commands.len(), 21);
    }

    #[test]
    fn rendered_buttons_have_distinct_names_and_visible_bounds() {
        for width in [295., 390., 730., 755., 1040., 1080., 1340.] {
            let ctx = egui::Context::default();
            crate::theme::apply_theme(&ctx, false, false, true);
            ctx.enable_accesskit();
            let mut editor = super::super::tests_for_studio();
            editor.set_reference(Some(("AR".into(), editor.cues.clone())));
            editor.set_dual(false).unwrap();
            editor.list_open = false;
            editor.session.list_only = false;
            let out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(width, 820.),
                    )),
                    ..Default::default()
                },
                |ui| {
                    editor.show(ui, false, &mut String::new(), &Default::default());
                },
            );
            let tree = out.platform_output.accesskit_update.unwrap();
            let mut names = HashSet::new();
            for (_, n) in &tree.nodes {
                if !matches!(n.role(), Role::Button | Role::CheckBox) {
                    continue;
                }
                let Some(name) = n.label().filter(|s| !s.is_empty()) else {
                    continue;
                };
                assert!(names.insert(name), "{width}: repeated {name}");
                if let Some(b) = n.bounds() {
                    assert!(
                        b.x0 >= -1. && b.x1 <= width as f64 + 1.,
                        "{width}: {name} extends outside window {b:?}"
                    );
                }
            }
            for expected in [
                "Export",
                "Play",
                "Stop and return to the beginning",
                "Bold",
                "Italic",
                "Underline",
                "Mute",
                "Previous subtitle",
                "Loop selected subtitle",
            ] {
                assert!(
                    names.contains(expected),
                    "{width}: {expected} missing from {names:?}"
                );
            }
            for cmd in TOOLS {
                assert!(
                    names.contains(cmd.label()),
                    "{cmd:?} missing from {names:?}"
                );
            }
        }
    }

    #[test]
    fn sync_preview_roundtrips_and_keeps_reference_locked() {
        let mut editor = super::super::tests_for_studio();
        let original = editor.cues.clone();
        let mut reference = original.clone();
        for cue in &mut reference {
            cue.start_ms += 2000;
            cue.end_ms += 2000;
            cue.text = "مرحباً".into();
        }
        editor.set_reference(Some(("AR".into(), reference.clone())));
        editor.session.shift = 2000;
        editor.session.factor = "0,97".into();
        editor.sync(&egui::Context::default(), true).unwrap();
        let result = editor
            .session
            .pending
            .take()
            .unwrap()
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap()
            .unwrap();
        assert_eq!(editor.cues, original);
        assert_eq!(result.cues[1].start_ms, 3940);
        editor.session.proposal = Some(result);
        editor.apply_proposal().unwrap();
        assert_eq!(editor.cues[0].start_ms, 2000);
        editor.nudge(-100).unwrap();
        assert_eq!(editor.cues[0].start_ms, 1900);
        editor.undo();
        editor.undo();
        assert_eq!(editor.cues, original);
        assert_eq!(editor.reference.unwrap().1, reference);
    }

    #[test]
    fn click_sync_nudge_undo_and_switch_compact_pane() {
        for width in [620., 1230.] {
            let ctx = egui::Context::default();
            crate::theme::apply_theme(&ctx, true, false, false);
            ctx.enable_accesskit();
            let mut editor = super::super::tests_for_studio();
            editor.set_reference(Some(("AR".into(), editor.cues.clone())));
            editor.set_dual(false).unwrap();
            editor.list_open = true;
            let frame = |e: &mut Editor, events| {
                ctx.run_ui(
                    egui::RawInput {
                        events,
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            vec2(width, 610.),
                        )),
                        ..Default::default()
                    },
                    |ui| {
                        e.show(ui, false, &mut String::new(), &Default::default());
                    },
                )
            };
            let click = |e: &mut Editor, name: &str| {
                for _ in 0..2 {
                    let _ = frame(e, vec![]);
                }
                let tree = frame(e, vec![]).platform_output.accesskit_update.unwrap();
                let bounds = tree
                    .nodes
                    .iter()
                    .find(|(_, n)| n.label() == Some(name))
                    .and_then(|(_, n)| n.bounds())
                    .unwrap_or_else(|| panic!("missing {name} at {width}"));
                let pos = egui::pos2(
                    (bounds.x0 + bounds.x1) as f32 / 2.,
                    (bounds.y0 + bounds.y1) as f32 / 2.,
                );
                for pressed in [true, false] {
                    let _ = frame(
                        e,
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
            };
            if width < 700. {
                click(&mut editor, "Edit selected subtitle");
                assert!(editor.session.detail);
                click(&mut editor, "Cue list");
                assert!(editor.list_open);
            }
            click(&mut editor, "Sync");
            click(&mut editor, "+100 ms");
            assert_eq!(editor.cues[0].start_ms, 100);
            click(&mut editor, "Sync");
            click(&mut editor, "Undo");
            assert_eq!(editor.cues[0].start_ms, 0);
            click(&mut editor, "Export");
            assert!(editor.session.tray == Tray::Export);
            click(&mut editor, "Close panel");
            assert!(editor.session.tray == Tray::Closed);
        }
    }
}
