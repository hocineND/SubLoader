//! Export-only timing experiments on an immutable snapshot of the editor.
//! The background worker never has a write path into the editor or its files.
use super::{save_new, Preview, Tools};
use crate::{
    bilingual::{self, ResultSet},
    icons::{self, Icon},
    subtitle_text::{format_time, write_srt, Cue},
    time_fit,
};
use eframe::egui;
use std::{
    path::Path,
    sync::{mpsc, Arc},
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Method {
    Auto,
    Manual,
    Pair,
}
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Settings {
    reference_b: bool,
    method: Method,
    shift: bool,
    speed: bool,
    cuts: bool,
    match_endings: bool,
    ai: bool,
    factor: String,
    offset: String,
    pins: String,
    dual: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            reference_b: false,
            method: Method::Auto,
            shift: true,
            speed: true,
            cuts: false,
            match_endings: true,
            ai: false,
            factor: "1".into(),
            offset: "0".into(),
            pins: String::new(),
            dual: false,
        }
    }
}

#[derive(Default)]
pub(super) struct Panel {
    same_language: bool,
    settings: Settings,
    // Always stored as [locked reference, editable working copy].
    tracks: Option<Arc<[Vec<Cue>; 2]>>,
    labels: [String; 2],
    exported: Option<String>,
    numbers: [usize; 2],
    rows: Vec<(String, String, String, bool)>,
    review_only: bool,
    page: usize,
    pin_error: String,
    estimate: Option<(f64, f64)>,
}
pub(super) struct Inspection {
    result: Result<ResultSet, String>,
}
impl Settings {
    fn ordered<'a>(&self, tracks: &'a [Vec<Cue>; 2]) -> [&'a [Cue]; 2] {
        let i = usize::from(self.reference_b);
        [&tracks[i], &tracks[1 - i]]
    }
    fn inspect(&self, tracks: &[Vec<Cue>; 2]) -> Inspection {
        let [reference, source] = self.ordered(tracks);
        Inspection {
            result: self.preview(reference, source),
        }
    }
    fn preview(&self, reference: &[Cue], source: &[Cue]) -> Result<ResultSet, String> {
        let mode = match self.method {
            Method::Pair => return bilingual::align(reference, source, &self.pins, self.dual),
            Method::Manual => "combined",
            Method::Auto if self.cuts => "adaptive",
            Method::Auto => match (self.shift, self.speed) {
                (true, true) => "auto",
                (true, false) => "auto_offset",
                (false, true) => "auto_speed",
                _ => return Err("Select offset, speed or both.".into()),
            },
        };
        let correction = time_fit::cascade(
            reference,
            source,
            mode,
            &self.pins,
            &self.factor,
            &self.offset,
            self.ai,
            self.match_endings,
        )?;
        let mut rows = Vec::with_capacity(source.len());
        let mut review = 0;
        for (j, c) in correction.cues.iter().enumerate() {
            let next = reference.partition_point(|r| r.start_ms < c.start_ms);
            let i = if next == reference.len()
                || (next > 0
                    && c.start_ms - reference[next - 1].start_ms
                        <= reference[next].start_ms - c.start_ms)
            {
                next - 1
            } else {
                next
            };
            let r = &reference[i];
            let cut = correction.cut_indices.contains(&j);
            let flag = cut
                || c.start_ms.abs_diff(r.start_ms) > 500
                || (j > 0 && c.start_ms < correction.cues[j - 1].end_ms);
            if flag {
                review += 1
            }
            let label = format!(
                "{}Ref #{} at {} · #{}   {} → {}",
                if cut { "Possible cut · " } else { "" },
                i + 1,
                format_time(r.start_ms),
                j + 1,
                format_time(source[j].start_ms),
                format_time(c.start_ms)
            );
            // Many source cues may share the same nearest reference line.
            rows.push((label, short(&r.text), short(&c.text), flag));
        }
        let output = if self.dual {
            crate::subtitle_ops::merge_tracks(reference, &correction.cues)?.cues
        } else {
            correction.cues
        };
        let estimate = (self.method == Method::Auto && !self.cuts)
            .then_some((correction.factor, correction.offset));
        Ok(ResultSet{rows,output,estimate,note:format!("{} · {review} to review. Showing the nearest reference starts. Check possible cuts, gaps over 500 ms and overlapping lines.",correction.note)})
    }
}
fn short(s: &str) -> String {
    match s.char_indices().nth(320) {
        Some((n, _)) => format!("{}…", &s[..n]),
        None => s.into(),
    }
}
impl Panel {
    pub fn reset(&mut self) {
        *self = Self::default();
    }
    fn clear_results(&mut self) {
        self.exported = None;
        self.rows.clear();
        self.estimate = None;
        self.page = 0;
        self.review_only = false;
    }
    fn clear_pins(&mut self) {
        self.settings.ai = false;
        self.settings.pins.clear();
        self.numbers = [1, 1];
        self.pin_error.clear();
    }
    fn pin_picker(&mut self, ui: &mut egui::Ui) {
        let Some(tracks) = &self.tracks else {
            return;
        };
        let tracks = self.settings.ordered(tracks);
        if tracks.iter().any(|t| t.is_empty()) {
            return;
        }
        ui.collapsing("Find matching lines", |ui| {
            for (i, t) in tracks.iter().enumerate() {
                ui.horizontal_wrapped(|ui| {
                    let label = ui.label(if i == 0 { "Reference #" } else { "Other #" });
                    self.numbers[i] = self.numbers[i].clamp(1, t.len());
                    ui.add(egui::DragValue::new(&mut self.numbers[i]).range(1..=t.len()))
                        .labelled_by(label.id);
                    let c = &t[self.numbers[i] - 1];
                    ui.weak(format_time(c.start_ms));
                });
                crate::subtitle_display::show(ui, &short(&t[self.numbers[i] - 1].text), false);
            }
            if ui.button("Pin these lines").clicked() {
                let pair = format!("{}={}", self.numbers[0], self.numbers[1]);
                let pins = &mut self.settings.pins;
                let last = pins
                    .split(',')
                    .next_back()
                    .and_then(|s| s.split_once('='))
                    .and_then(|(a, b)| {
                        Some([
                            a.trim().parse::<usize>().ok()?,
                            b.trim().parse::<usize>().ok()?,
                        ])
                    });
                if pins.trim().is_empty() {
                    *pins = pair;
                    self.pin_error.clear();
                } else if last.is_some_and(|p| p[0] < self.numbers[0] && p[1] < self.numbers[1]) {
                    pins.push_str(", ");
                    pins.push_str(&pair);
                    self.pin_error.clear();
                } else {
                    self.pin_error =
                        "Select a later line in both tracks or edit the pairs above.".into();
                }
            }
            if !self.pin_error.is_empty() {
                ui.label(&self.pin_error);
            }
        });
    }
    fn options(&mut self, ui: &mut egui::Ui) {
        let s = &mut self.settings;
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut s.method, Method::Auto, "Automatic");
            ui.selectable_value(&mut s.method, Method::Manual, "Manual");
            ui.selectable_value(&mut s.method, Method::Pair, "Pair lines");
        });
        match s.method {
            Method::Auto => {
                ui.horizontal_wrapped(|ui| {
                    ui.add_enabled(!s.cuts, egui::Checkbox::new(&mut s.shift, "Detect offset"));
                    ui.add_enabled(!s.cuts, egui::Checkbox::new(&mut s.speed, "Detect speed"));
                    if ui.checkbox(&mut s.cuts, "Different cuts").changed() && s.cuts {
                        s.shift = true;
                        s.speed = true;
                    }
                });
                ui.weak(if s.cuts{"Leave pairs blank to detect jumps, or pin lines on both sides of edits. Timing changes gradually between pins."}
                    else{"Leave pairs blank for automatic matching. With both options, one pair sets the offset and two also set speed."});
                if s.pins.trim().is_empty() {
                    ui.checkbox(&mut s.match_endings, "Match recurring endings")
                        .on_hover_text("Adjust repeated small end-time differences on isolated lines with matching starts.");
                    ui.weak("If timing fails, check names, numbers and Arabic, German and English words.");
                    ui.checkbox(&mut s.ai, "Try local Qwen3 only if both checks fail");
                    if s.ai {
                        ui.weak("Optional · up to 96 lines per track go to local Ollama. Requires qwen3-embedding:0.6b. This may take a few minutes.");
                    }
                }
            }
            Method::Manual => {
                ui.horizontal_wrapped(|ui| {
                    let label = ui.label("Time factor");
                    ui.add(egui::TextEdit::singleline(&mut s.factor).desired_width(96.))
                        .labelled_by(label.id);
                });
                ui.horizontal_wrapped(|ui| {
                    let label = ui.label("Offset (ms)");
                    ui.add(egui::TextEdit::singleline(&mut s.offset).desired_width(90.))
                        .labelled_by(label.id);
                });
                ui.horizontal_wrapped(|ui| {
                    egui::ComboBox::from_id_salt("sync_fps")
                        .selected_text("FPS shortcut")
                        .show_ui(ui, |ui| {
                            for (label, k) in [
                                ("23.976 → 25", 960. / 1001.),
                                ("25 → 23.976", 1001. / 960.),
                                ("24 → 25", 0.96),
                                ("25 → 24", 25. / 24.),
                                ("23.976 → 24", 1000. / 1001.),
                                ("24 → 23.976", 1.001),
                                ("Reset factor", 1.),
                            ] {
                                if ui.button(label).clicked() {
                                    s.factor = k.to_string();
                                    ui.close();
                                }
                            }
                        });
                });
                ui.weak("New time = old time × factor + offset. Use 0.97 or 0,97. Negative offsets move lines earlier.");
            }
            Method::Pair => {
                ui.weak("Use reference intervals and join split lines. Check unmatched lines before saving.");
            }
        }
        if let Some((factor, offset)) = self.estimate {
            if s.method == Method::Auto && !s.cuts && ui.button("Fine-tune in Manual").clicked() {
                s.factor = factor.to_string();
                s.offset = (offset.round() as i64).to_string();
                s.method = Method::Manual;
            }
        }
        ui.checkbox(&mut s.dual, "Include reference text in SRT");
        if s.method != Method::Manual {
            let label = ui.label("Optional matching lines · reference=other");
            if ui
                .add(egui::TextEdit::singleline(&mut s.pins).hint_text("12=15, 30=34"))
                .labelled_by(label.id)
                .changed()
            {
                self.pin_error.clear();
            }
            self.pin_picker(ui);
        }
    }
    pub fn review(&mut self, ui: &mut egui::Ui) {
        if self.rows.is_empty() {
            return;
        }
        if ui.checkbox(&mut self.review_only, "Review only").changed() {
            self.page = 0;
        }
        let data = self
            .rows
            .iter()
            .filter(|r| !self.review_only || r.3)
            .collect::<Vec<_>>();
        let pages = data.len().div_ceil(25).max(1);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(self.page > 0, egui::Button::new("Previous"))
                .clicked()
            {
                self.page = self.page.saturating_sub(1);
            }
            ui.label(format!("Page {} / {pages}", self.page + 1));
            if ui
                .add_enabled(self.page + 1 < pages, egui::Button::new("Next"))
                .clicked()
            {
                self.page += 1;
            }
        });
        if data.is_empty() {
            ui.weak("No rows flagged.");
        }
        for (label, l, r, flag) in data.into_iter().skip(self.page * 25).take(25) {
            ui.strong(format!("{}{}", label, if *flag { " · Review" } else { "" }));
            for text in [l, r] {
                if !text.is_empty() {
                    crate::subtitle_display::show(ui, &short(text), false);
                }
            }
            ui.separator();
        }
    }
}
fn save_copy(path: &Path, rows: &[Cue]) -> Result<(), String> {
    if path
        .extension()
        .and_then(|e| e.to_str())
        .is_none_or(|e| !e.eq_ignore_ascii_case("srt"))
    {
        return Err("Choose an SRT filename.".into());
    }
    if rows.is_empty() {
        return Err("Generate a preview before exporting.".into());
    }
    save_new(path, write_srt(rows).as_bytes()).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            "This file already exists. Choose a new filename.".into()
        } else {
            e.to_string()
        }
    })
}

impl Tools {
    fn capture_tracks(&mut self) -> Result<(), String> {
        if self.pending.is_some() {
            return Err("Finish the current task before inspecting timing.".into());
        }
        let (locked, reference) = self
            .editor
            .reference_snapshot()
            .ok_or("Add a reference from Dual first.")?;
        let (working, source) = self.editor.snapshot()?;
        if source.is_empty() || reference.is_empty() {
            return Err("Open two nonempty tracks first.".into());
        }
        let label = |name: &str, code: &str| {
            crate::language::code(code)
                .map_or_else(|| name.to_owned(), |lang| format!("{name} · {lang}"))
        };
        self.sync_panel.labels = [label("Reference", &locked), label("Editable", &working)];
        self.sync_panel.tracks = Some(Arc::new([reference, source]));
        self.sync_panel.numbers = [1, 1];
        self.clear_inspection();
        Ok(())
    }

    fn clear_inspection(&mut self) {
        self.sync_panel.clear_results();
        self.output.clear();
        self.status.clear();
    }

    fn inspect_options(&mut self, ui: &mut egui::Ui) {
        let p = &mut self.sync_panel;
        let old = (p.settings.clone(), p.same_language, self.sync_drift);
        ui.horizontal_wrapped(|ui| {
            ui.label("Use timing from");
            for (i, label) in p.labels.iter().enumerate() {
                ui.radio_value(&mut p.settings.reference_b, i == 1, label);
            }
        });
        if old.0.reference_b != p.settings.reference_b {
            p.clear_pins();
        }
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut p.same_language, false, "Any language");
            ui.selectable_value(&mut p.same_language, true, "Same language");
        });
        if p.same_language {
            ui.checkbox(&mut self.sync_drift, "Correct gradual timing drift");
            ui.weak("Matches unique dialogue shared by both tracks. Use at least six matching lines spanning 30 seconds, or two minutes for drift.");
        } else {
            p.options(ui);
        }
        if old.0 != p.settings || old.1 != p.same_language || old.2 != self.sync_drift {
            self.clear_inspection();
        }
    }

    fn start_inspection(&mut self, ctx: &egui::Context) -> Result<(), String> {
        if self.pending.is_some() {
            return Err("Wait for the current task to finish.".into());
        }
        let tracks = self
            .sync_panel
            .tracks
            .clone()
            .ok_or("Open both tracks first.")?;
        let settings = self.sync_panel.settings.clone();
        let same = self.sync_panel.same_language;
        let drift = self.sync_drift;
        self.clear_inspection();
        let (tx, rx) = mpsc::channel();
        let wake = ctx.clone();
        std::thread::Builder::new()
            .name("timing-preview".into())
            .spawn(move || {
                let result = if same {
                    let [r, s] = settings.ordered(&tracks);
                    crate::subtitle_sync::synchronize(s, r, drift)
                        .map(|(cues, estimate)| Preview::Synced(cues, estimate))
                } else {
                    Ok(Preview::Timing(Box::new(settings.inspect(&tracks))))
                };
                let _ = tx.send(result);
                wake.request_repaint();
            })
            .map_err(|e| format!("Could not start preview. {e}"))?;
        self.pending = Some(rx);
        Ok(())
    }

    pub(super) fn receive_sync(&mut self, data: Inspection) {
        self.clear_inspection();
        match data.result {
            Ok(data) => {
                self.output = data.output;
                self.status = data.note;
                self.sync_panel.rows = data.rows;
                self.sync_panel.estimate = data.estimate;
            }
            Err(e) => self.status = e,
        }
    }

    fn inspection_body(&mut self, ui: &mut egui::Ui) {
        let busy = self.pending.is_some();
        ui.weak("Export a synchronized SRT copy from the open tracks. The editor and its manual matches stay unchanged.");
        ui.add_enabled_ui(!busy, |ui| self.inspect_options(ui));
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            if icons::primary(ui, Icon::ArrowSync, "Generate preview", !busy, 0.).clicked() {
                if let Err(e) = self.start_inspection(ui.ctx()) {
                    self.status = e;
                }
            }
            if self.pending.is_some() {
                ui.spinner();
                ui.label("Calculating timing…");
            } else if !self.output.is_empty()
                && ui
                    .add(icons::button(ui, Icon::Save, "Export SRT copy…"))
                    .clicked()
            {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("SubRip", &["srt"])
                    .set_file_name("synchronized.srt")
                    .save_file()
                {
                    self.sync_panel.exported = Some(match save_copy(&path, &self.output) {
                        Ok(()) => format!("Saved {}", path.display()),
                        Err(e) => e,
                    });
                }
            }
        });
        if !self.status.is_empty() {
            ui.label(&self.status);
        }
        if let Some(message) = &self.sync_panel.exported {
            ui.label(message);
        }
        let p = &mut self.sync_panel;
        if p.same_language && !self.output.is_empty() && p.rows.is_empty() {
            if let Some(tracks) = p.tracks.as_ref() {
                let [_, source] = p.settings.ordered(tracks);
                p.rows = source
                    .iter()
                    .zip(&self.output)
                    .enumerate()
                    .map(|(i, (old, new))| {
                        let label = format!(
                            "#{}  {} → {}",
                            i + 1,
                            format_time(old.start_ms),
                            format_time(new.start_ms)
                        );
                        let overlap = i > 0 && self.output[i - 1].end_ms > new.start_ms;
                        (label, short(&new.text), String::new(), overlap)
                    })
                    .collect();
            }
        }
        p.review(ui);
    }

    fn close_inspection(&mut self) {
        // Detach this preview's receiver so late results cannot revive an
        // earlier snapshot when the user reopens the dialog.
        self.pending = None;
        self.clear_inspection();
        self.sync_panel.reset();
        self.inspect_open = false;
    }

    pub(super) fn inspection_dialog(&mut self, ui: &mut egui::Ui) {
        if !self.inspect_open {
            return;
        }
        if self.sync_panel.tracks.is_none() {
            if let Err(error) = self.capture_tracks() {
                self.inspect_open = false;
                self.status = error;
                return;
            }
        }
        let dialog = egui::Modal::new(egui::Id::new("editor-inspection")).show(ui.ctx(), |ui| {
            let frame = ui.ctx().content_rect();
            ui.set_width((frame.width() - 52.).clamp(205., 735.));
            ui.horizontal(|ui| {
                ui.heading("Advanced timing");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icons::action(ui, Icon::Dismiss, None, "Close timing preview", 30., true)
                        .clicked()
                    {
                        ui.close();
                    }
                });
            });
            ui.separator();
            egui::ScrollArea::vertical()
                .id_salt("timing-inspection")
                .max_height((frame.height() - 126.).max(105.))
                .auto_shrink([false, true])
                .show(ui, |ui| self.inspection_body(ui));
        });
        if dialog.should_close() {
            self.close_inspection();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tracks() -> (Vec<Cue>, Vec<Cue>) {
        let german = vec![
            Cue {
                start_ms: 10000,
                end_ms: 11000,
                text: "Guten Tag.".into(),
            },
            Cue {
                start_ms: 30000,
                end_ms: 32000,
                text: "Danke!".into(),
            },
        ];
        let arabic = vec![
            Cue {
                start_ms: 10050,
                end_ms: 11020,
                text: "مرحبا".into(),
            },
            Cue {
                start_ms: 29450,
                end_ms: 31390,
                text: "شكراً".into(),
            },
        ];
        (arabic, german)
    }
    #[test]
    fn both_reference_choices_preserve_wording_and_reference() {
        let (a, b) = tracks();
        for other in [true, false] {
            let s = Settings {
                reference_b: other,
                pins: "1=1, 2=2".into(),
                ..Default::default()
            };
            let data = s.inspect(&[a.clone(), b.clone()]);
            let (r, src) = if other { (&b, &a) } else { (&a, &b) };
            let corrected = data.result.unwrap().output;
            for (i, c) in corrected.iter().enumerate() {
                assert_eq!(c.start_ms, r[i].start_ms);
                assert_eq!(c.end_ms, r[i].end_ms);
                assert_eq!(c.text, src[i].text);
            }
        }
    }
    #[test]
    fn automatic_endings_are_optional() {
        let (reference, mut source) = tracks();
        for (c, r) in source.iter_mut().zip(&reference) {
            c.start_ms = r.start_ms;
            c.end_ms = r.end_ms + 300;
        }
        let mut options = Settings::default();
        let adjusted = options.preview(&reference, &source).unwrap();
        assert_eq!(adjusted.output[0].end_ms, reference[0].end_ms);
        options.match_endings = false;
        assert_eq!(options.preview(&reference, &source).unwrap().output, source);
    }

    #[test]
    fn manual_export_uses_exact_intervals_and_preserves_every_line() {
        let (a, b) = tracks();
        let mut s = Settings {
            method: Method::Manual,
            factor: "0,97".into(),
            offset: "+350".into(),
            dual: true,
            ..Default::default()
        };
        let result = s.preview(&a, &b).unwrap();
        assert_eq!(result.output.len(), 2);
        assert_eq!(result.output[0].text, "مرحبا\nGuten Tag.");
        s.dual = false;
        let result = s.preview(&a, &b).unwrap();
        let text = crate::subtitle_text::write_srt(&result.output);
        assert_eq!(
            crate::subtitle_text::parse_srt(&text).unwrap(),
            result.output
        );
        assert_eq!(result.output[1].end_ms, 31390);
        assert_eq!(result.output[1].text, "Danke!");
    }
    #[test]
    fn failed_preview_allows_pinning_and_clears_old_output() {
        let (a, b) = tracks();
        let mut t = Tools::default();
        t.sync_panel.tracks = Some(Arc::new([a, b]));
        t.sync_panel.settings.pins = "1=1".into();
        t.receive_sync(
            t.sync_panel
                .settings
                .inspect(t.sync_panel.tracks.as_ref().unwrap()),
        );
        assert_eq!(t.output[0].start_ms, 10050);
        assert_eq!(t.sync_panel.estimate, Some((1., 50.)));
        t.sync_panel.settings.pins = "0=4".into();
        t.receive_sync(
            t.sync_panel
                .settings
                .inspect(t.sync_panel.tracks.as_ref().unwrap()),
        );
        assert!(t.output.is_empty());
        assert!(t.sync_panel.rows.is_empty());
        assert!(t.sync_panel.tracks.is_some());
    }
    fn prepared(reference: Vec<Cue>, source: Vec<Cue>) -> Tools {
        let mut t = Tools::studio();
        t.editor = crate::editor_ui::Editor::new(
            source,
            "Episode".into(),
            "DE".into(),
            String::new(),
            Some(("AR".into(), reference)),
            0,
        )
        .unwrap();
        // These paths are intentionally absent. Timing must use the editor.
        t.primary = Some("missing-main.srt".into());
        t.editor_reference = Some("missing-reference.srt".into());
        t.open_inspection().unwrap();
        t.capture_tracks().unwrap();
        t
    }

    fn preview(t: &mut Tools) -> Preview {
        t.start_inspection(&egui::Context::default()).unwrap();
        t.pending
            .take()
            .unwrap()
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap()
            .unwrap()
    }

    #[test]
    fn reopens_on_current_unsaved_copy_and_detaches_old_workers() {
        let (reference, original) = tracks();
        let mut t = prepared(reference.clone(), original.clone());
        t.start_inspection(&egui::Context::default()).unwrap();
        t.close_inspection();
        assert!(!t.inspect_open && t.pending.is_none() && t.output.is_empty());
        let mut edited = original.clone();
        edited[0].text = "Neu bearbeitet".into();
        t.editor = crate::editor_ui::Editor::new(
            edited.clone(),
            "Episode".into(),
            "DE".into(),
            String::new(),
            Some(("AR".into(), reference.clone())),
            0,
        )
        .unwrap();
        t.editor.set_original(original);
        t.open_inspection().unwrap();
        t.capture_tracks().unwrap();
        t.sync_panel.settings.method = Method::Manual;
        t.sync_panel.settings.offset = "700".into();
        let Preview::Timing(data) = preview(&mut t) else {
            panic!("expected timing")
        };
        t.receive_sync(*data);
        assert_eq!(t.output[0].text, edited[0].text);
        assert_eq!(t.output[0].start_ms, edited[0].start_ms + 700);
        assert_eq!(t.editor.snapshot().unwrap().1, edited);
        assert_eq!(t.editor.reference_snapshot().unwrap().1, reference);
        assert!(t.editor.has_edits());
        t.close_inspection();
        t.open_inspection().unwrap();
        assert!(t.output.is_empty() && t.sync_panel.rows.is_empty());
        assert!(t.sync_panel.tracks.is_none() && t.sync_panel.settings.pins.is_empty());
    }

    #[test]
    fn same_language_worker_respects_selected_clock_and_drift_option() {
        let source = (0..8)
            .map(|i| Cue {
                start_ms: 10_000 + i * 20_000,
                end_ms: 11_000 + i * 20_000,
                text: format!("Eindeutiger Satz {i}"),
            })
            .collect::<Vec<_>>();
        let mut reference = source.clone();
        for cue in &mut reference {
            cue.start_ms = cue.start_ms * 104 / 100 + 650;
            cue.end_ms = cue.end_ms * 104 / 100 + 650;
        }
        let mut t = prepared(reference.clone(), source.clone());
        t.sync_panel.same_language = true;
        t.sync_drift = true;
        for reverse in [false, true] {
            t.sync_panel.settings.reference_b = reverse;
            let Preview::Synced(cues, stats) = preview(&mut t) else {
                panic!("expected same-language preview")
            };
            assert_eq!(stats.anchors, 8);
            assert_eq!(
                cues,
                if reverse {
                    source.clone()
                } else {
                    reference.clone()
                }
            );
        }
        assert_eq!(t.editor.snapshot().unwrap().1, source);
        assert_eq!(t.editor.reference_snapshot().unwrap().1, reference);
    }

    #[test]
    fn synchronized_copy_never_overwrites_existing_output() {
        let (r, s) = tracks();
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("subloader-inspect-{nonce}.srt"));
        assert!(save_copy(&path, &[]).is_err());
        assert!(save_copy(&path.with_extension("vtt"), &r).is_err());
        save_copy(&path, &r).unwrap();
        assert!(save_copy(&path, &s).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), write_srt(&r));
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn render_reference_panel_at_phone_and_desktop_widths() {
        let ctx = egui::Context::default();
        crate::theme::apply_theme(&ctx, true, false, true);
        ctx.enable_accesskit();
        let (a, b) = tracks();
        let mut tools = prepared(a, b);
        for width in [320., 340., 395., 440., 500., 580., 640., 720., 800., 1024.] {
            for method in [Method::Auto, Method::Manual, Method::Pair] {
                tools.sync_panel.settings.method = method;
                tools.sync_panel.settings.pins = "1=1,2=2".into();
                tools.receive_sync(
                    tools
                        .sync_panel
                        .settings
                        .inspect(tools.sync_panel.tracks.as_ref().unwrap()),
                );
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 650.),
                    )),
                    ..Default::default()
                };
                let _ = ctx.run_ui(input.clone(), |ui| tools.inspection_dialog(ui));
                let tree = ctx
                    .run_ui(input, |ui| tools.inspection_dialog(ui))
                    .platform_output
                    .accesskit_update
                    .unwrap();
                assert!(tree
                    .nodes
                    .iter()
                    .any(|(_, n)| n.label() == Some("Close timing preview")));
                for (_, node) in tree.nodes {
                    if !matches!(
                        node.role(),
                        egui::accesskit::Role::Button
                            | egui::accesskit::Role::CheckBox
                            | egui::accesskit::Role::RadioButton
                    ) {
                        continue;
                    }
                    if let Some(b) = node.bounds() {
                        assert!(
                            b.x0 >= -1. && b.x1 <= width as f64 + 1.,
                            "width {width} exceeded by {:?} {:?}",
                            node.label(),
                            b
                        );
                    }
                }
            }
        }
    }
}
