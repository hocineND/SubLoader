//! Cached, adaptive result list with a virtualized flattened hierarchy.
use crate::search_ui::Provider;
use crate::{
    language::name as language_name,
    language_ui,
    model::Subtitle,
    result_tree::{self, Group},
};
use eframe::egui;

pub(crate) enum Selection {
    One(usize),
    Save(Vec<usize>),
    Dual([usize; 2]),
    VideoPair([usize; 2]),
    Preview(usize),
    Translate(usize),
}
use std::collections::{BTreeMap, HashMap};
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Node {
    Movies,
    Season(u32),
    Episode(u32, Group),
    Unknown,
}
#[derive(Clone)]
enum Row {
    Header(Node, String, usize),
    Subtitle(usize, usize),
}
struct Entry {
    id: String,
    key: String,
    classification: Option<(u32, Group)>,
}
#[derive(Default)]
struct SeasonSummary {
    count: usize,
    groups: BTreeMap<Group, usize>,
}

fn season_label(season: u32) -> String {
    if season == 0 {
        "Specials".into()
    } else {
        format!("Season {season:02}")
    }
}

#[derive(Default)]
pub(crate) struct ResultsView {
    entries: Vec<Entry>,
    checked: Vec<usize>,
    compare: usize,
    basis: Option<crate::compatibility::Reference>,
    ratings: Vec<crate::compatibility::Rating>,
    best: Vec<bool>,
    by_match: bool,
    footer_height: f32,
    rows: Vec<Row>,
    expanded: HashMap<Node, bool>,
    filter: String,
    language: String,
    grouped: bool,
    dirty: bool,
    visible: usize,
    seasons: BTreeMap<u32, SeasonSummary>,
    selected_season: Option<u32>,
    selected_group: Option<Group>,
    reset_scroll: bool,
    sources: Vec<Provider>,
    source: Provider,
    suggested: Option<[usize; 2]>,
    // A video with insufficient evidence must never fall back to a text-only pair.
    video_search: bool,
    video_pair: Option<[usize; 2]>,
}
fn name(sub: &Subtitle) -> &str {
    if sub.release_name.is_empty() {
        &sub.name
    } else {
        &sub.release_name
    }
}
fn provider(sub: &Subtitle) -> &'static str {
    Provider::for_subtitle(sub).label()
}
impl ResultsView {
    pub(crate) fn for_video(&mut self, pair: Option<[usize; 2]>) {
        self.video_search = true;
        self.video_pair = pair;
        self.dirty = true;
    }

    pub(crate) fn is_video_pair(&self, pair: [usize; 2]) -> bool {
        self.video_pair == Some(pair) && self.suggested == Some(pair)
    }

    pub fn has_selection(&self) -> bool {
        !self.checked.is_empty()
    }
    pub(crate) fn reset(&mut self, subs: &[Subtitle]) {
        *self = Self::default();
        self.entries = subs
            .iter()
            .map(|s| Entry {
                id: crate::downloads::key(s),
                key: format!(
                    "{} {} {} {} {}",
                    name(s),
                    s.name,
                    provider(s),
                    s.language,
                    language_name(&s.language)
                )
                .to_lowercase(),
                classification: result_tree::classify(s),
            })
            .collect();
        for sub in subs {
            let source = Provider::for_subtitle(sub);
            if !self.sources.contains(&source) {
                self.sources.push(source);
            }
        }
        for entry in &self.entries {
            if let Some((season, group)) = &entry.classification {
                let summary = self.seasons.entry(*season).or_default();
                summary.count += 1;
                *summary.groups.entry(group.clone()).or_default() += 1;
            }
        }
        self.dirty = true;
        self.reset_scroll = true;
    }

    pub(crate) fn source_filter(&mut self, ui: &mut egui::Ui) {
        let before = self.source;
        crate::search_ui::source_picker(ui, &mut self.source, &self.sources);
        if self.source != before {
            self.dirty = true;
            self.reset_scroll = true;
        }
    }

    // Unknown rows must remain reachable through All seasons.
    fn sole_season(&self) -> Option<u32> {
        let (&season, summary) = self.seasons.first_key_value()?;
        (summary.count == self.entries.len()).then_some(season)
    }

    fn select_season(&mut self, season: Option<u32>) {
        if self.selected_season != season {
            self.selected_season = season;
            self.selected_group = None;
            self.expanded.clear();
            self.dirty = true;
            self.reset_scroll = true;
        }
    }

    fn select_group(&mut self, group: Option<Group>) {
        if self.selected_group != group {
            self.selected_group = group;
            self.dirty = true;
            self.reset_scroll = true;
        }
    }

    pub(crate) fn episode_filters(&mut self, ui: &mut egui::Ui) {
        if self.seasons.is_empty() {
            return;
        }
        let mut season = self.selected_season;
        if let Some(only) = self.sole_season() {
            season = Some(only);
        }
        {
            let label = season.map(season_label).unwrap_or_else(|| "All seasons".into());
            let picker = egui::ComboBox::from_id_salt("result_season")
                .selected_text(label.as_str())
                .width(118.0)
                .show_ui(ui, |ui| {
                    if self.sole_season().is_none() {
                        ui.selectable_value(
                            &mut season,
                            None,
                            format!("All seasons · {}", self.entries.len()),
                        );
                    }
                    for (&s, summary) in &self.seasons {
                        ui.selectable_value(
                            &mut season,
                            Some(s),
                            format!("{} · {}", season_label(s), summary.count),
                        );
                    }
                });
            crate::icons::named(ui, &picker.response, &format!("Filter by season · {label}"));
        }
        self.select_season(season);
        let Some(summary) = season.and_then(|s| self.seasons.get(&s)) else {
            return;
        };
        let mut group = self.selected_group.clone();
        if summary.groups.len() == 1 {
            group = summary.groups.keys().next().cloned();
        }
        {
            let label = group
                .as_ref()
                .map(Group::label)
                .unwrap_or_else(|| "All episodes".into());
            let picker = egui::ComboBox::from_id_salt("result_episode")
                .selected_text(label.as_str())
                .width(124.0)
                .show_ui(ui, |ui| {
                    if summary.groups.len() > 1 {
                        ui.selectable_value(&mut group, None, format!("All episodes · {}", summary.count));
                    }
                    for (g, n) in &summary.groups {
                        ui.selectable_value(&mut group, Some(g.clone()), format!("{} · {n}", g.label()));
                    }
                });
            crate::icons::named(ui, &picker.response, &format!("Filter by episode · {label}"));
        }
        self.select_group(group);
    }
    fn open(&self, node: &Node, default: bool) -> bool {
        self.expanded.get(node).copied().unwrap_or(default)
    }
    pub fn compare_to(
        &mut self,
        ui: &mut egui::Ui,
        subs: &[Subtitle],
        mut refs: Vec<crate::compatibility::Reference>,
    ) {
        let checked = self.checked.first().copied();
        if let Some(i) = checked {
            let s = &subs[i];
            refs.push((
                format!("Selected · {} · {}", s.language, name(s)),
                crate::compatibility::reference(name(s), &s.metadata),
                s.season.zip(s.episode),
            ));
        }
        self.compare = self.compare.min(refs.len().saturating_sub(1));
        if !refs.is_empty() {
            ui.horizontal(|ui| {
                ui.label("Compare with");
                egui::ComboBox::from_id_salt("compat-reference")
                    .width((ui.available_width() - 165.).clamp(90., 380.))
                    .truncate()
                    .selected_text(&refs[self.compare].0)
                    .show_ui(ui, |ui| {
                        for (n, (label, ..)) in refs.iter().enumerate() {
                            ui.selectable_value(&mut self.compare, n, label);
                        }
                    });
                if ui
                    .checkbox(&mut self.by_match, "Best match first")
                    .on_hover_text("Estimated from release details. Verify timing in Dual.")
                    .changed()
                {
                    self.dirty = true;
                }
            });
        }
        let basis = refs.get(self.compare).cloned();
        if self.basis != basis {
            self.ratings = basis
                .as_ref()
                .map(|(label, r, ep)| {
                    subs.iter()
                        .enumerate()
                        .map(|(i, s)| {
                            if label.starts_with("Selected ·") && checked == Some(i) {
                                crate::compatibility::Rating(0, "Comparison reference".into())
                            } else {
                                crate::compatibility::rate(r, *ep, s)
                            }
                        })
                        .collect()
                })
                .unwrap_or_default();
            self.basis = basis;
            self.dirty = true;
        }
    }
    fn rebuild(
        &mut self,
        subs: &[Subtitle],
        filter: &str,
        language: &str,
        grouped: bool,
        season: &str,
        episode: &str,
    ) {
        let mut matching: Vec<usize> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(i, entry)| {
                let in_scope = match (self.selected_season, &entry.classification) {
                    (None, _) => true,
                    (Some(s), Some((season, group))) => {
                        s == *season && self.selected_group.as_ref().is_none_or(|g| g == group)
                    }
                    (Some(_), None) => false,
                };
                in_scope
                    && self.source.includes(Provider::for_subtitle(&subs[*i]))
                    && (language.is_empty() || subs[*i].language == language)
                    && (filter.is_empty() || entry.key.contains(filter))
            })
            .map(|(i, _)| i)
            .collect();
        self.suggested = if self.video_search {
            self.video_pair.filter(|pair| pair.iter().all(|i| matching.contains(i)))
        } else {
            crate::pairing::suggested(subs, &matching)
                .filter(|pair| pair.iter().all(|&i| !subs[i].rank_conflict))
        };
        self.best = vec![false; subs.len()];
        if !self.ratings.is_empty() {
            let mut top = HashMap::new();
            for &i in &matching {
                let score = self.ratings[i].0;
                let entry = top
                    .entry((&subs[i].language, subs[i].season, subs[i].episode))
                    .or_insert(0);
                *entry = score.max(*entry);
            }
            for &i in &matching {
                self.best[i] = self.ratings[i].0 >= 40
                    && self.ratings[i].0
                        == top[&(&subs[i].language, subs[i].season, subs[i].episode)];
            }
            if self.by_match {
                matching.sort_by_key(|&i| std::cmp::Reverse(self.ratings[i].0));
            }
        }
        self.visible = matching.len();
        self.rows.clear();
        let mut seasons: BTreeMap<u32, BTreeMap<Group, Vec<usize>>> = BTreeMap::new();
        let mut movies = Vec::new();
        let mut unknown = Vec::new();
        if grouped && self.selected_group.is_none() {
            for &i in &matching {
                if let Some((s, g)) = &self.entries[i].classification {
                    seasons
                        .entry(*s)
                        .or_default()
                        .entry(g.clone())
                        .or_default()
                        .push(i);
                } else if subs[i].media == crate::model::Media::Movie {
                    movies.push(i);
                } else {
                    unknown.push(i);
                }
            }
        }
        if seasons.is_empty() && (movies.is_empty() || unknown.is_empty()) {
            self.rows
                .extend(matching.into_iter().map(|i| Row::Subtitle(i, 0)));
            return;
        }
        if !movies.is_empty() {
            self.rows
                .push(Row::Header(Node::Movies, format!("Movies · {}", movies.len()), 0));
            if self.open(&Node::Movies, true) {
                self.rows.extend(movies.into_iter().map(|i| Row::Subtitle(i, 1)));
            }
        }
        let one = seasons.len() == 1;
        let filtering = !filter.is_empty() || !language.is_empty();
        for (s, groups) in seasons {
            let depth = usize::from(self.selected_season.is_none());
            if self.selected_season.is_none() {
                let node = Node::Season(s);
                let count: usize = groups.values().map(Vec::len).sum();
                let open = self.open(&node, one || season.parse::<u32>().ok() == Some(s) || filtering);
                self.rows.push(Row::Header(
                    node,
                    format!("{} · {count} subtitles", season_label(s)),
                    0,
                ));
                if !open {
                    continue;
                }
            }
            let single = groups.len() == 1;
            for (g, indices) in groups {
                let node = Node::Episode(s, g.clone());
                let open = self.open(
                    &node,
                    single
                        || filtering
                        || matches!(&g,Group::Episode(e) if episode.parse::<u32>().ok()==Some(*e)),
                );
                self.rows.push(Row::Header(
                    node,
                    format!("{} · {}", g.label(), indices.len()),
                    depth,
                ));
                if open {
                    self.rows
                        .extend(indices.into_iter().map(|i| Row::Subtitle(i, depth + 1)));
                }
            }
        }
        if !unknown.is_empty() {
            let node = Node::Unknown;
            let open = self.open(&node, true);
            self.rows
                .push(Row::Header(node, format!("Other results · {}", unknown.len()), 0));
            if open {
                self.rows.extend(unknown.into_iter().map(|i| Row::Subtitle(i, 1)));
            }
        }
    }
    pub(crate) fn show(
        &mut self,
        ui: &mut egui::Ui,
        subs: &[Subtitle],
        filter: &str,
        language: &str,
        grouped: bool,
        compact: bool,
        season: &str,
        episode: &str,
        downloads: &crate::downloads::Downloads,
        download_ready: impl Fn(&Subtitle) -> bool,
    ) -> Option<Selection> {
        if self.entries.len() != subs.len() {
            self.reset(subs);
        }
        let normalized = filter.trim().to_lowercase();
        let changed = self.filter != normalized || self.language != language || self.grouped != grouped;
        if self.dirty || changed {
            self.reset_scroll |= changed;
            self.rebuild(subs, &normalized, language, grouped, season, episode);
            self.filter = normalized;
            self.language = language.to_owned();
            self.grouped = grouped;
            self.dirty = false;
        }
        let mut selected = None;
        let mut footer_rect = ui.available_rect_before_wrap();
        footer_rect.min.y = (footer_rect.max.y - self.footer_height.max(crate::theme::height(ui) + 18.))
            .max(footer_rect.min.y);
        let mut footer = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("actions")
                .max_rect(footer_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        let bar = egui::Frame::new()
            .fill(ui.visuals().panel_fill)
            .stroke(egui::Stroke::new(
                1.,
                ui.visuals().widgets.noninteractive.bg_stroke.color,
            ))
            .corner_radius(10)
            .inner_margin(8);
        let saved = |i: usize| {
            subs[i]
                .local
                .as_ref()
                .map(std::slice::from_ref)
                .or_else(|| downloads.files(&self.entries[i].id))
        };
        let busy = !downloads.pending.is_empty();
        let selection = !self.checked.is_empty();
        let offer = self
            .suggested
            .filter(|[a, b]| crate::downloads::compatible(&subs[*a], &subs[*b]));
        let mut reserve = 0.;
        if selection || offer.is_some() {
            let response = bar.show(&mut footer, |ui| {
                ui.set_width(ui.available_width());
                if !self.checked.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.add_sized([82.,crate::theme::height(ui)],egui::Label::new(egui::RichText::new(format!("{} selected",self.checked.len())).strong()));
                        for &i in self.checked.iter().take(2){
                            language_ui::badge(ui,&subs[i].language,26.);
                        }
                        let narrow=ui.max_rect().width()<490.;
                        if narrow {ui.add_space((ui.available_size_before_wrap().x-65.).max(0.));}
                        if ui.button("Clear").clicked(){self.checked.clear();return;}
                        if narrow {ui.add_space(ui.available_size_before_wrap().x.max(0.));}
                        let missing:Vec<_> = self.checked.iter().copied().filter(|&i|saved(i).is_none()).collect();
                        let ready = !busy && missing.iter().all(|&i|download_ready(&subs[i]));
                        if !missing.is_empty() && ui.add_enabled(ready,egui::Button::new(format!("Save ({})",missing.len()))).clicked(){
                            selected=Some(Selection::Save(missing.clone()));
                        }
                        match self.checked.as_slice(){
                            &[i] if saved(i).is_some()=>{
                                if ui.button("Preview").clicked(){selected=Some(Selection::Preview(i));}
                                let srt=matches!(saved(i),Some([p]) if p.extension().is_some_and(|x|x.eq_ignore_ascii_case("srt")));
                                if srt && crate::language::SUPPORTED.iter().any(|(code,_)|*code==subs[i].language) && ui.button("Translate").clicked(){
                                    selected=Some(Selection::Translate(i));
                                }
                            }
                            &[a,b]=>{
                                let valid=crate::downloads::compatible(&subs[a],&subs[b]);
                                if crate::icons::primary(ui,crate::icons::Icon::Merge,"Open in Dual",valid&&ready,0.).on_hover_text(format!("{} downloads needed for review",missing.len())).on_disabled_hover_text("Choose two languages for the same movie or episode.").clicked(){selected=Some(Selection::Dual([a,b]));}
                            }
                            _=>{}
                        }

                    });
                } else if let Some([a, b]) = offer {
                    {
                        ui.horizontal_wrapped(|ui| {
                            language_ui::badge(ui, &subs[a].language, 28.);
                            language_ui::badge(ui, &subs[b].language, 28.);
                            let missing=[a,b].into_iter().filter(|&i|saved(i).is_none()).collect::<Vec<_>>();
                            let label=match missing.len(){0=>"Review pair",1=>"Save 1 and review",_=>"Save 2 and review"};
                            let ready=!busy&&missing.iter().all(|&i|download_ready(&subs[i]));
                            if crate::icons::primary(ui,crate::icons::Icon::Merge,label,ready,0.)
                            .on_hover_text(format!("{} downloads\n{}\n{}",missing.len(),name(&subs[a]),name(&subs[b])))
                            .clicked(){
                                selected=Some(if self.video_search {
                                    Selection::VideoPair([a,b])
                                } else {
                                    Selection::Dual([a,b])
                                });
                            }
                            ui.weak(if self.video_search {
                                "Video release match · Check timing in preview"
                            } else {
                                "Release match · Timing unchecked"
                            });
                        });
                    }
                }

            });
            let measured = response.response.rect.height();
            if (self.footer_height - measured).abs() > 0.5 {
                self.footer_height = measured;
                ui.ctx().request_discard("Anchor result actions after wrapping");
            }
            reserve = measured + 8.;
        }
        if self.video_search && self.video_pair.is_none() && !selection && self.visible > 0 {
            ui.weak("No unique video pair. Choose two languages or select matching releases manually.");
        }
        if self.visible == subs.len() {
            ui.label(if self.visible == 1 {
                "1 subtitle".into()
            } else {
                format!("{} subtitles", self.visible)
            });
        } else {
            ui.label(format!("{} of {} subtitles", self.visible, subs.len()));
        }
        if self.visible == 0 {
            ui.label("No subtitles match these filters.");
            return selected;
        }
        let row_height = if crate::theme::height(ui) >= 44.0 {
            64.0
        } else if compact {
            40.0
        } else {
            60.0
        };
        let mut toggle = None;
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt("unified_results")
            .min_scrolled_height(20.)
            .max_height((ui.available_height() - reserve).max(20.))
            .auto_shrink([false, false]);
        if std::mem::take(&mut self.reset_scroll) {
            scroll = scroll.vertical_scroll_offset(0.0);
        }
        scroll.show_rows(ui, row_height, self.rows.len(), |ui, range| {
            for row_index in range {
                ui.push_id(row_index, |ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(ui.available_width(), row_height),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| match &self.rows[row_index] {
                            Row::Header(node, label, depth) => {
                                ui.add_space(*depth as f32 * 12.0);
                                let open = self.rows.get(row_index + 1).is_some_and(|r| match r {
                                    Row::Header(_, _, d) | Row::Subtitle(_, d) => d > depth,
                                });
                                let response = crate::icons::disclosure(ui, open, label);
                                if response.clicked() {
                                    toggle = Some((node.clone(), !open));
                                }
                            }
                            Row::Subtitle(i, depth) => {
                                let sub = &subs[*i];
                                ui.add_space(*depth as f32 * 12.0);
                                let mut checked = self.checked.contains(i);
                                if checked {
                                    let rect = egui::Rect::from_min_size(
                                        ui.cursor().min,
                                        egui::vec2(ui.available_width(), row_height),
                                    );
                                    ui.painter().rect_filled(
                                        rect,
                                        6,
                                        crate::theme::accent(ui.visuals().dark_mode).gamma_multiply(0.10),
                                    );
                                }
                                let check = ui.checkbox(&mut checked, "");
                                crate::icons::named(
                                    ui,
                                    &check,
                                    &format!("Select {} · {}", language_name(&sub.language), name(sub)),
                                );
                                if check.changed() {
                                    if checked {
                                        self.checked.push(*i);
                                    } else {
                                        self.checked.retain(|v| v != i);
                                    }
                                }
                                let side = if compact { 26. } else { 30. };
                                let wide = ui.available_width() >= 520.0;
                                let action_width = if wide {
                                    106.0
                                } else {
                                    crate::theme::height(ui).max(38.)
                                };
                                let text_width = (ui.available_width()
                                    - action_width
                                    - side
                                    - 3. * ui.spacing().item_spacing.x)
                                    .max(24.0);
                                let media = match sub.media {
                                    crate::model::Media::Movie => "Movie",
                                    crate::model::Media::Series => "TV",
                                    _ => "Local",
                                };
                                let mut meta = format!("{media} · {}", provider(sub));
                                if saved(*i).is_some() {
                                    meta.push_str(" · Saved");
                                }
                                let language = language_name(&sub.language);
                                if let Some((s, e)) = result_tree::conflict(sub) {
                                    meta.push_str(&format!(
                                        " · Check episode: filename says S{s:02}E{e:02}"
                                    ));
                                }
                                if !sub.evidence.is_empty() {
                                    meta.push_str(&format!(" · {}", sub.evidence));
                                }
                                let mut why = String::new();
                                if let Some(r) = self.ratings.get(*i) {
                                    let badge = if self.best[*i] {
                                        "★ Best match · "
                                    } else {
                                        ""
                                    };
                                    meta = format!("{badge}{} · {meta}", r.label());
                                    why = format!("\nEstimate only · {}", r.1);
                                }
                                let hint = format!(
                                    "{}\n{language} · {meta}\n{}{}{}",
                                    name(sub),
                                    sub.name,
                                    sub.metadata,
                                    why
                                );
                                ui.allocate_ui_with_layout(
                                    egui::vec2(text_width, row_height),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| {
                                        ui.set_width(text_width);
                                        ui.add_space((row_height - 32.) * 0.5);
                                        ui.spacing_mut().item_spacing.y = 0.0;
                                        ui.add(egui::Label::new(name(sub)).truncate().selectable(true))
                                            .on_hover_text(&hint);
                                        ui.add(
                                            egui::Label::new(name(sub)).truncate().selectable(true),
                                        )
                                        .on_hover_text(&hint);
                                        ui.add(
                                            egui::Label::new(if self.best[*i] {
                                                egui::RichText::new(&meta).size(12.).strong().color(
                                                    crate::theme::accent(ui.visuals().dark_mode),
                                                )
                                            } else {
                                                egui::RichText::new(&meta).size(12.).weak()
                                            })
                                            .truncate(),
                                        )
                                        .on_hover_text(&hint);
                                    },
                                );
                                language_ui::badge(ui, &sub.language, side);
                                let id = &self.entries[*i].id;
                                let local = saved(*i).is_some();
                                let waiting = downloads.pending.iter().any(|(k, _)| k == id);
                                use crate::icons::Icon;
                                let (icon, label) = if local {
                                    (Icon::DocumentSearch, "Preview")
                                } else if waiting {
                                    (Icon::Clock, "Saving…")
                                } else if downloads.failed.contains(id) {
                                    (Icon::ArrowSync, "Retry")
                                } else {
                                    (Icon::ArrowDownload, "Save")
                                };
                                let description = format!("{label} {language} · {} · {meta}", name(sub));
                                if crate::icons::action(
                                    ui,
                                    icon,
                                    wide.then_some(label),
                                    &description,
                                    action_width,
                                    local || download_ready(sub),
                                )
                                .clicked()
                                {
                                    selected = Some(if local {
                                        Selection::Preview(*i)
                                    } else {
                                        Selection::One(*i)
                                    });
                                }
                            }
                        },
                    );
                });
            }
        });
        if let Some((node, open)) = toggle {
            self.expanded.insert(node, open);
            self.dirty = true;
            ui.ctx().request_repaint();
        }
        selected
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn sub(name: &str, language: &str) -> Subtitle {
        serde_json::from_value(serde_json::json!({"release_name":name,"language":language})).unwrap()
    }
    #[test]
    fn match_order_retains_provider_indices() {
        let subs = vec![sub("First", "DE"), sub("Second", "DE")];
        let mut view = ResultsView::default();
        view.reset(&subs);
        view.checked.push(0);
        view.by_match = true;
        view.ratings = vec![
            crate::compatibility::Rating(1, String::new()),
            crate::compatibility::Rating(100, String::new()),
        ];
        view.rebuild(&subs, "", "", false, "", "");
        assert!(matches!(view.rows.first(), Some(Row::Subtitle(1, 0))));
        assert_eq!(view.checked, vec![0]);
        assert_eq!(view.best, vec![false, true]);
    }
    #[test]
    fn mixed_results_keep_movies_above_seasons() {
        let mut movie = sub("Film", "DE");
        movie.media = crate::model::Media::Movie;
        let subs = vec![sub("Show.S01E02", "DE"), movie];
        let mut view = ResultsView::default();
        view.reset(&subs);
        view.rebuild(&subs, "", "", true, "", "");
        assert!(matches!(view.rows.first(), Some(Row::Header(Node::Movies, _, 0))));
        assert!(matches!(view.rows.get(1), Some(Row::Subtitle(1, 1))));
        assert!(matches!(
            view.rows.get(2),
            Some(Row::Header(Node::Season(1), _, 0))
        ));
    }

    #[test]
    fn groups_and_filters_keep_unknown() {
        let subs = vec![
            sub("Show.S01E02", "DE"),
            sub("Show.S01E03", "EN"),
            sub("Other", "DE"),
        ];
        let mut v = ResultsView::default();
        v.reset(&subs);
        v.rebuild(&subs, "", "DE", true, "1", "2");
        assert_eq!(v.visible, 2);
        assert!(v.rows.iter().any(|r| matches!(r, Row::Subtitle(0, _))));
        assert!(v.rows.iter().any(|r| matches!(r, Row::Subtitle(2, _))));
    }
    #[test]
    fn flat_list_and_case_insensitive_cache() {
        let subs = vec![sub("Movie.BluRay", "DE"), sub("Movie.WEB", "EN")];
        let mut v = ResultsView::default();
        v.reset(&subs);
        v.rebuild(&subs, "bluray", "", false, "", "");
        assert_eq!(v.visible, 1);
        assert!(matches!(v.rows.as_slice(), [Row::Subtitle(0, 0)]));
    }
    #[test]
    fn episode_scope_preserves_indices_and_clears_on_season_change() {
        let subs = vec![
            sub("Show.S02E07", "DE"),
            sub("Show.S00E07", "AR"),
            sub("Show.S02E07.WEB", "AR"),
            sub("Show.S02E09", "DE"),
        ];
        let mut v = ResultsView::default();
        v.reset(&subs);
        assert_eq!(v.sole_season(), None);
        assert_eq!(v.seasons[&2].groups[&Group::Episode(7)], 2);
        assert_eq!(season_label(0), "Specials");
        v.select_season(Some(2));
        v.rebuild(&subs, "", "", true, "", "");
        assert!(matches!(
            v.rows.first(),
            Some(Row::Header(Node::Episode(2, _), _, 0))
        ));
        v.select_group(Some(Group::Episode(7)));
        v.rebuild(&subs, "web", "AR", true, "", "");
        assert!(matches!(v.rows.as_slice(), [Row::Subtitle(2, 0)]));
        v.dirty = false;
        v.reset_scroll = false;
        v.select_season(Some(0));
        assert!(v.dirty && v.reset_scroll);
        assert!(v.selected_group.is_none());
        v.rebuild(&subs, "", "", false, "", "");
        assert!(matches!(v.rows.as_slice(), [Row::Subtitle(1, 0)]));
    }

    #[test]
    fn video_filters_never_substitute_a_different_pair() {
        let mut rows = vec![];
        for name in ["Film.2025.1080p.WEB-DL-Atlas", "Film.2025.Extended.1080p.WEB-DL-Atlas"] {
            for lang in ["DE", "AR"] {
                let mut row = sub(name, lang);
                row.os_id = Some(rows.len() as u64 + 1);
                row.media = crate::model::Media::Movie;
                rows.push(row);
            }
        }
        let mut view = ResultsView::default();
        view.reset(&rows);
        view.for_video(Some([0,1]));
        view.rebuild(&rows, "", "", false, "", "");
        assert!(view.is_video_pair([0,1]));
        view.rebuild(&rows, "extended", "", false, "", "");
        assert_eq!(view.suggested, None);
        view.rebuild(&rows, "", "DE", false, "", "");
        assert_eq!(view.suggested, None);
        view.for_video(None);
        view.rebuild(&rows, "extended", "", false, "", "");
        assert_eq!(view.suggested, None);
        view.reset(&rows);
        view.rebuild(&rows, "extended", "", false, "", "");
        assert_eq!(view.suggested, Some([2,3]));
        assert!(!view.is_video_pair([2,3]));
    }

    #[test]
    fn source_filter_recomputes_pairs_and_keeps_original_indices() {
        let release = "Film.2025.1080p.WEB-DL.AMZ-Group";
        let mut rows = vec![sub(release, "AR"), sub(release, "DE")];
        for row in &mut rows {
            row.media = crate::model::Media::Movie;
        }
        rows[0].os_id = Some(1);
        rows[1].url = "/release.zip".into();
        let mut view = ResultsView::default();
        view.reset(&rows);
        view.rebuild(&rows, "", "", false, "", "");
        assert_eq!(view.suggested, Some([1, 0]));
        view.source = Provider::SubDL;
        view.rebuild(&rows, "", "", false, "", "");
        assert_eq!(view.suggested, None);
        assert!(matches!(view.rows.as_slice(), [Row::Subtitle(1, 0)]));
        view.reset(&rows);
        assert_eq!(view.source, Provider::All);
    }
    #[test]
    fn clearing_filters_restores_packs_and_unclassified_rows() {
        let subs = vec![
            sub("Show.S01E01", "DE"),
            sub("Show.S01E02", "AR"),
            sub("Show.S01", "DE"),
            sub("Other", "AR"),
        ];
        let mut v = ResultsView::default();
        v.reset(&subs);
        assert_eq!(v.sole_season(), None);
        v.select_season(Some(1));
        v.select_group(Some(Group::Episode(2)));
        v.rebuild(&subs, "", "", false, "", "");
        assert!(matches!(v.rows.as_slice(), [Row::Subtitle(1, 0)]));
        v.select_group(None);
        v.rebuild(&subs, "", "", false, "", "");
        assert_eq!(v.visible, 3);
        v.select_season(None);
        v.rebuild(&subs, "", "", false, "", "");
        assert_eq!(v.visible, 4);
        v.reset(&subs[..3]);
        assert_eq!(v.sole_season(), Some(1));
        assert_eq!(v.seasons[&1].groups[&Group::SeasonPack], 1);
    }
}
