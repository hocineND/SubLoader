//! An editable group may span several reference cues. Keep group decisions
//! separate from the virtual list of individual cue intervals.
use super::super::{
    format_time,
    offline::{Concern, ReviewRow, Status},
    Cue,
};
use crate::{
    icons::{self, Icon},
    subtitle_display, theme,
};
use eframe::egui::{self, vec2, Color32, RichText, Ui};

fn interval(cue: &Cue) -> String {
    let time = |ms| {
        let t = format_time(ms).replace(',', ".");
        t.strip_prefix("00:").unwrap_or(&t).to_string()
    };
    format!("{} – {}", time(cue.start_ms), time(cue.end_ms))
}

fn cell(ui: &mut Ui, cue: Option<&Cue>, wide: bool) {
    let Some(cue) = cue else {
        ui.weak("—");
        return;
    };
    let shown: String = cue
        .text
        .chars()
        .take(360)
        .map(|c| if c == '\n' { ' ' } else { c })
        .collect();
    let stamp = interval(cue);
    let response = ui
        .scope(|ui| {
            let time = RichText::new(&stamp)
                .color(theme::secondary(ui.visuals().dark_mode))
                .size(12.);
            if wide {
                ui.label(time);
            } else {
                ui.add_sized(
                    [if cue.end_ms >= 3_600_000 { 159. } else { 124. }, 24.],
                    egui::Label::new(time).truncate(),
                );
            }
            let width = ui.available_width();
            if width < 10. {
                return;
            }
            if subtitle_display::needs_rtl(&shown) {
                subtitle_display::show_fragment(ui, &shown);
            } else {
                ui.add(egui::Label::new(shown).truncate());
            }
        })
        .response;
    response.on_hover_ui(|ui| {
        ui.set_width((ui.ctx().content_rect().width() - 65.).clamp(150., 420.));
        ui.weak(stamp);
        subtitle_display::show(ui, &cue.text, false);
    });
}

const HEADINGS: [&str; 3] = ["Original", "Reference", "Proposed"];

fn heading(ui: &mut Ui, row: &mut ReviewRow, part: usize) {
    let v = ui.visuals();
    let (label, color) = match row.state {
        Status::High => (
            "High confidence",
            if v.dark_mode {
                Color32::from_rgb(112, 227, 181)
            } else {
                Color32::from_rgb(0, 107, 75)
            },
        ),
        Status::Converted => ("Reference timing", theme::accent(v.dark_mode)),
        Status::Manual => ("Manual", theme::accent(v.dark_mode)),
        Status::Review if row.concern == Some(Concern::Overlap) => ("Overlap", v.warn_fg_color),
        Status::Review => ("Review", v.warn_fg_color),
        Status::Unmatched => ("Unmatched", theme::secondary(v.dark_mode)),
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).strong().color(color));
        let a = row.main.len();
        let b = row.other.len();
        let mut note = match (a, b) {
            (0, _) => format!("Reference #{}", row.other.start + part + 1),
            (_, 0) | (1, 1) => format!("Cue #{}", row.main.start + part + 1),
            (1, _) => format!("Split 1 into {b}"),
            (_, 1) => format!("Merge {a} into 1"),
            (2, 2) if row.state == Status::Review => "Move break".to_owned(),
            _ => format!("{a} to {b}"),
        };
        let n = a.max(b);
        if n > 1 {
            note.push_str(&format!("   ({}/{n})", part + 1));
        }
        ui.weak(note);
        if row.state == Status::Review {
            if row.after.is_empty() {
                ui.label("Match manually");
            } else if part == 0 {
                let check = ui.checkbox(&mut row.accept, "Include group");
                icons::named(ui, &check, &format!("Include group at cue {}", row.main.start + 1));
                check.on_hover_text(match row.concern {
                    Some(Concern::Overlap) => "This change would overlap a neighbouring cue. Review the adjacent groups together.",
                    Some(Concern::Speakers) => "The two tracks show different numbers of speakers. Check who says each line.",
                    Some(Concern::Question) => "A question appears on only one side of this interval. Check the neighbouring lines.",
                    Some(Concern::Repeated) => "Only one track repeats this line. Check that the next sentence belongs here.",
                    Some(Concern::Lines) => "This change would put more than two lines on screen at once.",
                    Some(Concern::Pace) => "One part needs over 20 characters per second and reads more than twice as fast as another. Check the break.",
                    None => "Use the proposed text and timing for this group. Leave unchecked to keep the original.",
                });
            } else {
                ui.weak(if row.accept { "Included" } else { "Keep original" });
            }
        }
    });
}

pub(super) fn show(
    ui: &mut Ui,
    summary: &str,
    rows: &mut [ReviewRow],
    main: &[Cue],
    other: &[Cue],
) -> bool {
    let screen = ui.ctx().content_rect();
    ui.set_width((screen.width() - 55.).clamp(210., 1000.));
    let wide = ui.available_width() >= 700.;
    ui.spacing_mut().item_spacing.y = 3.;
    ui.heading("Review Smart Sync");
    ui.add(egui::Label::new(summary).truncate())
        .on_hover_text(summary);
    let id = ui.id().with("sync-review-filter");
    let mut tab = ui.data_mut(|m| m.get_temp::<usize>(id)).unwrap_or_default();
    let counts = [
        rows.len(),
        rows.iter().filter(|r| r.state == Status::Review).count(),
        rows.iter().filter(|r| r.state == Status::Unmatched).count(),
    ];
    if counts[tab] == 0 {
        tab = 0;
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().interact_size.y = 28.;
        ui.spacing_mut().button_padding = vec2(5., 3.);
        for (i, title) in ["All", "Review", "Unmatched"].iter().enumerate() {
            ui.add_enabled_ui(counts[i] > 0, |ui| {
                ui.selectable_value(&mut tab, i, format!("{title} {}", counts[i]));
            });
        }
    });
    ui.data_mut(|m| m.insert_temp(id, tab));
    if wide {
        ui.columns(3, |cols| {
            for (ui, heading) in cols.iter_mut().zip(HEADINGS) {
                ui.strong(heading);
            }
        });
    }
    // Keep the footer visible when the filter wraps in a compact window.
    let chrome = if wide {
        245.
    } else if ui.available_width() < 350. {
        230.
    } else {
        212.
    };
    let row_height = if wide { 84. } else { 117. };
    let mut visible = Vec::with_capacity(counts[tab]);
    for (i, row) in rows.iter().enumerate() {
        if tab == 1 && row.state != Status::Review || tab == 2 && row.state != Status::Unmatched {
            continue;
        }
        visible.extend((0..row.main.len().max(row.other.len())).map(|part| (i, part)));
    }
    egui::ScrollArea::vertical()
        .id_salt(("sync-review", tab))
        .max_height((screen.height() - chrome).clamp(100., 620.))
        .auto_shrink([false, false])
        .show_rows(ui, row_height, visible.len(), |ui, range| {
            ui.spacing_mut().interact_size.y = 26.;
            ui.spacing_mut().button_padding = vec2(4., 2.);
            for j in range {
                let (i, part) = visible[j];
                let row = &mut rows[i];
                let (rect, _) = ui.allocate_exact_size(
                    vec2(ui.available_width(), row_height),
                    egui::Sense::hover(),
                );
                let mut child =
                    ui.new_child(egui::UiBuilder::new().id_salt((i, part)).max_rect(rect));
                child.set_clip_rect(rect.intersect(ui.clip_rect()));
                child.painter().hline(
                    rect.x_range(),
                    rect.top(),
                    child.visuals().widgets.noninteractive.bg_stroke,
                );
                let ui = &mut child;
                ui.add_space(2.);
                heading(ui, row, part);
                let cues = [
                    main[row.main.clone()].get(part),
                    other[row.other.clone()].get(part),
                    row.after.get(part),
                ];
                if wide {
                    ui.columns(3, |cols| {
                        for (ui, cue) in cols.iter_mut().zip(cues) {
                            cell(ui, cue, true);
                        }
                    });
                } else {
                    ui.spacing_mut().interact_size.y = 24.;
                    ui.spacing_mut().item_spacing.x = 4.;
                    for (title, cue) in HEADINGS.iter().zip(cues) {
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                [68., 24.],
                                egui::Label::new(RichText::new(*title).strong().size(13.)),
                            );
                            cell(ui, cue, false);
                        });
                    }
                }
            }
        });
    ui.separator();
    let count = rows
        .iter()
        .filter(|r| r.output(main) != &main[r.main.clone()])
        .count();
    let mut accept = false;
    ui.horizontal_wrapped(|ui| {
        accept = icons::primary(ui, Icon::CheckmarkCircle, "Apply Sync", count > 0, 0.).clicked();
        if ui.button("Discard").clicked() {
            ui.close();
        }
        let unit = if count == 1 { "change" } else { "changes" };
        ui.weak(format!("{count} {unit}"));
    });
    accept
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Event, Modifiers, PointerButton, Pos2, Rect};

    #[test]
    fn ambiguous_split_requires_an_explicit_choice_before_apply() {
        for (w, h) in [(420., 460.), (1150., 730.)] {
            let ctx = Context::default();
            theme::apply_theme(&ctx, false, false, true);
            ctx.enable_accesskit();
            let cue = |start_ms, end_ms, text: &str| Cue {
                start_ms,
                end_ms,
                text: text.into(),
            };
            let original = [cue(0, 3000, "Hallo! Warte.")];
            let reference = [cue(100, 1100, "مرحبا!"), cue(1250, 2600, "انتظر.")];
            let mut rows = [ReviewRow {
                baseline: vec![],
                decided: false,
                classification: None,
                main: 0..1,
                other: 0..2,
                state: Status::Review,
                accept: false,
                concern: None,
                after: vec![cue(100, 1100, "Hallo!"), cue(1250, 2600, "Warte.")],
            }];
            let mut frame = |events| {
                ctx.run_ui(
                    egui::RawInput {
                        events,
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w, h))),
                        ..Default::default()
                    },
                    |ui| {
                        egui::Modal::new(egui::Id::new("review")).show(ui.ctx(), |ui| {
                            show(ui, "Offline", &mut rows, &original, &reference);
                        });
                    },
                )
                .platform_output
                .accesskit_update
                .unwrap()
                .nodes
            };
            frame(vec![]);
            frame(vec![]);
            let nodes = frame(vec![]);
            let get = |name| {
                nodes
                    .iter()
                    .find(|(_, n)| n.label() == Some(name))
                    .unwrap()
                    .1
                    .clone()
            };
            let apply = get("Apply Sync");
            assert!(apply.is_disabled());
            let bounds = apply.bounds().unwrap();
            assert!(bounds.y1 <= h as f64 && bounds.x1 <= w as f64);
            let r = get("Include group at cue 1").bounds().unwrap();
            let pos = egui::pos2((r.x0 + r.x1) as f32 * 0.5, (r.y0 + r.y1) as f32 * 0.5);
            for pressed in [true, false] {
                frame(vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ]);
            }
            assert!(frame(vec![])
                .iter()
                .any(|(_, n)| n.label() == Some("Apply Sync") && !n.is_disabled()));
            assert!(rows[0].accept);
        }
    }
}
