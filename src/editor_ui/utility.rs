//! Diagnostics inspect the current editable working copy, including a valid
//! draft. Neither operation reads or writes the original file.
use super::{session::Proposal, Editor};
use crate::{
    subtitle_ops,
    subtitle_text::write_srt,
    subtitle_validate::{self, Report, Severity},
};
use eframe::egui;
use std::sync::{Arc, OnceLock};

type Results = Arc<OnceLock<Report>>;

impl Editor {
    // The generation changes on selection, commit, undo, redo and document
    // replacement. An uncommitted draft also needs to invalidate this cache.
    fn working_report(&self, ctx: &egui::Context) -> Result<Results, String> {
        if !self.loaded() {
            return Err("Open a subtitle first.".into());
        }
        let draft = self
            .dirty
            .then_some((&self.draft.start, &self.draft.end, &self.draft.text));
        let key = egui::Id::new((self.session.generation, draft));
        let slot = egui::Id::new("editor-working-report");
        if let Some((id, report)) = ctx.data(|d| d.get_temp::<(egui::Id, Results)>(slot)) {
            if id == key {
                return Ok(report);
            }
        }

        let proposal = self.dirty.then(|| self.proposal()).transpose()?;
        let mut cues = self.cues.clone();
        if let Some(c) = proposal {
            cues[self.selected] = c;
        }
        let results = Results::default();
        let target = results.clone();
        let check = move || {
            let _ = target.set(subtitle_validate::validate(&write_srt(&cues)));
        };
        if self.cues.len() > 1000 || self.bytes > 256 * 1024 {
            let wake = ctx.clone();
            std::thread::Builder::new()
                .name("subtitle-check".into())
                .spawn(move || {
                    check();
                    wake.request_repaint();
                })
                .map_err(|e| format!("Could not start validation. {e}"))?;
        } else {
            check();
        }
        // Keep only the most recent report. A worker for an earlier document
        // can finish its own snapshot but cannot replace the current one.
        ctx.data_mut(|d| d.insert_temp(slot, (key, results.clone())));
        Ok(results)
    }

    fn show_finding(&mut self, index: usize) -> Result<(), String> {
        if index >= self.cues.len() {
            return Err("This cue is no longer available.".into());
        }
        self.pause();
        // Keep an incomplete draft intact when navigating back to fix it.
        if index != self.selected {
            self.commit()?;
            self.select(index);
        }
        if self.matches.binary_search(&index).is_err() {
            self.filter.clear();
            self.edits_only = false;
            self.refresh_matches();
        }
        self.grid.cancel_gesture();
        self.grid.other_selected = None;
        self.session.focus_find = false;
        self.session.detail = true;
        self.session.hide_text = false;
        self.list_open = false;
        self.reveal = true;
        self.cue_seek();
        if self.dirty {
            if let Ok(draft) = self.proposal() {
                self.session.play.position = draft.start_ms;
            }
        }
        self.session.media.seek();
        Ok(())
    }

    pub(super) fn validation_panel(&mut self, ui: &mut egui::Ui, status: &mut String) {
        let snapshot = match self.working_report(ui.ctx()) {
            Ok(snapshot) => snapshot,
            Err(error) => {
                ui.colored_label(ui.visuals().error_fg_color, &error);
                if self.loaded()
                    && ui
                        .button(format!("Return to cue {}", self.selected + 1))
                        .clicked()
                {
                    let _ = self.show_finding(self.selected);
                    *status = error;
                    self.session.validating = false;
                }
                return;
            }
        };
        let Some(report) = snapshot.get() else {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Checking the editable track…");
            });
            return;
        };
        ui.horizontal_wrapped(|ui| {
            let f = &mut self.session.finding_filter;
            ui.selectable_value(f, 0, format!("All {}", report.errors + report.warnings));
            ui.selectable_value(f, 1, format!("Errors {}", report.errors));
            ui.selectable_value(f, 2, format!("Warnings {}", report.warnings));
            ui.selectable_value(f, 3, "Reading speed");
        });
        if report.issues.is_empty() {
            ui.weak("No issues found in the editable track.");
            return;
        }
        let issues: Vec<_> = report
            .issues
            .iter()
            .filter(|i| match self.session.finding_filter {
                1 => matches!(i.severity, Severity::Error),
                2 => matches!(i.severity, Severity::Warning),
                3 => i.message.contains("characters per second"),
                _ => true,
            })
            .collect();
        if issues.is_empty() {
            ui.weak("No findings in this filter.");
        }
        if report.errors + report.warnings > report.issues.len() {
            ui.label(format!(
                "Showing the first {} findings. The totals include all findings.",
                report.issues.len()
            ));
        }
        let h = ui.spacing().interact_size.y.max(30.);
        let mut chosen = None;
        egui::ScrollArea::vertical()
            .id_salt(("cue-findings", self.session.finding_filter))
            .max_height(ui.available_height().max(30.))
            .show_rows(ui, h, issues.len(), |ui, rows| {
                for n in rows {
                    let issue = issues[n];
                    let (severity, color) = match issue.severity {
                        Severity::Error => ("Error", ui.visuals().error_fg_color),
                        Severity::Warning => ("Warning", ui.visuals().warn_fg_color),
                    };
                    let label = format!("Cue {} · {severity} · {}", issue.cue, issue.message);
                    let response = ui.add_sized(
                        [ui.available_width(), h],
                        egui::Button::new(egui::RichText::new(&label).color(color)).truncate(),
                    );
                    if response
                        .on_hover_text(format!("{label}\nWorking SRT line {}", issue.line))
                        .clicked()
                    {
                        chosen = Some(issue);
                    }
                }
            });
        if let Some(issue) = chosen {
            if let Some(index) = issue.cue.checked_sub(1) {
                *status = self
                    .show_finding(index)
                    .err()
                    .unwrap_or_else(|| format!("Cue {} · {}", issue.cue, issue.message));
                if ui.ctx().content_rect().height() < 420. {
                    self.session.validating = false;
                }
            }
        }
    }

    /// The explicit offset-only variant can omit cues ending at or before
    /// zero. Normal manual timing and Smart Sync remain non-destructive.
    pub(super) fn clip_shift(&mut self) -> Result<(), String> {
        if !self.loaded() {
            return Err("Open a subtitle first.".into());
        }
        if self.session.pending.is_some() || self.session.proposal.is_some() {
            return Err("Finish the current preview first.".into());
        }
        let offset = self.session.shift;
        if offset == 0 {
            return Err("Enter a nonzero delay in milliseconds.".into());
        }
        self.commit()?;
        let output = subtitle_ops::shift(&self.cues, offset)?;
        if output
            .iter()
            .any(|c| c.end_ms >= 3_600_000_000 || c.start_ms >= c.end_ms)
        {
            return Err(
                "This delay creates an unsupported timestamp. Choose a smaller delay.".into(),
            );
        }
        let removed = self.cues.len() - output.len();
        if removed > 0 && (!self.links.is_empty() || !self.session.pins.trim().is_empty()) {
            return Err("Clipping would renumber matched cues. Reduce the delay or clear matches and cue pairs first.".into());
        }
        let clipped = self
            .cues
            .iter()
            .filter(|c| {
                offset < 0 && c.start_ms < offset.unsigned_abs() && c.end_ms > offset.unsigned_abs()
            })
            .count();
        let mut summary = format!("Delay only {offset:+} ms · {clipped} clipped starts");
        if removed > 0 {
            // Review rows are compared by output position. Name the original
            // cues that are actually disappearing, even with overlapping speech.
            let labels = self
                .cues
                .iter()
                .enumerate()
                .filter(|(_, c)| c.end_ms <= offset.unsigned_abs())
                .take(8)
                .map(|(i, _)| format!("#{}", i + 1))
                .collect::<Vec<_>>();
            summary += &format!(" · Omit {}", labels.join(", "));
            if removed > labels.len() {
                summary += &format!(" and {} more", removed - labels.len());
            }
        }
        let mut proposal = Proposal::new(&self.cues, output, summary)?;
        proposal.timing = true;
        self.session.proposal = Some(proposal);
        self.pause();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests_for_studio;
    use super::*;

    #[test]
    fn clipped_shift_is_previewed_before_removal_and_can_be_undone() {
        let mut e = tests_for_studio();
        let original = e.cues.clone();
        e.session.shift = -2200;
        e.session.factor = "1.25".into(); // The clipping operation is delay only.
        e.session.play.playing = true;
        e.clip_shift().unwrap();
        assert_eq!(e.cues, original);
        assert!(!e.session.play.playing);
        let preview = e.session.proposal.as_ref().unwrap();
        assert_eq!(preview.removed, 1);
        assert!(preview.summary.contains("Omit #1"));
        assert_eq!(preview.cues[0].text, original[1].text);
        assert_eq!((preview.cues[0].start_ms, preview.cues[0].end_ms), (0, 800));
        assert!(e.clip_shift().is_err()); // Never replace an open proposal.
        e.apply_proposal().unwrap();
        assert_eq!(e.cues.len(), 1);
        e.undo();
        assert_eq!(e.cues, original);
        e.redo();
        assert_eq!(e.cues[0].text, original[1].text);
    }

    #[test]
    fn no_shift_can_disconnect_or_renumber_confirmed_matches() {
        let mut e = tests_for_studio();
        let reference = e.cues.clone();
        e.set_reference(Some(("AR".into(), reference.clone())));
        e.link(vec![1], vec![1]).unwrap();
        let links = e.links.clone();
        e.session.shift = -1000;
        assert!(e.clip_shift().is_err());
        assert!(e.session.proposal.is_none());
        e.session.shift = -350;
        e.clip_shift().unwrap();
        e.apply_proposal().unwrap();
        assert_eq!((e.cues[0].start_ms, e.cues[0].end_ms), (0, 650));
        assert_eq!(e.links, links);
        assert_eq!(e.reference.as_ref().unwrap().1, reference);
        e.undo();
        assert_eq!(e.cues, reference);
        assert_eq!(e.links, links);
        e.unlink(true, 1).unwrap();
        e.session.pins = "2=2".into();
        e.session.shift = -1000;
        assert!(e.clip_shift().is_err());
        assert!(e.session.proposal.is_none());
    }

    #[test]
    fn impossible_delays_or_invalid_drafts_leave_the_preview_empty() {
        let mut e = tests_for_studio();
        for shift in [0, -3000, i64::MIN, i64::MAX, 3_600_000_000 - 3000] {
            e.session.shift = shift;
            assert!(e.clip_shift().is_err());
            assert!(e.session.proposal.is_none());
        }
        e.session.shift = 200;
        e.draft.text.clear();
        e.dirty = true;
        assert!(e.clip_shift().is_err());
        assert!(e.session.proposal.is_none());
        e.draft.text = "Hallo".into();
        e.clip_shift().unwrap();
        let preview = e.session.proposal.as_ref().unwrap();
        assert_eq!(preview.cues[0].start_ms, 200);
        assert_eq!(preview.cues[0].text, "Hallo");
        assert_eq!(e.cues[0].start_ms, 0);
    }

    #[test]
    fn validation_includes_the_draft_without_recording_an_edit() {
        let mut e = tests_for_studio();
        let ctx = egui::Context::default();
        let original = e.cues.clone();
        let initial = e.working_report(&ctx).unwrap();
        assert_eq!(initial.get().unwrap().warnings, 0);
        assert!(Arc::ptr_eq(&initial, &e.working_report(&ctx).unwrap()));
        e.draft.end = "00:00:02,200".into();
        e.dirty = true;
        let modified = e.working_report(&ctx).unwrap();
        assert!(modified
            .get()
            .unwrap()
            .issues
            .iter()
            .any(|issue| issue.cue == 2 && issue.message.contains("Overlaps")));
        assert_eq!(e.cues, original);
        assert!(e.undo.is_empty());
        e.draft.end.clear();
        assert!(e.working_report(&ctx).is_err());
        e.show_finding(0).unwrap();
        assert!(e.draft.end.is_empty() && e.dirty);
        e.draft.end = "00:00:01,100".into();
        assert_eq!(e.working_report(&ctx).unwrap().get().unwrap().warnings, 0);
    }

    #[test]
    fn click_a_warning_in_the_editor_to_reveal_and_seek_a_filtered_cue() {
        use super::super::session::Tray;
        let mut e = tests_for_studio();
        e.cues[1].end_ms = 2100;
        e.session.tray = Tray::Validate;
        e.filter = "Alpha".into();
        e.refresh_matches();
        let ctx = egui::Context::default();
        crate::theme::apply_theme(&ctx, false, false, true);
        ctx.enable_accesskit();
        let mut status = String::new();
        let mut frame = |editor: &mut Editor, events| {
            ctx.run_ui(
                egui::RawInput {
                    events,
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(540., 690.),
                    )),
                    ..Default::default()
                },
                |ui| {
                    editor.show(ui, false, &mut status, &Default::default());
                },
            )
        };
        let _ = frame(&mut e, vec![]);
        let _ = frame(&mut e, vec![]);
        let tree = frame(&mut e, vec![])
            .platform_output
            .accesskit_update
            .unwrap();
        let rect = tree
            .nodes
            .iter()
            .find(|(_, n)| n.label().is_some_and(|s| s.starts_with("Cue 2 · Warning")))
            .and_then(|(_, n)| n.bounds())
            .expect("Missing cue warning");
        let pos = egui::pos2(
            (rect.x0 + rect.x1) as f32 / 2.,
            (rect.y0 + rect.y1) as f32 / 2.,
        );
        for pressed in [true, false] {
            let _ = frame(
                &mut e,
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
        assert!(e.session.tray == Tray::Closed);
        assert!(e.session.validating);
        assert!(status.starts_with("Cue 2"));
        assert_eq!(e.selected, 1);
        assert_eq!(e.session.play.position, 2000);
        assert!(e.filter.is_empty() && !e.session.play.playing);
        assert!(e.show_finding(100).is_err());
    }
}
