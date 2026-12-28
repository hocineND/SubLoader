//! Two independent cue sequences in one aligned virtual list. Gestures
//! carry original file indices so a gap, search or scroll cannot retarget a link.
mod alignment;
mod marker;
use super::{format_time, formatting, links::lookup, Cue, Editor};
use crate::{icons, language, subtitle_display, theme};
use alignment::Alignment;
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, CursorIcon, FontId, Key, Layout, Pos2, Rect, Sense,
    Stroke, StrokeKind, Ui,
};
pub(super) use marker::paint_marker;
use std::collections::BTreeSet;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
struct Cell {
    main: bool,
    index: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Text,
    Start,
    End,
}

#[derive(Clone, Copy)]
struct Edit {
    generation: u64,
    field: Field,
    focus: bool,
}

#[derive(Default)]
pub(super) struct Grid {
    pub matching: bool,
    pub other_selected: Option<usize>,
    edit: Option<Edit>,
    drag: Option<(Cell, Pos2)>,
    tapped: Option<Cell>,
    group: BTreeSet<Cell>,
    anchor: Option<Cell>,
    flash: Option<(Cell, f64)>,
    alignment: Alignment,
    // Visible row indices, never file indices. Refreshing the alignment
    // invalidates this cache. Seeking through matching cues does not.
    filter: Option<(String, bool, Vec<usize>)>,
}

impl Grid {
    pub fn cancel_gesture(&mut self) {
        self.drag = None;
        self.tapped = None;
        self.group.clear();
        self.anchor = None;
    }

    pub fn group_indices(&self, main: bool) -> Vec<usize> {
        self.group.iter().filter(|c| c.main == main).map(|c| c.index).collect()
    }
    pub fn has_group(&self) -> bool { !self.group.is_empty() }
    pub fn main_group_contains(&self, i: usize) -> bool {
        self.group.contains(&Cell { main: true, index: i })
    }
    pub fn select_main_group(&mut self, i: usize, range: bool) {
        self.select_group(Cell { main: true, index: i }, range);
    }
    fn select_group(&mut self, cell: Cell, range: bool) {
        if let Some(anchor) = self.anchor.filter(|a| range && a.main == cell.main) {
            for index in anchor.index.min(cell.index)..=anchor.index.max(cell.index) {
                self.group.insert(Cell { main: cell.main, index });
            }
        } else {
            if !self.group.remove(&cell) { self.group.insert(cell); }
            self.anchor = Some(cell);
        }
    }

    pub fn reset_gesture(&mut self) {
        *self = Self {
            matching: self.matching,
            alignment: std::mem::take(&mut self.alignment),
            ..Self::default()
        };
    }
}

enum Action {
    Open(Cell, Field),
    Link(Vec<usize>, Vec<usize>),
    Unlink(Cell),
    Commit,
}

fn pair(from: Cell, to: Cell) -> Action {
    let (a, b) = if from.main { (from, to) } else { (to, from) };
    Action::Link(vec![a.index], vec![b.index])
}

#[derive(Clone, Copy)]
struct Block {
    cell: Cell,
    body: Rect,
    time: Rect,
}

impl Block {
    fn new(row: Rect, cell: Cell) -> Self {
        let w = (row.width() * 0.105)
            .clamp(76., 119.)
            .min(row.width() * 0.23);
        let mut time = row;
        let mut body = row;
        if cell.main {
            time.max.x = time.min.x + w;
            body.min.x = time.right();
            body.max.x = row.center().x;
        } else {
            time.min.x = time.max.x - w;
            body.min.x = row.center().x;
            body.max.x = time.left();
        }
        Self { cell, body, time }
    }
    fn port(&self, inset: f32) -> Pos2 {
        if self.cell.main {
            self.body.right_center() - vec2(inset, 0.)
        } else {
            self.body.left_center() + vec2(inset, 0.)
        }
    }
}

fn stamp(ms: u64) -> String {
    let value = format_time(ms).replace(',', ".");
    if ms < 3_600_000 {
        value[3..].into()
    } else {
        value
    }
}

fn palette(ui: &Ui, main: bool) -> Color32 {
    match (ui.visuals().dark_mode, main) {
        (false, true) => Color32::from_rgb(12, 77, 183),
        (true, true) => Color32::from_rgb(147, 202, 255),
        (false, false) => Color32::from_rgb(0, 110, 93),
        (true, false) => Color32::from_rgb(113, 222, 194),
    }
}

fn heading(ui: &Ui, b: Block, language: &str, parallel: bool) {
    let p = ui.painter();
    let main = b.cell.main;
    let color = palette(ui, main);
    let dark = ui.visuals().dark_mode;
    p.rect_filled(
        b.time.union(b.body),
        0.,
        color.gamma_multiply(if dark { 0.1 } else { 0.055 }),
    );
    p.text(
        b.time.center(),
        Align2::CENTER_CENTER,
        if b.time.width() >= 65. {
            "Start / End"
        } else {
            "Time"
        },
        FontId::proportional(12.),
        theme::secondary(dark),
    );
    let dir = if main { 1. } else { -1. };
    let edge = if main {
        b.body.left_center()
    } else {
        b.body.right_center()
    };
    let badge = Rect::from_center_size(edge + vec2(dir * 25., 0.), vec2(32., 20.));
    let lang = language::code(language);
    p.rect_filled(
        badge,
        4.,
        if main {
            Color32::from_rgb(12, 85, 200)
        } else {
            Color32::from_rgb(0, 117, 101)
        },
    );
    p.text(
        badge.center(),
        Align2::CENTER_CENTER,
        lang.unwrap_or(if main { "A" } else { "B" }),
        FontId::proportional(12.),
        Color32::WHITE,
    );
    if main && parallel {
        let warning = ui.visuals().warn_fg_color;
        if b.body.width() >= 134. {
            p.text(
                edge + vec2(48., 0.),
                Align2::LEFT_CENTER,
                if b.body.width() >= 219. {
                    "Editable · No overlap"
                } else {
                    "No overlap"
                },
                FontId::proportional(13.),
                warning,
            );
        } else {
            icons::Icon::Warning.paint(ui, edge + vec2(56., 0.), warning);
        }
        ui.interact(b.body, ui.id().with("parallel"), Sense::hover())
            .on_hover_text("The tracks do not overlap in time. Lines are side by side for manual matching only.");
        return;
    }
    let role = if main { "Editable" } else { "Reference" };
    let label = if !main && b.body.width() >= 210. {
        "Reference · read-only".into()
    } else if b.body.width() > 227. && lang.is_some() {
        format!("{}  ·  {}", language::name(language), role)
    } else if b.body.width() >= 128. {
        role.to_string()
    } else {
        String::new()
    };
    let align = if main {
        Align2::LEFT_CENTER
    } else {
        Align2::RIGHT_CENTER
    };
    let start = edge + vec2(dir * 50., 0.);
    let label = p.text(start, align, label, FontId::proportional(13.), color);
    if !main {
        let c = label.left_center() - vec2(11., 0.);
        if b.body.width() >= 300. && lang.is_some() {
            p.text(
                c - vec2(14., 0.),
                Align2::RIGHT_CENTER,
                language::name(language),
                FontId::proportional(13.),
                color,
            );
        }
        p.circle_stroke(c - vec2(0., 2.), 3.3, Stroke::new(1.4, color));
        p.rect_filled(
            Rect::from_center_size(c + vec2(0., 2.), vec2(10., 8.)),
            1.5,
            color,
        );
    }
}

fn caption(ui: &mut Ui, rect: Rect, text: &str, color: Color32) {
    if !rect.is_positive() {
        return;
    }
    let text = formatting::plain(text);
    if subtitle_display::needs_rtl(&text) {
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::left_to_right(Align::Center)),
        );
        child.set_clip_rect(rect.intersect(ui.clip_rect()));
        child.visuals_mut().override_text_color = Some(color);
        subtitle_display::show(&mut child, &text, false);
    } else {
        let font = FontId::proportional(if rect.width() > 190. { 15. } else { 14. });
        let mut job = egui::text::LayoutJob::simple(text, font, color, rect.width());
        job.wrap.max_rows = 2;
        let galley = ui.painter().layout_job(job);
        let pos = rect.left_center() - vec2(0., galley.size().y / 2.);
        ui.painter()
            .with_clip_rect(rect.intersect(ui.clip_rect()))
            .galley(pos, galley, color);
    }
}

fn arrow(ui: &Ui, from: Pos2, to: Pos2, color: Color32) {
    let bend = vec2((to.x - from.x) * 0.55, 0.);
    let p = ui.painter();
    let controls = [from, from + bend, to - bend, to];
    for (width, col) in [(4.5, ui.visuals().panel_fill), (1.9, color)] {
        p.add(egui::epaint::CubicBezierShape::from_points_stroke(
            controls,
            false,
            Color32::TRANSPARENT,
            Stroke::new(width, col),
        ));
    }
    p.circle_filled(from, 3.5, color);
    let dir = if to.x >= from.x { 1. } else { -1. };
    p.add(egui::Shape::convex_polygon(
        vec![to, to - vec2(8. * dir, 4.), to - vec2(8. * dir, -4.)],
        color,
        Stroke::NONE,
    ));
}

impl Editor {
    fn search_both(&mut self, ui: &mut Ui) {
        if self.session.find_open {
            ui.horizontal(|ui| {
                let field = ui.add(
                    egui::TextEdit::singleline(&mut self.filter)
                        .hint_text("Find in both tracks")
                        .desired_width((ui.available_width() - 112.).max(40.)),
                );
                if self.session.focus_find {
                    field.request_focus();
                    self.session.focus_find = false;
                }
                if field.changed() | ui.checkbox(&mut self.edits_only, "Edited").changed() {
                    self.refresh_matches();
                    self.grid.reset_gesture();
                }
            });
        }
        if self.filter.is_empty() && !self.edits_only {
            self.grid.filter = None;
            return;
        }
        if self.grid.filter.as_ref().is_some_and(|(q, edited, rows)| {
            *q == self.filter
                && *edited == self.edits_only
                && (!*edited || rows.len() == self.matches.len())
        }) {
            return;
        }
        let row = |main, index| self.grid.alignment.row(Cell { main, index });
        let mut rows: Vec<_> = self.matches.iter().filter_map(|&i| row(true, i)).collect();
        if let Some((_, other)) = self.reference.as_ref().filter(|_| !self.edits_only) {
            let query = self.filter.to_lowercase();
            rows.extend(
                other
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| c.text.to_lowercase().contains(&query))
                    .filter_map(|(i, _)| row(false, i)),
            );
        }
        rows.sort_unstable();
        rows.dedup();
        self.grid.filter = Some((self.filter.clone(), self.edits_only, rows));
    }

    pub(super) fn editable_selection(&self) -> Vec<usize> {
        if self.grid.has_group() {
            self.grid.group_indices(true)
        } else if self.loaded() && self.grid.other_selected.is_none() {
            vec![self.selected]
        } else {
            Vec::new()
        }
    }

    pub(super) fn reference_selection(&self) -> Vec<usize> {
        if self.grid.has_group() {
            self.grid.group_indices(false)
        } else {
            self.grid.other_selected.into_iter().collect()
        }
    }

    pub(super) fn link_selection(&mut self) -> Result<(), String> {
        let a = self.editable_selection();
        let b = self.reference_selection();
        if a.is_empty() || b.is_empty() {
            return Err("Select cues on both tracks.".into());
        }
        // Reuse the same timing and structural-edit path as drag matching.
        self.perform_grid(Action::Link(a, b), 0.)?;
        self.grid.cancel_gesture();
        Ok(())
    }

    pub(super) fn open_selected_text(&mut self, ui: &Ui) -> Result<(), String> {
        let selected = self.editable_selection();
        if selected.len() != 1 { return Err("Select one editable cue.".into()); }
        self.commit()?;
        self.grid.cancel_gesture();
        self.grid.matching = false;
        self.select(selected[0]);
        self.cue_seek();
        if self.session.dual_open {
            self.grid.edit = Some(Edit { generation:self.session.generation, field:Field::Text, focus:true });
        } else {
            self.session.list_only = false;
            self.session.hide_text = false;
            self.session.detail = true;
            self.list_open = false;
            ui.memory_mut(|m| m.request_focus(self.text_id()));
        }
        Ok(())
    }

    fn perform_grid(&mut self, action: Action, now: f64) -> Result<(), String> {
        self.pause();
        if let Action::Open(cell, field) = &action {
            if cell.main && cell.index == self.selected && self.dirty && !self.grid.matching {
                // A failed validation should never lock the user out of the
                // very field they need to fix (including after a search).
                self.grid.edit = Some(Edit {
                    generation: self.session.generation,
                    field: *field,
                    focus: true,
                });
                self.grid.other_selected = None;
                return Ok(());
            }
        }
        self.commit()?;
        // Commit the draft first. A group match may replace several cues.
        self.grid.edit = None;
        match action {
            Action::Link(mut a, b) => {
                if a.len() == 1 && b.len() == 1 {
                    if let Some(split) = self.session.reference_fragments.get_mut(&b[0]) {
                        split.targets[split.selected] = Some(a[0]);
                        match split.targets {
                            [Some(first), Some(second)] if first.checked_add(1) == Some(second) => {
                                a = vec![first, second]
                            }
                            [Some(_), Some(_)] => {
                                split.targets = [None, None];
                                return Err(
                                    "Choose consecutive editable cues in fragment order.".into()
                                );
                            }
                            _ => {
                                split.selected = 1 - split.selected;
                                *self.book.warning.get_or_insert_with(String::new)="Fragment selected · match the other fragment to the next editable cue.".into();
                                return Ok(());
                            }
                        }
                    }
                }
                self.link(a, b)?;
                self.grid.cancel_gesture();
                self.grid.flash = Some((
                    Cell {
                        main: true,
                        index: self.selected,
                    },
                    now + 0.65,
                ));
            }
            Action::Unlink(cell) => self.unlink(cell.main, cell.index)?,
            Action::Open(cell, field) => {
                let i = cell.index;
                if cell.main {
                    self.select(i);
                    self.grid.other_selected = None;
                    self.cue_seek();
                    if !self.grid.matching {
                        self.grid.edit = Some(Edit {
                            generation: self.session.generation,
                            field,
                            focus: true,
                        });
                    }
                } else {
                    self.grid.other_selected = Some(i);
                    self.session.play.position = self.reference.as_ref().unwrap().1[i].start_ms;
                }
                // Clicking an already visible row must not recenter it under the mouse.
                self.reveal = false;
                self.session.media.seek();
            }
            Action::Commit => self.reveal = false,
        }
        Ok(())
    }

    fn inline(&mut self, ui: &mut Ui, b: Block, edit: Edit) -> Option<Action> {
        let id = self.text_id();
        let mut changed = false;
        let mut leave = false;
        let focused = ui.memory(|m| {
            [id, id.with("Start"), id.with("End")]
                .into_iter()
                .any(|id| m.has_focus(id))
        });
        // consume_key(NONE, ...) alone would eat Shift+Enter as well.
        // Look at the key event, not just the modifiers at frame end.
        let enter = focused
            && ui.input_mut(|i| {
                let plain_return = i.events.iter().any(|e| {
                    matches!(e, egui::Event::Key {
                key: Key::Enter, pressed: true, modifiers, ..
            } if modifiers.is_none())
                });
                plain_return && i.consume_key(egui::Modifiers::NONE, Key::Enter)
            });
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("inline", id))
                .max_rect(b.body.union(b.time).shrink(2.)),
        );
        child.set_clip_rect(child.max_rect().intersect(ui.clip_rect()));
        if edit.field == Field::Text {
            let r = b.body.shrink(3.);
            let mut field = child.new_child(egui::UiBuilder::new().max_rect(r));
            field.set_clip_rect(r.intersect(ui.clip_rect()));
            let response = egui::ScrollArea::vertical()
                .id_salt(id)
                .min_scrolled_height(0.)
                .auto_shrink([false, false])
                .show(&mut field, |ui| {
                    let rtl = subtitle_display::needs_rtl(&self.draft.text);
                    ui.add(
                        egui::TextEdit::multiline(&mut self.draft.text)
                            .id(id)
                            .font(FontId::proportional(15.))
                            .desired_rows(2)
                            .desired_width(ui.available_width())
                            .horizontal_align(if rtl { Align::Max } else { Align::Min })
                            .return_key(egui::KeyboardShortcut::new(
                                egui::Modifiers::SHIFT,
                                Key::Enter,
                            )),
                    )
                })
                .inner;
            icons::named(ui, &response, "Edit selected subtitle");
            if edit.focus {
                response.request_focus();
            }
            changed = response.changed();
            leave = response.lost_focus();
        } else {
            let mut focused = false;
            for (field, key, value) in [
                (Field::Start, "Start", &mut self.draft.start),
                (Field::End, "End", &mut self.draft.end),
            ] {
                let h = b.time.height() * 0.5;
                let top = b.time.top() + if field == Field::Start { 0. } else { h };
                let rect = Rect::from_min_size(pos2(b.time.left(), top), vec2(b.time.width(), h))
                    .shrink2(vec2(3., 1.));
                let r = child.place(
                    rect,
                    egui::TextEdit::singleline(value)
                        .id(id.with(key))
                        .font(FontId::monospace(if b.time.width() >= 102. {
                            12.
                        } else {
                            10.
                        }))
                        .margin(2)
                        .desired_width(rect.width())
                        .vertical_align(Align::Center),
                );
                icons::named(ui, &r, key);
                if edit.focus && edit.field == field {
                    r.request_focus();
                }
                focused |= r.has_focus();
                changed |= r.changed();
                leave |= r.lost_focus();
            }
            leave &= !focused;
        }
        if let Some(e) = self.grid.edit.as_mut() {
            e.focus = false;
        }
        if changed {
            self.dirty = self.proposal().as_ref() != Ok(&self.cues[self.selected]);
        }
        if self.dirty && self.proposal().is_err() {
            let rect = if edit.field == Field::Text {
                b.body
            } else {
                b.time
            };
            ui.painter().rect_stroke(
                rect.shrink(1.),
                4.,
                Stroke::new(1.7, ui.visuals().error_fg_color),
                StrokeKind::Inside,
            );
        }
        (leave || enter).then_some(Action::Commit)
    }

    pub(super) fn dual_grid(&mut self, ui: &mut Ui, status: &mut String) {
        let other_len = self.reference.as_ref().map_or(0, |r| r.1.len());
        let area = ui.available_rect_before_wrap();
        let edge = ui.visuals().widgets.noninteractive.bg_stroke;
        ui.painter()
            .rect(area, 6., ui.visuals().panel_fill, edge, StrokeKind::Inside);
        self.search_both(ui);
        ui.spacing_mut().item_spacing.y = 0.;
        let (header, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.), Sense::hover());
        for (main, lang) in [
            (true, self.language.as_str()),
            (false, self.reference.as_ref().map_or("", |r| r.0.as_str())),
        ] {
            let b = Block::new(header, Cell { main, index: 0 });
            if main || other_len > 0 {
                heading(ui, b, lang, self.grid.alignment.parallel);
            } else {
                let rect = b.body.union(b.time);
                let label = if rect.width() > 300. {
                    "Choose a reference above to start matching"
                } else {
                    "No reference"
                };
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    label,
                    FontId::proportional(13.),
                    theme::secondary(ui.visuals().dark_mode),
                );
            }
        }
        ui.painter().hline(header.x_range(), header.bottom(), edge);
        let height = if area.height() > 355. { 58. } else { 48. };
        let visible = self.grid.filter.as_ref().map(|v| v.2.as_slice());
        let total = visible.map_or(self.grid.alignment.rows.len(), |rows| rows.len());
        if total == 0 {
            ui.weak("No matching cues");
            return;
        }
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt("dual-grid")
            .auto_shrink([false, false]);
        if self.reveal {
            let cell = Cell {
                main: self.grid.other_selected.is_none(),
                index: self.grid.other_selected.unwrap_or(self.selected),
            };
            let index = self.grid.alignment.row(cell).unwrap_or(0);
            let row = visible.map_or(index, |rows| rows.binary_search(&index).unwrap_or(0));
            // Snap automatic reveals to whole rows. Manual wheel/drag scrolling
            // stays continuous, even if the two tracks have different lengths.
            let above = ((ui.available_height() / height - 1.) * 0.45).round() as usize;
            scroll = scroll.vertical_scroll_offset(row.saturating_sub(above) as f32 * height);
            self.reveal = false;
        }
        let now = ui.input(|i| i.time);
        let mut action = None;
        let b = Block::new(
            header,
            Cell {
                main: true,
                index: 0,
            },
        );
        for x in [
            b.body.left(),
            header.center().x,
            header.right() - b.time.width(),
        ] {
            ui.painter().vline(x, header.top()..=area.bottom(), edge);
        }
        scroll.show_rows(ui, height, total, |ui, range| {
            let mut cells = Vec::with_capacity(range.len() * 2);
            for row in range {
                let index = self.grid.filter.as_ref().map_or(row, |v| v.2[row]);
                let pair = &self.grid.alignment.rows[index];
                let (r, _) = ui.allocate_exact_size(vec2(area.width(), height), Sense::hover());
                for (main, value) in [(true, pair.main), (false, pair.other)] {
                    if let Some(index) = value {
                        cells.push(Block::new(r, Cell { main, index }));
                    }
                }
                ui.painter().hline(r.x_range(), r.bottom(), edge);
            }
            action = self.grid_gestures(ui, &cells, now);
        });
        if let Some(action) = action {
            if let Err(e) = self.perform_grid(action, now) {
                *status = e;
            }
            ui.ctx().request_repaint();
        }
    }

    fn grid_gestures(&mut self, ui: &mut Ui, cells: &[Block], now: f64) -> Option<Action> {
        let (ctrl, shift, down, press, release, pointer, cancelled) = ui.input(|i| {
            (
                i.modifiers.ctrl || i.modifiers.command,
                i.modifiers.shift,
                i.pointer.primary_down(),
                i.pointer.primary_pressed(),
                i.pointer.primary_released(),
                i.pointer.interact_pos(),
                !i.focused || i.key_pressed(Key::Escape),
            )
        });
        let enabled = ui.is_enabled()
            && !cancelled
            && self.session.pending.is_none()
            && self.session.proposal.is_none()
            && !self.confirm_leave
            && ui.ctx().memory(|m| m.top_modal_layer().is_none());
        let target = cells
            .iter()
            .find(|b| enabled && ui.rect_contains_pointer(b.body))
            .copied();
        let hover = target.map(|b| b.cell);
        let mut action = None;
        if !enabled {
            self.grid.cancel_gesture();
        }
        if !self.grid.matching {
            self.grid.tapped = None;
        }
        if enabled && (press || release) {
            if let Some(block) = target.filter(|b| !b.cell.main) {
                if let Some(split) = self.session.reference_fragments.get_mut(&block.cell.index) {
                    if let Some(pos) = pointer {
                        split.selected = usize::from(pos.y >= block.body.center().y);
                    }
                }
            }
        }
        let editing = self.session.tool_group() == super::session::ToolGroup::Edit;
        let grouping = ctrl || (editing && (shift || self.session.additive_selection));
        if press {
            self.grid.drag = None;
            if let Some(cell) = hover {
                self.pause();
                if grouping {
                    self.grid.tapped = None;
                    if editing && self.grid.edit.is_some() {
                        match self.commit() {
                            Ok(()) => self.grid.edit = None,
                            Err(e) => {
                                self.book.warning = Some(e);
                                return None;
                            }
                        }
                    }
                    self.grid.select_group(cell, editing && shift);
                } else if let Some(pos) = pointer {
                    if editing { self.grid.cancel_gesture(); }
                    self.grid.drag = Some((cell, pos));
                }
            }
        }
        let dragging = self.grid.drag.filter(|(origin, start)| {
            pointer.is_some_and(|p| p.distance(*start) > 5.)
                && (!origin.main
                    || self.grid.edit.is_none()
                    || self.selected != origin.index
                    || hover.is_some_and(|c| !c.main))
        });
        if !editing && !ctrl && !down && !self.grid.group.is_empty() {
            let group = std::mem::take(&mut self.grid.group);
            let mut a = Vec::new();
            let mut b = Vec::new();
            for c in group {
                if c.main {
                    a.push(c.index);
                } else {
                    b.push(c.index);
                }
            }
            if !a.is_empty() && !b.is_empty() {
                action = Some(Action::Link(a, b));
            }
        }
        if editing && enabled && self.grid.has_group() && self.grid.edit.is_none()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter))
        {
            let a = self.grid.group_indices(true);
            let b = self.grid.group_indices(false);
            if !a.is_empty() && !b.is_empty() {
                action = Some(Action::Link(a, b));
            }
        }
        if release {
            if let (Some((origin, _)), Some(to)) = (self.grid.drag.take(), hover) {
                if origin.main != to.main {
                    self.grid.tapped = None;
                    action = Some(pair(origin, to));
                }
            }
        } else if !down {
            self.grid.drag = None;
        }

        let manual = |c: Cell| lookup(&self.links, c.main, c.index);
        let hovered_link = hover.and_then(manual);
        let suggested = hover
            .filter(|_| hovered_link.is_none() && dragging.is_none())
            .and_then(|c| {
                super::links::suggest(self, c.main, c.index).map(|(index, strong)| {
                    (
                        Cell {
                            main: !c.main,
                            index,
                        },
                        strong,
                    )
                })
            });
        let flash = self
            .grid
            .flash
            .filter(|(_, until)| now < *until)
            .and_then(|(c, _)| manual(c));
        if flash.is_some() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(80));
        }
        let green = palette(ui, false);
        let blue = palette(ui, true);
        let warning = ui.visuals().warn_fg_color;
        let error = ui.visuals().error_fg_color;
        let dark = ui.visuals().dark_mode;
        let inset = if self.grid.matching { 22. } else { 14. };
        let mut ports = Vec::new();
        let mut edit = None;
        let mut review_focus = None;
        let mut review_ports = Vec::new();
        let mut split_action = None;
        for &b in cells {
            let c = b.cell;
            let (main, i) = (c.main, c.index);
            let cue: &Cue = if main {
                &self.cues[i]
            } else {
                &self.reference.as_ref().unwrap().1[i]
            };
            let review_index = self
                .session
                .proposal
                .as_ref()
                .and_then(|p| p.offline.as_ref())
                .and_then(|r| {
                    r.rows.iter().position(|row| {
                        matches!(
                            row.state,
                            super::offline::Status::Review | super::offline::Status::Unmatched
                        ) && !row.decided
                            && if main {
                                row.main.contains(&i)
                            } else {
                                row.other.contains(&i)
                            }
                    })
                });
            let marker = self.sdh_marker(main, i);
            let active = (cue.start_ms..cue.end_ms).contains(&self.session.play.position);
            let link = manual(c);
            let selected = if main {
                self.selected == i && self.grid.other_selected.is_none()
            } else {
                self.grid.other_selected == Some(i)
            };
            let linked = link
                .zip(hovered_link)
                .is_some_and(|(a, b)| std::ptr::eq(a, b))
                && dragging.is_none();
            let auto = suggested.filter(|(cell, _)| *cell == c);
            let flashing = link.zip(flash).is_some_and(|(a, b)| std::ptr::eq(a, b));
            let hot = hover == Some(c);
            let source = dragging.is_some_and(|(a, _)| a == c);
            let chosen = self.grid.group.contains(&c) || self.grid.tapped == Some(c) || source;
            let drop = hot && dragging.is_some_and(|(a, _)| a.main != main);
            let line = b.time.union(b.body).shrink(1.);
            let accent = palette(ui, main);
            let ink = if chosen || (selected && !(active && marker.is_some())) {
                accent
            } else {
                ui.visuals().text_color()
            };
            let highlight = if flashing || drop {
                Some(green)
            } else if chosen || linked {
                Some(blue)
            } else if let Some((_, strong)) = auto {
                Some(if strong { green } else { warning })
            } else {
                None
            };
            if let Some(col) = highlight {
                ui.painter().rect(
                    line,
                    4.,
                    col.gamma_multiply(if dark { 0.17 } else { 0.085 }),
                    Stroke::new(if chosen || drop || flashing { 1.8 } else { 1. }, col),
                    StrokeKind::Inside,
                );
            } else if (hot || selected) && (!active || marker.is_none()) {
                ui.painter().rect_filled(
                    line,
                    3.,
                    if selected {
                        accent.gamma_multiply(if dark { 0.16 } else { 0.085 })
                    } else {
                        ui.visuals().widgets.hovered.weak_bg_fill
                    },
                );
            }
            if let Some((color, _)) = &marker {
                if active {
                    ui.painter().rect_filled(
                        b.body.shrink(1.),
                        2.,
                        color.gamma_multiply(if dark { 0.21 } else { 0.16 }),
                    );
                }
            }
            if selected {
                let x = if main {
                    line.left() + 2.
                } else {
                    line.right() - 2.
                };
                ui.painter().rect_filled(
                    Rect::from_center_size(pos2(x, line.center().y), vec2(3., line.height() - 7.)),
                    2.,
                    accent,
                );
            }
            if let Some(index) = review_index {
                ui.painter()
                    .rect_stroke(line, 4., Stroke::new(1.7, warning), StrokeKind::Inside);
                ui.painter().text(
                    b.port(inset),
                    Align2::CENTER_CENTER,
                    "!",
                    FontId::proportional(15.),
                    warning,
                );
                if self.session.review_cursor == index {
                    review_ports.push((main, b.port(inset)));
                    ui.painter()
                        .circle_stroke(b.port(inset), 9., Stroke::new(1., warning));
                }
            }
            if linked || auto.is_some() || (hot && suggested.is_some()) {
                ports.push((
                    b,
                    if linked {
                        blue
                    } else if suggested.is_some_and(|(_, strong)| strong) {
                        green
                    } else {
                        warning
                    },
                ));
            }
            let point = b.port(inset);
            if link.is_some() || chosen || drop {
                ui.painter().circle_filled(
                    point,
                    if chosen { 4. } else { 3. },
                    if drop { green } else { blue },
                );
            } else if hot && self.reference.is_some() && suggested.is_none() && dragging.is_none() {
                ui.painter()
                    .circle_stroke(point, 3., Stroke::new(1.5, error));
            }
            let inline = self.grid.edit.filter(|e| {
                main && self.selected == i
                    && e.generation == self.session.generation
                    && !self.grid.matching
            });
            if inline.is_none_or(|e| e.field == Field::Text) {
                for (start, t) in [(true, cue.start_ms), (false, cue.end_ms)] {
                    let s = stamp(t);
                    let size = ((b.time.width() - 10.) / (s.len() as f32 * 0.62)).clamp(8., 13.);
                    ui.painter().text(
                        b.time.center() + vec2(0., if start { -9.5 } else { 9.5 }),
                        Align2::CENTER_CENTER,
                        s,
                        FontId::monospace(size),
                        if start { ink } else { theme::secondary(dark) },
                    );
                }
                let name = if main {
                    "Edit time"
                } else {
                    "Seek to reference"
                };
                let response = ui.interact(b.time, ui.id().with(("time", c)), Sense::click());
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::WidgetType::Button,
                        response.enabled(),
                        format!("{name} {}", i + 1),
                    )
                });
                icons::focus(ui, &response);
                if response.clicked() && enabled && action.is_none() {
                    let first = pointer.is_none_or(|p| p.y < b.time.center().y);
                    action = Some(Action::Open(
                        c,
                        if first { Field::Start } else { Field::End },
                    ));
                }
                response.on_hover_text(format!(
                    "{}  –  {}\n{name}",
                    format_time(cue.start_ms),
                    format_time(cue.end_ms)
                ));
            }
            let mut rect = b.body.shrink2(vec2(8., 2.));
            if main {
                rect.max.x -= inset;
            } else {
                rect.min.x += inset;
            }
            if let Some((color, _)) = &marker {
                paint_marker(ui, &mut rect, *color, self.sdh_kind(main, i));
            }
            if let Some(e) = inline {
                let mut field = b;
                if marker.is_some() {
                    field.body.min.x = rect.left() - 3.;
                }
                edit = Some((field, e));
                if e.field == Field::Text {
                    continue;
                }
            }
            let text = if main && self.selected == i {
                &self.draft.text
            } else {
                &cue.text
            };
            if !main {
                if let Some(split) = self.session.reference_fragments.get(&i) {
                    let parts = split.parts(text);
                    for (n, part) in parts.iter().enumerate() {
                        let mut fragment = rect;
                        if n == 0 {
                            fragment.max.y = rect.center().y;
                        } else {
                            fragment.min.y = rect.center().y;
                        }
                        if self.grid.matching && split.selected == n {
                            ui.painter()
                                .rect_filled(fragment, 2., green.gamma_multiply(0.13));
                        }
                        caption(ui, fragment, part, ink);
                        if split.targets[n].is_some() {
                            ui.painter()
                                .circle_filled(fragment.left_center(), 3., green);
                        }
                    }
                    ui.painter()
                        .hline(rect.x_range(), rect.center().y, Stroke::new(1., green));
                } else {
                    caption(ui, rect, text, ink);
                }
            } else {
                caption(ui, rect, text, ink);
            }
            let response = ui.interact(b.body, ui.id().with(("cue", c)), Sense::click_and_drag());
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::Button,
                    response.enabled(),
                    selected || chosen,
                    format!(
                        "{} cue {} · {text}",
                        if main { "Editable" } else { "Reference" },
                        i + 1
                    ),
                )
            });
            if let Some((_, name)) = &marker {
                ui.ctx().accesskit_node_builder(response.id, |node| {
                    node.set_description(name.as_str());
                });
            }
            icons::focus(ui, &response);
            if response.clicked() && review_index.is_some() {
                review_focus = review_index;
            }
            if enabled && !grouping && action.is_none() && response.clicked() {
                if self.grid.matching {
                    match self.grid.tapped.take() {
                        Some(from) if from.main != c.main => action = Some(pair(from, c)),
                        Some(from) if from == c => {}
                        _ => self.grid.tapped = Some(c),
                    }
                } else {
                    action = Some(Action::Open(c, Field::Text));
                }
            }
            if link.is_some() || !main {
                response.context_menu(|ui| {
                    if !main && enabled {
                        let split = self.session.reference_fragments.contains_key(&i);
                        if ui
                            .button(if split {
                                "Undo text-only split"
                            } else {
                                "Split reference text only"
                            })
                            .on_hover_text("Keep both timestamps and the original reference cue")
                            .clicked()
                        {
                            split_action = Some((i, split));
                            ui.close();
                        }
                    }
                    if link.is_some() && ui.button("Unlink match").clicked() {
                        action = Some(Action::Unlink(c));
                        ui.close();
                    }
                });
            }
            response
                .on_hover_cursor(if ctrl || self.grid.matching {
                    CursorIcon::PointingHand
                } else {
                    CursorIcon::Grab
                })
                .on_hover_ui(|ui| {
                    ui.set_max_width(360.);
                    if let Some((_, label)) = &marker {
                        subtitle_display::show(ui, label, true);
                    }
                    subtitle_display::show(ui, &formatting::plain(text), false);
                    let (col, hint) = if let Some(group) = link {
                        let opposite = if main { &group.other } else { &group.main };
                        let numbers = opposite
                            .iter()
                            .take(6)
                            .map(|i| (i + 1).to_string())
                            .collect::<Vec<_>>()
                            .join(", ");
                        (
                            blue,
                            format!("Manual match · {numbers} · Right-click to unlink"),
                        )
                    } else if let Some((other, strong)) = suggested {
                        let (col, label) = if strong {
                            (green, "Time overlap")
                        } else {
                            (warning, "Partial overlap")
                        };
                        (
                            col,
                            format!("{label} with cue {} · unconfirmed", other.index + 1),
                        )
                    } else {
                        (error, "No timing match".to_string())
                    };
                    ui.colored_label(col, hint);
                    if main && !self.grid.matching {
                        ui.weak("Click to edit · Enter to save · Shift+Enter for a new line");
                    }
                    ui.weak(
                        "Drag to copy both times. Ctrl-click consecutive cues to split or merge.",
                    );
                });
        }
        if editing && self.grid.has_group() {
            let a: Vec<_> = cells.iter().filter(|b| b.cell.main && self.grid.group.contains(&b.cell)).collect();
            let b: Vec<_> = cells.iter().filter(|b| !b.cell.main && self.grid.group.contains(&b.cell)).collect();
            if !a.is_empty() && !b.is_empty() {
                for i in 0..a.len().max(b.len()) {
                    let from = a[i * a.len() / a.len().max(b.len())].port(inset);
                    let to = b[i * b.len() / a.len().max(b.len())].port(inset);
                    arrow(ui, from, to, green);
                }
            }
        }
        for &(main, from) in &review_ports {
            if main {
                for &(_, to) in review_ports.iter().filter(|p| !p.0) {
                    arrow(ui, from, to, warning);
                }
            }
        }
        if let Some((i, remove)) = split_action {
            if remove {
                self.session.reference_fragments.remove(&i);
            } else {
                let text = &self.reference.as_ref().unwrap().1[i].text;
                match super::session::ReferenceSplit::new(text) {
                    Ok(split) => {
                        self.session.reference_fragments.insert(i, split);
                        self.grid.matching = true;
                    }
                    Err(e) => self.book.warning = Some(e),
                }
            }
        }
        if let Some(index) = review_focus {
            self.focus_review(index);
        }
        if let Some((block, e)) = edit {
            let commit = self.inline(ui, block, e);
            if action.is_none() && self.grid.drag.is_none() && self.grid.group.is_empty() {
                action = commit;
            }
        }
        if let (Some((origin, start)), Some(end)) = (dragging, pointer) {
            // Once the origin scrolls offscreen, draw from the edge rather
            // than making an unrelated cue look like the start of the drag.
            let view = ui.clip_rect();
            let origin_y = cells
                .iter()
                .find(|b| b.cell == origin)
                .map(|b| b.body.center().y)
                .unwrap_or_else(|| {
                    let row = |c| self.grid.alignment.row(c);
                    if cells.first().is_some_and(|b| row(b.cell) > row(origin)) {
                        view.top()
                    } else {
                        view.bottom()
                    }
                });
            let from = pos2(start.x, origin_y);
            let valid = hover.is_some_and(|c| c.main != origin.main);
            arrow(ui, from, end, if valid { green } else { blue });
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            // Long-distance drags continue even once the source has scrolled out.
            let speed = ui.input(|i| i.stable_dt.clamp(1. / 200., 1. / 30.)) * 550.;
            let y = if end.y < view.top() + 16. {
                speed
            } else if end.y > view.bottom() - 16. {
                -speed
            } else {
                0.
            };
            if down && y != 0. {
                ui.scroll_with_delta_animation(vec2(0., y), egui::style::ScrollAnimation::none());
                ui.ctx().request_repaint();
            }
        } else if let Some(start) = target {
            for (end, col) in ports
                .into_iter()
                .filter(|(end, _)| end.cell.main != start.cell.main)
            {
                arrow(ui, start.port(inset), end.port(inset), col);
            }
        }
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Event, Modifiers, PointerButton, RawInput};

    struct Test {
        ctx: Context,
        editor: Editor,
        status: String,
    }

    fn pos(left: bool, index: usize) -> Pos2 {
        pos2(if left { 250. } else { 710. }, 63. + index as f32 * 58.)
    }

    impl Test {
        fn new() -> Self {
            let track = |offset, lines: &[&str]| {
                lines
                    .iter()
                    .enumerate()
                    .map(|(i, text)| Cue {
                        start_ms: offset + 2000 * i as u64,
                        end_ms: offset + 2000 * i as u64 + 1100,
                        text: text.to_string(),
                    })
                    .collect::<Vec<_>>()
            };
            let editor = Editor::new(
                track(0, &["Warte kurz.", "Bist du bereit?", "Hier, bitte."]),
                "Example".into(),
                "DE".into(),
                "".into(),
                Some((
                    "AR".into(),
                    track(50000, &["مرحباً", "انتظر لحظة.", "هل أنت مستعد؟", "تفضل."]),
                )),
                0,
            )
            .unwrap();
            let mut s = Self {
                ctx: Context::default(),
                editor,
                status: String::new(),
            };
            theme::apply_theme(&s.ctx, false, false, true);
            s.frame(false, vec![]);
            s
        }

        fn frame(&mut self, ctrl: bool, events: Vec<Event>) -> egui::FullOutput {
            self.ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(960., 450.))),
                    modifiers: if ctrl {
                        Modifiers::CTRL
                    } else {
                        Modifiers::NONE
                    },
                    events,
                    ..Default::default()
                },
                |ui| self.editor.dual_grid(ui, &mut self.status),
            )
        }

        fn pointer(&mut self, p: Pos2, pressed: bool, ctrl: bool) {
            self.frame(
                ctrl,
                vec![
                    Event::PointerMoved(p),
                    Event::PointerButton {
                        pos: p,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: if ctrl {
                            Modifiers::CTRL
                        } else {
                            Modifiers::NONE
                        },
                    },
                ],
            );
        }

        fn click(&mut self, p: Pos2, ctrl: bool) {
            self.pointer(p, true, ctrl);
            self.pointer(p, false, ctrl);
        }
    }

    #[test]
    fn drag_across_different_rows_links_on_release_only() {
        let mut s = Test::new();
        let original = (s.editor.cues.clone(), s.editor.reference.clone());
        s.pointer(pos(true, 0), true, false);
        let drag = s.frame(false, vec![Event::PointerMoved(pos(false, 1))]);
        assert!(drag
            .shapes
            .iter()
            .any(|s| matches!(s.shape, egui::Shape::CubicBezier(_))));
        assert!(s.editor.links.is_empty());
        s.pointer(pos(false, 1), false, false);
        assert!(s.status.is_empty(), "{}", s.status);
        assert_eq!(s.editor.links.len(), 1);
        assert_eq!(s.editor.links[0].main, vec![0]);
        assert_eq!(s.editor.links[0].other, vec![1]);
        assert_eq!(
            (s.editor.cues[0].start_ms, s.editor.cues[0].end_ms),
            (52_000, 53_100)
        );
        assert_eq!(s.editor.session.play.position, 52_000);
        assert_eq!(s.editor.cues[0].text, original.0[0].text);
        assert_eq!(s.editor.reference, original.1);
        let snapped = s.editor.cues.clone();
        s.editor.undo();
        assert!(s.editor.links.is_empty());
        assert_eq!(s.editor.cues, original.0);
        s.editor.redo();
        assert_eq!(s.editor.links.len(), 1);
        assert_eq!(s.editor.cues, snapped);
        assert_eq!(s.editor.reference, original.1);
    }

    #[test]
    fn right_click_unlinks_a_whole_group_and_undo_restores_it() {
        let mut s = Test::new();
        s.editor.link(vec![0, 1], vec![1]).unwrap();
        s.frame(false, vec![]);
        let at = pos(false, 1);
        for pressed in [true, false] {
            s.frame(
                false,
                vec![
                    Event::PointerMoved(at),
                    Event::PointerButton {
                        pos: at,
                        button: PointerButton::Secondary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
        let out = s.frame(false, vec![]);
        let menu = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "Unlink match" => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
            .expect("Unlink action");
        s.click(menu, false);
        assert!(s.editor.links.is_empty());
        s.editor.undo();
        assert_eq!(s.editor.links[0].main, vec![0]);
        assert_eq!(s.editor.links[0].other, vec![1]);
        assert_eq!(s.editor.cues[0].text, "Warte kurz.\nBist du bereit?");
        s.editor.undo();
        assert_eq!(s.editor.cues.len(), 3);
        assert_eq!(s.editor.cues[1].text, "Bist du bereit?");
    }

    #[test]
    fn shift_enter_adds_a_line_and_plain_enter_commits() {
        let mut s = Test::new();
        s.click(pos(true, 0), false);
        s.frame(false, vec![]);
        let enter = |modifiers| Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        s.frame(false, vec![enter(Modifiers::SHIFT)]);
        assert!(s.editor.grid.edit.is_some());
        assert_eq!(s.editor.draft.text, "Warte kurz.\n");
        s.frame(false, vec![Event::Text("Hallo!".into())]);
        s.frame(false, vec![enter(Modifiers::NONE)]);
        assert_eq!(s.editor.cues[0].text, "Warte kurz.\nHallo!");
        assert!(s.editor.grid.edit.is_none());
    }

    #[test]
    fn time_cell_edit_is_validated_and_commits_as_one_undo_step() {
        let mut s = Test::new();
        let original = s.editor.cues.clone();
        let reference = s.editor.reference.clone();
        s.click(pos2(55., 51.), false);
        s.frame(false, vec![]);
        assert!(matches!(
            s.editor.grid.edit,
            Some(Edit {
                field: Field::Start,
                ..
            })
        ));
        let key = |key, modifiers| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        s.frame(true, vec![key(Key::A, Modifiers::COMMAND)]);
        s.frame(false, vec![Event::Text("00:00:00,234".into())]);
        s.frame(false, vec![key(Key::Enter, Modifiers::NONE)]);
        assert!(s.status.is_empty(), "{}", s.status);
        assert_eq!(s.editor.cues[0].start_ms, 234);
        assert_eq!(s.editor.reference, reference);
        s.editor.undo();
        assert_eq!(s.editor.cues, original);
    }

    #[test]
    fn drag_near_edge_scrolls_without_retargeting_the_source() {
        let mut s = Test::new();
        let other = &mut s.editor.reference.as_mut().unwrap().1;
        for i in 4..50 {
            other.push(Cue {
                start_ms: i * 2000,
                end_ms: i * 2000 + 1000,
                text: format!("Line {i}"),
            });
        }
        s.editor.reindex();
        s.frame(false, vec![]);
        s.pointer(pos(true, 0), true, false);
        for _ in 0..68 {
            s.frame(false, vec![Event::PointerMoved(pos2(710., 448.))]);
        }
        s.pointer(pos2(710., 270.), false, false);
        assert!(s.status.is_empty(), "{}", s.status);
        assert_eq!(s.editor.links.len(), 1);
        assert_eq!(s.editor.links[0].main, vec![0]);
        assert!(s.editor.links[0].other[0] > 7, "{:?}", s.editor.links);
    }

    #[test]
    fn escape_cancels_drag_and_pending_group_without_losing_a_draft() {
        let mut s = Test::new();
        s.editor.draft.text = "New text".into();
        s.editor.dirty = true;
        s.click(pos(true, 0), true);
        s.click(pos(false, 1), true);
        s.editor.grid.cancel_gesture();
        s.frame(false, vec![]);
        s.pointer(pos(false, 1), true, false);
        s.editor.grid.cancel_gesture();
        s.pointer(pos(true, 0), false, false);
        assert!(s.editor.links.is_empty());
        assert_eq!(s.editor.draft.text, "New text");
        assert!(s.editor.dirty);
    }

    #[test]
    fn edit_group_stays_selected_until_explicit_link_or_merge() {
        let mut s = Test::new();
        s.editor.session.tools = super::super::session::ToolGroup::Edit;
        let original = s.editor.cues.clone();
        let reference = s.editor.reference.clone();
        for p in [pos(true, 0), pos(true, 1), pos(false, 1)] {
            s.click(p, true);
            s.frame(false, vec![]);
        }
        assert_eq!(s.editor.editable_selection(), [0,1]);
        assert_eq!(s.editor.reference_selection(), [1]);
        assert!(s.editor.links.is_empty());
        s.editor.link_selection().unwrap();
        assert_eq!(s.editor.reference, reference);
        assert_eq!(s.editor.links.len(), 1);
        s.editor.undo();
        assert_eq!(s.editor.cues, original);
        s.editor.grid.select_main_group(0, false);
        s.editor.grid.select_main_group(2, true);
        let selected = s.editor.editable_selection();
        assert_eq!(selected, [0,1,2]);
        s.editor.merge_selection(&selected).unwrap();
        assert_eq!(s.editor.cues.len(), 1);
        assert_eq!(s.editor.reference, reference);
        s.editor.undo();
        assert_eq!(s.editor.cues, original);
    }

    #[test]
    fn release_ctrl_commits_one_group_even_for_extra_reference_rows() {
        let mut s = Test::new();
        for p in [pos(false, 3), pos(true, 2), pos(true, 1), pos(false, 2)] {
            s.click(p, true);
            assert!(s.editor.links.is_empty());
        }
        s.frame(false, vec![]);
        assert!(s.status.is_empty(), "{}", s.status);
        assert_eq!(s.editor.links.len(), 1);
        assert_eq!(s.editor.links[0].main, vec![1, 2]);
        assert_eq!(s.editor.links[0].other, vec![2, 3]);
        assert_eq!(s.editor.undo.len(), 1);
    }

    #[test]
    fn click_edits_inline_and_reference_only_seeks() {
        let mut s = Test::new();
        let original = s.editor.reference.clone();
        s.click(pos(true, 1), false);
        assert_eq!(s.editor.selected, 1);
        assert!(s.editor.grid.edit.is_some());
        s.frame(false, vec![]);
        s.frame(false, vec![Event::Text("!".into())]);
        assert!(s.editor.dirty);
        s.click(pos(false, 3), false);
        assert_eq!(s.editor.grid.other_selected, Some(3));
        assert_eq!(s.editor.session.play.position, 56000);
        assert_eq!(s.editor.cues[1].text, "Bist du bereit?!");
        assert_eq!(s.editor.reference, original);
        assert!(s.editor.grid.edit.is_none());
        assert!(s.editor.links.is_empty());
    }

    #[test]
    fn invalid_draft_and_drop_outside_the_grid_do_not_match() {
        let mut s = Test::new();
        s.pointer(pos(true, 0), true, false);
        s.pointer(pos2(980., 400.), false, false);
        assert!(s.editor.links.is_empty());
        s.editor.draft.text.clear();
        s.editor.dirty = true;
        s.pointer(pos(false, 3), true, false);
        s.pointer(pos(true, 1), false, false);
        assert!(s.editor.links.is_empty());
        assert!(s.editor.dirty && s.editor.draft.text.is_empty());
        assert!(!s.status.is_empty());
        assert_eq!(s.editor.selected, 0);
    }

    #[test]
    fn two_taps_match_and_filter_keeps_reference_indices() {
        let mut s = Test::new();
        s.editor.grid.matching = true;
        s.click(pos(true, 1), false);
        s.click(pos(false, 2), false);
        assert_eq!(s.editor.links.len(), 1);
        assert_eq!(s.editor.links[0].main, vec![1]);
        assert_eq!(s.editor.links[0].other, vec![2]);
        s.editor.filter = "تفضل".into();
        s.editor.session.find_open = true;
        s.editor.refresh_matches();
        s.frame(false, vec![]);
        let visible = s.editor.grid.filter.unwrap().2;
        assert_eq!(visible.len(), 1);
        assert_eq!(s.editor.grid.alignment.rows[visible[0]].other, Some(3));
        assert_eq!(s.editor.cues[1].start_ms, 54000);
    }

    fn timed(start_ms: u64, text: &str) -> Cue {
        Cue {
            start_ms,
            end_ms: start_ms + 1200,
            text: text.into(),
        }
    }

    fn missing_sounds() -> Test {
        let mut s = Test::new();
        s.editor = Editor::new(
            vec![
                timed(0, "Hallo!"),
                timed(2000, "[Regen]"),
                timed(4000, "Lina: Warte!"),
                timed(6000, "Los!"),
                timed(8000, "[Musik]"),
            ],
            "Film".into(),
            "DE".into(),
            String::new(),
            Some((
                "AR".into(),
                vec![
                    timed(80, "مرحباً"),
                    timed(4100, "انتظر لحظة."),
                    timed(5800, "صوت المطر"),
                    timed(6020, "هيا!"),
                    timed(7900, "تصفيق"),
                    timed(8100, "موسيقى"),
                ],
            )),
            0,
        )
        .unwrap();
        s.frame(false, vec![]);
        s
    }

    #[test]
    fn missing_sound_effects_do_not_shift_dialogue_or_consume_music() {
        let mut s = missing_sounds();
        let e = &mut s.editor;
        let pairs = e
            .grid
            .alignment
            .rows
            .iter()
            .map(|r| (r.main, r.other))
            .collect::<Vec<_>>();
        assert_eq!(
            pairs,
            [
                (Some(0), Some(0)),
                (Some(1), None),
                (Some(2), Some(1)),
                (None, Some(2)),
                (Some(3), Some(3)),
                (None, Some(4)),
                (Some(4), Some(5)),
            ]
        );
        assert_eq!(e.aligned_partner(true, 1), None);
        assert_eq!(e.aligned_partner(false, 2), None);
        assert_eq!(e.aligned_partner(false, 1), Some(2));
        assert_eq!(e.aligned_partner(true, 4), Some(5));
        assert!(e.links.is_empty() && !e.has_edits());
        e.grid.reset_gesture();
        assert_eq!(e.aligned_partner(true, 2), Some(1));
        e.session.dual_open = false;
        e.refresh_alignment();
        assert_eq!(e.aligned_partner(false, 5), Some(4));
    }

    #[test]
    fn gaps_have_no_hit_target_and_manual_groups_override_timing_until_undo() {
        let mut s = missing_sounds();
        let original = (s.editor.cues.clone(), s.editor.reference.clone());
        s.pointer(pos(true, 1), true, false);
        s.pointer(pos(false, 1), false, false);
        assert!(s.editor.links.is_empty());
        for p in [pos(true, 1), pos(true, 2), pos(false, 2)] {
            s.click(p, true);
        }
        s.frame(false, vec![]);
        assert_eq!(s.editor.links[0].main, vec![1, 2]);
        assert_eq!(s.editor.links[0].other, vec![1]);
        assert_eq!(s.editor.aligned_partner(false, 1), Some(1));
        assert_eq!(s.editor.aligned_partner(true, 2), Some(1));
        assert!(s.editor.grid.alignment.rows[2].other.is_none());
        s.editor.undo();
        assert_eq!(s.editor.aligned_partner(false, 1), Some(2));
        s.frame(false, vec![]);
        s.pointer(pos(true, 2), true, false);
        s.pointer(pos(false, 3), false, false);
        assert_eq!(s.editor.links[0].main, vec![2]);
        assert_eq!(s.editor.links[0].other, vec![2]);
        assert_eq!(s.editor.aligned_partner(true, 2), Some(2));
        assert_eq!(s.editor.aligned_partner(false, 1), None);
        assert_eq!(
            (s.editor.cues[2].start_ms, s.editor.cues[2].end_ms),
            (5800, 7000)
        );
        s.editor.undo();
        assert_eq!(original, (s.editor.cues, s.editor.reference));
    }

    #[test]
    fn find_on_reference_reveals_its_actual_partner_and_preserves_indices() {
        let mut s = missing_sounds();
        s.editor.filter = "لحظة".into();
        s.editor.session.find_open = true;
        s.editor.refresh_matches();
        s.frame(false, vec![]);
        assert_eq!(s.editor.grid.filter.as_ref().unwrap().2, [2]);
        s.click(pos2(710., 92.), false);
        assert_eq!(s.editor.grid.other_selected, Some(1));
        assert_eq!(s.editor.session.play.position, 4100);
        s.click(pos2(235., 92.), false);
        assert_eq!(s.editor.selected, 2);
        assert_eq!(s.editor.session.play.position, 4000);
        s.editor.draft.text = "Warte!".into();
        s.editor.dirty = true;
        s.editor.commit().unwrap();
        s.editor.filter.clear();
        s.editor.edits_only = true;
        s.editor.refresh_matches();
        s.frame(false, vec![]);
        assert_eq!(s.editor.grid.filter.as_ref().unwrap().2, [2]);
        s.editor.mark_saved();
        s.frame(false, vec![]);
        assert!(s.editor.grid.filter.as_ref().unwrap().2.is_empty());
    }

    #[test]
    fn reference_reveal_scrolls_to_the_aligned_row_after_many_gaps() {
        let mut s = Test::new();
        let line = |i: u64| timed(i * 2000, &format!("Line {i}"));
        s.editor = Editor::new(
            (0..120).map(line).collect(),
            "Film".into(),
            "DE".into(),
            String::new(),
            Some(("EN".into(), (0..120).step_by(2).map(line).collect())),
            0,
        )
        .unwrap();
        s.editor.grid.other_selected = Some(42);
        s.editor.reveal = true;
        let out = s.frame(false, vec![]);
        assert_eq!(out.shapes.iter().filter(|shape| matches!(&shape.shape, egui::Shape::Text(t)
            if t.galley.text() == "Line 84" && (180.0..300.0).contains(&t.visual_bounding_rect().center().y))).count(), 2);
        s.click(pos(true, 3), false);
        assert_eq!(s.editor.selected, 84);
        assert_eq!(s.editor.grid.other_selected, None);
    }

    #[test]
    fn sdh_shows_both_speaker_dots_and_tints_only_the_active_interval() {
        let mut s = missing_sounds();
        s.editor.session.play.position = 4300;
        s.editor.sdh.open = true;
        let (color, name) = s.editor.sdh_marker(true, 2).unwrap();
        assert_eq!(name, "Lina");
        assert_eq!(s.editor.sdh_marker(false, 1), Some((color, name)));
        let marks = |out: egui::FullOutput| {
            let dots = out
                .shapes
                .iter()
                .filter(|s| {
                    matches!(&s.shape,
                egui::Shape::Circle(c) if c.fill == color)
                })
                .count();
            let tints = out
                .shapes
                .iter()
                .filter(|s| {
                    matches!(&s.shape,
                egui::Shape::Rect(r) if r.fill == color.gamma_multiply(0.16))
                })
                .count();
            (dots, tints)
        };
        assert_eq!(marks(s.frame(false, vec![])), (2, 2));
        s.editor.session.play.position = 5200;
        assert_eq!(marks(s.frame(false, vec![])), (2, 1));
        s.editor.sdh.open = false;
        assert_eq!(marks(s.frame(false, vec![])), (0, 0));
    }

    #[test]
    fn disjoint_side_by_side_rows_are_not_partners_until_manually_linked() {
        let mut s = Test::new();
        assert!(s.editor.grid.alignment.parallel);
        assert_eq!(s.editor.aligned_partner(true, 0), None);
        let out = s.frame(false, vec![]);
        assert!(out
            .shapes
            .iter()
            .any(|s| matches!(&s.shape, egui::Shape::Text(t)
            if t.galley.text().contains("No overlap"))));
        s.editor.link(vec![0], vec![1, 2]).unwrap();
        assert_eq!(s.editor.aligned_partner(true, 0), Some(1));
        assert_eq!(s.editor.aligned_partner(false, 2), Some(1));
        assert_eq!(
            (
                s.editor.cues[0].text.as_str(),
                s.editor.cues[1].text.as_str()
            ),
            ("Warte", "kurz.")
        );
        assert_eq!(s.editor.aligned_partner(false, 3), None);
    }
}
