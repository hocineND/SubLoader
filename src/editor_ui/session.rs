//! Only one clock and one working copy. A proposal is detached from the
//! history until accepted. Async jobs never hold a reference to the document.
use super::{
    media::Media,
    timeline::{Playback, Timeline},
    Cue, Editor,
};
use crate::{subtitle_clean, subtitle_formats::Format, subtitle_text::write_srt};
use eframe::egui;
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Destination {
    Search,
    Translate,
    Inspect,
    ImportSettings,
    Review,
    Open,
    Secondary,
    Reference,
    RemoveReference,
    Swap,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Tray {
    #[default]
    Closed,
    Open,
    Sync,
    Clean,
    More,
    Properties,
    Export,
    Manual,
    Timing,
    Validate,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum ToolGroup {
    #[default]
    Auto,
    Closed,
    Edit,
    Sync,
}

#[derive(Default)]
pub(super) struct Session {
    pub play: Playback,
    pub timeline: Timeline,
    pub media: Media,
    pub media_path: Option<PathBuf>,
    pub tray: Tray,
    pub tools: ToolGroup,
    pub additive_selection: bool,
    pub pending: Option<Receiver<Result<Proposal, String>>>,
    pub proposal: Option<Proposal>,
    pub auto_preview: bool,
    pub auto_only: bool,
    pub analysis: Option<Receiver<Result<Proposal, String>>>,
    pub automatic: Option<Proposal>,
    pub review_cursor: usize,
    pub review_filter: usize,
    pub reference_fragments: std::collections::BTreeMap<usize, ReferenceSplit>,
    pub clean: subtitle_clean::Options,
    pub strip: bool,
    pub hearing: bool,
    pub factor: String,
    pub shift: i64,
    pub pins: String,
    pub ai: bool,
    pub keep_ends: bool,
    pub cuts: bool,
    pub export_format: Format,
    pub export_bom: bool,
    pub reference_first: bool,
    pub dual: bool,
    pub dual_open: bool,
    pub dual_preview: bool,
    pub validating: bool,
    pub inspector_preview: bool,
    pub inspector_width: f32,
    pub finding_filter: usize,
    pub left: f32,
    pub upper: f32,
    pub fullscreen: bool,
    pub list_only: bool,
    pub hide_preview: bool,
    pub hide_text: bool,
    pub generation: u64,
    pub focus_find: bool,
    pub find_open: bool,
    pub detail: bool,
    pub max_end: u64,
    pub main: Index,
    pub other: Index,
    last: Option<Instant>,
}

impl Session {
    pub fn tool_group(&self) -> ToolGroup {
        match self.tools {
            ToolGroup::Auto if self.dual_open => ToolGroup::Sync,
            ToolGroup::Auto => ToolGroup::Closed,
            group => group,
        }
    }

    pub fn inline_edit(&self, width: f32) -> bool {
        self.tool_group() == ToolGroup::Edit && width >= 1250.
    }
}

// Logical fragments are views of a locked parent cue. They never enter either
// parsed reference or timeline; only the grouped final correspondence is timed.
#[derive(Clone, Debug)]
pub(super) struct ReferenceSplit {
    pub cut: usize,
    pub selected: usize,
    pub targets: [Option<usize>; 2],
}
impl ReferenceSplit {
    pub fn new(text: &str) -> Result<Self, String> {
        // Choose a line boundary first, otherwise the whitespace nearest the
        // centre. Refuse markup-internal cuts until an explicit text parser
        // can safely expose them.
        if text.contains(['<', '{']) {
            return Err("Choose an unstyled reference cue for text-only splitting.".into());
        }
        let first = text
            .find(|c: char| !c.is_whitespace())
            .ok_or("Both reference fragments need text.")?;
        let last = text
            .rfind(|c: char| !c.is_whitespace())
            .ok_or("Both reference fragments need text.")?;
        let cut = text
            .char_indices()
            .filter(|(i, c)| c.is_whitespace() && *i > first && *i < last)
            .min_by_key(|(i, c)| (if *c == '\n' { 0 } else { 1 }, i.abs_diff(text.len() / 2)))
            .map(|(i, _)| i)
            .ok_or("Both reference fragments need text.")?;
        Ok(Self {
            cut,
            selected: 0,
            targets: [None, None],
        })
    }
    pub fn parts<'a>(&self, text: &'a str) -> [&'a str; 2] {
        let (a, b) = text.split_at(self.cut);
        [a.trim(), b.trim()]
    }
}

pub(super) struct Proposal {
    pub cues: Vec<Cue>,
    pub summary: String,
    pub changed: Vec<usize>,
    pub removed: usize,
    pub timing: bool,
    pub speaker_styles: bool,
    pub retained: Option<Vec<usize>>,
    pub offline: Option<super::offline::Review>,
}

impl Proposal {
    pub fn new(old: &[Cue], cues: Vec<Cue>, summary: String) -> Result<Self, String> {
        if cues.is_empty() {
            return Err("The operation would remove every line.".into());
        }
        let changed: Vec<_> = cues
            .iter()
            .enumerate()
            .filter_map(|(i, c)| (old.get(i) != Some(c)).then_some(i))
            .collect();
        let removed = old.len().saturating_sub(cues.len());
        if changed.is_empty() && removed == 0 {
            return Err(format!("No changes needed · {summary}"));
        }
        Ok(Self {
            cues,
            summary,
            changed,
            removed,
            timing: false,
            speaker_styles: false,
            retained: None,
            offline: None,
        })
    }
}

// Sorted indices and prefix maxima also support overlapping speakers and
// out-of-order input without scanning an episode for each visible row.
#[derive(Default)]
pub(super) struct Index {
    order: Vec<usize>,
    ends: Vec<u64>,
}
impl Index {
    pub fn new(cues: &[Cue]) -> Self {
        let mut order: Vec<_> = (0..cues.len()).collect();
        order.sort_by_key(|&i| cues[i].start_ms);
        let mut end = 0;
        let ends = order
            .iter()
            .map(|&i| {
                end = end.max(cues[i].end_ms);
                end
            })
            .collect();
        Self { order, ends }
    }
    pub fn active<'a>(
        &'a self,
        cues: &'a [Cue],
        l: u64,
        r: u64,
    ) -> impl Iterator<Item = usize> + 'a {
        let first = self.ends.partition_point(|&e| e <= l);
        self.order[first..]
            .iter()
            .copied()
            .take_while(move |&i| cues[i].start_ms < r)
            .filter(move |&i| cues[i].end_ms > l)
    }
}
impl Session {
    pub fn advance(&mut self, delta: u64, selected: &Cue) {
        let pb = &mut self.play;
        if !pb.playing {
            return;
        }
        if pb.loop_cue && selected.end_ms > selected.start_ms && selected.start_ms < pb.duration {
            let end = selected.end_ms.min(pb.duration);
            let len = end - selected.start_ms;
            pb.position = selected.start_ms
                + (pb
                    .position
                    .saturating_sub(selected.start_ms)
                    .saturating_add(delta))
                    % len;
        } else {
            pb.position = pb.position.saturating_add(delta).min(pb.duration);
            if pb.position >= pb.duration {
                pb.playing = false;
            }
        }
    }
}

impl Editor {
    pub(super) fn reindex(&mut self) {
        self.sdh.ensure_tracks(
            &self.cues,
            self.reference.as_ref().map_or(&[], |r| r.1.as_slice()),
        );
        self.session.timeline.reindex(
            &self.cues,
            self.reference.as_ref().map_or(&[][..], |r| r.1.as_slice()),
        );
        self.session.main = Index::new(&self.cues);
        self.session.other =
            Index::new(self.reference.as_ref().map_or(&[][..], |r| r.1.as_slice()));
        self.session.max_end =
            self.session
                .main
                .ends
                .last()
                .copied()
                .unwrap_or(0)
                .max(if self.session.dual_open {
                    self.session.other.ends.last().copied().unwrap_or(0)
                } else {
                    0
                });
        self.session.play.duration = self
            .session
            .media
            .duration()
            .unwrap_or(self.session.max_end);
        self.refresh_alignment();
    }
    pub(crate) fn set_reference(&mut self, reference: Option<(String, Vec<Cue>)>) {
        self.session.auto_only = false;
        self.forget_link_history();
        self.grid = Default::default();
        self.session.dual_open = reference.is_some();
        self.session.tools = ToolGroup::Auto;
        self.session.additive_selection = false;
        self.session.auto_preview = reference.is_some();
        self.reference = reference;
        self.properties[1] = None;
        self.session.reference_fragments.clear();
        self.sdh
            .set_other(self.reference.as_ref().map_or(&[], |r| r.1.as_slice()));
        self.bind_links(true);
        self.session.tray = Tray::Closed;
        self.session.pins.clear();
        self.session.ai = false;
        self.session.pending = None;
        self.session.proposal = None;
        self.session.dual = false;
        self.reindex();
        self.load_sdh_overrides(false);
    }
    pub(crate) fn snapshot(&mut self) -> Result<(String, Vec<Cue>), String> {
        self.commit()?;
        Ok((self.language.clone(), self.cues.clone()))
    }
    pub(crate) fn reference_snapshot(&self) -> Option<(String, Vec<Cue>)> {
        self.reference.clone()
    }
    pub(crate) fn swapped_from(&mut self, old: &mut Editor) {
        self.adopt_transport(old);
        self.links = old
            .links
            .iter()
            .map(|g| super::links::Link {
                shared_reference: g.shared_reference,
                main: g.other.clone(),
                other: g.main.clone(),
                before: None,
            })
            .collect();
        self.grid.matching = old.grid.matching;
        self.sdh = std::mem::take(&mut old.sdh);
        self.sdh.swap();
        self.refresh_alignment();
    }
    pub(crate) fn adopt_transport(&mut self, old: &mut Editor) {
        let s = &mut self.session;
        old.pause();
        s.dual_open = true;
        s.dual_preview = old.session.dual_preview;
        s.media_path = old.session.media_path.take();
        s.media = std::mem::take(&mut old.session.media);
        s.play = std::mem::take(&mut old.session.play);
        s.media.seek();
        self.reindex();
    }
    pub(crate) fn pause(&mut self) {
        self.session.play.playing = false;
        self.session.last = None;
    }
    pub(crate) fn suspend(&mut self, ctx: &egui::Context) {
        self.pause();
        if self.session.media_path.is_some() {
            self.session.media.update(
                ctx,
                self.session.play.position,
                false,
                self.session.play.volume,
            );
        }
    }
    pub(super) fn cue_seek(&mut self) {
        self.session.play.position = self.cues[self.selected].start_ms;
        self.session.last = None;
    }
    pub(super) fn tick(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        let s = &mut self.session;
        s.play.duration = s.media.duration().unwrap_or(s.max_end);
        s.play.position = s.play.position.min(s.play.duration);
        if s.play.playing {
            let previous = s.last.unwrap_or(now);
            let dt = now.saturating_duration_since(previous).as_millis() as u64;
            s.last = Some(previous + Duration::from_millis(dt));
            let selected = self
                .grid
                .other_selected
                .and_then(|i| self.reference.as_ref()?.1.get(i))
                .unwrap_or(&self.cues[self.selected]);
            s.advance(dt, selected);
            ctx.request_repaint_after(Duration::from_millis(16));
        } else {
            s.last = None;
        }
    }
    pub(super) fn follow(&mut self, ctx: &egui::Context) {
        let time = self.session.play.position;
        // Never steal the caret from a draft. The preview continues playing.
        if !self.dirty && !ctx.egui_wants_keyboard_input() && !self.session.play.loop_cue {
            if let (Some(current), Some((_, track))) =
                (self.grid.other_selected, self.reference.as_ref())
            {
                if let Some(i) = self
                    .session
                    .other
                    .active(track, time, time.saturating_add(1))
                    .next()
                {
                    if i != current {
                        self.grid.other_selected = Some(i);
                        self.reveal = true;
                    }
                }
                return;
            }
            let next = self
                .session
                .main
                .active(&self.cues, time, time.saturating_add(1))
                .next();
            if let Some(i) = next {
                if i != self.selected {
                    self.select(i)
                }
            }
        }
    }
    pub(super) fn toggle_play(&mut self) {
        let p = &mut self.session.play;
        if !p.playing && p.position >= p.duration {
            p.position = 0;
        }
        p.playing = !p.playing;
    }
    pub(super) fn start_conversion(&mut self, ctx: &egui::Context, status: &mut String) {
        if !self.session.auto_preview || !self.dual_open() || self.busy() {
            return;
        }
        self.session.auto_preview = false;
        if let [Some(a), Some(b)] = &self.properties {
            if let Some(reason) = a.warnings(b).into_iter().find(|w| {
                [
                    "IMDb ID:", "TMDb ID:", "Season:", "Episode:", "Year:", "Edition:",
                ]
                .iter()
                .any(|key| w.starts_with(key))
            }) {
                *status = format!("Check reference before Smart Sync · {reason}");
                return;
            }
        }
        match self.convert(ctx) {
            Ok(()) => (),
            Err(e) => *status = e,
        }
    }

    pub(super) fn convert(&mut self, ctx: &egui::Context) -> Result<(), String> {
        self.run_sync(ctx, false, true)?;
        self.session.analysis = self.session.pending.take();
        Ok(())
    }

    pub(super) fn sync(&mut self, ctx: &egui::Context, manual: bool) -> Result<(), String> {
        self.run_sync(ctx, manual, false)
    }

    fn run_sync(&mut self, ctx: &egui::Context, manual: bool, convert: bool) -> Result<(), String> {
        self.session.auto_preview = false;
        self.session.analysis = None;
        self.session.automatic = None;
        self.commit()?;
        let source = self.cues.clone();
        let reference = self
            .reference
            .as_ref()
            .filter(|_| self.session.dual_open)
            .map(|r| r.1.clone());
        let links = if manual { vec![] } else { self.links.clone() };
        if !manual && reference.is_none() {
            return Err("Open a timing reference first.".into());
        }
        let metadata = reference.as_ref().filter(|_| !manual).map(|r| {
            (
                self.metadata(true, 0..source.len()),
                self.metadata(false, 0..r.len()),
            )
        });
        let dialogue = if !manual
            && (self.sdh_dialogue_only(true) || self.sdh_dialogue_only(false))
            && self.session.pins.trim().is_empty()
        {
            let evidence = |main, n| {
                let dialogue_only = self.sdh_dialogue_only(main);
                (0..n)
                    .filter(|&i| {
                        !dialogue_only
                            || self.sdh_kind(main, i).is_none()
                            || super::links::lookup(&links, main, i).is_some()
                    })
                    .collect::<Vec<_>>()
            };
            let a = evidence(true, source.len());
            let m = reference.as_ref().map_or(0, Vec::len);
            let b = evidence(false, m);
            (a.len() != source.len() || b.len() != m).then_some((a, b))
        } else {
            None
        };
        let release_hint = if manual {
            None
        } else {
            self.properties[0]
                .as_ref()
                .zip(self.properties[1].as_ref())
                .map(|(a, b)| (a.ratio(b), a.warnings(b)))
        };
        let s = &mut self.session;
        let mode = if manual {
            "combined"
        } else if s.cuts {
            "adaptive"
        } else {
            "auto"
        };
        let pins = if manual {
            String::new()
        } else {
            s.pins.clone()
        };
        let factor = if s.factor.trim().is_empty() {
            "1".to_string()
        } else {
            s.factor.clone()
        };
        let (offset, ai, ends) = (s.shift.to_string(), !manual && s.ai, !s.keep_ends);
        let (tx, rx) = mpsc::channel();
        s.pending = Some(rx);
        let wake = ctx.clone();
        std::thread::spawn(move || {
            let result = (|| {
                let target = reference.as_deref().unwrap_or(&source);
                let fit = |r: &[Cue], c: &[Cue], groups: &[super::links::Link]| {
                    if groups.is_empty() {
                        crate::time_fit::cascade_release(
                            r,
                            c,
                            mode,
                            &pins,
                            &factor,
                            &offset,
                            ai,
                            ends,
                            release_hint.as_ref().and_then(|(rate, _)| *rate),
                        )
                        .map(|result| (result.cues, result.note))
                    } else {
                        super::anchored::fit(r, c, groups, ai, ends, mode == "adaptive")
                    }
                };
                let Some(metadata) = metadata else {
                    let (out, summary) = fit(target, &source, &[])?;
                    let mut proposal = Proposal::new(&source, out, summary)?;
                    proposal.timing = true;
                    return Ok(proposal);
                };
                let mut clock = source.clone();
                super::offline::restore_clock(&mut clock, &links);
                let fitted = if let Some((a, b)) = dialogue {
                    super::anchored::dialogue_fit(&clock, target, &a, &b, links.clone(), fit)
                } else {
                    fit(target, &clock, &links)
                };
                // A short excerpt may have no global rhythm to estimate, yet
                // still contain excellent local pairs, even a single 1:2.
                let (out, summary) = match fitted {
                    Ok(result) => result,
                    Err(_)
                        if links.is_empty()
                            && pins.trim().is_empty()
                            && !source.is_empty()
                            && !target.is_empty()
                            && [source.as_slice(), target].iter().all(|track| {
                                track.windows(2).all(|p| p[0].start_ms <= p[1].start_ms)
                                    && track
                                        .iter()
                                        .all(|c| c.start_ms < c.end_ms && c.end_ms < 3_600_000_000)
                            }) =>
                    {
                        (
                            clock,
                            "Local matches only · no reliable overall timing change".to_owned(),
                        )
                    }
                    Err(e) => return Err(e),
                };
                let anchors = if links.is_empty() {
                    super::translated::confirmed(&source, target, &[], &pins)?
                } else {
                    links
                };
                let mut summary = summary;
                if let Some((_, warnings)) = &release_hint {
                    if !warnings.is_empty() {
                        summary
                            .push_str(&format!(" · Release differences: {}", warnings.join("; ")));
                    }
                }
                super::offline::propose_mode(
                    &source, target, &out, &anchors, metadata, summary, convert,
                )
            })();
            let _ = tx.send(result);
            wake.request_repaint();
        });
        Ok(())
    }
    pub(crate) fn undo_auto_before_swap(&mut self) {
        if self.session.auto_only && !self.dirty && !self.busy() {
            self.undo();
        }
    }

    pub(super) fn finish_conversion(
        &mut self,
        mut p: Proposal,
        status: &mut String,
    ) -> Result<(), String> {
        use super::offline::Status;
        let Some(review) = p.offline.as_mut() else {
            return Ok(());
        };
        let count: usize = review
            .rows
            .iter()
            .filter(|r| matches!(r.state, Status::High | Status::Converted))
            .map(|r| r.main.len())
            .sum();
        let pending = review
            .rows
            .iter()
            .filter(|r| r.state == Status::Review)
            .count();
        let unmatched = review
            .rows
            .iter()
            .filter(|r| r.state == Status::Unmatched && !r.main.is_empty())
            .count();
        let clean = !self.has_edits();
        if !p.changed.is_empty()
            && (count > 0 || review.rows.iter().any(|r| r.state == Status::Manual))
        {
            // Apply one atomic working-copy change. Rebase outstanding choices
            // on the converted rows, including any earlier splits or merges.
            self.apply_offline(review)?;
            self.session.auto_only = clean && self.has_edits();
            self.sync_history.push(p.summary.clone());
            if self.sync_history.len() > 32 {
                self.sync_history.remove(0);
            }
            let mut cursor = 0;
            for r in &mut review.rows {
                let n = if r.accept && !r.after.is_empty() {
                    r.after.len()
                } else {
                    r.main.len()
                };
                r.main = cursor..cursor + n;
                r.baseline = self.cues[r.main.clone()].to_vec();
                cursor += n;
            }
            p.changed.clear();
            p.removed = 0;
            *status=format!("{count} cues synced · {pending} to review · {unmatched} unmatched · Undo available");
        } else {
            *status = format!("{count} matched · {pending} to review · {unmatched} unmatched");
        }
        self.show_auto_groups(review);
        self.session.automatic = Some(p);
        Ok(())
    }

    pub(super) fn stage_review(&mut self, p: Proposal) {
        let cursor = p.offline.as_ref().and_then(|r| {
            r.rows
                .iter()
                .position(|row| row.state == super::offline::Status::Review)
        });
        self.session.review_filter = if cursor.is_some() { 0 } else { 2 };
        let index = cursor.unwrap_or(0);
        self.session.review_cursor = index;
        self.session.proposal = Some(p);
        self.focus_review(index);
    }
    pub(super) fn poll(&mut self, status: &mut String) {
        if let Some(task) = self.session.analysis.as_ref() {
            match task.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return,
                Ok(Ok(p)) if !self.busy() && !self.dirty && self.dual_open() => {
                    self.session.analysis = None;
                    if let Err(message) = self.finish_conversion(p, status) {
                        *status = message;
                    }
                }
                Ok(Err(message)) => {
                    self.session.analysis = None;
                    *status = message;
                }
                _ => self.session.analysis = None,
            }
        }
        if let Some(task) = self.session.pending.as_ref() {
            let result = match task.try_recv() {
                Ok(r) => r,
                Err(mpsc::TryRecvError::Disconnected) => Err("Sync worker stopped.".into()),
                Err(mpsc::TryRecvError::Empty) => return,
            };
            self.session.pending = None;
            match result {
                Ok(p) => {
                    self.stage_review(p);
                }
                Err(e) => *status = e,
            }
        }
    }
    pub(super) fn clean(&mut self) -> Result<(), String> {
        self.commit()?;
        let mut copy = self.cues.clone();
        if self.session.hearing {
            // A whole bracketed sound description is optional. Preserve
            // speaker tags with speech and all ordinary text.
            for c in &mut copy {
                c.text = c
                    .text
                    .lines()
                    .filter(|l| {
                        let l = l.trim();
                        !(l.starts_with('[')
                            && l.ends_with(']')
                            && !l[1..l.len() - 1].contains([']', '[']))
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
            }
            copy.retain(|c| !c.text.trim().is_empty());
        }
        if self.session.strip {
            for c in &mut copy {
                c.text = super::formatting::plain(&c.text);
            }
        }
        let (cleaned, stats) = subtitle_clean::clean(copy, self.session.clean);
        if !self.links.is_empty() && (stats.reordered || cleaned.len() != self.cues.len()) {
            return Err("Cleanup would move or remove matched cues. Disable sorting and removals or unlink first.".into());
        }
        let note = format!(
            "{} trimmed · {} duplicates · {} lines remaining",
            stats.trimmed,
            stats.duplicates,
            cleaned.len()
        );
        self.session.proposal = Some(Proposal::new(&self.cues, cleaned, note)?);
        Ok(())
    }
    pub(super) fn apply_proposal(&mut self) -> Result<(), String> {
        let mut proposal = self
            .session
            .proposal
            .take()
            .ok_or("Preview the change first.")?;
        let n = self.cues.len();
        if proposal.speaker_styles {
            self.sdh.register_styles();
        }
        if let Some(review) = &proposal.offline {
            if let Err(message) = self.apply_offline(review) {
                proposal.summary.clone_from(&message);
                self.session.proposal = Some(proposal);
                return Err(message);
            }
        } else if let Some(kept) = proposal.retained {
            self.apply_filtered(proposal.cues, &kept)?;
        } else if proposal.timing
            && self.links.iter().any(|g| g.before.is_some())
            && proposal.cues.len() == n
            && proposal
                .cues
                .iter()
                .zip(&self.cues)
                .all(|(a, b)| a.text == b.text)
        {
            // A whole-track timing change, including translation-assisted sync,
            // consumes the old anchor offsets just like offline matching.
            let mut links = self.links.clone();
            for link in &mut links {
                link.before = None;
            }
            self.commit_matches(
                0..n,
                proposal.cues,
                &(0..n).collect::<Vec<_>>(),
                links,
                self.selected,
            )?;
        } else {
            self.replace_range(0, n, proposal.cues, self.selected)?;
        }
        if proposal.timing {
            self.sync_history.push(proposal.summary.clone());
            if self.sync_history.len() > 32 {
                self.sync_history.remove(0);
            }
        }
        self.cue_seek();
        self.session.tray = Tray::Closed;
        Ok(())
    }
    pub(crate) fn export_bytes(&self, text: &str) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(text.len() + 3);
        if self.session.export_bom { bytes.extend_from_slice(&[0xef, 0xbb, 0xbf]); }
        bytes.extend_from_slice(text.as_bytes());
        bytes
    }

    fn export_content(&mut self) -> Result<String, String> {
        self.commit()?;
        let f = self.session.export_format;
        let output = if f == Format::Ass && self.sdh.export_styles {
            self.styled_ass(self.session.dual)?
        } else {
            let mut copy = self.cues.clone();
            if self.session.dual {
                let (_, other) = self.reference.as_ref().ok_or("Choose a reference first.")?;
                copy = if self.session.reference_first {
                    crate::subtitle_ops::merge_tracks(other, &copy)?.cues
                } else {
                    crate::subtitle_ops::merge_tracks(&copy, other)?.cues
                };
            }
            if f == Format::Srt {
                write_srt(&copy)
            } else {
                for cue in &mut copy {
                    cue.text = super::formatting::plain(&cue.text);
                }
                crate::subtitle_formats::write(&copy, f)?
            }
        };
        Ok(output)
    }

    pub(super) fn export_other(&mut self) -> Result<Option<PathBuf>, String> {
        let output = self.export_content()?;
        let f = self.session.export_format;
        let Some(p) = rfd::FileDialog::new()
            .add_filter(f.label(), &[f.ext()])
            .set_file_name(format!(
                "{}.{}",
                if self.session.dual {
                    "bilingual"
                } else {
                    "edited"
                },
                f.ext()
            ))
            .save_file()
        else {
            return Ok(None);
        };
        if !p
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case(f.ext()))
        {
            return Err(format!("Use a .{} filename.", f.ext()));
        }
        crate::tools_ui::save_new(&p, &self.export_bytes(&output))
            .map_err(|e| format!("Choose a new file. {e}"))?;
        if let Err(e) = self.inherit_export(&p, self.session.dual) {
            return Err(format!(
                "File exported to {} but metadata could not be saved: {e}",
                p.display()
            ));
        }
        Ok(Some(p))
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn bilingual_export_respects_top_line_and_encoding() {
        let mut e = super::super::tests_for_studio();
        let other = e.cues.iter().map(|c| super::Cue {text:"مرحبا".into(), ..c.clone()}).collect();
        e.set_reference(Some(("AR".into(), other)));
        e.session.dual = true;
        let editable_first = e.export_content().unwrap();
        assert!(editable_first.contains("Alpha beta\nمرحبا") || editable_first.contains("Alpha beta\r\nمرحبا"));
        e.session.reference_first = true;
        let reference_first = e.export_content().unwrap();
        assert!(reference_first.contains("مرحبا\nAlpha beta") || reference_first.contains("مرحبا\r\nAlpha beta"));
        assert!(!e.export_bytes(&reference_first).starts_with(&[0xef,0xbb,0xbf]));
        e.session.export_bom = true;
        assert!(e.export_bytes(&reference_first).starts_with(&[0xef,0xbb,0xbf]));
    }

    #[test]
    fn no_media_clock_loops_and_stops() {
        let mut e = super::super::tests_for_studio();
        e.toggle_play();
        e.session.advance(475, &e.cues[0]);
        assert_eq!(e.session.play.position, 475);
        e.session.play.loop_cue = true;
        e.session.advance(750, &e.cues[0]);
        assert_eq!(e.session.play.position, 225);
        e.session.play.loop_cue = false;
        e.session.advance(4000, &e.cues[0]);
        assert_eq!(e.session.play.position, 3000);
        assert!(!e.session.play.playing);
    }
    #[test]
    fn stage_clean_and_undo_without_mutating_reference() {
        let mut e = super::super::tests_for_studio();
        let mut original = e.cues.clone();
        e.set_reference(Some(("AR".into(), original.clone())));
        original[0].text = "[Bell]\nAlpha".into();
        e.splice(0, original.len(), original.clone(), 0);
        e.session.hearing = true;
        e.clean().unwrap();
        assert_eq!(e.cues, original);
        e.apply_proposal().unwrap();
        assert_eq!(e.cues[0].text, "Alpha");
        e.undo();
        assert_eq!(e.cues, original);
        assert_eq!(e.reference.as_ref().unwrap().1[0].text, "Alpha beta");
    }
}
