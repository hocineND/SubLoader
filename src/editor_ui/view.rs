use super::{reference_at, Action, Editor};
use crate::{
    icons::{self, Icon},
    language, language_ui, subtitle_display,
    subtitle_text::format_time,
    theme,
};
use eframe::egui::{self, vec2, Align, Align2, FontId, Layout, RichText, ScrollArea, Ui};

impl Editor {
    pub(crate) fn show(&mut self, ui: &mut Ui, library: bool, status: &mut String) -> Action {
        let compact = ui.available_width() < 720.;
        let mut action = Action::Stay;
        let mut back = false;
        let mut save = false;
        let narrow = ui.available_width() < 640.;
        let height = theme::height(ui).max(38.);
        ui.horizontal(|ui| {
            let destination = if library { "Library" } else { "Tools" };
            back = icons::action(
                ui,
                Icon::ChevronLeft,
                (!narrow).then_some(destination),
                &format!("Return to {destination}"),
                height,
                true,
            )
            .clicked();
            if !narrow {
                ui.separator();
            }
            let space = if narrow {
                0.
            } else if ui.available_width() > 700. {
                405.
            } else {
                348.
            };
            let size = vec2((ui.available_width() - space).max(52.), 0.);
            ui.allocate_ui_with_layout(size, Layout::top_down(Align::Min), |ui| {
                ui.set_width(size.x);
                ui.add(
                    egui::Label::new(
                        RichText::new(&self.title)
                            .size(if compact { 18. } else { 23. })
                            .strong(),
                    )
                    .truncate(),
                )
                .on_hover_text(&self.title);
                ui.horizontal(|ui| {
                    if !self.language.is_empty() {
                        language_ui::badge(ui, &self.language, 22.);
                    }
                    let mut parts = Vec::new();
                    if !narrow && !self.language.is_empty() {
                        parts.push(language::name(&self.language));
                    }
                    if !self.release.is_empty() {
                        parts.push(&self.release);
                    }
                    parts.push("SRT");
                    let text = parts.join("  ·  ");
                    ui.add(egui::Label::new(RichText::new(&text).weak()).truncate())
                        .on_hover_text(text);
                });
            });
            if !narrow {
                self.actions(ui, &mut save);
            }
        });
        if narrow {
            ui.horizontal_wrapped(|ui| self.actions(ui, &mut save));
        }
        if !self.confirm_leave {
            save |= ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S));
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) {
                self.list_open = true;
                ui.memory_mut(|m| m.request_focus(egui::Id::new("editor-find")));
            }
        }
        if !status.is_empty() {
            ui.horizontal(|ui| {
                if icons::action(ui, Icon::Dismiss, None, "Dismiss message", height, true).clicked()
                {
                    status.clear();
                }
                ui.add(egui::Label::new(status.as_str()).truncate())
                    .on_hover_text(status.as_str());
            });
        }
        ui.separator();
        if compact {
            if self.list_open {
                if icons::action(
                    ui,
                    Icon::ChevronLeft,
                    Some("Current cue"),
                    "Return to the current cue",
                    height,
                    true,
                )
                .clicked()
                {
                    self.list_open = false;
                }
                self.list(ui);
            } else {
                ScrollArea::vertical()
                    .id_salt("cue-card")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if self.selected > 0 && self.row(ui, self.selected - 1, height) {
                            self.go_to(self.selected - 1);
                        }
                        self.details(ui, true);
                        if self.selected + 1 < self.cues.len()
                            && self.row(ui, self.selected + 1, height)
                        {
                            self.go_to(self.selected + 1);
                        }
                    });
            }
        } else {
            let area = ui.available_size();
            let left = area.x * 0.53;
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    vec2(left, area.y),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(left);
                        self.list(ui);
                    },
                );
                ui.separator();
                ui.allocate_ui_with_layout(
                    ui.available_size(),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ScrollArea::vertical()
                            .id_salt("cue-detail")
                            .auto_shrink([false, false])
                            .show(ui, |ui| self.details(ui, false));
                    },
                );
            });
        }
        if back {
            if self.has_edits() {
                self.confirm_leave = true;
            } else {
                action = Action::Leave;
            }
        } else if save {
            action = Action::Save { leave: false };
        }
        if self.confirm_leave {
            let dialog = egui::Modal::new(egui::Id::new("editor-leave")).show(ui.ctx(), |ui| {
                ui.set_max_width(320.);
                ui.heading("Unsaved subtitle edits");
                ui.label("Save a new copy before leaving?");
                ui.horizontal_wrapped(|ui| {
                    if icons::primary(ui, Icon::Save, "Save a copy", true, 0.).clicked() {
                        action = Action::Save { leave: true };
                        ui.close();
                    }
                    if ui.button("Keep editing").clicked() {
                        ui.close();
                    }
                    if ui.button("Discard changes").clicked() {
                        action = Action::Leave;
                        ui.close();
                    }
                });
            });
            if dialog.should_close() {
                self.confirm_leave = false;
            }
        }
        action
    }

    fn actions(&mut self, ui: &mut Ui, save: &mut bool) {
        let size = theme::height(ui).max(42.);
        if self.has_edits() && ui.available_width() >= 390. {
            ui.colored_label(ui.visuals().warn_fg_color, "Unsaved changes");
        } else if self.has_edits() {
            ui.colored_label(ui.visuals().warn_fg_color, "Unsaved");
        }
        if ui
            .add_enabled(
                self.dirty || !self.undo.is_empty(),
                egui::Button::new("Undo").min_size(vec2(size, 0.)),
            )
            .clicked()
        {
            self.undo();
        }
        if ui
            .add_enabled(
                !self.dirty && !self.redo.is_empty(),
                egui::Button::new("Redo").min_size(vec2(size, 0.)),
            )
            .clicked()
        {
            self.redo();
        }
        *save = icons::primary(ui, Icon::Save, "Save a copy", true, 0.).clicked();
    }

    fn list(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            let find = ui.add(
                egui::TextEdit::singleline(&mut self.filter)
                    .id(egui::Id::new("editor-find"))
                    .hint_text("Find in subtitles")
                    .desired_width((ui.available_width() - 155.).max(95.)),
            );
            icons::named(ui, &find, "Find in subtitles");
            let previous = self.edits_only;
            egui::ComboBox::from_id_salt("cue-filter")
                .selected_text(if self.edits_only {
                    "Edited cues"
                } else {
                    "All cues"
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.edits_only, false, "All cues");
                    ui.selectable_value(&mut self.edits_only, true, "Edited cues");
                })
                .response
                .on_hover_text("Filter cues");
            if find.changed() || self.edits_only != previous {
                self.refresh_matches();
            }
        });
        if self.matches.is_empty() {
            ui.weak("No matching cues.");
            if ui.button("Clear filters").clicked() {
                self.filter.clear();
                self.edits_only = false;
                self.refresh_matches();
            }
            return;
        }
        let h = theme::height(ui).max(42.);
        let mut scroll = ScrollArea::vertical()
            .id_salt("cue-list")
            .auto_shrink([false, false]);
        if std::mem::take(&mut self.reveal) {
            let index = self.matches.binary_search(&self.selected).unwrap_or(0);
            let y = (h + ui.spacing().item_spacing.y) * (index as f32 + 0.5)
                - ui.available_height() / 2.;
            scroll = scroll.vertical_scroll_offset(y.max(0.));
        }
        let mut target = None;
        scroll.show_rows(ui, h, self.matches.len(), |ui, range| {
            for n in range {
                let i = self.matches[n];
                if self.row(ui, i, h) {
                    target = Some(i);
                }
            }
        });
        if let Some(i) = target {
            self.go_to(i);
            self.reveal = false;
        }
    }

    fn row(&self, ui: &mut Ui, i: usize, height: f32) -> bool {
        let cue = &self.cues[i];
        let selected = self.selected == i;
        let raw = if selected {
            &self.draft.text
        } else {
            &cue.text
        };
        let stamp = if selected {
            self.draft.start.clone()
        } else {
            format_time(cue.start_ms)
        };
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), height), egui::Sense::click());
        let accent = theme::accent(ui.visuals().dark_mode);
        let painter = ui.painter();
        if selected {
            painter.rect_filled(rect, 6, ui.visuals().selection.bg_fill);
            painter.rect_filled(
                egui::Rect::from_min_size(rect.min, vec2(4., height)),
                3,
                accent,
            );
        } else if response.hovered() {
            painter.rect_filled(rect, 6, ui.visuals().widgets.hovered.weak_bg_fill);
        } else {
            painter.hline(
                rect.x_range(),
                rect.bottom(),
                ui.visuals().widgets.noninteractive.bg_stroke,
            );
        }
        let edited = cue != &self.baseline[i] || (selected && self.dirty);
        let secondary = if edited {
            accent
        } else {
            theme::secondary(ui.visuals().dark_mode)
        };
        let left = rect.left_center();
        let number = if edited {
            format!("{}*", i + 1)
        } else {
            (i + 1).to_string()
        };
        painter.text(
            left + vec2(10., 0.),
            Align2::LEFT_CENTER,
            number,
            FontId::proportional(13.),
            secondary,
        );
        let mut offset = 60.;
        if rect.width() > 325. {
            painter
                .with_clip_rect(
                    rect.intersect(egui::Rect::from_min_size(rect.min, vec2(162., height))),
                )
                .text(
                    left + vec2(offset, 0.),
                    Align2::LEFT_CENTER,
                    &stamp,
                    FontId::monospace(13.),
                    secondary,
                );
            offset = 170.;
        }
        let clip = egui::Rect::from_min_max(rect.min + vec2(offset, 0.), rect.max - vec2(8., 0.));
        let text = raw
            .chars()
            .take(240)
            .collect::<String>()
            .replace(['\r', '\n'], " ");
        if subtitle_display::needs_rtl(&text) {
            let mut line =
                ui.new_child(egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(
                    clip.left_center() - vec2(0., 12.),
                    vec2(clip.width(), 24.),
                )));
            line.shrink_clip_rect(line.max_rect());
            subtitle_display::show(&mut line, &text, false);
        } else {
            painter.with_clip_rect(clip).text(
                clip.left_center(),
                Align2::LEFT_CENTER,
                &text,
                FontId::proportional(15.),
                ui.visuals().text_color(),
            );
        }
        icons::focus(ui, &response);
        let label = format!(
            "Cue {} · {} to {} · {}",
            i + 1,
            stamp,
            format_time(cue.end_ms),
            raw
        );
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, &label)
        });
        response.clicked()
    }

    fn details(&mut self, ui: &mut Ui, compact: bool) {
        let size = theme::height(ui).max(40.);
        ui.horizontal_wrapped(|ui| {
            ui.heading(format!("Cue {}", self.selected + 1));
            ui.weak(format!("of {}", self.cues.len()));
            if compact
                && icons::action(ui, Icon::List, None, "Find in cue list", size, true).clicked()
            {
                self.list_open = true;
                self.reveal = true;
            }
            if icons::action(
                ui,
                Icon::ChevronLeft,
                None,
                "Previous cue",
                size,
                self.selected > 0,
            )
            .clicked()
            {
                self.go_to(self.selected - 1);
            }
            if icons::action(
                ui,
                Icon::ChevronRight,
                None,
                "Next cue",
                size,
                self.selected + 1 < self.cues.len(),
            )
            .clicked()
            {
                self.go_to(self.selected + 1);
            }
        });
        let mut edited = false;
        // Bound egui's retained text state and prevent Ctrl+Z from inserting
        // another cue's contents after a selection change or file handoff.
        let field_id = |name| egui::Id::new(("editor-field", name));
        if std::mem::take(&mut self.reset_fields) {
            for name in ["Start", "End", "Text"] {
                egui::TextEdit::store_state(ui.ctx(), field_id(name), Default::default());
            }
        }
        ui.scope(|ui| {
            ui.columns(2, |columns| {
                for (col, (label, value)) in columns.iter_mut().zip([
                    ("Start", &mut self.draft.start),
                    ("End", &mut self.draft.end),
                ]) {
                    let name = col.label(label);
                    edited |= col
                        .add(
                            egui::TextEdit::singleline(value)
                                .id(field_id(label))
                                .font(FontId::monospace(14.))
                                .char_limit(30)
                                .desired_width(f32::INFINITY),
                        )
                        .labelled_by(name.id)
                        .changed();
                }
            });
            if let (Ok(start), Ok(end)) = (
                crate::subtitle_text::timestamp(self.draft.start.trim()),
                crate::subtitle_text::timestamp(self.draft.end.trim()),
            ) {
                if end > start {
                    ui.weak(format!("Duration {:.2} s", (end - start) as f64 / 1000.));
                }
            }
            ui.add_space(6.);
            ui.horizontal(|ui| {
                if self.language.is_empty() {
                    ui.strong("Cue text");
                } else {
                    language_ui::badge(ui, &self.language, 26.);
                    ui.strong(language::name(&self.language));
                }
            });
            let rtl = subtitle_display::needs_rtl(&self.draft.text);
            let edit = ui.add(
                egui::TextEdit::multiline(&mut self.draft.text)
                    .id(field_id("Text"))
                    .char_limit(64 * 1024 + 1)
                    .font(FontId::proportional(19.))
                    .horizontal_align(if rtl { Align::Max } else { Align::Min })
                    .desired_rows(if compact { 3 } else { 4 })
                    .desired_width(f32::INFINITY)
                    .margin(egui::Margin::same(9)),
            );
            icons::named(ui, &edit, "Cue text");
            edited |= edit.changed();
            if rtl {
                ui.weak("Reading preview");
                subtitle_display::show(ui, &self.draft.text, false);
            }
        });
        if edited {
            self.dirty = self.proposal().as_ref() != Ok(&self.cues[self.selected]);
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(self.dirty, egui::Button::new("Apply"))
                .clicked()
            {
                let _ = self.commit();
            }
            if ui
                .add_enabled(
                    self.dirty || self.cues[self.selected] != self.baseline[self.selected],
                    egui::Button::new("Revert cue"),
                )
                .clicked()
            {
                self.revert();
            }
        });
        let cue = match self.proposal() {
            Ok(c) => c,
            Err(error) => {
                ui.colored_label(ui.visuals().error_fg_color, error);
                return;
            }
        };
        let overlap = self.cues.iter().enumerate().find(|(i, c)| {
            *i != self.selected && c.start_ms < cue.end_ms && cue.start_ms < c.end_ms
        });
        if let Some((i, _)) = overlap {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                format!("Overlaps cue {}", i + 1),
            );
        } else if !compact {
            ui.weak("No overlap for this cue");
        }
        if let Some((lang, track)) = &self.reference {
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                if !lang.is_empty() {
                    language_ui::badge(ui, lang, 26.);
                    ui.strong(language::name(lang));
                }
                ui.weak("Reference · read-only");
            });
            if let Some(text) = reference_at(track, &cue) {
                subtitle_display::show(ui, text, false);
            } else {
                ui.weak("No matching line");
            }
        }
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
                    editor.show(ui, true, &mut String::new());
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
                editor.show(ui, true, &mut String::new());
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
