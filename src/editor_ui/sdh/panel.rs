use super::{Editor, Kind, Sounds, Speaker, Tab};
use crate::{icons, theme};
use eframe::egui::{self, vec2, Color32, Stroke, StrokeKind, Ui};

const PLACES: [&str; 9] = [
    "Bottom left",
    "Bottom centre",
    "Bottom right",
    "Middle left",
    "Centre",
    "Middle right",
    "Top left",
    "Top centre",
    "Top right",
];
fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Dialogue => "Dialogue",
        Kind::Sound => "Sound effect",
        Kind::Music => "Music",
    }
}
fn placement(ui: &mut Ui, speaker: &mut Speaker) {
    let (area, _) = ui.allocate_exact_size(vec2(42., 36.), egui::Sense::hover());
    for row in 0..3 {
        for col in 0..3 {
            let n = 7 - row * 3 + col;
            let rect = egui::Rect::from_min_size(
                area.min + vec2(col as f32 * 14., row as f32 * 12.),
                vec2(14., 12.),
            );
            let hit = ui.interact(rect, ui.id().with(("anchor", n)), egui::Sense::click());
            let title = PLACES[n as usize - 1];
            let selected = speaker.position == n;
            hit.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::Button,
                    true,
                    selected,
                    format!("{} · {title}", speaker.name),
                )
            });
            if hit.clicked() {
                speaker.position = n;
            }
            let fill = if selected {
                speaker.color
            } else if hit.hovered() {
                ui.visuals().widgets.hovered.bg_fill
            } else {
                Color32::TRANSPARENT
            };
            let border = if hit.has_focus() || hit.hovered() {
                theme::accent(ui.visuals().dark_mode)
            } else {
                theme::secondary(ui.visuals().dark_mode)
            };
            ui.painter().rect(
                rect.shrink(1.4),
                2.,
                fill,
                Stroke::new(1., border),
                StrokeKind::Inside,
            );
            hit.on_hover_text(title);
        }
    }
}

fn speaker_row(ui: &mut Ui, sp: &mut Speaker, selected: bool, index: usize, focus: bool) -> bool {
    let w = ui.available_width();
    let mut assign = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.;
        let (rect, chip) = ui.allocate_exact_size(vec2(32., 30.), egui::Sense::click());
        let label = format!("Colour of {}", sp.name);
        chip.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label));
        let border = if chip.has_focus() || chip.hovered() {
            theme::accent(ui.visuals().dark_mode)
        } else {
            theme::secondary(ui.visuals().dark_mode)
        };
        ui.painter()
            .circle(rect.center(), 11., sp.color, Stroke::new(1., border));
        egui::Popup::menu(&chip)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.spacing_mut().slider_width = 235.;
                egui::color_picker::color_picker_color32(
                    ui,
                    &mut sp.color,
                    egui::color_picker::Alpha::Opaque,
                );
            });
        chip.on_hover_text("Change speaker colour");
        let name = ui.add(
            egui::TextEdit::singleline(&mut sp.name)
                .desired_width((w - 342.).clamp(62., 210.))
                .char_limit(64)
                .hint_text("Name"),
        );
        if focus {
            name.request_focus();
            name.scroll_to_me(Some(egui::Align::Center));
        }
        let title = PLACES[sp.position as usize - 1];
        egui::ComboBox::from_id_salt("position")
            .selected_text(title)
            .width(138.)
            .show_ui(ui, |ui| {
                for (p, place) in PLACES.iter().enumerate().rev() {
                    ui.selectable_value(&mut sp.position, p as u8 + 1, *place);
                }
            });
        if w > 405. {
            placement(ui, sp);
        }
        let label = if selected { "Assigned" } else { "Assign" };
        let button = ui.add(
            egui::Button::new(label)
                .selected(selected)
                .min_size(vec2(76., 27.)),
        );
        icons::named(
            ui,
            &button,
            &format!("{label} {} to cue {}", sp.name, index + 1),
        );
        assign = button
            .on_hover_text(if selected {
                "Clear this cue’s speaker"
            } else {
                "Use this speaker for the selected cue"
            })
            .clicked();
    });
    assign
}

impl Editor {
    fn sdh_selection(&self) -> (bool, usize) {
        if self.session.dual_open {
            if let Some(i) = self
                .grid
                .other_selected
                .filter(|&i| i < self.sdh.other.len())
            {
                return (false, i);
            }
        }
        (true, self.selected)
    }
    fn set_speaker(&mut self, main: bool, i: usize, id: Option<usize>) {
        // The last explicit choice wins on a shared pair. Do not copy
        // assignments to a different cue when a match is later corrected.
        if self.sdh.both && self.session.dual_open {
            if let Some(j) = self.aligned_partner(main, i) {
                self.sdh.entry_mut(!main, j).assignment = None;
            }
        }
        let a = self.sdh.entry_mut(main, i);
        a.embedded = false;
        a.assignment = Some(id);
        if id.is_some() && a.kind() != Kind::Dialogue {
            a.correction = Some(Kind::Dialogue);
            self.refresh_alignment();
        }
    }
    fn sdh_speakers(&mut self, ui: &mut Ui, main: bool, i: usize, status: &mut String) {
        let dual = self.session.dual_open && self.reference.is_some();
        let id = self.speaker_id(main, i);
        let width = ui.available_width();
        let count = self.sdh.speakers.len();
        let focus = std::mem::take(&mut self.sdh.new_speaker);
        let room = (ui.available_height() - 44.).clamp(50., 140.);
        if count == 0 {
            ui.label("Select a line and add a speaker. Set their colour and position, then assign them to other lines.");
        } else {
            let mut list = egui::ScrollArea::vertical()
                .id_salt("speaker-list")
                .max_height(room)
                .auto_shrink([false, true]);
            let row = if width < 375. { 72. } else { 38. };
            if focus {
                let bottom = (row + ui.spacing().item_spacing.y) * count as f32 - room;
                list = list.vertical_scroll_offset(bottom.max(0.));
            }
            let mut change = None;
            list.show_rows(ui, row, count, |ui, range| {
                for j in range {
                    ui.push_id(j, |ui| {
                        let active = id == Some(j);
                        if speaker_row(
                            ui,
                            &mut self.sdh.speakers[j],
                            active,
                            i,
                            focus && j + 1 == count,
                        ) {
                            change = Some((!active).then_some(j));
                        }
                    });
                }
            });
            if let Some(value) = change {
                self.set_speaker(main, i, value);
            }
        }
        ui.horizontal_wrapped(|ui| {
            if dual {
                let text = if width >= 500. {
                    "Preview styles in both languages"
                } else {
                    "Both languages"
                };
                let _ = theme::toggle(ui, &mut self.sdh.both, text);
                ui.label(text);
            }
            if count != 0
                && ui
                    .button("Review styles")
                    .on_hover_text(
                        "Apply styles to the editable SRT or use Export → ASS for a styled copy.",
                    )
                    .clicked()
            {
                self.pause();
                if let Err(e) = self.review_speakers() {
                    *status = e;
                }
            }
        });
    }

    fn sdh_detect(&mut self, ui: &mut Ui, main: bool, i: usize, status: &mut String) {
        let mut enabled = self.is_sdh(main);
        if ui
            .checkbox(
                &mut enabled,
                if main {
                    "Editable SDH / CC"
                } else {
                    "Reference SDH / CC"
                },
            )
            .changed()
        {
            self.set_sdh_track(main, enabled);
        }
        let track = self.sdh.track(main);
        let a = track[i];
        let descriptions = track.iter().filter(|a| a.kind() == Kind::Sound).count();
        let music = track.iter().filter(|a| a.kind() == Kind::Music).count();
        let mut correction = a.correction;
        let mut next = None;
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!(
                "{} #{}",
                if main { "Editable" } else { "Reference" },
                i + 1
            ));
            egui::ComboBox::from_id_salt("cue-kind")
                .selected_text(kind_name(a.kind()))
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut correction,
                        None,
                        format!("Auto · {}", kind_name(a.detected)),
                    );
                    for k in [Kind::Dialogue, Kind::Sound, Kind::Music] {
                        ui.selectable_value(&mut correction, Some(k), kind_name(k));
                    }
                });
            if ui
                .button("Reset cue")
                .on_hover_text("Restore the detected type and speaker")
                .clicked()
            {
                next = Some(i);
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("{descriptions} sounds · {music} music"));
            if ui
                .add_enabled(descriptions + music > 0, egui::Button::new("Next sound"))
                .clicked()
            {
                next = (1..=track.len())
                    .map(|n| (i + n) % track.len())
                    .find(|&j| track[j].kind() != Kind::Dialogue);
                if next == Some(i) {
                    next = None;
                }
            }
        });
        if correction != a.correction || next == Some(i) {
            let b = self.sdh.entry_mut(main, i);
            if next == Some(i) {
                b.correction = None;
                b.review_class = None;
                b.assignment = None;
            } else {
                b.correction = correction;
                b.review_class = None;
            }
            self.refresh_alignment();
            self.reveal = true;
        } else if let Some(j) = next {
            if let Err(e) = self.commit() {
                *status = e;
                return;
            }
            self.pause();
            self.grid.reset_gesture();
            if main {
                self.select(j);
                self.cue_seek();
            } else if let Some((_, track)) = &self.reference {
                self.grid.other_selected = Some(j);
                self.session.play.position = track[j].start_ms;
                self.reveal = true;
            }
            self.session.media.seek();
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("Sound preview");
            for (value, label) in [
                (Sounds::Show, "Show"),
                (Sounds::Dim, "Dim"),
                (Sounds::Hide, "Hide"),
            ] {
                ui.selectable_value(&mut self.sdh.sounds, value, label);
            }
        });
        if self.session.dual_open && self.reference.is_some() {
            ui.checkbox(&mut self.sdh.dialogue_sync,"Use dialogue for Smart Sync")
                .on_hover_text("While SDH is open, exclude sound and music cues from automatic matching. Confirmed matches take priority.");
        }
    }
    fn sdh_cleanup(&mut self, ui: &mut Ui, status: &mut String) {
        ui.strong("Remove from the editable track");
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.sdh.remove_sound, "Sound effects");
            ui.checkbox(&mut self.sdh.remove_music, "Music");
            ui.checkbox(&mut self.sdh.remove_labels, "Speaker labels");
        });
        ui.horizontal_wrapped(|ui| {
            let can = self.sdh.remove_sound || self.sdh.remove_music || self.sdh.remove_labels;
            if ui
                .add_enabled(can, egui::Button::new("Review cleanup"))
                .clicked()
            {
                self.pause();
                if let Err(e) = self.review_sdh() {
                    *status = e;
                }
            }
            ui.weak("Check each change before applying.");
        });
    }

    pub(in crate::editor_ui) fn sdh_panel(&mut self, ui: &mut Ui, status: &mut String) {
        let (main, i) = self.sdh_selection();
        if self.sdh.tab != Tab::Transfer {
            self.sdh.transfer.plan = None;
        }
        ui.spacing_mut().interact_size.y = 26.;
        ui.spacing_mut().button_padding = vec2(6., 3.);
        let width = ui.available_width();
        egui::ScrollArea::vertical()
            .id_salt("sdh-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = if width < 420. { 2. } else { 6. };
                    if width > 310. {
                        ui.heading("SDH");
                        ui.separator();
                    }
                    for (value, label) in [
                        (Tab::Detect, "Detect"),
                        (Tab::Speakers, "Speakers"),
                        (Tab::Cleanup, "Cleanup"),
                        (Tab::Transfer, "Transfer"),
                    ] {
                        let r = ui.selectable_value(&mut self.sdh.tab, value, label);
                        if self.sdh.tab == value {
                            let rect = r.rect;
                            ui.painter().hline(
                                rect.x_range(),
                                rect.bottom(),
                                Stroke::new(2., theme::accent(ui.visuals().dark_mode)),
                            );
                        }
                    }
                    if self.sdh.tab == Tab::Speakers
                        && ui
                            .button(if width > 420. { "+ Add speaker" } else { "+" })
                            .on_hover_text("Create a speaker and assign to the selected cue")
                            .clicked()
                    {
                        let id = self.sdh.add(None, (None, None));
                        self.set_speaker(main, i, Some(id));
                        self.sdh.new_speaker = true;
                    }
                });
                ui.separator();
                match self.sdh.tab {
                    Tab::Speakers => self.sdh_speakers(ui, main, i, status),
                    Tab::Detect => self.sdh_detect(ui, main, i, status),
                    Tab::Cleanup => self.sdh_cleanup(ui, status),
                    Tab::Transfer => self.transfer_panel(ui, status),
                }
            });
    }
}
