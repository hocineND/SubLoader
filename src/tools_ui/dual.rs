//! File comparison and export dialog. Independent previews never mutate the open grid.
use super::{named_encoding_picker, read, save_new, PairRequest, Preview, Tools};
use crate::{
    dual_subtitles::{Export, Review, Timing, Variant},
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

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Tab {
    #[default]
    Compare,
    Playback,
    Tools,
    Options,
}

impl Tab {
    fn preview(self) -> bool {
        matches!(self, Self::Compare | Self::Playback)
    }
}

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
    clock: Option<&mut bool>,
) -> bool {
    let name = if top { "Top" } else { "Bottom" };
    let lang = path.as_ref().and_then(|p| recent.language(p));
    let label = lang
        .map(|code| format!("{name} · {}", language::name(code)))
        .unwrap_or_else(|| format!("{name} track"));
    let mut changed = false;
    ui.push_id(name, |ui| {
        let card_width = ui.available_width();
        let inline_picker = card_width >= 360. && recent.count() > 0;
        ui.horizontal_wrapped(|ui| {
            if let Some(code) = lang {
                language_ui::badge(ui, code, 26.);
            }
            ui.strong(&label);
            if let Some(clock) = clock {
                let active = *clock != top;
                let caption = if card_width >= 310. {
                    "Timing reference"
                } else {
                    "Reference"
                };
                let response = ui.radio_value(
                    clock,
                    !top,
                    egui::RichText::new(caption).color(if active {
                        theme::accent(ui.visuals().dark_mode)
                    } else {
                        theme::secondary(ui.visuals().dark_mode)
                    }),
                );
                icons::named(ui, &response, &format!("Use {label} as timing reference"));
                response.on_hover_text(
                    "Keep this track fixed in the preview, export and browser review.",
                );
            }
        });
        ui.horizontal(|ui| {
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
                .unwrap_or_else(|| "Choose file".to_string());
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
                if let Some(new) = rfd::FileDialog::new()
                    .add_filter("SubRip", &["srt"])
                    .pick_file()
                {
                    *path = Some(new);
                    changed = true;
                }
            }
            if path.is_some() {
                if icons::action(
                    ui,
                    Icon::Dismiss,
                    None,
                    &format!("Clear {label}"),
                    clear,
                    true,
                )
                .clicked()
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
    let drag = ui.add(
        egui::DragValue::new(&mut number)
            .range(1..=pages)
            .speed(0.25),
    );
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
    let mm_ss = format!(
        "{:02}:{:02}.{:03}",
        seconds / 60 % 60,
        seconds % 60,
        ms % 1000
    );
    if seconds >= 3600 {
        format!("{}:{mm_ss}", seconds / 3600)
    } else {
        mm_ss
    }
}

const TABLE_WIDTH: f32 = 730.;
const TIME_WIDTH: f32 = 198.;

fn display_row(ui: &mut egui::Ui, view: &Variant, index: usize, stacked: bool, reverse: bool) {
    let cue = &view.merged.cues[index];
    let (a, b) = view.merged.lines(index);
    let time = format!(
        "{} – {}",
        display_time(cue.start_ms),
        display_time(cue.end_ms)
    );
    let missing = if a.is_empty() {
        Some("Bottom only")
    } else if b.is_empty() {
        Some("Top only")
    } else {
        None
    };
    let table = !stacked && ui.available_width() >= TABLE_WIDTH;
    let timestamp = |ui: &mut egui::Ui| {
        ui.weak(&time);
        if let Some(label) = missing {
            ui.colored_label(ui.visuals().warn_fg_color, label);
        }
    };
    if !table {
        ui.scope(|ui| {
            ui.spacing_mut().interact_size.y = 20.;
            ui.horizontal_wrapped(&timestamp);
        });
    } else {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(TIME_WIDTH);
                timestamp(ui);
            });
            ui.columns(2, |cols| {
                for (col, text) in cols.iter_mut().zip([a, b]) {
                    if !text.is_empty() {
                        subtitle_display::show(col, text, false);
                    }
                }
            });
        });
        ui.separator();
        return;
    }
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
    pub(super) fn timing(&self) -> Timing {
        Timing {
            bottom_reference: self.transfer.bottom_timing.unwrap_or(false),
            tolerance: self.merge_tolerance.unwrap_or(200),
            match_endings: !self.keep_endings,
        }
    }

    /// Return the editable file first, then its locked timing reference.
    /// Use the displayed review's clock, independent of top/bottom placement.
    pub(crate) fn pair_editor_paths(&self) -> Option<(&PathBuf, &PathBuf)> {
        let review = self.review.as_ref()?;
        let [fixed, moving] = review
            .timing
            .order(self.primary.as_ref()?, self.secondary.as_ref()?);
        (moving != fixed).then_some((moving, fixed))
    }

    /// The editor is a separate workspace. Copy only the chosen variant and
    /// leave the review intact, including its preview toggle and page.
    pub(crate) fn open_pair_editor(
        &mut self,
        pair: &Self,
        title: String,
        [language, reference_language]: [String; 2],
        release: String,
        cue: usize,
        library: bool,
    ) -> Result<(), String> {
        if !self.can_load_downloads() || !pair.can_load_downloads() {
            return Err("Finish the current operation or save your open edits first.".into());
        }
        let (source, reference) = pair
            .pair_editor_paths()
            .ok_or("Preview two different files first.")?;
        let review = pair.review.as_ref().ok_or("Generate a preview first.")?;
        let [top, bottom] = review.tracks(pair.shifted);
        let [fixed, moving] = review.timing.order(top, bottom);
        let [fixed_encoding, moving_encoding] =
            review.timing.order(pair.encoding, pair.secondary_encoding);
        let mut editor = crate::editor_ui::Editor::new(
            moving.to_vec(),
            title,
            language,
            release,
            Some((reference_language, fixed.to_vec())),
            cue,
        )?;
        if moving != review.original_moving.as_slice() {
            editor.set_original(review.original_moving.clone());
        }

        // Do not discard an existing editor until all validation succeeds.
        self.clear_preview();
        self.page = 3;
        self.primary = Some(source.clone());
        self.encoding = moving_encoding;
        self.editor_reference = Some(reference.clone());
        self.secondary_encoding = fixed_encoding;
        self.library_edit = library;
        self.editor_back = false;
        self.editor = editor;
        Ok(())
    }

    fn set_clock(&mut self, bottom: bool) {
        self.clear_preview();
        self.transfer.bottom_timing = Some(bottom);
        self.preview_pair = PairRequest::Preview;
    }

    fn choose_tracks(&mut self, ui: &mut egui::Ui, recent: &RecentTracks) {
        let pair = self.primary.as_ref().zip(self.secondary.as_ref());
        let mut clock = pair.map(|(top, bottom)| {
            *self.transfer.bottom_timing.get_or_insert_with(|| {
                super::transfer::prefer_bottom(recent.language(top), recent.language(bottom))
            })
        });
        let previous = clock;
        let mut changed = false;
        let mut card = |ui: &mut egui::Ui, top| {
            let (path, encoding) = if top {
                (&mut self.primary, &mut self.encoding)
            } else {
                (&mut self.secondary, &mut self.secondary_encoding)
            };
            theme::surface(ui, |ui| {
                changed |= track(ui, top, path, encoding, recent, clock.as_mut());
            });
        };
        if ui.available_width() >= 610. {
            ui.columns(2, |cols| {
                card(&mut cols[0], true);
                card(&mut cols[1], false);
            });
        } else {
            card(ui, true);
            card(ui, false);
        }
        if changed {
            self.clear_preview();
            if let (Some(a), Some(b)) = (&self.primary, &self.secondary) {
                self.transfer.bottom_timing = Some(super::transfer::prefer_bottom(
                    recent.language(a),
                    recent.language(b),
                ));
                self.preview_pair = PairRequest::Preview;
            }
        } else if clock != previous {
            self.set_clock(clock.unwrap_or_default());
        }
    }

    fn dual_navigation(&mut self, ui: &mut egui::Ui, has_pair: bool, tools_allowed: bool) {
        let before = self.dual_tab;
        if !tools_allowed && before == Tab::Tools {
            self.dual_tab = Tab::Compare;
        }
        let wide = ui.available_width() >= 570.;
        let mut swap = false;
        ui.horizontal_wrapped(|ui| {
            let choices = [
                (Tab::Compare, "Compare"),
                (Tab::Playback, "Playback"),
                (Tab::Tools, "More tools"),
                (Tab::Options, "Options"),
            ];
            let n = if !has_pair {
                1
            } else if tools_allowed {
                4
            } else {
                3
            };
            let outer = if wide {
                151.
            } else if has_pair {
                56.
            } else {
                0.
            };
            let width = ((ui.available_width() - outer - 10.) / n as f32).clamp(60., 136.);
            let fill = ui.visuals().widgets.inactive.bg_fill;
            let bg = ui
                .visuals()
                .widgets
                .noninteractive
                .bg_stroke
                .color
                .gamma_multiply(0.47);
            egui::Frame::default()
                .fill(bg)
                .corner_radius(8)
                .inner_margin(3.)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 1.;
                    ui.spacing_mut().button_padding.x = 3.;
                    for (page, caption) in choices {
                        if !has_pair && page != Tab::Options || page == Tab::Tools && !tools_allowed
                        {
                            continue;
                        }
                        let active = page == self.dual_tab;
                        let narrow = width < 92.;
                        let text = if narrow && page == Tab::Tools {
                            "Tools"
                        } else {
                            caption
                        };
                        let text = if narrow && page == Tab::Playback {
                            "Play"
                        } else {
                            text
                        };
                        let caption =
                            egui::RichText::new(text).size(if narrow { 12. } else { 14. });
                        let tab = if active {
                            egui::Button::new(caption.strong()).fill(fill)
                        } else {
                            egui::Button::new(caption).frame_when_inactive(false)
                        };
                        let r = ui.add_sized([width, theme::height(ui)], tab);
                        icons::focus(ui, &r);
                        if active {
                            ui.ctx().accesskit_node_builder(r.id, |node| {
                                node.set_aria_current(egui::accesskit::AriaCurrent::Page)
                            });
                        }
                        if r.clicked() {
                            self.dual_tab = if !has_pair && active {
                                Tab::Compare
                            } else {
                                page
                            };
                        }
                    }
                });
            if has_pair {
                swap = if wide {
                    ui.add(
                        icons::button(ui, Icon::ArrowSwap, "Swap tracks")
                            .frame_when_inactive(false),
                    )
                } else {
                    icons::action(ui, Icon::ArrowSwap, None, "Swap tracks", 40., true)
                }
                .on_hover_text("Switch display order and keep the same reference file.")
                .clicked();
            }
        });
        if swap {
            let bottom = !self.timing().bottom_reference;
            std::mem::swap(&mut self.primary, &mut self.secondary);
            std::mem::swap(&mut self.encoding, &mut self.secondary_encoding);
            self.set_clock(bottom);
        } else if before != self.dual_tab {
            self.status.clear();
            self.reset_scroll = true;
            if self.dual_tab.preview() && self.review.is_none() && has_pair {
                self.preview_pair = PairRequest::Preview;
            }
        }
    }

    fn dual_options(&mut self, ui: &mut egui::Ui, recent: &mut RecentTracks) {
        let mut changed = false;
        theme::surface(ui, |ui| {
            ui.strong("Timing");
            let mut automatic = !self.keep_endings;
            let exact = self.merge_tolerance == Some(0);
            changed |= ui
                .add_enabled(
                    !exact,
                    egui::Checkbox::new(&mut automatic, "Match recurring endings"),
                )
                .changed();
            self.keep_endings = !automatic;
            ui.weak("Adjust repeated differences up to 500 ms on clearly paired lines. The reference stays fixed.");
            ui.horizontal_wrapped(|ui| {
                let label = ui.label("Timing tolerance (ms)");
                changed |= ui
                    .add(
                        egui::DragValue::new(self.merge_tolerance.get_or_insert(200))
                            .range(0..=1000),
                    )
                    .labelled_by(label.id)
                    .changed();
                ui.weak("Set 0 to keep all original boundaries.");
            });
            ui.separator();
            ui.strong("Encoding");
            for (id, name, encoding) in [
                ("primary_encoding", "Top track", &mut self.encoding),
                (
                    "secondary_encoding",
                    "Bottom track",
                    &mut self.secondary_encoding,
                ),
            ] {
                changed |= named_encoding_picker(ui, id, encoding, name);
            }
            ui.checkbox(&mut self.rtl_marks, "Protect RTL punctuation in exports")
                .on_hover_text(
                    "Add invisible direction marks to RTL lines with boundary punctuation.",
                );
            if recent.count() > 0 && ui.button("Clear recent list").clicked() {
                recent.clear();
            }
        });
        if changed {
            let clock = self.transfer.bottom_timing;
            self.clear_preview();
            self.transfer.bottom_timing = clock;
            self.dual_tab = Tab::Options;
        }
    }

    fn compare_files(
        &mut self,
        ui: &egui::Ui,
        fixed: PathBuf,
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
        let timing = self.timing();
        let [encoding, other_encoding] = timing.order(self.encoding, self.secondary_encoding);
        let [_, other_path] = timing.order(self.primary.as_ref(), self.secondary.as_ref());
        let secondary = if preview && other_path == paths.first() {
            other_encoding
        } else {
            Encoding::Auto
        };
        std::thread::spawn(move || {
            let result = (|| -> Result<Preview, String> {
                let upper = read(&fixed, encoding)?;
                let translated = reference
                    .as_ref()
                    .map(|p| read(p, Encoding::Auto))
                    .transpose()?;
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
                        if path == fixed
                            || reference.as_ref() == Some(&path)
                            || episode_warning(&fixed, &path).is_some()
                        {
                            return Err("Duplicate file or different episode".to_owned());
                        }
                        let lower = read(&path, secondary)?;
                        let fit = match &model {
                            Some(m) => m.compare(&upper, &lower)?,
                            None => {
                                crate::matching::estimate(&upper, &lower, translated.as_deref())?
                            }
                        };
                        Ok((fit, lower))
                    })();
                    if cancel.load(std::sync::atomic::Ordering::Acquire) {
                        return Err("Cancelled".into());
                    }
                    let (score, note) = match candidate {
                        Ok((fit, lower)) => {
                            if preview {
                                let review =
                                    Review::evaluate(upper, lower, timing, None, Some(fit))?;
                                return Ok(Preview::Semantic(path, secondary, Box::new(review)));
                            }
                            let e = fit.estimate;
                            let n = e.anchors;
                            let coverage = 100 * n / upper.len();
                            (n,format!("{n} anchors · {coverage}% of reference cues · {:.0} ms residual · {:+.0} ms offset",e.residual_ms,e.offset_ms))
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
            let safe = self
                .primary
                .as_ref()
                .zip(self.secondary.as_ref())
                .is_some_and(|(a, b)| a != b && episode_warning(a, b).is_none());
            self.shifted =
                safe && self.merge_tolerance.unwrap_or(200) <= 200 && review.strong_correction();
            self.status = if self.shifted {
                "Auto-aligned the two subtitle tracks for preview. Check playback before export."
            } else if safe && review.baseline.overlap() >= 90. {
                "The subtitle tracks already overlap closely. Check playback before export."
            } else {
                "Review timing manually. No automatic shift was applied."
            }
            .into();
        }
        self.review = Some(review);
        self.reset_scroll = true;
    }

    fn start_pair(
        &mut self,
        ui: &egui::Ui,
        top: PathBuf,
        bottom: PathBuf,
        reference: Option<PathBuf>,
        request: PairRequest,
    ) {
        let timing = self.timing();
        let (a, b) = (self.encoding, self.secondary_encoding);
        self.clear_preview();
        self.transfer.bottom_timing = Some(timing.bottom_reference);
        let wake = ui.ctx().clone();
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        std::thread::spawn(move || {
            let result = (|| {
                let upper = read(&top, a).map_err(|e| format!("Top track · {e}"))?;
                let lower = read(&bottom, b).map_err(|e| format!("Bottom track · {e}"))?;
                let comparison = reference.map(|p| read(&p, Encoding::Auto)).transpose()?;
                let [fixed, moving] = timing.order(upper, lower);
                Review::evaluate(fixed, moving, timing, comparison.as_deref(), None)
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
                save_new(&path, text.as_bytes())
                    .map_err(|e| format!("Could not save a new file. {e}"))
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
        let current = review.current(self.shifted);
        let [top, bottom] = review.tracks(self.shifted);
        let moving = if review.timing.bottom_reference {
            "top"
        } else {
            "bottom"
        };
        let label = format!("{} timing overlap", overlap_label(current));
        let detail = format!(
            "Both tracks appear for {:.1} of {:.1} subtitled seconds.\nTop cues {} · Bottom cues {} · Cues adjusted {}\nTiming alone cannot verify the translation.",
            current.shared_ms as f64 / 1000.,
            current.active_ms as f64 / 1000.,
            top.len(), bottom.len(), current.adjusted
        );
        let compact = ui.available_width() < 630.;
        let mut caption = None;
        ui.horizontal_wrapped(|ui| {
            let response = ui.strong(&label);
            icons::named(ui, &response, &format!("{label}. {detail}"));
            response.on_hover_text(detail);
            if current.matched_endings > 0 {
                ui.weak("·");
                ui.colored_label(theme::accent(ui.visuals().dark_mode),format!("{} endings matched",current.matched_endings))
                    .on_hover_text("Repeated end-time differences corrected. Disable Match recurring endings in Options to compare.");
            }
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
                        format!("Moved {moving} track {seconds} s {direction}"),
                        "Undo shift",
                    )
                } else {
                    (
                        format!(
                            "Move {moving} track {seconds} s {direction} for {} overlap",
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
            } else if current.adjusted != 0 && current.matched_endings == 0 {
                let unit = if current.adjusted == 1 { "cue" } else { "cues" };
                ui.weak(format!("· {} {unit} adjusted", current.adjusted));
            }
        });
        if let Some(text) = caption {
            ui.label(text);
        }
        if !conflicting_episodes && !review.timing_note.is_empty() {
            ui.weak(&review.timing_note);
        }
    }

    fn review_rows(&mut self, ui: &mut egui::Ui, recent: &RecentTracks) {
        let Some(review) = &self.review else { return };
        let view = review.current(self.shifted);
        let inline_pager = ui.available_width() >= 700.;
        let old_page = self.preview_page;
        let mut new_page = self.preview_page;
        if !view.gaps.is_empty() || (inline_pager && view.count(false) > PAGE) {
            ui.horizontal_wrapped(|ui| {
            if !view.gaps.is_empty()
                && ui
                    .checkbox(
                        &mut self.gaps_only,
                        format!("One track only ({})", view.gaps.len()),
                    )
                    .on_hover_text("Intervals when only one track is visible. A partial interval can belong to a translated line.")
                    .changed()
            {
                new_page = 0;
                self.reset_scroll = true;
            }
            if inline_pager {
                pager(ui, &mut new_page, view.count(self.gaps_only));
            }
        });
        }
        let total = view.count(self.gaps_only);
        if !inline_pager && total > PAGE {
            ui.horizontal(|ui| pager(ui, &mut new_page, total));
        }
        new_page = new_page.min(total.saturating_sub(1) / PAGE);
        self.preview_page = new_page;
        self.reset_scroll |= old_page != new_page;
        if self.dual_tab == Tab::Compare && ui.available_width() >= 480. {
            let table = ui.available_width() >= TABLE_WIDTH;
            ui.horizontal(|ui| {
                if table {
                    ui.vertical(|ui| {
                        ui.set_width(TIME_WIDTH);
                        ui.horizontal(|ui| {
                            ui.strong("Time");
                        });
                    });
                }
                ui.columns(2, |cols| {
                    for (i, path) in [&self.primary, &self.secondary].into_iter().enumerate() {
                        let code = path.as_ref().and_then(|p| recent.language(p));
                        let title = code.map(language::name).unwrap_or(if i == 0 {
                            "Top track"
                        } else {
                            "Bottom track"
                        });
                        let rtl = matches!(code, Some("AR" | "HE" | "FA" | "UR"));
                        let layout = if rtl {
                            egui::Layout::right_to_left(egui::Align::Center)
                        } else {
                            egui::Layout::left_to_right(egui::Align::Center)
                        };
                        cols[i].with_layout(layout, |ui| {
                            if let Some(code) = code {
                                language_ui::badge(ui, code, 26.);
                            }
                            ui.strong(title);
                        });
                    }
                });
            });
            ui.separator();
        }
        let start = new_page * PAGE;
        let end = (start + PAGE).min(total);
        for row in start..end {
            display_row(
                ui,
                view,
                view.index(row, self.gaps_only),
                self.dual_tab == Tab::Playback,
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

    fn dual_tools(
        &mut self,
        ui: &mut egui::Ui,
        recent: &RecentTracks,
        top: &PathBuf,
        bottom: &PathBuf,
    ) {
        let timing = self.timing();
        let [fixed, other] = timing.order(top, bottom);
        // Keep optional actions out of the preview and make the input to each action explicit.
        theme::surface(ui, |ui| self.timing_transfer(ui, top, bottom));
        if self.pending.is_some() {
            return;
        }
        if self.review.is_none() {
            ui.weak("Generate a preview to compare alternate files.");
            return;
        }
        theme::surface(ui, |ui| {
            ui.strong("Compare dialogue");
            ui.weak("Use an existing translation of the reference with the same timestamps.");
            ui.horizontal_wrapped(|ui| {
                if ui.button("Compare translated dialogue…").clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Translated SRT", &["srt"])
                        .pick_file()
                    {
                        self.start_pair(
                            ui,
                            top.clone(),
                            bottom.clone(),
                            Some(path),
                            PairRequest::Manual,
                        );
                        return;
                    }
                }
                if ui.button("Rank translated files…").clicked() {
                    if let Some(reference) = rfd::FileDialog::new()
                        .set_title("Choose a translation of the reference")
                        .add_filter("Translated SRT", &["srt"])
                        .pick_file()
                    {
                        if let Some(files) = rfd::FileDialog::new()
                            .set_title("Choose up to eight alternative tracks")
                            .add_filter("Candidates", &["srt"])
                            .pick_files()
                        {
                            self.compare_files(ui, fixed.clone(), Some(reference), files, false);
                        }
                    }
                }
            });
            if self.pending.is_some() {
                return;
            }
            ui.collapsing("Local Qwen3 comparison",|ui|{
                ui.weak("These actions send dialogue to Ollama on this PC. Install Qwen3 in Translate first.");
                ui.horizontal_wrapped(|ui|{
                    if ui.button("Compare this pair locally").clicked(){
                        self.compare_files(ui,fixed.clone(),None,vec![other.clone()],true);return;
                    }
                    if ui.button("Rank local subtitles…").clicked(){
                        if let Some(files)=rfd::FileDialog::new().set_title("Choose up to eight alternative tracks").add_filter("Candidates",&["srt"]).pick_files(){
                            self.compare_files(ui,fixed.clone(),None,files,false);
                        }
                    }
                });
            });
            if self.pending.is_some() {
                return;
            }
            let mut selected = None;
            for (file, score, note) in &self.comparisons {
                ui.horizontal_wrapped(|ui| {
                    ui.label(file.file_name().unwrap_or_default().to_string_lossy())
                        .on_hover_text(file.display().to_string());
                    ui.weak(note);
                    if *score > 0 && ui.button("Review").clicked() {
                        selected = Some(file.clone());
                    }
                });
            }
            if let Some(path) = selected {
                if self.reference.is_none() {
                    self.compare_files(ui, fixed.clone(), None, vec![path], true);
                    return;
                }
                let [upper, lower] = timing.order(fixed.clone(), path);
                if timing.bottom_reference {
                    self.primary = Some(upper.clone());
                    self.encoding = Encoding::Auto;
                } else {
                    self.secondary = Some(lower.clone());
                    self.secondary_encoding = Encoding::Auto;
                }
                self.start_pair(
                    ui,
                    upper,
                    lower,
                    self.reference.clone(),
                    PairRequest::Manual,
                );
            }
        });
        if self.pending.is_some() {
            return;
        }
        let lang = recent.language(top);
        if matches!(lang, Some("DE" | "EN")) && recent.language(bottom) == Some("AR") {
            theme::surface(ui, |ui| {
                ui.strong("Missing Arabic dialogue");
                ui.weak("Save only complete lines that have no overlapping Arabic subtitle.");
                if ui.button("Translate gaps…").clicked() {
                    let cues = self.review.as_ref().unwrap().untranslated(self.shifted);
                    if cues.is_empty() {
                        self.status = "No completely unmatched top lines.".into();
                    } else if let Some(p) = rfd::FileDialog::new()
                        .set_file_name("unmatched.srt")
                        .add_filter("SRT", &["srt"])
                        .save_file()
                    {
                        match save_new(&p, crate::subtitle_text::write_srt(&cues).as_bytes()) {
                            Ok(()) => self.gap_translation = Some((p, lang == Some("DE"))),
                            Err(e) => self.status = format!("Cannot save unmatched lines. {e}"),
                        }
                    }
                }
            });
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
            let wide = ui.available_width() >= 470.;
            let busy = self.pending.is_some();
            ui.horizontal_wrapped(|ui| {
                theme::page_heading(ui, "File comparison");
                if !busy && wide && self.dual_tab.preview() && self.review.is_some() {
                    ui.add_space((ui.available_size_before_wrap().x - 282.).max(0.));
                    self.export_controls(ui);
                }
            });
            ui.add_enabled_ui(!busy, |ui| self.choose_tracks(ui, recent));
            if busy {
                if let Some(cancel) = &self.model_cancel {
                    let n = self
                        .model_progress
                        .load(std::sync::atomic::Ordering::Acquire);
                    theme::task_progress(
                        ui,
                        &format!("Comparing dialogue · {n} passages processed"),
                        cancel,
                    );
                    return;
                }
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Checking both timelines…");
                });
                return;
            }
            let both = self.primary.as_ref().zip(self.secondary.as_ref());
            let tools_allowed = both.is_some_and(|(top, bottom)| {
                top != bottom && episode_warning(top, bottom).is_none()
            });
            self.dual_navigation(ui, both.is_some(), tools_allowed);
            if self.dual_tab == Tab::Options {
                self.dual_options(ui, recent);
                if self.primary.is_some()
                    && self.secondary.is_some()
                    && ui.button("Return to preview").clicked()
                {
                    self.dual_tab = Tab::Compare;
                    if self.review.is_none() {
                        self.preview_pair = PairRequest::Preview;
                    }
                    ui.ctx().request_repaint();
                }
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
            if self.dual_tab == Tab::Tools && warning.is_none() {
                self.dual_tools(ui, recent, &top, &bottom);
                if !self.status.is_empty() {
                    ui.label(&self.status);
                }
                return;
            }
            if self.review.is_none() {
                if request != PairRequest::Manual
                    || icons::primary(ui, Icon::DocumentSearch, "Generate preview", true, 0.)
                        .clicked()
                {
                    self.start_pair(ui, top.clone(), bottom.clone(), None, request);
                    ui.ctx().request_repaint();
                }
                if !self.status.is_empty() {
                    ui.colored_label(ui.visuals().error_fg_color, &self.status);
                }
                return;
            }
            if !wide {
                ui.horizontal_wrapped(|ui| self.export_controls(ui));
            }
            if !self.status.is_empty() {
                ui.label(&self.status);
            }
            match self.merge_format {
                Export::Separate => {
                    ui.weak(
                        "ASS places the top track above the bottom track in compatible players.",
                    );
                }
                Export::Reversed => {
                    ui.weak(
                        "ASS places the bottom track above the top track. Timing stays the same.",
                    );
                }
                _ => {}
            }
            theme::surface(ui, |ui| {
                self.timing_summary(ui, warning.is_some());
                self.review_rows(ui, recent);
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::subtitle_text::Cue;

    #[test]
    fn changing_the_reference_regenerates_without_reordering_the_files() {
        let dir = std::env::temp_dir().join(format!("subloader-dual-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let top = dir.join("sample.de.srt");
        let bottom = dir.join("sample.ar.srt");
        for (path, text, tail) in [(&top, "DE", 334), (&bottom, "AR", 0)] {
            let cues = [1000, 4000].map(|start| Cue {
                start_ms: start,
                end_ms: start + 1500 + tail,
                text: text.into(),
            });
            std::fs::write(path, crate::subtitle_text::write_srt(&cues)).unwrap();
        }
        let mut tools = Tools::dual();
        tools.primary = Some(top.clone());
        tools.secondary = Some(bottom.clone());
        tools.preview_pair = PairRequest::Preview;
        let ctx = egui::Context::default();
        let mut recent = RecentTracks::default();
        for bottom_reference in [true, false] {
            if !bottom_reference {
                tools.set_clock(false);
            }
            let _ = ctx.run_ui(Default::default(), |ui| tools.show(ui, &mut recent));
            if let Some(rx) = tools.pending.take() {
                let reply = rx
                    .recv_timeout(std::time::Duration::from_secs(5))
                    .unwrap()
                    .unwrap();
                let Preview::Merged(review, request) = reply else {
                    panic!("expected a pair preview")
                };
                tools.accept_pair(review, request);
            }
            let view = tools.review.as_ref().unwrap();
            assert_eq!(view.timing.bottom_reference, bottom_reference);
            assert_eq!(view.baseline.matched_endings, 2);
            assert_eq!(view.baseline.merged.lines(0), ("DE", "AR"));
            assert_eq!(
                view.baseline.merged.cues[0].end_ms,
                if bottom_reference { 2500 } else { 2834 }
            );
            assert_eq!(tools.primary.as_ref(), Some(&top));
            assert_eq!(tools.secondary.as_ref(), Some(&bottom));
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn timeline_handoff_keeps_preview_clock_original_and_unsaved_work() {
        let mut pair = Tools::dual();
        let top = PathBuf::from("episode.de.srt");
        let bottom = PathBuf::from("episode.ar.srt");
        pair.primary = Some(top.clone());
        pair.secondary = Some(bottom.clone());
        for bottom_reference in [false, true] {
            let make = |text: &str, tail: u64| {
                [1000, 4000]
                    .map(|start| Cue {
                        start_ms: start,
                        end_ms: start + 1500 + tail,
                        text: text.into(),
                    })
                    .to_vec()
            };
            let fixed = make("Reference", 0);
            let original = make("Editable", 334);
            let timing = Timing {
                bottom_reference,
                tolerance: 200,
                match_endings: true,
            };
            pair.review = Some(Box::new(
                Review::evaluate(fixed.clone(), original.clone(), timing, None, None).unwrap(),
            ));
            let [reference, source] = timing.order(&top, &bottom);
            let mut tools = Tools::default();
            let open = |t: &mut Tools| {
                t.open_pair_editor(
                    &pair,
                    "Episode".into(),
                    ["DE".into(), "AR".into()],
                    "Release".into(),
                    1,
                    true,
                )
            };
            open(&mut tools).unwrap();
            assert_eq!(tools.editor_location(), Some((source.as_path(), 1)));
            assert_eq!(tools.editor_reference.as_ref(), Some(reference));
            assert_eq!(
                tools.editor.reference_snapshot(),
                Some(("AR".into(), fixed))
            );
            assert_eq!(tools.editor.for_save().unwrap(), make("Editable", 0));
            assert!(tools.has_unsaved_edits());
            assert!(open(&mut tools).is_err());
            assert_eq!(tools.primary.as_ref(), Some(source));
            assert_eq!(pair.review.as_ref().unwrap().original_moving, original);
        }
        pair.review = Some(shifted_pair());
        for shifted in [false, true] {
            pair.shifted = shifted;
            let mut tools = Tools::default();
            tools
                .open_pair_editor(
                    &pair,
                    "Episode".into(),
                    ["AR".into(), "DE".into()],
                    String::new(),
                    0,
                    false,
                )
                .unwrap();
            assert_eq!(
                tools.editor.for_save().unwrap(),
                pair.review.as_ref().unwrap().tracks(shifted)[1]
            );
            assert_eq!(tools.has_unsaved_edits(), shifted);
        }
    }

    #[test]
    fn compare_keeps_optional_workflows_off_the_preview() {
        let ctx = egui::Context::default();
        theme::apply_theme(&ctx, false, false, true);
        let mut recent = RecentTracks::default();
        let mut tools = Tools::dual();
        tools.primary = Some("sample.de.srt".into());
        tools.secondary = Some("sample.ar.srt".into());
        tools.review = Some(shifted_pair());
        for width in [310., 480., 620., 950.] {
            for tab in [Tab::Compare, Tab::Playback, Tab::Options, Tab::Tools] {
                tools.dual_tab = tab;
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 1100.),
                    )),
                    ..Default::default()
                };
                let out = ctx.run_ui(input, |ui| {
                    tools.show(ui, &mut recent);
                    assert!(
                        ui.min_rect().width() <= width + 1.,
                        "tab {} {:?} exceeds {width}",
                        tab as u8,
                        ui.min_rect()
                    );
                });
                let text = out
                    .shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        egui::Shape::Text(t) => Some(t.galley.text()),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                assert_eq!(text.contains("Save review"), tab == Tab::Tools);
                assert_eq!(
                    text.contains("Match recurring endings"),
                    tab == Tab::Options
                );
                assert_eq!(text.contains("timing overlap"), tab.preview());
            }
        }
    }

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
        recent.select_pair(
            1,
            ("DE".into(), "Show.S02E03.de.srt".into()),
            ("AR".into(), "Show.S02E03.ar.srt".into()),
        );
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
                egui::Shape::Text(t)
                    if matches!(t.galley.text(), "Preview shift" | "Undo shift") =>
                {
                    Some((
                        t.galley.text().to_owned(),
                        t.visual_bounding_rect().center(),
                    ))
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
