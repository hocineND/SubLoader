//! Fixed transport and independently clipped, resizable panes.
use super::{
    format_time, formatting,
    session::Tray,
    timeline::{Event, Tracks},
    Action, Editor,
};
use crate::{icons, language, subtitle_display, theme};
use eframe::egui::{
    self, pos2, vec2, Align, Color32, Layout, Rect, RichText, Sense, Stroke, StrokeKind, Ui,
};

pub(super) fn pane(ui: &mut Ui, name: &str, r: Rect, add: impl FnOnce(&mut Ui)) {
    if r.width() < 1. || r.height() < 1. {
        return;
    }
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(name)
            .max_rect(r)
            .layout(Layout::top_down(Align::Min)),
    );
    child.set_clip_rect(r.intersect(ui.clip_rect()));
    child.spacing_mut().item_spacing = vec2(6., 4.);
    child.spacing_mut().button_padding = vec2(8., 4.);
    child.spacing_mut().interact_size.y = child.spacing().interact_size.y.clamp(30., 36.);
    add(&mut child);
}
pub(super) fn card(ui: &Ui, r: Rect) {
    ui.painter().rect(
        r,
        6.,
        ui.visuals().panel_fill,
        ui.visuals().widgets.noninteractive.bg_stroke,
        StrokeKind::Inside,
    );
}
fn grip(ui: &Ui, r: Rect, horizontal: bool, value: &mut f32, total: f32) {
    let response = ui
        .interact(r, ui.id().with(("grip", horizontal)), Sense::drag())
        .on_hover_cursor(if horizontal {
            egui::CursorIcon::ResizeVertical
        } else {
            egui::CursorIcon::ResizeHorizontal
        });
    if response.dragged() {
        let d = response.drag_delta();
        *value = (*value + (if horizontal { d.y } else { d.x }) / total).clamp(0.1, 0.9);
    }
    let size = if horizontal {
        vec2(36., 2.)
    } else {
        vec2(2., 36.)
    };
    ui.painter().rect_filled(
        Rect::from_center_size(r.center(), size),
        1.,
        if response.hovered() {
            theme::accent(ui.visuals().dark_mode)
        } else {
            ui.visuals().widgets.noninteractive.bg_stroke.color
        },
    );
}
fn stamp(ms: u64) -> String {
    let t = format_time(ms).replace(',', ".");
    if ms < 3_600_000 {
        t[3..].to_string()
    } else {
        t
    }
}
fn cell(ui: &mut Ui, r: Rect, text: &str, ink: Color32, bold: bool) {
    let text = formatting::plain(text);
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(r)
            .layout(Layout::left_to_right(Align::Center)),
    );
    child.set_clip_rect(r.intersect(ui.clip_rect()));
    child.visuals_mut().override_text_color = Some(ink);
    if subtitle_display::needs_rtl(&text) {
        subtitle_display::show(&mut child, &text, false);
    } else {
        let label = RichText::new(text.replace('\n', "  "))
            .size(if r.width() > 205. { 15. } else { 14. })
            .color(ink);
        child.add(
            egui::Label::new(if bold { label.strong() } else { label })
                .truncate()
                .selectable(false),
        );
    }
}
fn heading(ui: &mut Ui, r: Rect, code: &str) {
    let col = Color32::from_rgb(12, 85, 200);
    let badge = Rect::from_center_size(pos2(r.left() + 21., r.center().y), vec2(32., 21.));
    let name = language::name(code);
    let label = "Editable";
    let start = if code.is_empty() {
        6.
    } else {
        ui.painter().rect_filled(badge, 4., col);
        ui.painter().text(
            badge.center(),
            egui::Align2::CENTER_CENTER,
            language::code(code).unwrap_or("CC"),
            egui::FontId::proportional(12.),
            Color32::WHITE,
        );
        44.
    };
    let mut rect = r;
    rect.min.x += start;
    let text: String = if code.is_empty() {
        label.into()
    } else if rect.width() > 143. {
        format!("{name}  ·  {label}")
    } else {
        name.into()
    };
    cell(ui, rect, &text, ui.visuals().strong_text_color(), true);
}

impl Editor {
    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        library: bool,
        status: &mut String,
        recent: &crate::recent_tracks::RecentTracks,
    ) -> Action {
        if !self.loaded() {
            return Action::Stay;
        }
        // File metadata is bound by the caller before this first frame.
        if self.properties.iter().all(Option::is_some) {
            self.start_conversion(ui.ctx(),status);
        }
        self.poll(status);
        if let Some(message) = self.book.warning.take() {
            *status = message;
        }
        let ctx = ui.ctx().clone();
        let busy = self.busy();
        let reviewing = self
            .session
            .proposal
            .as_ref()
            .is_some_and(|p| p.offline.is_some());
        if busy {
            self.pause();
        }
        self.tick(&ctx);
        if self.session.play.playing {
            self.follow(&ctx);
        }
        let mut action = Action::Stay;
        let r = ui.available_rect_before_wrap();
        let narrow = r.width() < 755.;
        if self.session.tray == Tray::Validate {
            self.session.tray = Tray::Closed;
            self.session.validating = true;
            self.session.inspector_preview = false;
            self.sdh.open = false;
        }
        let full = self.session.fullscreen;
        self.session.timeline.compact = r.height() < 730.;
        self.session.timeline.review_main.clear();
        self.session.timeline.review_other.clear();
        if let Some(review) = self
            .session
            .proposal
            .as_ref()
            .and_then(|p| p.offline.as_ref())
        {
            self.session
                .timeline
                .review_main
                .resize(self.cues.len(), false);
            self.session
                .timeline
                .review_other
                .resize(self.reference.as_ref().map_or(0, |r| r.1.len()), false);
            for row in &review.rows {
                if !row.decided
                    && matches!(
                        row.state,
                        super::offline::Status::Review | super::offline::Status::Unmatched
                    )
                {
                    self.session.timeline.review_main[row.main.clone()].fill(true);
                    self.session.timeline.review_other[row.other.clone()].fill(true);
                }
            }
        }
        // Reserve the inspector before laying out the ruler. Keep the
        // transport and previous/next cue controls at the minimum window size.
        self.session.timeline.transport_only =
            (self.sdh.open || self.session.validating || reviewing)
                && !full
                && r.height() < if r.width() < 785. { 650. } else { 550. };
        let t = self.session.timeline.height(
            self.session.dual_open && self.reference.is_some(),
            r.width(),
        );
        let timeline =
            Rect::from_min_max(pos2(r.left(), (r.bottom() - t).max(r.top() + 116.)), r.max);
        let dock = Rect::from_min_max(
            pos2(r.left(), timeline.top() - 48.),
            pos2(r.right(), timeline.top() - 3.),
        );
        let mut body = r;
        body.min.y += if full { 0. } else { 46. };
        body.max.y = if full {
            timeline.top() - 4.
        } else {
            dock.top() - 6.
        };
        let short = body.height() - (if status.is_empty() { 0. } else { 29. }) < 295.;
        let compact = narrow || short;
        let list = self.list_open || self.session.list_only || (short && !self.session.detail);
        if !busy && ctx.memory(|m| m.top_modal_layer().is_none()) {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                if full {
                    self.session.fullscreen = false;
                } else if self.session.tray != Tray::Closed {
                    self.session.tray = Tray::Closed;
                } else if self.session.validating {
                    self.session.validating = false;
                } else if self.sdh.open {
                    self.sdh.open = false;
                } else if self.session.find_open {
                    self.toggle_find();
                }
                if self.session.dual_open {
                    self.grid.cancel_gesture();
                }
            }
            if !ctx.egui_wants_keyboard_input()
                && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Space))
            {
                self.toggle_play();
            }
        }
        if !full {
            let top = Rect::from_min_size(r.min, vec2(r.width(), 40.));
            pane(ui, "title", top, |ui| {
                self.header(
                    ui,
                    library,
                    (compact && !self.session.dual_open).then_some(list),
                    status,
                    &mut action,
                    busy,
                )
            });
            if reviewing || (self.session.tool_group() != super::session::ToolGroup::Closed
                && !self.session.inline_edit(body.width() - 10.))
            {
                let bar = Rect::from_min_size(
                    pos2(body.left(), body.bottom() - 40.),
                    vec2(body.width(), 40.),
                );
                card(ui, bar);
                pane(ui, "dual-tools", bar.shrink2(vec2(5., 2.)), |ui| {
                    if reviewing {
                        self.review_toolbar(ui, status);
                    } else {
                        self.context_bar(ui, status, &mut action);
                    }
                });
                body.max.y -= 46.;
            }
            if !status.is_empty() {
                let notice = Rect::from_min_size(body.min, vec2(body.width(), 28.));
                pane(ui, "notice", notice, |ui| {
                    ui.spacing_mut().interact_size.y = 25.;
                    ui.horizontal(|ui| {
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
                body.min.y += 29.;
            }
            if reviewing {
                let mut right = body;
                if body.width() >= 735. {
                    body.max.x =
                        body.left() + (body.width() * 0.61).clamp(395., body.width() - 325.);
                    right.min.x = body.right() + 7.;
                } else {
                    body.max.y = body.top() + (body.height() * 0.38).max(0.);
                    right.min.y = body.bottom() + 5.;
                }
                if body.height() > 55. {
                    pane(ui, "dual-grid", body, |ui| self.dual_grid(ui, status));
                }
                card(ui, right);
                pane(ui, "review-panel", right.shrink(5.), |ui| {
                    self.review_panel(ui)
                });
            } else if self.session.validating {
                let mut right = body;
                let width = body.width();
                if width >= 735. {
                    let ratio = &mut self.session.inspector_width;
                    if *ratio == 0. {
                        *ratio = 0.62;
                    }
                    body.max.x = body.left() + (width * *ratio).clamp(395., width - 330.);
                    right.min.x = body.right() + 9.;
                    grip(
                        ui,
                        Rect::from_min_max(body.right_top(), right.left_bottom()),
                        false,
                        ratio,
                        width,
                    );
                } else {
                    body.max.y =
                        body.top() + (body.height() - 185.).clamp(0., body.height().max(0.) * 0.42);
                    right.min.y = body.bottom() + 5.;
                }
                if body.height() > 55. {
                    if self.session.dual_open {
                        pane(ui, "dual-grid", body, |ui| self.dual_grid(ui, status));
                    } else {
                        if body.height() > 300. {
                            let mut draft = body;
                            draft.min.y = body.bottom() - 165.;
                            body.max.y = draft.top() - 6.;
                            card(ui, draft);
                            pane(ui, "draft", draft.shrink(5.), |ui| self.text(ui));
                        }
                        pane(ui, "table", body, |ui| self.list(ui));
                    }
                }
                card(ui, right);
                pane(ui, "inspector", right.shrink(6.), |ui| {
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut self.session.inspector_preview, true, "Preview");
                        ui.selectable_value(
                            &mut self.session.inspector_preview,
                            false,
                            "Validation",
                        );
                        if ui.button("×").on_hover_text("Close panel").clicked() {
                            self.session.validating = false;
                        }
                    });
                    ui.separator();
                    if self.session.inspector_preview {
                        pane(
                            ui,
                            "inspector-preview",
                            ui.available_rect_before_wrap(),
                            |ui| self.preview(ui),
                        );
                    } else {
                        self.validation_panel(ui, status);
                    }
                });
            } else if self.sdh.open {
                // Keep the SDH inspector under the live preview. The normal grid,
                // cue selection and the one transport remain shared across modes.
                let mut right = body;
                let stacked = body.width() < 785.;
                if stacked && body.height() < 265. {
                    body.max.y = body.min.y;
                } else if stacked {
                    let top = (body.height() * 0.30).clamp(78., 155.);
                    right.min.y += top + 5.;
                    body.max.y = right.top() - 5.;
                } else {
                    right.min.x +=
                        (body.width() * 0.52).max(if self.session.dual_open { 415. } else { 330. });
                    body.max.x = right.left() - 7.;
                }
                if self.session.dual_open {
                    pane(ui, "dual-grid", body, |ui| self.dual_grid(ui, status));
                } else {
                    pane(ui, "table", body, |ui| self.list(ui));
                }
                let h = right.height();
                let mut controls = right;
                if h > 160. {
                    let mut video = right;
                    let max_panel = (h - 74.).max(75.);
                    let panel_height = if self.sdh.transferring() {
                        (h * 0.62).clamp(265., 460.)
                    } else {
                        (h * 0.42).clamp(175., 196.)
                    }
                    .min(max_panel);
                    controls.min.y = right.bottom() - panel_height;
                    video.max.y = controls.top() - 5.;
                    pane(ui, "sdh-preview", video, |ui| self.preview(ui));
                }
                card(ui, controls);
                pane(ui, "sdh-panel", controls.shrink2(vec2(9., 4.)), |ui| {
                    self.sdh_panel(ui, status)
                });
            } else if self.session.dual_open {
                if self.session.dual_preview && body.width() >= 900. {
                    let mut preview = body;
                    preview.min.x += (body.width() * 0.66).max(570.);
                    body.max.x = preview.left() - 8.;
                    pane(ui, "dual-video", preview, |ui| self.preview(ui));
                }
                pane(ui, "dual-grid", body, |ui| self.dual_grid(ui, status));
            } else if compact || self.session.list_only {
                if list {
                    pane(ui, "table", body, |ui| self.list(ui));
                } else {
                    self.right(ui, body);
                }
            } else {
                let s = &mut self.session;
                if s.left == 0. {
                    s.left = 0.51;
                }
                let w = (body.width() * s.left).clamp(348., body.width() - 329.);
                let mut left = body;
                left.max.x = left.left() + w;
                let mut right = body;
                right.min.x = left.right() + 9.;
                grip(
                    ui,
                    Rect::from_min_max(left.right_top(), right.left_bottom()),
                    false,
                    &mut s.left,
                    body.width(),
                );
                pane(ui, "table", left, |ui| self.list(ui));
                self.right(ui, right);
            }
            card(ui, dock);
            pane(ui, "dock", dock.shrink2(vec2(5., 3.)), |ui| {
                if reviewing {
                    self.review_actions(ui, status);
                } else {
                    self.dock(ui, status, &mut action, recent);
                }
            });
        } else {
            pane(ui, "cinema", body, |ui| self.preview(ui));
        }
        let before = self.session.play.position;
        let mut event = None;
        card(ui, timeline);
        pane(ui, "timeline", timeline, |ui| {
            let (lang, other) = self
                .reference
                .as_ref()
                .filter(|_| self.session.dual_open)
                .map_or(("", &[][..]), |(l, c)| (l.as_str(), c.as_slice()));
            let s = &mut self.session;
            event = s.timeline.show(
                ui,
                Tracks {
                    cues: &self.cues,
                    reference: other,
                    links: if s.dual_open { &self.links } else { &[] },
                    other_selected: self.grid.other_selected,
                    selected: self.selected,
                    language: &self.language,
                    reference_language: lang,
                    waveform: s.media.waveform(),
                },
                &mut s.play,
            );
        });
        if reviewing {
            let at = match event {
                Some(Event::Select(i)) => Some((true, i)),
                Some(Event::Reference(i)) => Some((false, i)),
                _ => None,
            };
            if let Some((main, i)) = at {
                let row = self
                    .session
                    .proposal
                    .as_ref()
                    .and_then(|p| p.offline.as_ref())
                    .and_then(|r| {
                        r.rows.iter().position(|row| {
                            if main {
                                row.main.contains(&i)
                            } else {
                                row.other.contains(&i)
                            }
                        })
                    });
                if let Some(row) = row {
                    self.focus_review(row);
                }
            }
            event = None; // Review proposals must never be invalidated by a timeline drag.
        }
        match event {
            Some(Event::Reference(i)) => {
                self.pause();
                if let Err(e) = self.commit() {
                    self.cue_seek();
                    *status = e;
                } else {
                    self.grid.reset_gesture();
                    self.grid.other_selected = Some(i);
                    self.reveal = true;
                    self.session.media.seek();
                }
            }
            Some(Event::Select(i)) => {
                self.go_to(i);
                if self.dirty {
                    self.pause();
                    self.cue_seek();
                }
            }
            Some(Event::Edit { index, start, end }) => {
                self.pause();
                if let Err(e) = self.move_cue(index, start, end) {
                    *status = e;
                } else {
                    self.cue_seek();
                }
            }
            None if before != self.session.play.position => self.follow(&ctx),
            None => {}
        }
        if self.session.play.playing && self.dirty {
            if let Err(e) = self.commit() {
                self.pause();
                *status = e;
            }
        }
        let s = &mut self.session;
        if s.media_path.is_some() {
            s.media
                .update(&ctx, s.play.position, s.play.playing, s.play.volume);
        }
        if before != s.play.position || s.play.playing {
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }
        ui.advance_cursor_after_rect(r);
        self.dialogs(ui, status, &mut action);
        action
    }

    fn list(&mut self, ui: &mut Ui) {
        let area = ui.available_rect_before_wrap();
        card(ui, area);
        if self.session.find_open {
            ui.horizontal(|ui| {
                let field = ui.add(
                    egui::TextEdit::singleline(&mut self.filter)
                        .hint_text("Find in cues")
                        .desired_width((area.width() - 109.).max(60.)),
                );
                if self.session.focus_find {
                    field.request_focus();
                    self.session.focus_find = false;
                }
                if field.changed() | ui.checkbox(&mut self.edits_only, "Edited").changed() {
                    self.refresh_matches();
                }
            });
        }
        let columns = |r: Rect| {
            let time = if r.width() > 450. { 99. } else { 74. };
            let w = (r.width() - time - 8.).max(1.);
            let first = pos2(r.left() + time, r.top());
            (
                Rect::from_min_max(r.min, pos2(first.x, r.bottom())),
                Rect::from_min_size(first, vec2(w, r.height())),
            )
        };
        let (header, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.), Sense::hover());
        let (time, a) = columns(header);
        let ink = ui.visuals().text_color();
        let dim = theme::secondary(ui.visuals().dark_mode);
        let edge = ui.visuals().widgets.noninteractive.bg_stroke;
        let blue = theme::accent(ui.visuals().dark_mode);
        cell(
            ui,
            time.shrink(5.),
            if header.width() > 450. {
                "Start / End"
            } else {
                "Time"
            },
            ink,
            true,
        );
        if a.width() > 450. && self.reference.is_none() {
            ui.painter().text(
                a.right_center() - vec2(12., 0.),
                egui::Align2::RIGHT_CENTER,
                "+  Drop a second subtitle for Dual",
                egui::FontId::proportional(13.),
                dim,
            );
        }
        heading(ui, a, &self.language);

        ui.painter().hline(area.x_range(), header.bottom(), edge);
        if self.matches.is_empty() {
            ui.weak("No matching cues");
            return;
        }
        let row = if area.height() < 275. {
            44.
        } else if area.height() > 460. {
            59.
        } else {
            53.
        };
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt("lines")
            .auto_shrink([false, false]);
        ui.spacing_mut().item_spacing.y = 0.;
        if self.reveal {
            if let Ok(index) = self.matches.binary_search(&self.selected) {
                let offset = (index as f32 * row - (ui.available_height() - row) * 0.45).max(0.);
                scroll = scroll.vertical_scroll_offset(offset);
            }
            self.reveal = false;
        }
        let mut click = None;
        scroll.show_rows(ui, row, self.matches.len(), |ui, range| {
            for n in range {
                let i = self.matches[n];
                let cue = &self.cues[i];
                let selected = self.selected == i;
                let grouped = self.grid.main_group_contains(i);
                let (r, response) = ui.allocate_exact_size(vec2(area.width(), row), Sense::click());
                if selected || grouped || response.hovered() {
                    ui.painter().rect_filled(
                        r.shrink(1.),
                        2.,
                        if selected || grouped {
                            ui.visuals().selection.bg_fill
                        } else {
                            ui.visuals().widgets.hovered.weak_bg_fill
                        },
                    );
                }
                if selected {
                    ui.painter()
                        .rect_filled(Rect::from_min_size(r.min, vec2(4., row)), 2., blue);
                }
                ui.painter().hline(r.x_range(), r.bottom(), edge);
                let (time, a) = columns(r);
                for (start, t) in [(true, cue.start_ms), (false, cue.end_ms)] {
                    ui.painter().text(
                        pos2(
                            time.left() + 9.,
                            time.center().y + if start { -9. } else { 9. },
                        ),
                        egui::Align2::LEFT_CENTER,
                        stamp(t),
                        egui::FontId::proportional(if r.width() > 450. { 13. } else { 11. }),
                        if start { ink } else { dim },
                    );
                }
                let text = if selected {
                    self.draft.text.as_str()
                } else {
                    &cue.text
                };
                let mut content = a.shrink(5.);
                if let Some((color, label)) = self.sdh_marker(true, i) {
                    super::grid::paint_marker(ui, &mut content, color, self.sdh_kind(true, i));
                    response.clone().on_hover_text(label);
                }
                cell(
                    ui,
                    content,
                    text,
                    if selected || grouped { blue } else { ink },
                    selected || grouped,
                );
                response.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::WidgetType::Button,
                        true,
                        selected || grouped,
                        format!("Cue {} · {}", i + 1, text),
                    )
                });
                if response.clicked() {
                    click = Some(i);
                }
                icons::focus(ui, &response);
            }
        });
        ui.painter().vline(a.left(), area.y_range(), edge);
        if let Some(i) = click {
            self.pause();
            let (ctrl, shift) = ui.input(|i| (i.modifiers.ctrl || i.modifiers.command, i.modifiers.shift));
            if self.session.tool_group() == super::session::ToolGroup::Edit
                && (ctrl || shift || self.session.additive_selection)
            {
                self.grid.select_main_group(i, shift);
                return;
            }
            self.grid.cancel_gesture();
            self.go_to(i);
            self.cue_seek();
            self.session.media.seek();
            if self.session.list_only {
                self.session.hide_preview = true;
                self.session.hide_text = false;
            }
            self.session.list_only = false;
        }
    }

    fn right(&mut self, ui: &mut Ui, r: Rect) {
        let s = &mut self.session;
        if s.hide_preview || r.height() < 295. && !s.hide_text {
            pane(ui, "draft", r, |ui| self.text(ui));
            return;
        }
        if s.hide_text {
            pane(ui, "preview", r, |ui| self.preview(ui));
            return;
        }
        if s.upper == 0. {
            s.upper = 0.61;
        }
        let h = (r.height() * s.upper).clamp(96., r.height() - 178.);
        let mut upper = r;
        upper.max.y = r.top() + h;
        let mut lower = r;
        lower.min.y = upper.bottom() + 9.;
        grip(
            ui,
            Rect::from_min_max(upper.left_bottom(), lower.right_top()),
            true,
            &mut s.upper,
            r.height(),
        );
        pane(ui, "preview", upper, |ui| self.preview(ui));
        pane(ui, "draft", lower, |ui| self.text(ui));
    }
    fn preview(&mut self, ui: &mut Ui) {
        let r = ui.available_rect_before_wrap();
        let s = &self.session;
        let p = ui.painter();
        p.rect_filled(r, 6., Color32::BLACK);
        if let Some(texture) = s.media.frame() {
            let size = texture.size_vec2();
            let scale = (r.width() / size.x).min(r.height() / size.y);
            p.image(
                texture.id(),
                Rect::from_center_size(r.center(), size * scale),
                Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
                Color32::WHITE,
            );
        }
        let t = s.play.position;
        let mut lines = Vec::new();
        let draft = self.dirty.then(|| self.proposal().ok()).flatten();
        for i in s.main.active(&self.cues, t, t.saturating_add(1)).take(6) {
            if i == self.selected {
                if let Some(c) = &draft {
                    if c.start_ms > t || c.end_ms <= t {
                        continue;
                    }
                }
                lines.extend(self.caption(true, i, &self.draft.text));
            } else {
                lines.extend(self.caption(true, i, &self.cues[i].text));
            }
        }
        if draft
            .as_ref()
            .is_some_and(|c| c.start_ms <= t && t < c.end_ms)
            && !(self.cues[self.selected].start_ms <= t && t < self.cues[self.selected].end_ms)
        {
            lines.extend(self.caption(true, self.selected, &self.draft.text));
        }
        if let Some((_, track)) = self.reference.as_ref().filter(|_| s.dual_open) {
            lines.extend(
                s.other
                    .active(track, t, t.saturating_add(1))
                    .take(6)
                    .filter_map(|i| self.caption(false, i, &track[i].text)),
            );
        }
        let msg = if s.media_path.is_none() {
            "Subtitle preview"
        } else {
            s.media.status()
        };
        let bar = r.shrink(8.);
        let btn = Rect::from_min_size(bar.right_top() - vec2(34., 0.), vec2(34., 32.));
        let mut captions = r.shrink(4.);
        let short = r.height() <= 125. && !lines.is_empty();
        if short {
            // A shallow preview has no space for a header above both languages.
            captions.max.x = btn.left() - 4.;
        } else {
            let status = Rect::from_min_size(bar.min, vec2(bar.width() - 44., 24.));
            p.with_clip_rect(status).text(
                status.left_center(),
                egui::Align2::LEFT_CENTER,
                msg,
                egui::FontId::proportional(12.),
                Color32::from_gray(202),
            );
            captions.min.y = btn.bottom();
        }
        formatting::paint_captions(ui, captions, &lines);
        let expand = ui.interact(btn, ui.id().with("expand"), Sense::click());
        let label = if self.session.fullscreen {
            "Restore editor (Esc)"
        } else {
            "Expand preview"
        };
        expand.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
        ui.painter()
            .rect_filled(btn, 5., Color32::from_black_alpha(155));
        for x in [-1., 1.] {
            for y in [-1., 1.] {
                let corner = btn.center() + vec2(x * 8., y * 7.);
                let stroke = Stroke::new(1.7, Color32::WHITE);
                ui.painter()
                    .line_segment([corner, corner - vec2(x * 5., 0.)], stroke);
                ui.painter()
                    .line_segment([corner, corner - vec2(0., y * 5.)], stroke);
            }
        }
        let hint = if short && s.media_path.is_some() {
            format!("{label}\n{msg}")
        } else {
            label.to_owned()
        };
        if expand.on_hover_text(hint).clicked() {
            self.session.fullscreen = !self.session.fullscreen;
        }
    }
    fn text(&mut self, ui: &mut Ui) {
        let rect = ui.available_rect_before_wrap();
        card(ui, rect);
        let id = self.text_id();
        pane(ui, "inset", rect.shrink2(vec2(9., 6.)), |ui| {
            egui::ScrollArea::vertical()
                .id_salt("fields")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let mut changed = false;
                    let width = ui.available_width();
                    ui.horizontal(|ui| {
                        if width >= 430. {
                            let lang = language::name(&self.language);
                            ui.strong(if lang.is_empty() {
                                format!("Cue {}", self.selected + 1)
                            } else {
                                format!("Edit {lang}  ·  {}", self.selected + 1)
                            });
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.allocate_ui_with_layout(
                                vec2(272., 32.),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    changed |= formatting::toolbar(ui, &mut self.draft.text, id);
                                },
                            );
                        });
                    });
                    let h = (rect.height() - 106.).clamp(46., 210.);
                    let text = ui.add_sized(
                        vec2(width, h),
                        egui::TextEdit::multiline(&mut self.draft.text)
                            .id(id)
                            .font(egui::FontId::proportional(17.))
                            .desired_rows(2)
                            .desired_width(width),
                    );
                    icons::named(ui, &text, "Edit selected subtitle");
                    if text.gained_focus() {
                        self.pause();
                    }
                    changed |= text.changed();
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().interact_size.y = 30.;
                        ui.spacing_mut().item_spacing.x = 5.;
                        for (key, value) in [
                            ("Start", &mut self.draft.start),
                            ("End", &mut self.draft.end),
                        ] {
                            let label = ui.label(key);
                            let field = ui
                                .add(
                                    egui::TextEdit::singleline(value)
                                        .id(id.with(key))
                                        .desired_width(101.),
                                )
                                .labelled_by(label.id);
                            changed |= field.changed();
                        }
                        if let Ok(c) = self.proposal() {
                            ui.weak(format!("{:.3} s", (c.end_ms - c.start_ms) as f64 / 1000.));
                        }
                    });
                    if changed {
                        self.pause();
                        self.dirty = self.proposal().as_ref() != Ok(&self.cues[self.selected]);
                    }
                    if self.dirty {
                        if let Err(e) = self.proposal() {
                            ui.colored_label(ui.visuals().error_fg_color, e);
                        }
                    }
                });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::subtitle_text::Cue;
    #[test]
    fn editor_fits_narrow_and_wide_layouts_and_only_renders_visible_rows() {
        for width in [295., 328., 390., 640., 720., 1024., 1500.] {
            let ctx = egui::Context::default();
            theme::apply_theme(&ctx, true, false, true);
            let cues: Vec<_> = (0..1000)
                .map(|i| Cue {
                    start_ms: i * 2000,
                    end_ms: i * 2000 + 1000,
                    text: "Siehst du das Licht?".into(),
                })
                .collect();
            let mut editor = Editor::new(
                cues,
                "Long name ".repeat(24),
                "DE".into(),
                "Atlas · WEB-DL 1080p".into(),
                Some((
                    "AR".into(),
                    vec![Cue {
                        start_ms: 1090000,
                        end_ms: 1091000,
                        text: "هل ترى الضوء؟".into(),
                    }],
                )),
                545,
            )
            .unwrap();
            editor.draft.text = "A change".into();
            editor.dirty = true;
            for list in [false, true] {
                editor.list_open = list;
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(width, 460.),
                    )),
                    ..Default::default()
                };
                let output = ctx.run_ui(input, |ui| {
                    editor.show(ui, true, &mut String::new(), &Default::default());
                    assert!(
                        ui.min_rect().width() <= width + 1.,
                        "width {width}, list {list}: {:?}",
                        ui.min_rect()
                    );
                });
                let rendered=output.shapes.iter().filter(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="Siehst du das Licht?")).count();
                assert!(
                    rendered > 0 && rendered < 20,
                    "width {width} rendered {rendered} rows"
                );
            }
        }
    }

    #[test]
    fn clicking_a_row_commits_only_valid_drafts_and_keeps_reference_read_only() {
        let ctx = egui::Context::default();
        let cues = vec![
            Cue {
                start_ms: 0,
                end_ms: 1000,
                text: "Alpha".into(),
            },
            Cue {
                start_ms: 1000,
                end_ms: 2000,
                text: "Beta".into(),
            },
        ];
        let mut editor = Editor::new(
            cues.clone(),
            "Title".into(),
            "DE".into(),
            "Atlas".into(),
            Some(("EN".into(), cues)),
            0,
        )
        .unwrap();
        let frame = |editor: &mut Editor, events| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(1024., 720.),
                )),
                events,
                ..Default::default()
            };
            ctx.run_ui(input, |ui| {
                editor.show(ui, true, &mut String::new(), &Default::default());
            })
        };
        for (text, expected) in [("", 0), ("New text", 1)] {
            editor.draft.text = text.into();
            editor.dirty = true;
            let output = frame(&mut editor, vec![]);
            let pos = output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == "Beta" => {
                        Some(t.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap();
            for pressed in [true, false] {
                frame(
                    &mut editor,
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
            assert_eq!(editor.selected, expected);
        }
        assert_eq!(editor.cues[0].text, "New text");
        assert_eq!(editor.reference.unwrap().1[0].text, "Alpha");
    }
}
