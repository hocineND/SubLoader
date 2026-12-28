//! Dual subtitles keeps its own preview, independent of the single-file tools.
use super::{encoding_picker, read, save_new, PairRequest, Preview, Tools};
use crate::{
    dual_subtitles::{Export, Review, Variant},
    icons::{self, Icon},
    language, language_ui,
    recent_tracks::RecentTracks,
    subtitle_display,
    subtitle_encoding::Encoding,
    subtitle_formats::Format,
    theme,
};
use eframe::egui;
use std::{
    path::{Path, PathBuf},
    sync::mpsc,
};

const PAGE: usize = 32;

fn episode_warning(top: &Path, bottom: &Path) -> Option<String> {
    use crate::result_tree::{parse_name, Group};
    let episode = |path: &Path| {
        let (s, Group::Episode(e)) = parse_name(&path.file_stem()?.to_string_lossy())? else {
            return None;
        };
        Some((s, e))
    };
    let (a, b) = (episode(top)?, episode(bottom)?);
    (a != b).then(|| format!(
        "Different episodes in filenames. Top S{:02}E{:02} · Bottom S{:02}E{:02}. Check both tracks before exporting.",
        a.0, a.1, b.0, b.1
    ))
}

fn track(
    ui: &mut egui::Ui,
    top: bool,
    path: &mut Option<PathBuf>,
    encoding: &mut Encoding,
    recent: &RecentTracks,
) -> bool {
    let name = if top { "Top" } else { "Bottom" };
    let lang = path.as_ref().and_then(|p| recent.language(p));
    let label = lang
        .map(|code| format!("{name} · {}", language::name(code)))
        .unwrap_or_else(|| format!("{name} track"));
    let mut changed = false;
    ui.push_id(name, |ui| {
        let compact = ui.available_width() < 505. && path.is_some();
        let inline_picker = ui.available_width() >= 360. && recent.count() > 0;
        if !compact {
            if let Some(code) = lang {
                ui.horizontal(|ui| {
                    language_ui::badge(ui, code, 26.);
                    ui.strong(&label);
                });
            } else {
                ui.strong(&label);
            }
        }
        ui.horizontal(|ui| {
            if compact {
                if let Some(code) = lang {
                    language_ui::badge(ui, code, 26.);
                }
                ui.add_sized(
                    [64., theme::height(ui)],
                    egui::Label::new(egui::RichText::new(name).strong()),
                )
                .on_hover_text(&label);
            }
            let clear = theme::height(ui).max(40.);
            let width = if path.is_some() {
                ui.available_width() - ui.spacing().item_spacing.x - clear
            } else if inline_picker {
                110.
            } else {
                ui.available_width()
            };
            let filename = path
                .as_ref()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "Browse…".to_string());
            let browse = ui.add_sized(
                [width.max(44.), theme::height(ui)],
                icons::button(ui, Icon::FolderOpen, &filename).truncate(),
            );
            let hint = path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| format!("Choose {name} SRT"));
            icons::named(ui, &browse, &format!("Choose {label} · {filename}"));
            icons::focus(ui, &browse);
            if browse.on_hover_text(hint).clicked() {
                if let Some(new) = rfd::FileDialog::new().add_filter("SubRip", &["srt"]).pick_file() {
                    *path = Some(new);
                    changed = true;
                }
            }
            if path.is_some() {
                if icons::action(ui, Icon::Dismiss, None, &format!("Clear {label}"), clear, true).clicked()
                {
                    *path = None;
                    changed = true;
                }
            } else if inline_picker {
                changed |= recent.picker(ui, top, path);
            }
        });
        if path.is_none() && !inline_picker {
            changed |= recent.picker(ui, top, path);
        }
    });
    if changed {
        *encoding = Encoding::Auto;
    }
    changed
}

fn pager(ui: &mut egui::Ui, page: &mut usize, count: usize) -> bool {
    let pages = count.div_ceil(PAGE);
    if pages <= 1 {
        return false;
    }
    let old = *page;
    let size = theme::height(ui).max(40.);
    if icons::action(
        ui,
        Icon::ChevronLeft,
        None,
        "Previous preview page",
        size,
        *page > 0,
    )
    .clicked()
    {
        *page = page.saturating_sub(1);
    }
    let mut number = *page + 1;
    let drag = ui.add(egui::DragValue::new(&mut number).range(1..=pages).speed(0.25));
    icons::named(ui, &drag, "Preview page");
    drag.on_hover_text("Enter a page number");
    *page = number.saturating_sub(1).min(pages - 1);
    ui.weak(format!("/ {pages}"));
    if icons::action(
        ui,
        Icon::ChevronRight,
        None,
        "Next preview page",
        size,
        *page + 1 < pages,
    )
    .clicked()
    {
        *page += 1;
    }
    old != *page
}

fn overlap_label(view: &Variant) -> String {
    let percent = view.overlap().round() as u32;
    match percent {
        0 if view.shared_ms > 0 => "<1%".into(),
        100 if view.shared_ms < view.active_ms => ">99%".into(),
        _ => format!("{percent}%"),
    }
}

fn display_time(ms: u64) -> String {
    let seconds = ms / 1000;
    let mm_ss = format!("{:02}:{:02}.{:03}", seconds / 60 % 60, seconds % 60, ms % 1000);
    if seconds >= 3600 {
        format!("{}:{mm_ss}", seconds / 3600)
    } else {
        mm_ss
    }
}

fn display_row(ui: &mut egui::Ui, view: &Variant, index: usize, stacked: bool, reverse: bool) {
    let cue = &view.merged.cues[index];
    let (a, b) = view.merged.lines(index);
    let time = format!("{} – {}", display_time(cue.start_ms), display_time(cue.end_ms));
    let missing = if a.is_empty() {
        Some("Bottom only")
    } else if b.is_empty() {
        Some("Top only")
    } else {
        None
    };
    ui.horizontal_wrapped(|ui| {
        ui.weak(time);
        if let Some(label) = missing {
            ui.colored_label(ui.visuals().warn_fg_color, label);
        }
    });
    if stacked {
        // Render each language in its own paragraph, as in the stacked export.
        let lines = if reverse { [b, a] } else { [a, b] };
        for line in lines.into_iter().filter(|s| !s.is_empty()) {
            subtitle_display::show(ui, line, true);
        }
    } else {
        let show = |ui: &mut egui::Ui, text: &str| {
            if text.is_empty() {
                ui.weak("No dialogue");
            } else {
                subtitle_display::show(ui, text, false);
            }
        };
        if ui.available_width() >= 480. {
            ui.columns(2, |cols| {
                show(&mut cols[0], a);
                show(&mut cols[1], b);
            });
        } else {
            if !a.is_empty() {
                show(ui, a);
            }
            if !b.is_empty() {
                show(ui, b);
            }
        }
    }
    ui.separator();
}

impl Tools {
    fn choose_tracks(&mut self, ui: &mut egui::Ui, recent: &mut RecentTracks) {
        let mut files_changed = false;
        let mut settings_changed = false;
        theme::surface(ui, |ui| {
            if ui.available_width() >= 580. {
                ui.columns(2, |cols| {
                    files_changed |=
                        track(&mut cols[0], true, &mut self.primary, &mut self.encoding, recent);
                    files_changed |= track(
                        &mut cols[1],
                        false,
                        &mut self.secondary,
                        &mut self.secondary_encoding,
                        recent,
                    );
                });
            } else {
                files_changed |= track(ui, true, &mut self.primary, &mut self.encoding, recent);
                files_changed |= track(
                    ui,
                    false,
                    &mut self.secondary,
                    &mut self.secondary_encoding,
                    recent,
                );
            }
            let show_swap = self.primary.is_some() || self.secondary.is_some();
            let id = ui.make_persistent_id("dual_options");
            let mut open = ui.ctx().data(|d| d.get_temp::<bool>(id).unwrap_or(false));
            ui.horizontal_wrapped(|ui| {
                if show_swap
                    && ui
                        .add(icons::button(ui, Icon::ArrowSwap, "Swap tracks").frame_when_inactive(false))
                        .on_hover_text("Swap both tracks and change the timing reference")
                        .clicked()
                {
                    std::mem::swap(&mut self.primary, &mut self.secondary);
                    std::mem::swap(&mut self.encoding, &mut self.secondary_encoding);
                    files_changed = true;
                }
                let options = icons::disclosure(ui, open, "Options");
                icons::named(ui, &options, "Timing, encoding and downloads");
                if options.clicked() {
                    open = !open;
                    ui.ctx().data_mut(|d| d.insert_temp(id, open));
                }
            });
            if open {
                ui.checkbox(&mut self.rtl_marks,"Protect RTL punctuation in exports").on_hover_text("Add invisible direction marks to RTL lines with boundary punctuation. Disable for unmodified dialogue.");
                ui.horizontal_wrapped(|ui| {
                    let label = ui.label("Timing tolerance (ms)");
                    settings_changed |= ui
                        .add(egui::DragValue::new(self.merge_tolerance.get_or_insert(200)).range(0..=1000))
                        .labelled_by(label.id)
                        .changed();
                    ui.weak("The top track sets preview timing. Use 0 for exact boundaries.");
                });
                for (id, name, encoding) in [
                    ("primary_encoding", "Top track", &mut self.encoding),
                    ("secondary_encoding", "Bottom track", &mut self.secondary_encoding),
                ] {
                    ui.strong(name);
                    settings_changed |= encoding_picker(ui, id, encoding);
                }
                if recent.count() > 0 && ui.button("Clear recent list").clicked() {
                    recent.clear();
                }
            }
        });
        if files_changed || settings_changed {
            self.clear_preview();
            if files_changed {
                self.preview_pair = PairRequest::Preview;
            }
        }
    }

    fn compare_files(
        &mut self,
        ui: &egui::Ui,
        top: PathBuf,
        reference: Option<PathBuf>,
        paths: Vec<PathBuf>,
        preview: bool,
    ) {
        if paths.is_empty() || paths.len() > 8 {
            self.status = "Choose one to eight candidates.".into();
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        self.status.clear();
        self.comparisons.clear();
        self.reference = None;
        let cancel = crate::extension_worker::Cancel::default();
        self.model_progress = Default::default();
        let progress = self.model_progress.clone();
        if reference.is_none() {
            self.model_cancel = Some(cancel.clone());
        }
        let wake = ui.ctx().clone();
        let encoding = self.encoding;
        let tolerance = self.merge_tolerance.unwrap_or(200);
        let secondary = if preview && self.secondary.as_ref() == paths.first() {
            self.secondary_encoding
        } else {
            Encoding::Auto
        };
        std::thread::spawn(move || {
            let result = (|| -> Result<Preview, String> {
                let upper = read(&top, encoding)?;
                let translated = reference.as_ref().map(|p| read(p, Encoding::Auto)).transpose()?;
                let model = if translated.is_none() {
                    Some(crate::semantic::Comparison::start(
                        &upper,
                        progress,
                        cancel.clone(),
                    )?)
                } else {
                    None
                };
                let mut results = vec![];
                for path in paths {
                    if cancel.load(std::sync::atomic::Ordering::Acquire) {
                        return Err("Cancelled".into());
                    }
                    let candidate = (|| {
                        if path == top
                            || reference.as_ref() == Some(&path)
                            || episode_warning(&top, &path).is_some()
                        {
                            return Err("Duplicate file or different episode".to_owned());
                        }
                        let lower = read(&path, secondary)?;
                        let fit = match &model {
                            Some(m) => m.compare(&upper, &lower)?,
                            None => crate::matching::estimate(&upper, &lower, translated.as_deref())?,
                        };
                        Ok((fit, lower))
                    })();
                    if cancel.load(std::sync::atomic::Ordering::Acquire) {
                        return Err("Cancelled".into());
                    }
                    let (score, note) = match candidate {
                        Ok((fit, lower)) => {
                            if preview {
                                let review = Review::evaluate(upper, lower, tolerance, None, Some(fit))?;
                                return Ok(Preview::Semantic(path, secondary, Box::new(review)));
                            }
                            let e = fit.estimate;
                            let n = e.anchors;
                            let coverage = 100 * n / upper.len();
                            (n,format!("{n} anchors · {coverage}% of top cues · {:.0} ms residual · {:+.0} ms offset",e.residual_ms,e.offset_ms))
                        }
                        Err(e) if preview => return Err(e),
                        Err(e) => (0, e),
                    };
                    results.push((path, score, note));
                }
                results.sort_by_key(|r| std::cmp::Reverse(r.1));
                Ok(Preview::Compared(reference, results))
            })();
            let _ = tx.send(result);
            wake.request_repaint();
        });
    }

    pub(super) fn accept_pair(&mut self, review: Box<Review>, request: PairRequest) {
        self.shifted = false;
        self.status.clear();
        if request == PairRequest::VideoMatch {
            // A broad manual tolerance can inflate overlap on unrelated tracks.
            let safe = self.primary.as_ref().zip(self.secondary.as_ref())
                .is_some_and(|(a, b)| a != b && episode_warning(a, b).is_none());
            self.shifted = safe && self.merge_tolerance.unwrap_or(200) <= 200
                && review.strong_correction();
            self.status = if self.shifted {
                "Auto-aligned the two subtitle tracks for preview. Check playback before export."
            } else if safe && review.baseline.overlap() >= 90. {
                "The subtitle tracks already overlap closely. Check playback before export."
            } else {
                "Review timing manually. No automatic shift was applied."
            }.into();
        }
        self.review = Some(review);
        self.reset_scroll = true;
    }

    fn start_pair(&mut self, ui: &egui::Ui, top: PathBuf, bottom: PathBuf, reference: Option<PathBuf>, request: PairRequest) {
        let tolerance = self.merge_tolerance.unwrap_or(200);
        let (a, b) = (self.encoding, self.secondary_encoding);
        self.clear_preview();
        let wake = ui.ctx().clone();
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        std::thread::spawn(move || {
            let result = (|| {
                let upper = read(&top, a).map_err(|e| format!("Top track · {e}"))?;
                let lower = read(&bottom, b).map_err(|e| format!("Bottom track · {e}"))?;
                let comparison = reference.map(|p| read(&p, Encoding::Auto)).transpose()?;
                match comparison {
                    Some(c) => Review::compare(upper, lower, tolerance, Some(&c)),
                    None => Review::build(upper, lower, tolerance),
                }
                .map(|p| Preview::Merged(Box::new(p), request))
            })();
            let _ = tx.send(result);
            wake.request_repaint();
        });
    }

    fn save_pair(&mut self) {
        let Some(review) = &self.review else { return };
        let ext = self.merge_format.format().ext();
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Subtitle", &[ext])
            .set_file_name(format!("bilingual.{ext}"))
            .save_file()
        else {
            return;
        };
        if path
            .extension()
            .and_then(|x| x.to_str())
            .is_none_or(|x| !x.eq_ignore_ascii_case(ext))
        {
            self.status = format!("Choose a .{ext} filename.");
            return;
        }
        let result = review
            .player_export(self.merge_format, self.shifted, self.rtl_marks)
            .and_then(|text| {
                save_new(&path, text.as_bytes()).map_err(|e| format!("Could not save a new file. {e}"))
            });
        self.status = match result {
            Ok(()) => "Saved a new subtitle file.".into(),
            Err(e) => e,
        };
    }

    fn export_controls(&mut self, ui: &mut egui::Ui) {
        let menu = egui::ComboBox::from_id_salt("dual_export_format")
            .selected_text(self.merge_format.label())
            .width(150.)
            .show_ui(ui, |ui| {
                for kind in Export::ALL {
                    if ui
                        .selectable_value(&mut self.merge_format, kind, kind.label())
                        .changed()
                    {
                        self.status.clear();
                    }
                }
            });
        icons::named(ui, &menu.response, "Export format and placement");
        if icons::primary(ui, Icon::Save, "Export…", true, 0.)
            .on_hover_text("Save all intervals with the current timing")
            .clicked()
        {
            self.save_pair();
        }
    }

    fn timing_summary(&mut self, ui: &mut egui::Ui, conflicting_episodes: bool) {
        let Some(review) = self.review.as_ref() else {
            return;
        };
        if !conflicting_episodes && !review.timing_note.is_empty() {
            ui.label(&review.timing_note);
        }
        let current = review.current(self.shifted);
        let label = format!("{} timing overlap", overlap_label(current));
        let detail = format!(
            "Both tracks appear for {:.1} of {:.1} subtitled seconds.\nTop cues {} · Bottom cues {} · Adjusted within tolerance {}\nTiming alone cannot verify the translation.",
            current.shared_ms as f64 / 1000.,
            current.active_ms as f64 / 1000.,
            review.top.len(), current.bottom.len(), current.adjusted
        );
        let compact = ui.available_width() < 630.;
        let mut caption = None;
        ui.horizontal_wrapped(|ui| {
            let response = ui.strong(&label);
            icons::named(ui, &response, &format!("{label}. {detail}"));
            response.on_hover_text(detail);
            if conflicting_episodes {
                return;
            }
            if let Some((hint, alternative)) = &review.alternative {
                let direction = if hint.shift_ms < 0 { "earlier" } else { "later" };
                let seconds = hint.shift_ms.abs() as f64 / 1000.;
                let (change, action) = if review.drift {
                    if self.shifted {
                        ("Corrected timeline".into(), "Undo correction")
                    } else {
                        (
                            format!("Corrected overlap {}", overlap_label(alternative)),
                            "Preview correction",
                        )
                    }
                } else if self.shifted {
                    (
                        format!("Bottom track moved {seconds} s {direction}"),
                        "Undo shift",
                    )
                } else {
                    (
                        format!(
                            "Move bottom track {seconds} s {direction} for {} overlap",
                            overlap_label(alternative)
                        ),
                        "Preview shift",
                    )
                };
                if !compact {
                    ui.label(&change);
                }
                let button = ui.button(action);
                icons::named(
                    ui,
                    &button,
                    &format!("{action}. {change}. {} matching cue times.", hint.anchors),
                );
                if button
                    .on_hover_text(format!(
                        "{} matching cue times across both files. Export uses the selected preview.",
                        hint.anchors
                    ))
                    .clicked()
                {
                    self.shifted = !self.shifted;
                    self.gaps_only = false;
                    self.preview_page = 0;
                    self.reset_scroll = true;
                    self.status.clear();
                    ui.ctx().request_repaint();
                }
                if compact {
                    caption = Some(change);
                }
            } else if current.overlap() < 50. {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    "Check the episode or release. No reliable shift found.",
                );
            } else if current.adjusted != 0 {
                let unit = if current.adjusted == 1 { "cue" } else { "cues" };
                ui.weak(format!("· {} {unit} adjusted", current.adjusted));
            }
        });
        if let Some(text) = caption {
            ui.label(text);
        }
    }

    fn review_rows(&mut self, ui: &mut egui::Ui, recent: &RecentTracks) {
        let Some(review) = &self.review else { return };
        let view = review.current(self.shifted);
        let inline_pager = ui.available_width() >= 700.;
        let old_page = self.preview_page;
        let mut new_page = self.preview_page;
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.stacked, false, "Compare");
            ui.selectable_value(&mut self.stacked, true, "Playback preview");
            if !view.gaps.is_empty()
                && ui
                    .checkbox(
                        &mut self.gaps_only,
                        format!("One track only ({})", view.gaps.len()),
                    )
                    .changed()
            {
                new_page = 0;
                self.reset_scroll = true;
            }
            if inline_pager {
                pager(ui, &mut new_page, view.count(self.gaps_only));
            }
        });
        let total = view.count(self.gaps_only);
        if !inline_pager && total > PAGE {
            ui.horizontal(|ui| pager(ui, &mut new_page, total));
        }
        new_page = new_page.min(total.saturating_sub(1) / PAGE);
        self.preview_page = new_page;
        self.reset_scroll |= old_page != new_page;
        if !self.stacked && ui.available_width() >= 480. {
            ui.columns(2, |cols| {
                for (i, path) in [&self.primary, &self.secondary].into_iter().enumerate() {
                    if let Some(code) = path.as_ref().and_then(|p| recent.language(p)) {
                        cols[i].horizontal(|ui| {
                            language_ui::badge(ui, code, 26.);
                            ui.strong(language::name(code));
                        });
                    } else {
                        cols[i].strong(if i == 0 { "Top track" } else { "Bottom track" });
                    }
                }
            });
        }
        let start = new_page * PAGE;
        let end = (start + PAGE).min(total);
        for row in start..end {
            display_row(
                ui,
                view,
                view.index(row, self.gaps_only),
                self.stacked,
                self.merge_format == Export::Reversed,
            );
        }
        if total > PAGE {
            ui.push_id("footer", |ui| {
                ui.horizontal_wrapped(|ui| {
                    if pager(ui, &mut self.preview_page, total) {
                        self.reset_scroll = true;
                    }
                    if ui.link("Back to top").clicked() {
                        self.reset_scroll = true;
                    }
                });
            });
        }
        if self.reset_scroll {
            ui.ctx().request_repaint();
        }
    }

    pub(super) fn show_dual(&mut self, ui: &mut egui::Ui, recent: &mut RecentTracks) {
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt("dual_workspace_scroll")
            .auto_shrink([false, false]);
        if std::mem::take(&mut self.reset_scroll) {
            scroll = scroll.vertical_scroll_offset(0.);
        }
        scroll.show(ui, |ui| {
            let wide = ui.available_width() >= 560.;
            let busy = self.pending.is_some();
            ui.horizontal_wrapped(|ui| {
                theme::page_heading(ui, "Dual subtitles");
                if !busy && wide && self.review.is_some() {
                    ui.add_space((ui.available_size_before_wrap().x - 282.).max(0.));
                    self.export_controls(ui);
                }
            });
            ui.add_enabled_ui(!busy, |ui| self.choose_tracks(ui, recent));
            if busy {
                if let Some(cancel)=&self.model_cancel{
                    let n=self.model_progress.load(std::sync::atomic::Ordering::Acquire);
                    theme::task_progress(ui,&format!("Comparing dialogue · {n} passages processed"),cancel);
                    return;
                }
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Checking both timelines…");
                });
                return;
            }
            let request = std::mem::take(&mut self.preview_pair);
            let (Some(top), Some(bottom)) = (&self.primary, &self.secondary) else {
                ui.weak("Choose two SRT files to preview them together.");
                return;
            };
            if top == bottom {
                ui.colored_label(ui.visuals().error_fg_color, "Choose two different files.");
                return;
            }
            if [top, bottom]
                .iter()
                .any(|p| Format::from_path(p) != Ok(Format::Srt))
            {
                ui.colored_label(ui.visuals().error_fg_color, "Choose two SRT files.");
                return;
            }
            let warning = episode_warning(top, bottom);
            if let Some(message) = &warning {
                ui.colored_label(ui.visuals().warn_fg_color, message);
            } else if top.parent() != bottom.parent() {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    "Different folders. Check the title and episode.",
                );
            }
            let (top, bottom) = (top.clone(), bottom.clone());
            if warning.is_none() && request == PairRequest::Manual {
                self.timing_transfer(ui, recent, &top, &bottom);
                if self.pending.is_some() {
                    return;
                }
            }
            if self.review.is_none() {
                if request != PairRequest::Manual
                    || icons::primary(ui, Icon::DocumentSearch, "Generate preview", true, 0.).clicked()
                {
                    self.start_pair(ui, top.clone(), bottom.clone(),None, request);
                    ui.ctx().request_repaint();
                }
                if !self.status.is_empty() {
                    ui.colored_label(ui.visuals().error_fg_color, &self.status);
                }
                return;
            }
            if warning.is_none(){
            ui.collapsing("Dialogue matching and translation",|ui|{
            ui.label("Compare meaning across languages with Qwen3. Install it in Translate first. These actions send dialogue to local Ollama on this PC.");
            if ui.button("Compare this pair locally").clicked(){
                self.compare_files(ui,top.clone(),None,vec![bottom.clone()],true);return;
            }
            if ui.button("Rank local subtitles…").clicked(){
                if let Some(files)=rfd::FileDialog::new().set_title("Choose up to eight bottom tracks").add_filter("Candidates",&["srt"]).pick_files(){
                    self.compare_files(ui,top.clone(),None,files,false);return;
                }
            }
            ui.separator();
            ui.weak("Already have a translation of the top track? Compare SRT files without a model.");
            if ui.button("Compare translated dialogue…").on_hover_text("Choose an SRT translation of the top track in the bottom language. Keep timestamps unchanged. Comparison stays on this device.").clicked(){
                if let Some(path)=rfd::FileDialog::new().add_filter("Translated SRT",&["srt"]).pick_file(){
                    self.start_pair(ui,top.clone(),bottom.clone(),Some(path),PairRequest::Manual);return;
                }
            }
            if ui.link("Rank other SRTs by translated dialogue…").on_hover_text("First choose the translated top SRT. Then choose up to eight candidate bottom files. All comparisons are local.").clicked(){
                if let Some(reference)=rfd::FileDialog::new().set_title("Choose translation of top track").add_filter("Translated SRT",&["srt"]).pick_file(){
                    if let Some(files)=rfd::FileDialog::new().set_title("Choose up to eight bottom tracks").add_filter("Candidates",&["srt"]).pick_files(){
                        self.compare_files(ui,top.clone(),Some(reference),files,false);return;
                    }
                }
            }
            let mut selected=None;
            for (file,score,note) in &self.comparisons{
                ui.horizontal_wrapped(|ui|{
                    ui.label(file.file_name().unwrap_or_default().to_string_lossy()).on_hover_text(file.display().to_string());
                    ui.weak(note);
                    if *score>0&&ui.button("Review").clicked(){selected=Some(file.clone());}
                });
            }
            if let Some(path)=selected{
                if self.reference.is_none(){self.compare_files(ui,top.clone(),None,vec![path],true);return;}
                self.secondary=Some(path.clone());self.secondary_encoding=Encoding::Auto;
                self.start_pair(ui,top.clone(),path,self.reference.clone(),PairRequest::Manual);return;
            }
            let lang=recent.language(&top);
            if matches!(lang,Some("DE"|"EN")) && recent.language(&bottom)==Some("AR")
              && ui.button("Translate gaps…").on_hover_text("Save top cues without any overlapping Arabic line. Review in Translate before running an extension.").clicked(){
                let cues=self.review.as_ref().unwrap().untranslated(self.shifted);
                if cues.is_empty(){self.status="No completely unmatched top lines.".into();}
                else if let Some(p)=rfd::FileDialog::new().set_file_name("unmatched.srt").add_filter("SRT",&["srt"]).save_file(){
                    match save_new(&p,crate::subtitle_text::write_srt(&cues).as_bytes()){
                       Ok(())=>self.gap_translation=Some((p,lang==Some("DE"))),
                       Err(e)=>self.status=format!("Cannot save unmatched lines. {e}")
                    }
                }
            }
            });
            if self.pending.is_some(){return;}
            }
            if !wide {
                ui.horizontal_wrapped(|ui| self.export_controls(ui));
            }
            if !self.status.is_empty() {
                ui.label(&self.status);
            }
            match self.merge_format {
                Export::Separate => {
                    ui.weak("ASS places the top track above the bottom track in compatible players.");
                }
                Export::Reversed => {
                    ui.weak("ASS places the bottom track above the top track. Timing stays the same.");
                }
                _ => {}
            }
            self.timing_summary(ui, warning.is_some());
            self.review_rows(ui, recent);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::subtitle_text::Cue;

    #[test]
    fn warn_only_on_conflicting_single_episode_names() {
        let first = Path::new("Show.S02E03.de.srt");
        for other in ["Show.2x04.ar.srt", "Show.S01E03.srt"] {
            assert!(episode_warning(first, Path::new(other)).is_some());
        }
        for other in [
            "Show.2x03.ar.srt",
            "Show.S02E03-E04.srt",
            "Show.S02.srt",
            "Film.1920x1080.srt",
        ] {
            assert!(episode_warning(first, Path::new(other)).is_none());
        }
    }

    #[test]
    fn partial_overlap_never_looks_perfect_or_absent() {
        let cue = |start_ms| Cue {
            start_ms,
            end_ms: 10_000,
            text: "A".into(),
        };
        for (start, label) in [(0, "100%"), (1, ">99%"), (9_999, "<1%")] {
            let review = Review::build(vec![cue(0)], vec![cue(start)], 0).unwrap();
            assert_eq!(overlap_label(&review.baseline), label);
        }
    }

    fn shifted_pair() -> Box<Review> {
        let track = |delay: u64| -> Vec<Cue> {
            [0, 5, 14, 22, 29, 39, 49, 56, 62, 70, 83, 91]
                .into_iter()
                .enumerate()
                .map(|(i, s): (usize, u64)| {
                    let start_ms = 40_000 + delay + 1_000 * s;
                    Cue {
                        start_ms,
                        end_ms: start_ms + 1_000 + i as u64 * 142,
                        text: "Hello".into(),
                    }
                })
                .collect()
        };
        Box::new(Review::build(track(0), track(2500), 200).unwrap())
    }

    #[test]
    fn only_a_strong_video_match_preselects_the_corrected_preview() {
        let mut tools = Tools::dual();
        let mut recent = RecentTracks::default();
        assert!(!tools.load_video_pair(&recent));
        recent.select_pair(1, ("DE".into(), "Show.S02E03.de.srt".into()),
                            ("AR".into(), "Show.S02E03.ar.srt".into()));
        assert!(tools.load_video_pair(&recent));
        let request = std::mem::take(&mut tools.preview_pair);
        assert!(request == PairRequest::VideoMatch);
        tools.accept_pair(shifted_pair(), request);
        assert!(tools.shifted && tools.status.contains("Auto-aligned"));
        assert!(tools.preview_pair == PairRequest::Manual);

        assert!(tools.load_downloads(&recent));
        let manual = std::mem::take(&mut tools.preview_pair);
        tools.accept_pair(shifted_pair(), manual);
        assert!(!tools.shifted && tools.status.is_empty());

        let mut weak = shifted_pair();
        weak.alternative.as_mut().unwrap().0.anchors = 7;
        tools.accept_pair(weak, request);
        assert!(!tools.shifted && tools.status.contains("manually"));
        assert!(tools.review.as_ref().unwrap().alternative.is_some());
        tools.merge_tolerance = Some(650);
        tools.accept_pair(shifted_pair(), request);
        assert!(!tools.shifted);
        tools.merge_tolerance = None;
        tools.secondary = Some("Show.S02E04.ar.srt".into());
        tools.accept_pair(shifted_pair(), request);
        assert!(!tools.shifted && tools.status.contains("manually"));

        assert!(tools.load_video_pair(&recent));
        tools.clear_preview();
        assert!(tools.preview_pair == PairRequest::Manual && tools.status.is_empty());
    }

    #[test]
    fn preview_button_is_optional_reversible_and_hidden_for_conflicting_episodes() {
        let ctx = egui::Context::default();
        let mut tools = Tools::dual();
        let mut recent = RecentTracks::default();
        tools.review = Some(shifted_pair());
        tools.primary = Some("Show.S02E03.de.srt".into());
        tools.secondary = Some("Show.S02E04.ar.srt".into());
        let mut frame = |tools: &mut Tools, events| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900., 620.),
                )),
                events,
                ..Default::default()
            };
            let output = ctx.run_ui(input, |ui| tools.show(ui, &mut recent));
            output.shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Text(t) if matches!(t.galley.text(), "Preview shift" | "Undo shift") => {
                    Some((t.galley.text().to_owned(), t.visual_bounding_rect().center()))
                }
                _ => None,
            })
        };
        assert!(frame(&mut tools, vec![]).is_none());
        tools.secondary = Some("Show.S02E03.ar.srt".into());
        for (action, expected) in [("Preview shift", true), ("Undo shift", false)] {
            let (label, pos) = frame(&mut tools, vec![]).unwrap();
            assert_eq!(action, label);
            assert_ne!(tools.shifted, expected);
            for pressed in [true, false] {
                frame(
                    &mut tools,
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
            assert_eq!(tools.shifted, expected);
        }
    }

    #[test]
    fn pager_does_not_push_narrow_preview_outside_the_window() {
        let ctx = egui::Context::default();
        theme::apply_theme(&ctx, true, false, true);
        let mut tools = Tools::dual();
        let top: Vec<_> = (0..40)
            .map(|i| Cue {
                start_ms: i * 5_000,
                end_ms: i * 5_000 + 2_000,
                text: "Guten Morgen!".into(),
            })
            .collect();
        let bottom = top
            .iter()
            .map(|cue| Cue {
                text: "صباح الخير!".into(),
                ..cue.clone()
            })
            .collect();
        tools.review = Some(Box::new(Review::build(top, bottom, 200).unwrap()));
        let recent = RecentTracks::default();
        for width in [310., 480., 720.] {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 500.),
                )),
                ..Default::default()
            };
            let _ = ctx.run_ui(input, |ui| {
                tools.review_rows(ui, &recent);
                assert!(
                    ui.min_rect().width() <= width + 1.,
                    "preview {:?} exceeds {width}",
                    ui.min_rect()
                );
            });
        }
    }
}
