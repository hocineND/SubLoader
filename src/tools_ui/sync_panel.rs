//! Two-track preview. Files are read in the existing tools worker, never on a UI frame.
use super::{encoding_picker, picker, Tools};
use crate::{
    bilingual::{self, ResultSet},
    subtitle_text::{format_time, Cue},
    time_fit,
};
use eframe::egui;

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
    pub enabled: bool,
    pub settings: Settings,
    tracks: Option<[Vec<Cue>; 2]>,
    numbers: [usize; 2],
    rows: Vec<(String, String, String, bool)>,
    review_only: bool,
    page: usize,
    pin_error: String,
    estimate: Option<(f64, f64)>,
}
pub(super) struct Inspection {
    tracks: [Vec<Cue>; 2],
    result: Result<ResultSet, String>,
}
impl Settings {
    pub fn inspect(&self, a: Vec<Cue>, b: Vec<Cue>) -> Inspection {
        let tracks = if self.reference_b { [b, a] } else { [a, b] };
        let result = self.preview(&tracks[0], &tracks[1]);
        Inspection { tracks, result }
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
        self.rows.clear();
        self.estimate = None;
        self.page = 0;
        self.review_only = false;
    }
    fn reset_tracks(&mut self) {
        self.settings.ai = false;
        self.settings.pins.clear();
        self.numbers = [1, 1];
        self.pin_error.clear();
        self.tracks = None;
    }
    fn pin_picker(&mut self, ui: &mut egui::Ui) {
        let Some(tracks) = &self.tracks else {
            ui.weak("Generate a preview to read both tracks and pin matching lines.");
            return;
        };
        if tracks.iter().any(Vec::is_empty) {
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
                crate::subtitle_display::show(ui, &short(text), false);
            }
            ui.separator();
        }
    }
}
impl Tools {
    pub(super) fn configure_sync(&mut self, ui: &mut egui::Ui, entering: bool) -> bool {
        let mut changed = ui
            .checkbox(
                &mut self.sync_panel.enabled,
                "Sync two tracks · any language",
            )
            .changed();
        if self.sync_panel.enabled {
            let old = self.sync_panel.settings.clone();
            let s = &mut self.sync_panel.settings;
            ui.horizontal_wrapped(|ui| {
                ui.label("Timing reference");
                ui.radio_value(&mut s.reference_b, false, "Track A");
                ui.radio_value(&mut s.reference_b, true, "Track B");
            });
            let mut track = |ui: &mut egui::Ui, second: bool| {
                let title = match (second, s.reference_b) {
                    (false, false) => "Track A · keep timing",
                    (true, false) => "Track B · adjust timing",
                    (true, true) => "Track B · keep timing",
                    (false, true) => "Track A · adjust timing",
                };
                if second {
                    changed |= picker(ui, title, &mut self.secondary, false);
                    changed |=
                        encoding_picker(ui, "reference_encoding", &mut self.secondary_encoding);
                } else {
                    changed |= picker(ui, title, &mut self.primary, false);
                    changed |= encoding_picker(ui, "primary_encoding", &mut self.encoding);
                }
            };
            if ui.available_width() >= 700. {
                ui.columns(2, |cols| {
                    track(&mut cols[0], false);
                    track(&mut cols[1], true);
                });
            } else {
                track(ui, false);
                track(ui, true);
            }
            if entering || changed || s.reference_b != old.reference_b {
                self.sync_panel.reset_tracks();
            }
            self.sync_panel.options(ui);
            changed |= self.sync_panel.settings != old;
        } else {
            self.sync_panel.reset_tracks();
            changed |= picker(ui, "Subtitle to synchronize", &mut self.primary, false);
            changed |= encoding_picker(ui, "primary_encoding", &mut self.encoding);
            changed |= picker(
                ui,
                "Correctly timed reference (same language)",
                &mut self.secondary,
                false,
            );
            changed |= encoding_picker(ui, "reference_encoding", &mut self.secondary_encoding);
            changed |= ui
                .checkbox(&mut self.sync_drift, "Correct gradual timing drift")
                .changed();
            ui.weak("Uses matching dialogue from two SRT files in the same language.");
        }
        changed
    }

    pub(super) fn receive_sync(&mut self, data: Inspection) {
        self.sync_panel.tracks = Some(data.tracks);
        self.sync_panel.reset();
        match data.result {
            Ok(data) => {
                self.output = data.output;
                self.status = data.note;
                self.sync_panel.rows = data.rows;
                self.sync_panel.estimate = data.estimate;
            }
            Err(e) => {
                self.output.clear();
                self.status = e;
            }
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
            let data = s.inspect(a.clone(), b.clone());
            assert_eq!(data.tracks[0], if other { b.clone() } else { a.clone() });
            let corrected = data.result.unwrap().output;
            for (i, c) in corrected.iter().enumerate() {
                assert_eq!(c.start_ms, data.tracks[0][i].start_ms);
                assert_eq!(c.end_ms, data.tracks[0][i].end_ms);
                assert_eq!(c.text, data.tracks[1][i].text);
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
        t.sync_panel.settings.pins = "1=1".into();
        t.receive_sync(t.sync_panel.settings.inspect(a.clone(), b.clone()));
        assert_eq!(t.output[0].start_ms, 10050);
        assert_eq!(t.sync_panel.estimate, Some((1., 50.)));
        t.sync_panel.settings.pins = "0=4".into();
        t.receive_sync(t.sync_panel.settings.inspect(a, b));
        assert!(t.output.is_empty());
        assert!(t.sync_panel.rows.is_empty());
        assert!(t.sync_panel.tracks.is_some());
    }
    #[test]
    fn render_reference_panel_at_phone_and_desktop_widths() {
        let ctx = egui::Context::default();
        crate::theme::apply_theme(&ctx, true, false, true);
        let mut tools = Tools {
            page: 7,
            ..Default::default()
        };
        tools.sync_panel.enabled = true;
        let mut recent = crate::recent_tracks::RecentTracks::default();
        for width in [320., 340., 395., 440., 500., 580., 640., 720., 800., 1024.] {
            for method in [Method::Auto, Method::Manual, Method::Pair] {
                tools.sync_panel.settings.method = method;
                tools.sync_panel.settings.pins = "1=1,2=2".into();
                let (a, b) = tracks();
                tools.receive_sync(tools.sync_panel.settings.inspect(a, b));
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 650.),
                    )),
                    ..Default::default()
                };
                let _ = ctx.run_ui(input, |ui| {
                    tools.show(ui, &mut recent);
                    assert!(
                        ui.min_rect().width() <= width + 1.,
                        "width {width} exceeded by {:?}",
                        ui.min_rect()
                    );
                });
            }
        }
    }
}
