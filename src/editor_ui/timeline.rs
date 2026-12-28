//! The editor owns the working copy. A gesture only changes the ghost until
//! its primary button is released, then yields one undoable edit.
use super::links::{lookup, partner_range, Link};
use super::session::Index;
use crate::{icons, language, subtitle_display, subtitle_text::Cue};
use eframe::egui::{
    self, pos2, vec2, Align2, Color32 as Color, CursorIcon, FontId, Painter, Pos2, Rect, Sense,
    Shape, Stroke, StrokeKind, Ui, WidgetInfo, WidgetType,
};

pub(super) struct Playback {
    pub position: u64,
    pub duration: u64,
    pub playing: bool,
    pub loop_cue: bool,
    pub volume: f32,
    pub snap: bool,
}
impl Default for Playback {
    fn default() -> Self {
        Self {
            position: 0,
            duration: 0,
            playing: false,
            loop_cue: false,
            volume: 0.75,
            snap: true,
        }
    }
}
pub(super) struct Tracks<'a> {
    pub cues: &'a [Cue],
    pub reference: &'a [Cue],
    pub selected: usize,
    pub other_selected: Option<usize>,
    pub links: &'a [Link],
    pub language: &'a str,
    pub reference_language: &'a str,
    pub waveform: &'a [f32],
}
#[derive(Debug, PartialEq)]
pub(super) enum Event {
    Select(usize),
    Reference(usize),
    Edit { index: usize, start: u64, end: u64 },
}

/// Focus follows either lane. A manual group can span several cues in each
/// lane and its members may be far apart in time before the sync is applied.
struct Selection<'a> {
    locked: bool,
    index: usize,
    start: u64,
    end: u64,
    group: Option<&'a Link>,
    partners: std::ops::Range<usize>,
}

impl Tracks<'_> {
    fn focused_reference(&self) -> Option<usize> {
        self.other_selected.filter(|&i| i < self.reference.len())
    }

    fn selection(&self, moving: Option<(usize, u64, u64)>) -> Option<Selection<'_>> {
        let (locked, index, start, end) = if let Some((i, l, r)) = moving {
            (false, i, l, r)
        } else if let Some(i) = self.focused_reference() {
            let c = &self.reference[i];
            (true, i, c.start_ms, c.end_ms)
        } else {
            let c = self.cues.get(self.selected)?;
            (false, self.selected, c.start_ms, c.end_ms)
        };
        Some(Selection {
            locked,
            index,
            start,
            end,
            group: lookup(self.links, !locked, index),
            partners: partner_range(self.links, !locked, index),
        })
    }
}

impl Selection<'_> {
    fn highlighted(&self, locked: bool, i: usize, c: &Cue) -> bool {
        if let Some(link) = self.group {
            let members = if locked { &link.other } else { &link.main };
            return members.binary_search(&i).is_ok();
        }
        if locked == self.locked {
            return i == self.index;
        }
        // Only use time overlap inside the same gap between manual groups.
        c.start_ms < self.end && c.end_ms > self.start && self.partners.contains(&i)
    }
}
#[derive(Default)]
pub(super) struct Timeline {
    left: f64,
    span: f64,
    ruler_width: f32,
    auto_zoom_for_dual: Option<bool>,
    last_position: Option<u64>,
    fit: bool,
    drag: Option<Drag>,
    audible: f32,
    pub(super) compact: bool,
    pub(super) transport_only: bool,
    pub(super) review_main: Vec<bool>,
    pub(super) review_other: Vec<bool>,
    main: Lanes,
    other: Lanes,
}
#[derive(Clone, Copy, PartialEq)]
enum Part {
    Start,
    End,
    Body,
}
#[derive(Clone, Copy)]
struct Drag {
    index: usize,
    part: Part,
    x: f32,
    start: u64,
    end: u64,
}
impl Drag {
    fn shifted(
        self,
        delta: i64,
        limit: u64,
        reference: &[Cue],
        threshold: u64,
    ) -> (u64, u64, Option<u64>) {
        let duration = self.end - self.start;
        let (mut l, mut r) = match self.part {
            Part::Start => (
                self.start.saturating_add_signed(delta).min(self.end - 1),
                self.end,
            ),
            Part::End => (
                self.start,
                self.end
                    .saturating_add_signed(delta)
                    .clamp(self.start + 1, limit),
            ),
            Part::Body => {
                let t = self
                    .start
                    .saturating_add_signed(delta)
                    .min(limit - duration);
                (t, t + duration)
            }
        };
        // Choose a single nearest edge. Never stretch a moved block or snap
        // through its opposite handle, even for an extremely short caption.
        let mut snapped = None;
        let mut best = threshold.saturating_add(1);
        if threshold > 0 {
            let (left, right) = (l, r);
            for t in reference.iter().flat_map(|c| [c.start_ms, c.end_ms]) {
                if t > limit {
                    continue;
                }
                let a = left.abs_diff(t);
                if self.part != Part::End
                    && a < best
                    && if self.part == Part::Body {
                        t <= limit - duration
                    } else {
                        t < right
                    }
                {
                    best = a;
                    snapped = Some(t);
                    l = t;
                    if self.part == Part::Body {
                        r = t + duration;
                    }
                }
                let b = right.abs_diff(t);
                if self.part != Part::Start
                    && b < best
                    && if self.part == Part::Body {
                        t >= duration
                    } else {
                        t > left
                    }
                {
                    best = b;
                    snapped = Some(t);
                    r = t;
                    if self.part == Part::Body {
                        l = t - duration;
                    }
                }
            }
        }
        (l, r, snapped)
    }
}
const BLUE: Color = Color::from_rgb(0, 77, 218);
const TEAL: Color = Color::from_rgb(0, 121, 104);
fn accent(dark: bool) -> Color {
    if dark {
        Color::from_rgb(120, 184, 255)
    } else {
        BLUE
    }
}
fn reference_accent(dark: bool) -> Color {
    if dark {
        Color::from_rgb(89, 227, 196)
    } else {
        TEAL
    }
}
fn clock(ms: u64, precision: bool) -> String {
    let t = ms / 1000;
    let mut s = if t >= 3600 {
        format!("{:02}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60)
    } else {
        format!("{:02}:{:02}", t / 60, t % 60)
    };
    if precision {
        s.push_str(&format!(".{:03}", ms % 1000));
    }
    s
}
fn line(p: &Painter, a: Pos2, b: Pos2, w: f32, col: Color) {
    p.line_segment([a, b], Stroke::new(w, col));
}
fn triangle(p: &Painter, pts: [Pos2; 3], col: Color) {
    p.add(Shape::convex_polygon(pts.into(), col, Stroke::NONE));
}
// A solitary clip uses the whole language lane. In a connected group
// of overlapping clips, assign each start to the first free row. Build this
// once in time order, even when the file is in a different order.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Band {
    Whole,
    Upper,
    Lower,
}
#[derive(Default)]
struct Lanes {
    rows: Vec<Band>,
    split: bool,
    end: u64,
    index: Index,
}
impl Lanes {
    fn new(cues: &[Cue]) -> Self {
        let index = Index::new(cues);
        let mut rows = vec![Band::Whole; cues.len()];
        let mut split = false;
        let mut until = [0; 2];
        let mut first = None;
        for i in index.active(cues, 0, u64::MAX) {
            let cue = &cues[i];
            if cue.start_ms >= until[0].max(until[1]) {
                first = Some(i);
                until[0] = cue.end_ms;
                continue;
            }
            if let Some(i) = first.take() {
                rows[i] = Band::Upper;
                split = true;
            }
            let row = usize::from(cue.start_ms < until[0]);
            rows[i] = [Band::Upper, Band::Lower][row];
            until[row] = until[row].max(cue.end_ms);
        }
        Self {
            rows,
            split,
            end: until[0].max(until[1]),
            index,
        }
    }
    fn height(&self, compact: bool) -> f32 {
        if !self.split {
            32.
        } else if compact {
            43.
        } else {
            57.
        }
    }
    fn band(&self, mut lane: Rect, index: usize) -> Rect {
        match self.rows[index] {
            Band::Whole => {}
            Band::Upper => lane.max.y = lane.center().y - 1.5,
            Band::Lower => lane.min.y = lane.center().y + 1.5,
        }
        lane
    }
    fn hit(
        &self,
        cues: &[Cue],
        lane: Rect,
        selected: usize,
        pt: Pos2,
        t: u64,
        ms_per_px: f64,
    ) -> Option<(usize, Part)> {
        if !lane.contains(pt) {
            return None;
        }
        let mut hit = None;
        for i in self.index.active(cues, t, t.saturating_add(1)) {
            if self.band(lane, i).contains(pt) {
                hit = Some(i);
                if i == selected {
                    break;
                }
            }
        }
        let i = hit?;
        let c = &cues[i];
        let edge = ((c.end_ms - c.start_ms) as f64 / 4.).min(7. * ms_per_px);
        let part = if ((t - c.start_ms) as f64) < edge {
            Part::Start
        } else if ((c.end_ms - t) as f64) < edge {
            Part::End
        } else {
            Part::Body
        };
        Some((i, part))
    }
}
impl Timeline {
    pub(super) fn reindex(&mut self, cues: &[Cue], reference: &[Cue]) {
        self.main = Lanes::new(cues);
        self.other = Lanes::new(reference);
    }
    pub(super) fn height(&self, dual: bool, width: f32) -> f32 {
        if self.transport_only {
            return if width < 740. { 82. } else { 50. };
        }
        let lane = |l: &Lanes| {
            if self.compact {
                35.
            } else {
                l.height(false) + 3.
            }
        };
        72. + lane(&self.main)
            + if dual { lane(&self.other) } else { 0. }
            + if width < 740. { 82. } else { 50. }
    }
    fn zoom(&mut self, ratio: f64, pivot: f64, limit: f64) {
        let origin = self.left + self.span * pivot;
        self.span = (self.span * ratio).clamp(500f64.min(limit), limit);
        self.left = (origin - pivot * self.span).clamp(0., limit - self.span);
        self.fit = false;
        self.auto_zoom_for_dual = None;
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        tracks: Tracks<'_>,
        pb: &mut Playback,
    ) -> Option<Event> {
        let dual = !tracks.reference.is_empty()
            || (tracks.cues.is_empty() && !tracks.reference_language.is_empty());
        // Standalone previews may bypass the editor's reindex path.
        if self.main.rows.len() != tracks.cues.len()
            || (dual && self.other.rows.len() != tracks.reference.len())
        {
            self.reindex(tracks.cues, tracks.reference);
        }
        let width = ui.available_width().max(1.);
        let (area, response) =
            ui.allocate_exact_size(vec2(width, self.height(dual, width)), Sense::hover());
        let bar_top = area.bottom() - if width < 740. { 82. } else { 50. };
        let end = if dual {
            self.main.end.max(self.other.end)
        } else {
            self.main.end
        };
        let duration = if pb.duration == 0 { end } else { pb.duration }.max(1);
        // Keep captions past the end of a shorter media file accessible.
        let limit = duration.max(end);
        let total = limit as f64;
        let mut event = None;
        let bar = Rect::from_min_max(pos2(area.left(), bar_top), area.max);
        if self.transport_only {
            self.drag = None;
            self.transport(ui, bar, &tracks, pb, (duration, total), &mut event);
            pb.position = pb.position.min(duration);
            return event;
        }
        let ruler = Rect::from_min_max(
            area.min + vec2(61f32.min(width * 0.23), 2.),
            pos2(area.right() - 5., bar_top - 5.),
        );
        if ruler.width() <= 1. {
            return None;
        }
        // Give short translations enough room for both shaped labels, including
        // when a reference is attached later. Never discard a chosen zoom.
        let ms_per_px = if dual { 8. } else { 15. };
        let default_span = (ruler.width() as f64 * ms_per_px).clamp(4000., 30000.);
        let change_scale = self.auto_zoom_for_dual == Some(!dual);
        if self.span <= 0. || self.ruler_width <= 0. {
            self.span = default_span;
            self.auto_zoom_for_dual = Some(dual);
        } else if !self.fit
            && (ruler.width() != self.ruler_width || change_scale)
            && self.drag.is_none()
        {
            // Preserve cue widths on resize. Keep the playhead anchored when
            // it is visible and preserve the center of a scrolled window.
            let pivot = (pb.position as f64 - self.left) / self.span;
            let pivot = if (0.0..=1.0).contains(&pivot) {
                pivot
            } else {
                0.5
            };
            let ratio = if change_scale {
                default_span / self.span
            } else {
                (ruler.width() / self.ruler_width) as f64
            };
            let auto = self.auto_zoom_for_dual.is_some();
            self.zoom(ratio, pivot, total);
            self.auto_zoom_for_dual = auto.then_some(dual);
        }
        self.ruler_width = if end > 0 { ruler.width() } else { 0. };
        self.span = if self.fit {
            total
        } else {
            self.span.min(total)
        };
        self.left = self.left.clamp(0., total - self.span);
        self.transport(ui, bar, &tracks, pb, (duration, total), &mut event);
        pb.position = pb.position.min(duration);
        let now = pb.position as f64;
        if self.drag.is_none()
            && self.last_position != Some(pb.position)
            && (self.last_position.is_none() || now < self.left || now >= self.left + self.span)
        {
            self.left = (now - self.span * 0.4).clamp(0., total - self.span);
        }
        self.last_position = Some(pb.position);

        let id = response.id.with("ruler");
        let body = ui.interact(ruler, id, Sense::click_and_drag());
        body.widget_info(|| WidgetInfo::slider(body.enabled(), now, "Timeline, milliseconds"));
        if body.hovered() && self.drag.is_none() {
            let wheel = ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta));
            let (alt, zoom) = ui.input(|i| (i.modifiers.alt, i.zoom_delta()));
            if alt || zoom != 1. {
                let x = body.hover_pos().unwrap_or(ruler.center()).x;
                let frac = ((x - ruler.left()) / ruler.width()).clamp(0., 1.);
                self.zoom(
                    (-(wheel.y as f64) / 240.).exp() / zoom.max(0.1) as f64,
                    frac as f64,
                    total,
                );
            } else {
                self.left = (self.left
                    - (wheel.x + wheel.y) as f64 * self.span / ruler.width() as f64)
                    .clamp(0., total - self.span);
            }
        }
        let scale = self.span / ruler.width() as f64;
        let origin = self.left;
        let time = |x: f32| {
            (origin + (x - ruler.left()) as f64 * scale)
                .round()
                .clamp(0., total) as u64
        };
        let to_x = |t: u64| ruler.left() + ((t as f64 - origin) / scale) as f32;
        let h = self.main.height(self.compact);
        let other_h = self.other.height(self.compact);
        let y = ruler.bottom() - 3. - h - if dual { other_h + 3. } else { 0. };
        let active = Rect::from_min_size(pos2(ruler.left(), y), vec2(ruler.width(), h));
        let reference = Rect::from_min_size(
            active.left_bottom() + vec2(0., 3.),
            vec2(ruler.width(), other_h),
        );
        let focused_reference = tracks.focused_reference();
        let target = |pt: Pos2| {
            let selected = if focused_reference.is_some() {
                usize::MAX
            } else {
                tracks.selected
            };
            self.main
                .hit(tracks.cues, active, selected, pt, time(pt.x), scale)
        };
        let reference_target = |pt: Pos2| {
            if !dual {
                return None;
            }
            self.other
                .hit(
                    tracks.reference,
                    reference,
                    focused_reference.unwrap_or(usize::MAX),
                    pt,
                    time(pt.x),
                    scale,
                )
                .map(|(i, _)| i)
        };
        let pointer = body
            .interact_pointer_pos()
            .or_else(|| ui.input(|i| i.pointer.latest_pos()));
        let primary = egui::PointerButton::Primary;
        if body.clicked() {
            if let Some(pt) = pointer {
                if let Some((index, _)) = target(pt) {
                    pb.position = tracks.cues[index].start_ms.min(duration);
                    event = Some(Event::Select(index));
                } else if let Some(index) = reference_target(pt) {
                    pb.position = tracks.reference[index].start_ms.min(duration);
                    event = Some(Event::Reference(index));
                } else {
                    pb.position = time(pt.x).min(duration);
                }
            }
        }
        if body.drag_started_by(primary) {
            self.drag = ui.input(|i| i.pointer.press_origin()).and_then(|pt| {
                let (index, part) = target(pt)?;
                let c = &tracks.cues[index];
                Some(Drag {
                    index,
                    part,
                    x: pt.x,
                    start: c.start_ms,
                    end: c.end_ms,
                })
            });
            if self.drag.is_some() {
                pb.playing = false;
            }
        }
        let mut ghost = None;
        if body.dragged_by(primary) || body.drag_stopped_by(primary) {
            if let Some(pt) = pointer {
                if let Some(d) = self.drag {
                    let dx = pt.x - d.x;
                    if dx.abs() >= 4.
                        && tracks
                            .cues
                            .get(d.index)
                            .is_some_and(|c| c.start_ms == d.start && c.end_ms == d.end)
                    {
                        let radius = if pb.snap && !ui.input(|i| i.modifiers.shift) {
                            (8. * scale).round().clamp(1., 180.) as u64
                        } else {
                            0
                        };
                        let (start, end, snap) = d.shifted(
                            (dx as f64 * scale).round() as i64,
                            limit,
                            tracks.reference,
                            radius,
                        );
                        ghost = Some((d.index, start, end, snap));
                        if body.drag_stopped_by(primary) && (start, end) != (d.start, d.end) {
                            pb.position = start.min(duration);
                            event = Some(Event::Edit {
                                index: d.index,
                                start,
                                end,
                            });
                        }
                    }
                } else {
                    pb.position = time(pt.x).min(duration);
                }
            }
        }
        if !body.dragged_by(primary) {
            self.drag = None;
        }
        let hover = body.hover_pos().and_then(target);
        let hovered_reference = body.hover_pos().and_then(reference_target);
        let focus = self
            .drag
            .map(|d| d.part)
            .or_else(|| hover.map(|(_, part)| part));
        if body.hovered() || body.dragged_by(primary) {
            ui.ctx().set_cursor_icon(match focus {
                Some(Part::Body) => CursorIcon::Grab,
                Some(_) => CursorIcon::ResizeHorizontal,
                None if hovered_reference.is_some() && !body.dragged() => CursorIcon::PointingHand,
                None => CursorIcon::Crosshair,
            });
        }
        let tooltip = if let Some(i) = hovered_reference {
            Some((i, &tracks.reference[i]))
        } else {
            hover.map(|(i, _)| (i, &tracks.cues[i]))
        };
        if let Some((i, c)) = tooltip {
            body.clone().on_hover_ui(|ui| {
                ui.strong(format!(
                    "#{}   {} – {}",
                    i + 1,
                    clock(c.start_ms, true),
                    clock(c.end_ms, true)
                ));
                subtitle_display::show(ui, &super::formatting::plain(&c.text), false);
                if let Some(link) = lookup(tracks.links, hovered_reference.is_none(), i) {
                    let partners = if hovered_reference.is_some() {
                        &link.main
                    } else {
                        &link.other
                    };
                    if let (Some(first), Some(last)) = (partners.first(), partners.last()) {
                        ui.strong(if first == last {
                            format!("Matched to #{}", first + 1)
                        } else {
                            format!("Matched to #{} – #{}", first + 1, last + 1)
                        });
                    }
                }
                ui.small(if hovered_reference.is_some() {
                    "Locked reference. Click to select or drag to scrub."
                } else {
                    "Drag to move or trim an edge. Hold Shift to bypass snapping."
                });
            });
        }
        let dark = ui.visuals().dark_mode;
        let accent = accent(dark);
        let grid = ui.visuals().widgets.noninteractive.bg_stroke.color;
        let text = ui.visuals().text_color();
        let p = ui.painter().with_clip_rect(ruler);
        let top = ruler.top();
        let selected = tracks.selection(ghost.map(|(i, l, r, _)| (i, l, r)));
        let tint = if selected.as_ref().is_some_and(|s| s.locked) {
            reference_accent(dark)
        } else {
            accent
        };
        let base = ui.visuals().panel_fill;
        if let Some(s) = &selected {
            let bounds = Rect::from_min_max(
                pos2(to_x(s.start), top + 28.),
                pos2(to_x(s.end), ruler.bottom()),
            )
            .intersect(ruler);
            if bounds.is_positive() {
                p.rect_filled(bounds, 0, base.lerp_to_gamma(tint, 0.055));
                line(&p, bounds.left_top(), bounds.right_top(), 2.5, tint);
            }
        }
        line(
            &p,
            pos2(ruler.left(), top + 28.),
            pos2(ruler.right(), top + 28.),
            1.,
            grid,
        );
        let step = major_tick(scale);
        let minor = (step / 5).max(1);
        let mut tick = origin as u64 / minor * minor;
        while tick <= (origin + self.span) as u64 {
            let x = to_x(tick);
            let major = tick % step == 0;
            line(
                &p,
                pos2(x, top + if major { 20. } else { 24. }),
                pos2(x, top + 28.),
                1.,
                if major { text } else { grid },
            );
            if major {
                line(
                    &p,
                    pos2(x, top + 29.),
                    pos2(x, ruler.bottom()),
                    1.,
                    grid.gamma_multiply(0.55),
                );
                let label = clock(tick, step < 1000);
                let half = label.len() as f32 * 3.5;
                if x >= ruler.left() + half && x <= ruler.right() - half {
                    p.text(
                        pos2(x, top + 10.),
                        Align2::CENTER_CENTER,
                        label,
                        FontId::monospace(11.5),
                        text,
                    );
                }
            }
            let Some(next) = tick.checked_add(minor) else {
                break;
            };
            tick = next;
        }
        let waveform =
            Rect::from_min_max(ruler.min + vec2(0., 31.), active.right_top() - vec2(0., 4.));
        // Compact layouts take the additional rows from the waveform strip.
        // Keep the offset and drag readout clear of the subtitle blocks.
        let readout = waveform.expand2(vec2(0., 3.));
        let half_label = (readout.height() * 0.5).min(10.);
        if !tracks.waveform.is_empty() {
            let samples = tracks.waveform;
            let col = base.lerp_to_gamma(ui.visuals().weak_text_color(), 0.58);
            let bin = |x: f32| {
                ((origin + x as f64 * scale) / duration as f64 * samples.len() as f64) as usize
            };
            for x in (0..waveform.width() as usize).step_by(2) {
                let first = bin(x as f32);
                if first >= samples.len() {
                    break;
                }
                let last = bin(x as f32 + 2.).clamp(first + 1, samples.len());
                let peak = samples[first..last]
                    .iter()
                    .fold(0f32, |a, v| a.max(v.abs()));
                let half = peak.clamp(0., 1.) * (waveform.height() * 0.5 - 1.) + 0.7;
                let center = waveform.left_center() + vec2(x as f32, 0.);
                line(
                    &p,
                    center - vec2(0., half),
                    center + vec2(0., half),
                    2.,
                    col,
                );
            }
        } else if ghost.is_none() {
            let x = to_x(pb.position);
            if x >= ruler.left() && x <= ruler.right() && waveform.width() >= 105. {
                let label = selected.as_ref().map_or_else(
                    || clock(pb.position, true),
                    |s| format!("{:+.3} s", (pb.position as f64 - s.start as f64) / 1000.),
                );
                let half = (label.len() as f32 * 3.45 + 6.).min(waveform.width() * 0.49);
                let center = pos2(
                    x.clamp(ruler.left() + half, ruler.right() - half),
                    waveform.center().y,
                );
                p.rect_filled(
                    Rect::from_center_size(center, vec2(half * 2., half_label * 2.)),
                    4,
                    base.lerp_to_gamma(tint, 0.12),
                );
                p.text(
                    center,
                    Align2::CENTER_CENTER,
                    label,
                    FontId::monospace(11.),
                    tint,
                );
            }
        }
        for locked in [false, true] {
            if locked && !dual {
                continue;
            }
            let lane = if locked { reference } else { active };
            let cues = if locked {
                tracks.reference
            } else {
                tracks.cues
            };
            let lang = if locked {
                tracks.reference_language
            } else {
                tracks.language
            };
            badge(ui, lane, lang, locked);
            p.rect_filled(
                lane,
                4,
                base.lerp_to_gamma(if locked { TEAL } else { accent }, 0.035),
            );
            // Draw the selected cue last, matching hit testing for overlaps.
            let front = selected
                .as_ref()
                .filter(|s| s.locked == locked)
                .map(|s| s.index);
            let lanes = if locked { &self.other } else { &self.main };
            let order = lanes
                .index
                .active(
                    cues,
                    origin.floor() as u64,
                    (origin + self.span).ceil() as u64,
                )
                .filter(|&i| Some(i) != front)
                .chain(front);
            let mut last_pixel = None;
            for i in order {
                let c = &cues[i];
                let (l, r) = ghost
                    .filter(|g| !locked && i == g.0)
                    .map_or((c.start_ms, c.end_ms), |g| (g.1, g.2));
                if r as f64 <= origin || l as f64 >= origin + self.span {
                    continue;
                }
                let on = selected
                    .as_ref()
                    .is_some_and(|s| s.highlighted(locked, i, c));
                let x = to_x(l);
                let y = to_x(r);
                let pixel = (x.floor() as i32, lanes.rows[i]);
                if !on && y - x < 1. && last_pixel == Some(pixel) {
                    continue;
                }
                last_pixel = Some(pixel);
                let lane = lanes.band(lane, i);
                let gap = if y - x >= 12. { 1.5 } else { 0. };
                let rect = Rect::from_min_max(
                    pos2(x + gap, lane.top()),
                    pos2((y - gap).max(x + 1.), lane.bottom()),
                );
                draw_block(ui, &p, lane, rect, &c.text, locked, on);
                if (if locked {
                    &self.review_other
                } else {
                    &self.review_main
                })
                .get(i)
                .copied()
                .unwrap_or(false)
                {
                    p.rect_stroke(
                        rect.intersect(lane),
                        5,
                        Stroke::new(1.7, ui.visuals().warn_fg_color),
                        StrokeKind::Inside,
                    );
                }
            }
        }
        let x = to_x(pb.position);
        if x >= ruler.left() && x <= ruler.right() {
            if tracks.waveform.is_empty() && ghost.is_none() && waveform.width() >= 105. {
                line(
                    &p,
                    pos2(x, 27. + top),
                    pos2(x, waveform.center().y - half_label),
                    1.6,
                    accent,
                );
                line(
                    &p,
                    pos2(x, waveform.center().y + half_label),
                    pos2(x, active.top()),
                    1.6,
                    accent,
                );
            } else {
                line(&p, pos2(x, 27. + top), pos2(x, active.top()), 1.6, accent);
            }
            line(
                &p,
                pos2(x, active.top()),
                pos2(x, ruler.bottom()),
                1.5,
                accent.gamma_multiply(0.65),
            );
            triangle(
                &p,
                [
                    pos2(x - 7., top + 17.),
                    pos2(x + 7., top + 17.),
                    pos2(x, top + 28.),
                ],
                accent,
            );
        }
        if let Some((_, l, r, snap)) = ghost {
            if let Some(t) = snap {
                let x = to_x(t);
                line(&p, pos2(x, top + 26.), pos2(x, ruler.bottom()), 2., TEAL);
            }
            p.rect_filled(readout, 4, ui.visuals().panel_fill);
            p.text(
                waveform.center(),
                Align2::CENTER_CENTER,
                format!(
                    "{} – {}{}",
                    clock(l, true),
                    clock(r, true),
                    if snap.is_some() { "  ·  Snapped" } else { "" }
                ),
                FontId::monospace(if readout.height() < 18. { 11. } else { 12. }),
                text,
            );
        }
        line(ui.painter(), bar.left_top(), bar.right_top(), 1., grid);
        event
    }
    fn transport(
        &mut self,
        ui: &Ui,
        bar: Rect,
        tracks: &Tracks<'_>,
        pb: &mut Playback,
        (duration, total): (u64, f64),
        event: &mut Option<Event>,
    ) {
        let wide = bar.width() >= 740.;
        let unit = if wide {
            34.
        } else {
            (bar.width() / 11.).min(37.)
        };
        let center = if wide {
            bar.center().y
        } else {
            bar.top() + 22.
        };
        let btn = |i: usize, kind: Glyph, name: &str, on: bool| {
            let x = if i < 7 {
                bar.left() + unit * (i as f32 + 0.5)
            } else {
                bar.right() - unit * (10.5 - i as f32)
            };
            let rect = Rect::from_center_size(pos2(x, center), vec2(unit, 36.));
            action(ui, rect, i, kind, name, on)
        };
        use Glyph::*;
        let reference = tracks.focused_reference();
        let (selected, lane) = match reference {
            Some(i) => (i, tracks.reference),
            None => (tracks.selected, tracks.cues),
        };
        let n = lane.len();
        let prev = btn(0, Prev, "Previous subtitle", false);
        if btn(1, Back, "Back five seconds", false) {
            pb.position = pb.position.saturating_sub(5000);
        }
        if btn(
            2,
            if pb.playing { Pause } else { Play },
            if pb.playing { "Pause" } else { "Play" },
            false,
        ) {
            if !pb.playing && pb.position >= duration {
                pb.position = 0;
            }
            pb.playing = !pb.playing;
        }
        if btn(3, Stop, "Stop and return to the beginning", false) {
            pb.playing = false;
            pb.position = 0;
        }
        if btn(4, Forward, "Forward five seconds", false) {
            pb.position = pb.position.saturating_add(5000).min(duration);
        }
        let next = btn(5, Next, "Next subtitle", false);
        if n > 0 && (prev || next) {
            let i = if prev {
                selected.saturating_sub(1)
            } else {
                selected.saturating_add(1)
            }
            .min(n - 1);
            pb.position = lane[i].start_ms.min(duration);
            *event = Some(if reference.is_some() {
                Event::Reference(i)
            } else {
                Event::Select(i)
            });
        }
        if btn(6, Loop, "Loop selected subtitle", pb.loop_cue) {
            pb.loop_cue = !pb.loop_cue;
        }
        if self.transport_only {
            let label = format!(
                "{} #{} / {n}",
                if reference.is_some() { "B" } else { "A" },
                selected + 1
            );
            ui.painter().text(
                pos2(bar.right() - unit * 2., center),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(12.),
                ui.visuals().text_color(),
            );
        } else {
            if !tracks.reference.is_empty()
                && btn(7, Snap, "Snap edits to reference boundaries", pb.snap)
            {
                pb.snap = !pb.snap;
            }
            let pivot = ((pb.position as f64 - self.left) / self.span).clamp(0., 1.);
            if btn(8, Minus, "Zoom out", false) {
                self.zoom(1.6, pivot, total);
            }
            if btn(9, Fit, "Fit entire timeline", self.fit) {
                self.left = 0.;
                self.span = total;
                self.fit = true;
            }
            if btn(10, Plus, "Zoom in", false) {
                self.zoom(1. / 1.6, pivot, total);
            }
        }
        let y = if wide { center } else { bar.bottom() - 19. };
        let left = if wide {
            bar.left() + unit * 7. + 8.
        } else {
            bar.left()
        };
        let right = if wide {
            bar.right() - unit * 4. - 8.
        } else {
            bar.right()
        };
        let volume_width = (0.22 * (right - left)).clamp(58., 108.);
        let volume = Rect::from_min_size(pos2(right - volume_width, y - 14.), vec2(27., 28.));
        if action(
            ui,
            volume,
            11,
            Speaker,
            if pb.volume > 0. { "Mute" } else { "Unmute" },
            pb.volume == 0.,
        ) {
            if pb.volume > 0. {
                self.audible = pb.volume;
                pb.volume = 0.;
            } else {
                pb.volume = if self.audible > 0. {
                    self.audible
                } else {
                    0.75
                };
            }
        }
        if let Some(v) = slider(
            ui,
            volume.right() + 2.,
            right - 6.,
            y,
            pb.volume as f64,
            "Volume",
        ) {
            pb.volume = v as f32;
        }
        let end = volume.left() - 6.;
        let time_width =
            ((end - left - 48.) / 2.).clamp(43., if duration >= 3600000 { 94. } else { 73. });
        let font = FontId::monospace(if time_width < 66. { 10. } else { 12. });
        let precise = time_width >= (if duration >= 3600000 { 90. } else { 65. });
        if let Some(f) = slider(
            ui,
            left + time_width,
            end - time_width,
            y,
            pb.position as f64 / duration as f64,
            "Seek",
        ) {
            pb.position = (f * duration as f64).round() as u64;
        }
        let ink = ui.visuals().text_color();
        ui.painter().text(
            pos2(left, y),
            Align2::LEFT_CENTER,
            clock(pb.position, precise),
            font.clone(),
            ink,
        );
        ui.painter().text(
            pos2(end, y),
            Align2::RIGHT_CENTER,
            clock(if tracks.cues.is_empty() { 0 } else { duration }, precise),
            font,
            ink,
        );
    }
}
fn slider(ui: &Ui, left: f32, right: f32, y: f32, f: f64, name: &str) -> Option<f64> {
    if right <= left {
        return None;
    }
    let rect = Rect::from_min_max(pos2(left - 4., y - 13.), pos2(right + 4., y + 13.));
    let r = ui.interact(
        rect,
        ui.id().with(("transport", name)),
        Sense::click_and_drag(),
    );
    let updated = if r.clicked() || r.dragged() || r.drag_stopped() {
        r.interact_pointer_pos()
            .map(|pos| ((pos.x - left) / (right - left)).clamp(0., 1.) as f64)
    } else {
        None
    };
    let value = updated.unwrap_or(f).clamp(0., 1.);
    let p = ui.painter();
    let x = left + (right - left) * value as f32;
    let col = accent(ui.visuals().dark_mode);
    line(
        p,
        pos2(left, y),
        pos2(right, y),
        4.,
        if ui.visuals().dark_mode {
            Color::from_rgb(77, 98, 124)
        } else {
            Color::from_rgb(178, 194, 214)
        },
    );
    line(p, pos2(left, y), pos2(x, y), 4., col);
    p.circle_filled(pos2(x, y), if r.hovered() { 7. } else { 5.5 }, col);
    icons::focus(ui, &r);
    r.widget_info(|| WidgetInfo::slider(r.enabled(), value, name));
    r.on_hover_text(format!("{name} · {:.0}%", value * 100.));
    updated
}
#[derive(Clone, Copy)]
enum Glyph {
    Prev,
    Next,
    Back,
    Forward,
    Play,
    Pause,
    Stop,
    Loop,
    Speaker,
    Snap,
    Minus,
    Fit,
    Plus,
}
fn action(ui: &Ui, rect: Rect, i: usize, kind: Glyph, label: &str, on: bool) -> bool {
    use Glyph::*;
    let r = ui.interact(rect, ui.id().with(("transport-button", i)), Sense::click());
    let p = ui.painter();
    let origin = rect.center();
    let primary = matches!(kind, Play | Pause);
    let accent = accent(ui.visuals().dark_mode);
    let col = if primary {
        Color::WHITE
    } else if on {
        accent
    } else {
        ui.visuals().text_color()
    };
    if primary {
        p.circle_filled(
            origin,
            (rect.width() * 0.46).min(16.),
            if r.hovered() {
                Color::from_rgb(0, 102, 246)
            } else {
                BLUE
            },
        );
    } else if on || r.hovered() {
        p.rect_filled(
            rect.shrink(1.),
            6,
            if on {
                ui.visuals().selection.bg_fill
            } else {
                ui.visuals().widgets.hovered.bg_fill
            },
        );
    }
    let at = |x: f32, y: f32| origin + vec2(x, y);
    let seg = |a, b| line(p, a, b, 1.8, col);
    let block = |x: f32, y: f32, w: f32, h: f32| {
        p.rect_filled(Rect::from_center_size(at(x, y), vec2(w, h)), 1, col);
    };
    match kind {
        Play => triangle(p, [at(-4., -7.), at(7., 0.), at(-4., 7.)], col),
        Pause => {
            block(-3.5, 0., 4., 13.);
            block(3.5, 0., 4., 13.);
        }
        Stop => block(0., 0., 12., 12.),
        Prev | Next => {
            let d = if matches!(kind, Next) { 1. } else { -1. };
            triangle(p, [at(-5. * d, -6.), at(4. * d, 0.), at(-5. * d, 6.)], col);
            block(6. * d, 0., 2., 13.);
        }
        Back | Forward | Loop => {
            let d = if matches!(kind, Back) { -1. } else { 1. };
            let points = (0..23)
                .map(|i| {
                    let a = -0.5 + i as f32 * 0.25;
                    at(8. * a.cos() * d, 8. * a.sin())
                })
                .collect();
            p.add(Shape::line(points, Stroke::new(1.65, col)));
            triangle(p, [at(0., -11.), at(6. * d, -7.), at(0., -4.)], col);
            if !matches!(kind, Loop) {
                p.text(
                    origin,
                    Align2::CENTER_CENTER,
                    "5",
                    FontId::proportional(11.),
                    col,
                );
            }
        }
        Speaker => {
            block(-6., 0., 4., 7.);
            triangle(p, [at(-1., -7.), at(-1., 7.), at(-8., 0.)], col);
            if on {
                seg(at(3., -3.), at(9., 3.));
                seg(at(9., -3.), at(3., 3.));
            } else {
                for radius in [5., 8.] {
                    let arc = (-4..=4)
                        .map(|i| {
                            let a = i as f32 * 0.21;
                            at(radius * a.cos(), radius * a.sin())
                        })
                        .collect();
                    p.add(Shape::line(arc, Stroke::new(1.6, col)));
                }
            }
        }
        Snap => {
            let path = vec![
                at(-6., -7.),
                at(-6., 2.),
                at(-4., 6.),
                at(0., 7.),
                at(4., 6.),
                at(6., 2.),
                at(6., -7.),
            ];
            p.add(Shape::line(path, Stroke::new(3., col)));
            for x in [-6., 6.] {
                block(x, -6., 5., 4.);
            }
        }
        Minus | Plus => {
            p.circle_stroke(at(-1., -1.), 6.5, Stroke::new(1.7, col));
            seg(at(4., 4.), at(9., 9.));
            block(-1., -1., 7., 1.5);
            if matches!(kind, Plus) {
                block(-1., -1., 1.5, 7.);
            }
        }
        Fit => {
            for d in [-1., 1.] {
                seg(at(8. * d, -7.), at(8. * d, 7.));
                triangle(p, [at(6. * d, 0.), at(2. * d, -4.), at(2. * d, 4.)], col);
            }
            seg(at(-3., 0.), at(3., 0.));
        }
    }
    icons::focus(ui, &r);
    r.widget_info(|| {
        if matches!(kind, Loop | Snap | Speaker) {
            WidgetInfo::selected(WidgetType::Checkbox, r.enabled(), on, label)
        } else {
            WidgetInfo::labeled(WidgetType::Button, r.enabled(), label)
        }
    });
    let clicked = r.clicked();
    r.on_hover_text(label);
    clicked
}

fn major_tick(ms_per_px: f64) -> u64 {
    let threshold = ms_per_px * 92.;
    let mut decade = 1u64;
    loop {
        for factor in [1, 2, 5] {
            let value = decade.saturating_mul(factor);
            if value as f64 >= threshold || value == u64::MAX {
                return value;
            }
        }
        decade = decade.saturating_mul(10);
    }
}
fn badge(ui: &Ui, lane: Rect, language: &str, locked: bool) {
    let p = ui.painter();
    let center = lane.left_center() - vec2(39., 0.);
    let col = if locked { TEAL } else { BLUE };
    let badge = Rect::from_center_size(center, vec2(31., 20.));
    p.rect_filled(badge, 5, col);
    p.text(
        center,
        Align2::CENTER_CENTER,
        language::code(language).unwrap_or(if locked { "B" } else { "A" }),
        FontId::proportional(12.),
        Color::WHITE,
    );
    if locked {
        let at = center + vec2(24., 0.);
        let col = if ui.visuals().dark_mode {
            Color::from_rgb(108, 225, 199)
        } else {
            TEAL
        };
        p.circle_stroke(at - vec2(0., 2.), 3., Stroke::new(1.6, col));
        p.rect_filled(
            Rect::from_center_size(at + vec2(0., 2.), vec2(10., 7.)),
            2,
            col,
        );
    }
    ui.interact(
        badge.expand2(vec2(8., 3.)),
        ui.id().with(("lane", locked)),
        Sense::hover(),
    )
    .on_hover_text(if locked {
        "Locked timing reference"
    } else {
        "Editable subtitles"
    });
}
fn draw_block(
    ui: &mut Ui,
    p: &Painter,
    lane: Rect,
    rect: Rect,
    text: &str,
    locked: bool,
    on: bool,
) {
    let dark = ui.visuals().dark_mode;
    let ink = if locked {
        reference_accent(dark)
    } else {
        accent(dark)
    };
    let base = ui.visuals().panel_fill;
    let wash = if locked && !dark {
        Color::from_rgb(0, 204, 148)
    } else {
        ink
    };
    let fill = base.lerp_to_gamma(wash, if on { 0.23 } else { 0.11 });
    let edge = if on {
        ink
    } else {
        base.lerp_to_gamma(ink, 0.42)
    };
    let block = rect.intersect(lane);
    p.rect_filled(block, 5, fill);
    p.rect_stroke(
        block,
        5,
        Stroke::new(if on { 1.8 } else { 1. }, edge),
        StrokeKind::Inside,
    );
    if on && !locked && rect.width() > 24. {
        for x in [rect.left() + 4., rect.right() - 4.] {
            line(
                p,
                pos2(x, block.center().y - 5.),
                pos2(x, block.center().y + 5.),
                2.,
                ink,
            );
        }
    }
    if block.width() < 20. {
        return;
    }
    let color = if on && !dark {
        ink.lerp_to_gamma(Color::BLACK, 0.22)
    } else if on {
        ink
    } else {
        ui.visuals().text_color()
    };
    let inset = block.shrink2(vec2(
        if on && !locked { 7. } else { 4. },
        ((block.height() - 24.) * 0.5).clamp(0., 3.),
    ));
    let shown: String = super::formatting::plain(text)
        .chars()
        .take(160)
        .map(|ch| if ch.is_whitespace() { ' ' } else { ch })
        .collect();
    if inset.width() >= 18. && subtitle_display::needs_rtl(&shown) {
        let bounds = Rect::from_center_size(block.center(), vec2(inset.width(), 24.));
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(bounds)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        child.set_clip_rect(inset.intersect(p.clip_rect()));
        child.visuals_mut().override_text_color = Some(color);
        let label = shown.trim();
        // A single shaped glyph is more useful than just an ellipsis.
        let short = if inset.width() < 30. {
            label
                .char_indices()
                .nth(1)
                .map_or(label, |(i, _)| &label[..i])
        } else {
            label
        };
        subtitle_display::show_fragment(&mut child, short);
    } else {
        let fragment = if inset.width() < 18. {
            "…"
        } else {
            shown.trim()
        };
        let mut job = egui::text::LayoutJob::simple_singleline(
            fragment.into(),
            FontId::proportional(if on { 14. } else { 13. }),
            color,
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(inset.width());
        let galley = p.layout_job(job);
        p.with_clip_rect(inset)
            .galley(block.center() - galley.size() * 0.5, galley, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cue(l: u64, r: u64) -> Cue {
        Cue {
            start_ms: l,
            end_ms: r,
            text: "Guten Tag".into(),
        }
    }
    #[test]
    fn center_preserves_length_edges_keep_a_positive_interval() {
        let d = Drag {
            part: Part::Body,
            index: 0,
            x: 0.,
            start: 1000,
            end: 2000,
        };
        assert_eq!(d.shifted(-1500, 3000, &[], 0), (0, 1000, None));
        assert_eq!(d.shifted(1500, 3000, &[], 0), (2000, 3000, None));
        assert_eq!(
            Drag {
                part: Part::Start,
                ..d
            }
            .shifted(3000, 3000, &[], 0),
            (1999, 2000, None)
        );
        assert_eq!(
            Drag {
                part: Part::End,
                ..d
            }
            .shifted(-3000, 3000, &[], 0),
            (1000, 1001, None)
        );
        let refs = &[cue(1180, 2210)];
        assert_eq!(d.shifted(200, 3000, refs, 24), (1210, 2210, Some(2210)));
        assert_eq!(d.shifted(200, 3000, refs, 0), (1200, 2200, None));
        assert_eq!(
            Drag {
                part: Part::Start,
                ..d
            }
            .shifted(200, 3000, refs, 24),
            (1180, 2000, Some(1180))
        );
    }
    #[test]
    fn tick_spacing_and_zoom_are_anchored() {
        let mut t = Timeline {
            left: 10_000.,
            span: 20_000.,
            ..Default::default()
        };
        t.zoom(0.5, 0.25, 100_000.);
        assert_eq!((t.left, t.span), (12_500., 10_000.));
        assert_eq!(clock(3_661_001, true), "01:01:01.001");
        for scale in [0.01, 0.8, 24.5, 8313.] {
            assert!(major_tick(scale) as f64 / scale >= 92.);
        }
    }

    fn pointer(pos: Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        }
    }

    #[test]
    fn manual_groups_win_over_overlap_in_either_direction() {
        let cues = [cue(500, 1400), cue(1500, 2100), cue(2800, 4800)];
        let reference = [cue(500, 1200), cue(3100, 3700), cue(3800, 4200)];
        let links = [Link {
            shared_reference: false,
            main: vec![0, 1],
            other: vec![1, 2],
            before: None,
        }];
        let mut tracks = Tracks {
            cues: &cues,
            reference: &reference,
            selected: 0,
            other_selected: None,
            links: &links,
            language: "DE",
            reference_language: "AR",
            waveform: &[],
        };
        for focus in [None, Some(2)] {
            tracks.other_selected = focus;
            let selected = tracks.selection(None).unwrap();
            for (i, c) in cues.iter().enumerate() {
                assert_eq!(selected.highlighted(false, i, c), i < 2);
            }
            for (i, c) in reference.iter().enumerate() {
                assert_eq!(selected.highlighted(true, i, c), i > 0);
            }
        }
        tracks.other_selected = Some(0);
        let selected = tracks.selection(None).unwrap();
        assert!(!selected.highlighted(false, 0, &cues[0]));
        assert!(!selected.highlighted(false, 2, &cue(600, 900)));
        tracks.links = &[];
        let selected = tracks.selection(None).unwrap();
        assert!(selected.highlighted(false, 0, &cues[0]));
    }

    #[test]
    fn entering_dual_widens_short_labels_and_preserves_a_chosen_zoom() {
        let ctx = egui::Context::default();
        let mut t = Timeline::default();
        let mut pb = Playback {
            duration: 60_000,
            position: 30_000,
            ..Default::default()
        };
        let reference = [cue(30_000, 31_000)];
        let mut frame = |t: &mut Timeline, dual| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1066., 300.))),
                ..Default::default()
            };
            let _ = ctx.run_ui(input, |ui| {
                t.show(
                    ui,
                    Tracks {
                        cues: &reference,
                        reference: if dual { &reference } else { &[] },
                        selected: 0,
                        other_selected: None,
                        links: &[],
                        language: "DE",
                        reference_language: "AR",
                        waveform: &[],
                    },
                    &mut pb,
                );
            });
        };
        frame(&mut t, false);
        assert_eq!(t.span, 15_000.);
        frame(&mut t, true);
        assert_eq!(t.span, 8_000.);
        assert_eq!(t.left + 0.4 * t.span, 30_000.);
        t.zoom(0.5, 0.4, 60_000.);
        frame(&mut t, false);
        assert_eq!(t.span, 4_000.);
    }

    #[test]
    fn narrow_timeline_keeps_shaped_labels_after_context_change_and_resize() {
        let mut reference = [cue(20229, 21813)];
        reference[0].text = "سآخذ البطاقة الزرقاء.".to_owned();
        let mut pb = Playback {
            duration: 31000,
            position: 20950,
            ..Default::default()
        };
        for _ in 0..2 {
            let ctx = egui::Context::default();
            let mut t = Timeline::default();
            for width in [1300., 295.] {
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 224.))),
                    ..Default::default()
                };
                let out = ctx.run_ui(input, |ui| {
                    t.show(
                        ui,
                        Tracks {
                            cues: &[cue(20229, 21813)],
                            reference: &reference,
                            selected: 0,
                            other_selected: None,
                            links: &[],
                            language: "DE",
                            reference_language: "AR",
                            waveform: &[],
                        },
                        &mut pb,
                    );
                });
                assert!(out.shapes.iter().any(
                    |s| matches!(&s.shape, Shape::Text(txt) if txt.galley.text() == "Guten Tag")
                ));
                assert!(t.left < pb.position as f64 && (pb.position as f64) < t.left + t.span);
                if width == 1300. {
                    // Same label and same width still need a texture upload
                    // for the new context. Exclude the default font atlas.
                    assert!(out.textures_delta.set.iter().any(|(id, delta)| {
                        let egui::ImageData::Color(image) = &delta.image;
                        *id != egui::TextureId::default()
                            && image.size[1] == 24
                            && image.pixels.iter().filter(|p| p.a() > 0).count() > 40
                    }));
                }
                assert!(out.shapes.iter().any(|s| matches!(&s.shape,Shape::Mesh(mesh) if mesh.texture_id != egui::TextureId::default() && s.clip_rect.width() > 40.)));
            }
        }
    }
    #[test]
    fn overlapping_speakers_are_stable_across_pan_zoom_and_compact_layouts() {
        let mut t = Timeline::default();
        let pairs = [
            cue(3_000, 4_000),
            cue(1_000, 2_500),
            cue(2_000, 3_500),
            cue(4_000, 6_000),
        ];
        let single = [cue(1_000, 2_000), cue(2_000, 3_000)];
        assert_eq!(t.height(true, 1000.), 192.);
        assert_eq!(t.height(false, 1000.), 157.);
        t.reindex(&single, &single);
        assert_eq!(t.height(true, 1000.), 192.);
        t.reindex(&single, &pairs);
        assert_eq!(t.height(true, 1000.), 217.);
        assert_eq!(t.height(false, 1000.), 157.);
        assert_eq!(
            t.other.rows,
            [Band::Upper, Band::Upper, Band::Lower, Band::Whole]
        );
        t.reindex(&pairs, &pairs);
        assert_eq!(t.height(true, 1000.), 242.);
        assert_eq!(t.height(false, 1000.), 182.);
        t.span = 3_000.;
        t.left = 3_000.;
        t.zoom(0.5, 0.75, 6_000.);
        // At this zoom the colliding cues are entirely offscreen.
        assert!(t.left > 4_000.);
        assert_eq!(t.height(true, 1000.), 242.);
        t.compact = true;
        assert_eq!(t.height(true, 1000.), 192.);
        assert_eq!(t.height(true, 500.), 224.);
        t.compact = false;
        t.reindex(&single, &single);
        assert_eq!(t.height(true, 1000.), 192.);
    }

    #[test]
    fn both_speakers_are_visible_selectable_and_draggable_at_the_same_time() {
        for compact in [false, true] {
            let ctx = egui::Context::default();
            let mut t = Timeline {
                fit: true,
                compact,
                ..Default::default()
            };
            let mut pb = Playback {
                duration: 10_000,
                snap: false,
                ..Default::default()
            };
            let mut cues = [cue(1000, 3800), cue(2000, 4000)];
            let mut reference = cues.clone();
            cues[0].text = "Warte kurz!".into();
            cues[1].text = "Was ist?".into();
            reference[0].text = "انتظر لحظة!".into();
            reference[1].text = "ما الأمر؟".into();
            t.reindex(&cues, &reference);
            let mut frame = |events: Vec<egui::Event>| {
                let mut answer = None;
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1066., 300.))),
                    events,
                    ..Default::default()
                };
                let out = ctx.run_ui(input, |ui| {
                    answer = t.show(
                        ui,
                        Tracks {
                            cues: &cues,
                            reference: &reference,
                            selected: 0,
                            other_selected: None,
                            links: &[],
                            language: "DE",
                            reference_language: "AR",
                            waveform: &[],
                        },
                        &mut pb,
                    );
                });
                (answer, pb.position, out)
            };
            let (_, _, out) = frame(vec![]);
            let mut labels = Vec::new();
            for shape in &out.shapes {
                match &shape.shape {
                    Shape::Text(txt) if matches!(txt.galley.text(), "Warte kurz!" | "Was ist?") => {
                        labels.push(shape.clip_rect)
                    }
                    Shape::Mesh(mesh) if mesh.texture_id != egui::TextureId::default() => {
                        labels.push(shape.clip_rect)
                    }
                    _ => {}
                }
            }
            labels.sort_by(|a, b| a.top().total_cmp(&b.top()));
            assert_eq!(labels.len(), 4);
            assert!(labels.windows(2).all(|p| p[0].bottom() < p[1].top()));
            let points: Vec<_> = labels.iter().map(|r| pos2(311., r.center().y)).collect();
            for (&p, expected, start) in [
                (&points[0], Event::Select(0), 1000),
                (&points[1], Event::Select(1), 2000),
                (&points[2], Event::Reference(0), 1000),
                (&points[3], Event::Reference(1), 2000),
            ] {
                frame(vec![egui::Event::PointerMoved(p), pointer(p, true)]);
                let (event, seek, _) = frame(vec![pointer(p, false)]);
                assert_eq!((event, seek), (Some(expected), start));
            }
            for (p, event) in [
                (
                    points[0],
                    Some(Event::Edit {
                        index: 0,
                        start: 1500,
                        end: 4300,
                    }),
                ),
                (
                    points[1],
                    Some(Event::Edit {
                        index: 1,
                        start: 2500,
                        end: 4500,
                    }),
                ),
                (
                    pos2(264., points[1].y),
                    Some(Event::Edit {
                        index: 1,
                        start: 2500,
                        end: 4000,
                    }),
                ),
                (points[3], None),
            ] {
                let dest = p + vec2(50., 0.);
                frame(vec![egui::Event::PointerMoved(p), pointer(p, true)]);
                assert_eq!(frame(vec![egui::Event::PointerMoved(dest)]).0, None);
                let (edit, seek, _) = frame(vec![pointer(dest, false)]);
                assert_eq!(edit, event);
                if edit.is_none() {
                    assert_eq!(seek, 3000);
                }
            }
        }
    }

    #[test]
    fn gestures_commit_once_and_reference_drag_only_scrubs() {
        let ctx = egui::Context::default();
        let mut t = Timeline {
            fit: true,
            ..Default::default()
        };
        let mut pb = Playback {
            duration: 10_000,
            snap: false,
            ..Default::default()
        };
        let cues = [cue(1000, 3000), cue(6000, 7000)];
        let reference = [cue(1200, 2900)];
        let mut frame = |events: Vec<egui::Event>| {
            let mut answer = None;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1066., 300.))),
                events,
                ..Default::default()
            };
            let _ = ctx.run_ui(input, |ui| {
                answer = t.show(
                    ui,
                    Tracks {
                        cues: &cues,
                        reference: &reference,
                        selected: 0,
                        other_selected: None,
                        links: &[],
                        language: "DE",
                        reference_language: "AR",
                        waveform: &[0., 0.5, 0.8],
                    },
                    &mut pb,
                );
            });
            (answer, pb.position)
        };
        frame(vec![]);
        let at = pos2(261., 82.);
        let moved = at + vec2(50., 0.);
        assert_eq!(
            frame(vec![egui::Event::PointerMoved(at), pointer(at, true)]).0,
            None
        );
        assert_eq!(frame(vec![egui::Event::PointerMoved(moved)]).0, None);
        assert_eq!(
            frame(vec![pointer(moved, false)]).0,
            Some(Event::Edit {
                index: 0,
                start: 1500,
                end: 3500
            })
        );
        assert_eq!(frame(vec![]).0, None);
        let reference_point = at + vec2(0., 35.);
        let dest = reference_point + vec2(40., 0.);
        frame(vec![
            egui::Event::PointerMoved(reference_point),
            pointer(reference_point, true),
        ]);
        assert_eq!(
            frame(vec![pointer(reference_point, false)]),
            (Some(Event::Reference(0)), 1200)
        );
        frame(vec![
            egui::Event::PointerMoved(reference_point),
            pointer(reference_point, true),
        ]);
        frame(vec![egui::Event::PointerMoved(dest)]);
        assert_eq!(frame(vec![pointer(dest, false)]), (None, 2400));
        let second = pos2(711., 80.);
        frame(vec![
            egui::Event::PointerMoved(second),
            pointer(second, true),
        ]);
        assert_eq!(
            frame(vec![pointer(second, false)]),
            (Some(Event::Select(1)), 6000)
        );
        let mut click = |x| {
            let p = pos2(x, 167.);
            frame(vec![egui::Event::PointerMoved(p), pointer(p, true)]);
            frame(vec![pointer(p, false)])
        };
        assert_eq!(click(187.), (Some(Event::Select(1)), 6000));
        assert_eq!(click(17.), (Some(Event::Select(0)), 1000));
        assert_eq!(click(153.), (None, 6000));
        assert_eq!(click(51.), (None, 1000));
        assert_eq!(click(119.), (None, 0));
        assert_eq!(click(527.), (None, 5000));
        click(85.);
        click(221.);
        click(827.);
        assert!(pb.playing && pb.loop_cue);
        assert_eq!(pb.volume, 0.);
    }

    #[test]
    fn reference_navigation_and_scrubbing_do_not_edit_the_locked_lane() {
        let ctx = egui::Context::default();
        let mut t = Timeline::default();
        let mut pb = Playback {
            duration: 8000,
            ..Default::default()
        };
        let main = [cue(1000, 3000)];
        let mut reference = [cue(1200, 2600), cue(3900, 6000)];
        reference[0].text = "انتظر لحظة".into();
        reference[1].text = "هل أنت مستعد؟".into();
        let mut other_selected = Some(0);
        let mut frame = |events: Vec<egui::Event>| {
            let mut answer = None;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1066., 300.))),
                events,
                ..Default::default()
            };
            let _ = ctx.run_ui(input, |ui| {
                answer = t.show(
                    ui,
                    Tracks {
                        cues: &main,
                        reference: &reference,
                        selected: 0,
                        other_selected,
                        links: &[],
                        language: "DE",
                        reference_language: "AR",
                        waveform: &[],
                    },
                    &mut pb,
                );
            });
            if let Some(Event::Reference(i)) = answer {
                other_selected = Some(i);
            }
            (answer, pb.position)
        };
        frame(vec![]);
        let mut click = |p| {
            frame(vec![egui::Event::PointerMoved(p), pointer(p, true)]);
            frame(vec![pointer(p, false)])
        };
        assert_eq!(click(pos2(187., 167.)), (Some(Event::Reference(1)), 3900));
        assert_eq!(click(pos2(17., 167.)), (Some(Event::Reference(0)), 1200));
        // A gap and the waveform seek freely, including past editable cues.
        assert_eq!(click(pos2(461., 117.)), (None, 3200));
        assert_eq!(click(pos2(811., 49.)), (None, 6000));
        assert_eq!(click(pos2(760., 117.)), (Some(Event::Reference(1)), 3900));
        assert_eq!(click(pos2(250., 82.)), (Some(Event::Select(0)), 1000));
    }
}
