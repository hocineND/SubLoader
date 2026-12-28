use super::*;
use std::collections::BTreeMap;

type Episodes<'a> = BTreeMap<Option<u32>, Vec<&'a Track>>;
type Seasons<'a> = BTreeMap<Option<u32>, Episodes<'a>>;

fn season_name(season: Option<u32>) -> String {
    match season {
        Some(0) => "Specials".into(),
        Some(n) => format!("Season {n}"),
        None => "Other".into(),
    }
}

fn episode_name(episode: Option<u32>) -> String {
    episode.map_or_else(|| "Other".into(), |n| format!("Episode {n}"))
}

fn selector(
    ui: &mut Ui,
    name: &str,
    width: f32,
    selected: &mut Option<u32>,
    values: impl Iterator<Item = Option<u32>>,
    label: fn(Option<u32>) -> String,
) {
    let choice = egui::ComboBox::from_id_salt(name)
        .width(width)
        .selected_text(label(*selected))
        .truncate()
        .show_ui(ui, |ui| {
            for id in values {
                if ui.selectable_value(selected, id, label(id)).clicked() {
                    ui.close();
                }
            }
        });
    icons::named(
        ui,
        &choice.response,
        &format!("Choose {name} · {}", label(*selected)),
    );
}

impl Views {
    // The title and file paths may outlive an index refresh. Resolve again every
    // frame so removal of a season cannot leave the user on a dead end.
    fn normalize(&mut self, seasons: &Seasons<'_>) {
        if !seasons.contains_key(&self.season) {
            self.season = seasons.keys().next().copied().flatten();
        }
        let episodes = &seasons[&self.season];
        if !episodes.contains_key(&self.episode) {
            self.episode = episodes.keys().next().copied().flatten();
        }
    }

    pub(super) fn detail(
        &mut self,
        ui: &mut Ui,
        title: &Title,
        art: &mut Artwork,
    ) -> Option<Action> {
        let mut seasons = Seasons::new();
        for t in &title.files {
            seasons
                .entry(t.season)
                .or_default()
                .entry(t.episode)
                .or_default()
                .push(t);
        }
        self.normalize(&seasons);
        let mut action = None;
        let wide = ui.available_width() >= 660.;
        let series = title.media == Media::Series;
        let mut back = false;
        ui.horizontal(|ui| {
            let item =
                ui.add(icons::button(ui, Icon::ChevronLeft, "Library").frame_when_inactive(false));
            icons::named(ui, &item, "Back to Library");
            back |= item.clicked();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                menu(ui, "Title options", |ui| {
                    if ui.button("Match title…").clicked() {
                        action = Some(Action::Match(title.key()));
                        ui.close();
                    }
                    if title.media != Media::All && ui.button("Find more subtitles").clicked() {
                        action = Some(self.search(title));
                        ui.close();
                    }
                });
                if icons::action(
                    ui,
                    Icon::FolderOpen,
                    wide.then_some("Open folder"),
                    "Open subtitle folder",
                    40.,
                    true,
                )
                .clicked()
                {
                    action = Some(Action::OpenFolder(
                        seasons[&self.season][&self.episode][0].path.clone(),
                    ));
                }
                if wide
                    && title.media != Media::All
                    && icons::action(
                        ui,
                        Icon::Image,
                        Some("Match title"),
                        "Match title",
                        0.,
                        true,
                    )
                    .clicked()
                {
                    action = Some(Action::Match(title.key()));
                }
            });
        });
        if back {
            self.back();
            return None;
        }
        let count = seasons.values().map(BTreeMap::len).sum();
        if let Some(selected) = self.hero(ui, title, art, count, wide) {
            action = Some(selected);
        }
        ui.add_space(5.);
        if wide && series {
            let width = (ui.available_width() * 0.29).clamp(195., 295.);
            let height = ui.available_height().max(1.);
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    vec2(width, height),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(width);
                        self.episode_list(ui, &seasons);
                    },
                );
                ui.separator();
                ui.allocate_ui_with_layout(
                    ui.available_size(),
                    Layout::top_down(Align::Min),
                    |ui| {
                        self.files(ui, &seasons[&self.season][&self.episode], &mut action);
                    },
                );
            });
        } else {
            if series {
                ui.horizontal(|ui| {
                    let width = (ui.available_width() - ui.spacing().item_spacing.x) * 0.5;
                    self.season_picker(ui, width, &seasons);
                    selector(
                        ui,
                        "episode",
                        width,
                        &mut self.episode,
                        seasons[&self.season].keys().copied(),
                        episode_name,
                    );
                });
                ui.separator();
            }
            self.files(ui, &seasons[&self.season][&self.episode], &mut action);
        }
        action
    }

    fn search(&self, title: &Title) -> Action {
        Action::Search(
            title.title.clone(),
            title.media,
            title.year,
            self.season,
            self.episode,
        )
    }

    fn hero(
        &self,
        ui: &mut Ui,
        title: &Title,
        art: &mut Artwork,
        count: usize,
        wide: bool,
    ) -> Option<Action> {
        // Keep the first track in view in short windows. The title menu also
        // offers the actions when there isn't space for a second button row.
        let height = if ui.available_height() < 410. {
            72.
        } else {
            (ui.available_height() * 0.32).min(if wide { 186. } else { 142. })
        };
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), height));
        cards::banner(ui, rect, title, art);
        let mut x = rect.left() + if wide { 18. } else { 12. };
        if wide {
            let poster = Rect::from_min_size(
                pos2(x, rect.top() + 12.),
                vec2((height - 24.) / 1.48, height - 24.),
            );
            cards::poster(ui, poster, title, art);
            x = poster.right() + 20.;
        }
        let available = rect.right() - x - 12.;
        let show_actions = height >= theme::height(ui) + 77.;
        let y = rect.center().y
            - if show_actions {
                14. + theme::height(ui) / 2.
            } else {
                12.
            };
        let mut meta = Vec::new();
        if let Some(year) = title.year {
            meta.push(year.to_string());
        }
        meta.push(category(title.media).into());
        if title.media == Media::Series {
            meta.push(number(count, "saved episode"));
        }
        cards::line(
            ui,
            pos2(x, y),
            available,
            &title.title,
            if wide { 26. } else { 21. },
            Color32::WHITE,
        );
        cards::line(
            ui,
            pos2(x, y + 26.),
            available,
            &meta.join("  ·  "),
            if wide { 15. } else { 13. },
            Color32::from_gray(237),
        );
        if show_actions {
            let controls =
                Rect::from_min_size(pos2(x, y + 46.), vec2(available, theme::height(ui)));
            let mut row = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(controls)
                    .layout(Layout::left_to_right(Align::Center)),
            );
            if title.media != Media::All
                && row
                    .add(icons::button(&row, Icon::Search, "Find more subtitles"))
                    .clicked()
            {
                return Some(self.search(title));
            }
            if (!wide || title.media == Media::All)
                && icons::action(
                    &mut row,
                    Icon::Image,
                    (title.media == Media::All).then_some("Match title"),
                    "Match title",
                    40.,
                    true,
                )
                .clicked()
            {
                return Some(Action::Match(title.key()));
            }
        }
        None
    }

    fn season_picker(&mut self, ui: &mut Ui, width: f32, seasons: &Seasons<'_>) {
        let previous = self.season;
        selector(
            ui,
            "season",
            width,
            &mut self.season,
            seasons.keys().copied(),
            season_name,
        );
        if self.season != previous {
            self.episode = seasons[&self.season].keys().next().copied().flatten();
        }
    }

    fn episode_list(&mut self, ui: &mut Ui, seasons: &Seasons<'_>) {
        self.season_picker(ui, ui.available_width(), seasons);
        let episodes = &seasons[&self.season];
        ui.add_space(6.);
        egui::ScrollArea::vertical()
            .id_salt(("saved_episodes", &self.selected, self.season))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (&episode, tracks) in episodes {
                    let name = episode_name(episode);
                    let active = self.episode == episode;
                    let (r, item) = ui.allocate_exact_size(
                        vec2(ui.available_width(), theme::height(ui).max(40.)),
                        Sense::click(),
                    );
                    if item.clicked() {
                        self.episode = episode;
                    }
                    let codes = languages(tracks.iter().copied());
                    item.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::SelectableLabel,
                            item.enabled(),
                            active,
                            format!("{name} · {}", codes.join(", ")),
                        )
                    });
                    if item.gained_focus() {
                        item.scroll_to_me(None);
                    }
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    let v = ui.visuals();
                    if active || item.hovered() {
                        ui.painter().rect_filled(
                            r,
                            6,
                            if active {
                                v.selection.bg_fill
                            } else {
                                v.widgets.hovered.weak_bg_fill
                            },
                        );
                    }
                    if active {
                        ui.painter().rect_filled(
                            Rect::from_center_size(
                                r.left_center() + vec2(2., 0.),
                                vec2(3., r.height() - 6.),
                            ),
                            2,
                            theme::accent(v.dark_mode),
                        );
                    }
                    let slot = (r.width() - 112.).min(codes.len() as f32 * 34.);
                    cards::line(
                        ui,
                        r.left_center() + vec2(14., 0.),
                        r.width() - slot - 24.,
                        &name,
                        15.,
                        v.text_color(),
                    );
                    cards::chips(ui, r.right_center() - vec2(slot + 6., 0.), slot, &codes);
                    icons::focus(ui, &item);
                }
            });
    }

    fn files(&self, ui: &mut Ui, tracks: &[&Track], action: &mut Option<Action>) {
        let pair = crate::collection::pair(tracks);
        let pin_pair = ui.available_height() >= 245.;
        let reserve = if pin_pair && pair.is_some() {
            theme::height(ui).max(40.) + 28.
        } else {
            0.
        };
        egui::ScrollArea::vertical()
            .id_salt(("saved_files", &self.selected, self.season, self.episode))
            .max_height((ui.available_height() - reserve).max(40.))
            .min_scrolled_height(40.)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let group = episode_code(self.season, self.episode);
                    if !group.is_empty() {
                        ui.heading(RichText::new(group).strong());
                    }
                    ui.label(RichText::new(number(tracks.len(), "file")).size(15.).weak());
                });
                for code in languages(tracks.iter().copied()) {
                    ui.add_space(4.);
                    let name = if code == "?" {
                        "Unknown language"
                    } else {
                        language::name(code)
                    };
                    ui.horizontal(|ui| {
                        crate::language_ui::badge(ui, code, 26.);
                        ui.label(RichText::new(name).size(18.).strong());
                    });
                    ui.separator();
                    for t in tracks
                        .iter()
                        .filter(|t| language::code(&t.language).unwrap_or("?") == code)
                    {
                        ui.push_id(&t.path, |ui| file_row(ui, t, action));
                        ui.separator();
                    }
                }
                if let Some((a, b)) = pair.filter(|_| !pin_pair) {
                    pair_bar(ui, a, b, action);
                }
            });
        if let Some((a, b)) = pair.filter(|_| pin_pair) {
            pair_bar(ui, a, b, action);
        }
    }
}

fn file_row(ui: &mut Ui, track: &Track, action: &mut Option<Action>) {
    let wide = ui.available_width() >= 480.;
    let path = track.path.display().to_string();
    let edit = matches!(track.format.as_str(), "SRT" | "ASS" | "SSA" | "VTT");
    let name = if edit { "Edit" } else { "Open folder" };
    let label = format!(
        "{name} · {} · {} · {path}",
        language::name(&track.language),
        track.release
    );
    ui.horizontal(|ui| {
        if ui.available_width() >= 315. {
            Icon::DocumentText.mark(ui, ui.visuals().text_color());
        }
        let start = ui.available_rect_before_wrap().left();
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            menu(ui, &format!("File options · {path}"), |ui| {
                ui.add(egui::Label::new(RichText::new(&path).small().weak()).wrap());
                ui.separator();
                if !track.metadata.is_empty() {
                    ui.collapsing("Technical details", |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(280.)
                            .show(ui, |ui| {
                                ui.add(egui::Label::new(&track.metadata).wrap().selectable(true));
                            });
                    });
                }
                if ui.button("Subtitle properties…").clicked() {
                    *action = Some(Action::Properties(track.path.clone()));
                    ui.close();
                }
                if ui.button("Open folder").clicked() {
                    *action = Some(Action::OpenFolder(track.path.clone()));
                    ui.close();
                }
                if ui.button("Copy file path").clicked() {
                    ui.ctx().copy_text(path.clone());
                    ui.close();
                }
            });
            let icon = if edit { Icon::Edit } else { Icon::FolderOpen };
            if icons::action(
                ui,
                icon,
                wide.then_some(name),
                &label,
                if wide { 88. } else { 42. },
                true,
            )
            .clicked()
            {
                *action = Some(if edit {
                    Action::Edit(track.path.clone())
                } else {
                    Action::OpenFolder(track.path.clone())
                });
            }
            let room = (ui.available_rect_before_wrap().right() - start).max(1.);
            let (_, rect) = ui.allocate_space(vec2(room, 46.));
            let info = [
                track.badges.as_str(),
                track.details.as_str(),
                &track.format,
                &track.source,
            ]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("  ·  ");
            cards::line(
                ui,
                rect.left_center() - vec2(0., 11.),
                room,
                &track.release,
                16.,
                ui.visuals().text_color(),
            );
            cards::line(
                ui,
                rect.left_center() + vec2(0., 11.),
                room,
                &info,
                13.,
                theme::secondary(ui.visuals().dark_mode),
            );
            ui.interact(rect, ui.id().with("file_info"), Sense::hover())
                .on_hover_text(format!("{}\n{info}\n{path}", track.release));
        });
    });
}

fn pair_bar(ui: &mut Ui, first: &Track, second: &Track, action: &mut Option<Action>) {
    let dark = ui.visuals().dark_mode;
    egui::Frame::default()
        .fill(ui.visuals().panel_fill)
        .stroke(egui::Stroke::new(
            1.,
            theme::accent(dark).gamma_multiply(0.35),
        ))
        .corner_radius(7)
        .inner_margin(8)
        .show(ui, |ui| {
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), theme::height(ui)),
                Layout::right_to_left(Align::Center),
                |ui| {
                    let button = icons::primary(ui, Icon::Merge, "Review pair", true, 126.);
                    let description = format!(
                        "Review {} · {} and {} in Dual",
                        first.release,
                        language::name(&first.language),
                        language::name(&second.language)
                    );
                    icons::named(ui, &button, &description);
                    if button.on_hover_text(description).clicked() {
                        *action = Some(Action::Review(first.path.clone(), second.path.clone()));
                    }
                    let (_, r) = ui.allocate_space(vec2(ui.available_width(), 30.));
                    let codes = [first.language.as_str(), second.language.as_str()];
                    let badge_width = 64.;
                    if r.width() > 99. {
                        cards::line(
                            ui,
                            r.left_center(),
                            r.width() - badge_width - 10.,
                            &first.release,
                            16.,
                            ui.visuals().text_color(),
                        );
                    }
                    cards::chips(
                        ui,
                        r.right_center() - vec2(badge_width, 0.),
                        badge_width,
                        &codes,
                    );
                },
            );
        });
}
