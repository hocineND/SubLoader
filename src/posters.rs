//! Optional Cinemeta metadata only. Never share subtitle credentials or fetch streams.
use crate::icons::{self, Icon};
use crate::model::Media;
use crate::workers::PendingQuery;
use eframe::egui;
use reqwest::{blocking::Client, Url};
use serde_json::Value;
use std::{
    io::{Cursor, Read},
    sync::mpsc::{self, Receiver},
    time::Duration,
};

#[derive(Clone)]
pub(crate) struct Title {
    pub name: String,
    pub media: Media,
    pub imdb: String,
    pub year: String,
    poster: Option<Url>,
}

impl Title {
    fn caption(&self) -> String {
        let kind = if self.media == Media::Movie {
            "Movie"
        } else {
            "TV series"
        };
        if self.year.is_empty() {
            kind.to_owned()
        } else {
            format!("{kind} · {}", self.year)
        }
    }

    fn label(&self) -> String {
        format!("{} · {}", self.name, self.caption())
    }
}

// Keep each catalog's relevance order while showing both types in the first row.
fn combined_titles(movies: Vec<Title>, series: Vec<Title>) -> Vec<Title> {
    let mut movies = movies.into_iter();
    let mut series = series.into_iter();
    let mut titles = Vec::with_capacity(movies.len() + series.len());
    while movies.len() + series.len() > 0 {
        titles.extend(movies.next());
        titles.extend(series.next());
    }
    titles
}

fn grid_size(width: f32, gap: f32) -> (usize, f32) {
    let columns = (((width + gap) / (152. + gap)).round() as usize).max(1);
    let card = ((width + gap) / columns as f32 - gap).clamp(1., 192.);
    (columns, card)
}

fn trusted(url: &Url) -> bool {
    url.scheme() == "https"
        && url.port_or_known_default() == Some(443)
        && url.username().is_empty()
        && url.password().is_none()
        && matches!(
            url.host_str(),
            Some(
                "images.metahub.space"
                    | "image.tmdb.org"
                    | "m.media-amazon.com"
                    | "images.strem.io"
                    | "images.cinemeta.strem.io"
            )
        )
}

fn parse(row: &Value, media: Media) -> Option<Title> {
    let name = row["name"].as_str()?.trim();
    let imdb = row["id"].as_str()?;
    let digits = imdb.strip_prefix("tt")?;
    if !(7..=12).contains(&digits.len())
        || !digits.bytes().all(|c| c.is_ascii_digit())
        || name.is_empty()
        || name.len() > 350
        || name.chars().any(char::is_control)
    {
        return None;
    }
    let raw = row["releaseInfo"]
        .as_str()
        .or_else(|| row["year"].as_str())
        .map(str::to_owned)
        .unwrap_or_else(|| row["year"].to_string());
    let year = raw
        .get(..4)
        .filter(|s| s.bytes().all(|c| c.is_ascii_digit()))
        .unwrap_or("");
    let poster = row["poster"]
        .as_str()
        .and_then(|s| Url::parse(s).ok())
        .filter(trusted);
    Some(Title {
        name: name.into(),
        media,
        imdb: imdb.into(),
        year: year.into(),
        poster,
    })
}

fn client() -> Option<Client> {
    Client::builder()
        .user_agent(concat!("SubLoader/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(8))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() <= 2 && trusted(attempt.url()) {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()
        .ok()
}

fn get(client: &Client, url: Url, limit: u64) -> Option<Vec<u8>> {
    let response = client.get(url).send().ok()?;
    if !response.status().is_success() || response.content_length().is_some_and(|n| n > limit) {
        return None;
    }
    let mut bytes = Vec::new();
    response.take(limit + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= limit).then_some(bytes)
}

fn catalog_url(query: &str, media: Media) -> Option<Url> {
    let kind = if media == Media::Movie { "movie" } else { "series" };
    // Stremio extras are form fields in a path segment. Protect &, + and /.
    let mut encoder = Url::parse("https://v3-cinemeta.strem.io/").ok()?;
    encoder.query_pairs_mut().append_pair("search", query);
    let extras = encoder.query()?.replace('+', "%20");
    Url::parse(&format!(
        "https://v3-cinemeta.strem.io/catalog/{kind}/top/{extras}.json"
    ))
    .ok()
}

fn catalog(client: &Client, query: &str, media: Media) -> Option<Vec<Title>> {
    let bytes = get(client, catalog_url(query, media)?, 2 * 1024 * 1024)?;
    let data: Value = serde_json::from_slice(&bytes).ok()?;
    Some(
        data["metas"]
            .as_array()?
            .iter()
            .filter_map(|row| parse(row, media))
            .take(12)
            .collect(),
    )
}

fn picture(url: Url) -> Option<egui::ColorImage> {
    let bytes = get(&client()?, url, 4 * 1024 * 1024)?;
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(3000);
    limits.max_image_height = Some(4500);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().ok()?.thumbnail(192, 288).into_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [image.width() as usize, image.height() as usize],
        image.as_raw(),
    ))
}

fn worker<T: Send + 'static>(ctx: &egui::Context, job: impl FnOnce() -> T + Send + 'static) -> Receiver<T> {
    let (tx, rx) = mpsc::channel();
    let wake = ctx.clone();
    std::thread::spawn(move || {
        let _ = tx.send(job());
        wake.request_repaint();
    });
    rx
}

#[derive(Default)]
pub(crate) struct Picker {
    lookup: Option<PendingQuery<(Vec<Title>, bool)>>,
    images: Vec<(usize, Receiver<Option<egui::ColorImage>>)>,
    cards: Vec<(Title, Option<egui::TextureHandle>)>,
    limited: bool,
    query: String,
    kind: Media,
    list: bool,
    year_filter: String,
    back: bool,
    pub chosen: Option<Title>,
}

impl Picker {
    pub fn select(&mut self, title: Title) {
        self.chosen = Some(title);
    }

    pub fn back_to_titles(&mut self) {
        self.back = self.chosen.is_some();
    }

    pub fn take_back(&mut self) -> Option<(String, Media)> {
        if !std::mem::take(&mut self.back) {
            return None;
        }
        self.chosen = None;
        Some((self.query.clone(), self.kind))
    }

    pub fn browsing(&self) -> bool {
        self.chosen.is_none() && (self.lookup.is_some() || !self.cards.is_empty())
    }

    pub fn reset_if_changed(&mut self, text: &str, media: Media, online: bool) {
        let matches = match &self.chosen {
            Some(t) => text.trim() == t.name && media == t.media,
            None => text.trim() == self.query && media == self.kind,
        };
        if !online || !matches {
            *self = Self::default();
        }
    }

    pub fn lookup(&mut self, ui: &egui::Ui, text: &str, media: Media) {
        let query = text.trim();
        if self.lookup.is_none() {
            *self = Self {
                query: query.into(),
                kind: media,
                ..Default::default()
            };
            let query = query.to_owned();
            let wake = ui.ctx().clone();
            self.lookup = Some(PendingQuery::start(
                move |cancel| {
                    let Some(http) = client() else {
                        return (Vec::new(), true);
                    };
                    let mut limited = false;
                    let mut fetch = |kind| {
                        if (media != Media::All && kind != media)
                            || cancel.load(std::sync::atomic::Ordering::Acquire)
                        {
                            return Vec::new();
                        }
                        catalog(&http, &query, kind).unwrap_or_else(|| {
                            limited = true;
                            Vec::new()
                        })
                    };
                    let cards = combined_titles(fetch(Media::Movie), fetch(Media::Series));
                    (cards, limited)
                },
                move || wake.request_repaint(),
            ));
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui) -> Option<Title> {
        use mpsc::TryRecvError;
        if let Some(rx) = &self.lookup {
            let (rows, limited) = match rx.try_recv() {
                Ok(data) => data,
                Err(TryRecvError::Disconnected) => (Vec::new(), true),
                Err(TryRecvError::Empty) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Finding titles on Cinemeta…");
                    });
                    return None;
                }
            };
            self.lookup = None;
            self.cards = rows.into_iter().map(|t| (t, None)).collect();
            self.limited = limited;
            if self.cards.is_empty() {
                ui.weak(if limited {
                    "Catalog unavailable. Searching by text…"
                } else {
                    "No catalog matches. Searching by text…"
                });
                return None;
            }
        }

        // Failed images leave a selectable card. Each URL is consumed only once.
        let cards = &mut self.cards;
        self.images.retain(|(index, rx)| match rx.try_recv() {
            Ok(Some(pixels)) => {
                cards[*index].1 = Some(ui.ctx().load_texture(
                    "poster",
                    pixels,
                    egui::TextureOptions::LINEAR,
                ));
                false
            }
            Err(TryRecvError::Empty) => true,
            _ => false,
        });

        if let Some(chosen) = &self.chosen {
            ui.horizontal(|ui| {
                if !self.cards.is_empty()
                    && icons::action(ui, Icon::ChevronLeft, None, "Back to titles", 38., true).clicked()
                {
                    self.back = true;
                }
                if let Some((_, Some(texture))) = self
                    .cards
                    .iter()
                    .find(|(t, _)| t.imdb == chosen.imdb && t.media == chosen.media)
                {
                    let size = texture.size_vec2();
                    ui.image((texture.id(), size * (84. / size.y).min(56. / size.x)));
                }
                ui.vertical(|ui| {
                    ui.set_max_width(ui.available_width());
                    ui.heading(&chosen.name);
                    ui.weak(chosen.caption());
                });
            });
            return None;
        }
        if self.cards.is_empty() {
            return None;
        }

        let mut years: Vec<_> = self
            .cards
            .iter()
            .map(|(t, _)| t.year.as_str())
            .filter(|s| !s.is_empty())
            .collect();
        years.sort_unstable_by(|a, b| b.cmp(a));
        years.dedup();
        let mut close = false;
        ui.horizontal_wrapped(|ui| {
            let count = self
                .cards
                .iter()
                .filter(|(t, _)| self.year_filter.is_empty() || t.year == self.year_filter)
                .count();
            ui.strong(if count == 1 {
                "1 title".to_owned()
            } else {
                format!("{count} titles")
            });
            if years.len() > 1 {
                let current = if self.year_filter.is_empty() {
                    "All years"
                } else {
                    &self.year_filter
                };
                let menu = egui::ComboBox::from_id_salt("poster_year")
                    .selected_text(current.to_owned())
                    .width(92.)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.year_filter, String::new(), "All years");
                        for year in years {
                            ui.selectable_value(&mut self.year_filter, year.to_owned(), year);
                        }
                    });
                icons::named(ui, &menu.response, "Filter titles by year");
            }
            let (icon, action) = if self.list {
                (Icon::Grid, "Show posters")
            } else {
                (Icon::List, "Show as a list")
            };
            if icons::action(ui, icon, None, action, 38., true).clicked() {
                self.list = !self.list;
            }
            close = ui
                .link("Search by text")
                .on_hover_text("Search subtitle sources without selecting a title")
                .clicked();
        });
        if close {
            *self = Self::default();
            return None;
        }
        if self.limited {
            ui.weak("Some catalog results are unavailable.");
        }
        ui.add_space(6.);

        let mut picked = None;
        let year = &self.year_filter;
        if self.list {
            for (title, _) in &self.cards {
                if !year.is_empty() && &title.year != year {
                    continue;
                }
                let row = ui.selectable_label(false, title.label());
                icons::focus(ui, &row);
                if row.gained_focus() {
                    row.scroll_to_me(None);
                }
                if row.on_hover_text(&title.imdb).clicked() {
                    picked = Some(title.clone());
                }
            }
            ui.hyperlink_to("Titles from Cinemeta", "https://www.stremio.com/");
            return picked;
        }

        let images = &mut self.images;
        let cards = &mut self.cards;
        let gap = ui.spacing().item_spacing.x.max(12.);
        let (columns, card) = grid_size(ui.available_width(), gap);
        let mut shown = 0;
        egui::Grid::new(("posters", &self.query, self.kind.label(), year, columns))
            .spacing(egui::vec2(gap, 18.))
            .show(ui, |ui| {
                for (i, (title, texture)) in cards.iter_mut().enumerate() {
                    if !year.is_empty() && &title.year != year {
                        continue;
                    }
                    let tile = ui.vertical(|ui| {
                        ui.set_width(card);
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(card, card * 1.5), egui::Sense::hover());
                        ui.painter()
                            .rect_filled(rect, 6, ui.visuals().widgets.inactive.bg_fill);
                        if let Some(handle) = texture {
                            let size = handle.size_vec2();
                            let scale = (rect.width() / size.x).min(rect.height() / size.y);
                            let dst = egui::Rect::from_center_size(rect.center(), size * scale);
                            ui.painter().image(
                                handle.id(),
                                dst,
                                egui::Rect::from_min_max(egui::pos2(0., 0.), egui::pos2(1., 1.)),
                                egui::Color32::WHITE,
                            );
                        } else {
                            if ui.is_enabled() && ui.is_rect_visible(rect) && images.len() < 3 {
                                if let Some(url) = title.poster.take() {
                                    images.push((i, worker(ui.ctx(), move || picture(url))));
                                }
                            }
                            let loading = title.poster.is_some() || images.iter().any(|(idx, _)| *idx == i);
                            ui.painter().text(
                                rect.center(),
                                egui::Align2::CENTER_CENTER,
                                if loading { "Loading…" } else { "No poster" },
                                egui::FontId::proportional(13.),
                                crate::theme::secondary(ui.visuals().dark_mode),
                            );
                        }
                        ui.add(
                            egui::Label::new(egui::RichText::new(&title.name).strong())
                                .truncate()
                                .selectable(false),
                        );
                        ui.add(
                            egui::Label::new(egui::RichText::new(title.caption()).weak())
                                .truncate()
                                .selectable(false),
                        );
                    });

                    // Artwork and caption form a single keyboard and pointer target.
                    let id = ui.make_persistent_id(("title_card", i));
                    let response = ui.interact(tile.response.rect, id, egui::Sense::click());
                    let label = title.label();
                    response.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label.as_str())
                    });
                    if response.gained_focus() {
                        response.scroll_to_me(None);
                    }
                    if response.hovered() || response.has_focus() {
                        ui.painter().rect_stroke(
                            response.rect.expand(3.),
                            6,
                            egui::Stroke::new(2., crate::theme::accent(ui.visuals().dark_mode)),
                            egui::StrokeKind::Inside,
                        );
                    }
                    if response.on_hover_text(label).clicked() {
                        picked = Some(title.clone());
                    }
                    shown += 1;
                    if shown % columns == 0 {
                        ui.end_row();
                    }
                }
            });
        ui.hyperlink_to("Titles from Cinemeta", "https://www.stremio.com/");
        picked
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn both_catalogs_share_the_first_row_without_losing_unpaired_matches() {
        let title =
            |name, media| parse(&json!({"name":name, "id":"tt1234567", "year":2024}), media).unwrap();
        let titles = combined_titles(
            vec![title("First", Media::Movie), title("Second", Media::Movie)],
            vec![title("First", Media::Series)],
        );
        assert_eq!(titles[0].label(), "First · Movie · 2024");
        assert_eq!(titles[1].label(), "First · TV series · 2024");
        assert_eq!(titles[2].name, "Second");
        assert_eq!(combined_titles(vec![], titles).len(), 3);
    }

    #[test]
    fn gallery_fits_narrow_and_wide_content() {
        for width in [96., 210., 285., 360., 580., 1000., 1730.] {
            let (columns, card) = grid_size(width, 12.);
            let used = card * columns as f32 + 12. * (columns - 1) as f32;
            assert!(used <= width + 0.01);
            assert!(card <= 192.);
            if width >= 285. {
                assert!(columns >= 2);
            }
        }
    }

    #[test]
    fn clicking_a_poster_without_artwork_selects_its_title() {
        let row = json!({"name":"Example","id":"tt1234567","year":2024});
        let title = parse(&row, Media::Movie).unwrap();
        let mut picker = Picker {
            cards: vec![(title, None)],
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let pos = egui::pos2(60., 130.);
        let mut selected = None;
        for pressed in [None, Some(true), Some(false)] {
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(330., 500.),
                )),
                ..Default::default()
            };
            input.events.push(egui::Event::PointerMoved(pos));
            if let Some(pressed) = pressed {
                input.events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let _ = ctx.run_ui(input, |ui| {
                if let Some(title) = picker.show(ui) {
                    selected = Some(title.imdb);
                }
            });
        }
        assert_eq!(selected.as_deref(), Some("tt1234567"));
    }

    #[test]
    fn back_restores_catalog_without_a_second_request() {
        let row = json!({"name":"Example Film","id":"tt1234567","year":2024});
        let title = parse(&row, Media::Movie).unwrap();
        let mut picker = Picker {
            query: "Example".into(),
            kind: Media::All,
            list: true,
            year_filter: "2024".into(),
            cards: vec![(title.clone(), None)],
            ..Default::default()
        };
        picker.select(title);
        picker.reset_if_changed("Example Film", Media::Movie, true);
        assert!(picker.chosen.is_some());
        picker.back = true;
        assert_eq!(picker.take_back(), Some(("Example".into(), Media::All)));
        assert!(picker.browsing() && picker.list && picker.lookup.is_none());
        assert_eq!(picker.cards.len(), 1);
        assert_eq!(picker.year_filter, "2024");
        assert!(picker.take_back().is_none());
    }

    #[test]
    fn only_trusted_artwork_hosts() {
        for url in [
            "http://image.tmdb.org/a",
            "https://images.metahub.space.invalid/a",
            "https://127.0.0.1/x",
            "https://image.tmdb.org:8000/x",
        ] {
            assert!(!trusted(&Url::parse(url).unwrap()));
        }
        assert!(trusted(
            &Url::parse("https://images.metahub.space/poster/small/tt1234567/img").unwrap()
        ));
    }

    #[test]
    fn query_is_one_path_segment() {
        let url = catalog_url("A/B #1?", Media::Movie).unwrap();
        assert_eq!(url.path(), "/catalog/movie/top/search=A%2FB%20%231%3F.json");
        assert!(url.query().is_none());
        let encoded = catalog_url("A&B + C", Media::Series).unwrap();
        assert_eq!(encoded.path(), "/catalog/series/top/search=A%26B%20%2B%20C.json");
    }

    #[test]
    fn preserve_title_without_art_and_drop_stale_ids() {
        let mut row = json!({"name":"Example","id":"tt1234567","releaseInfo":"2019–2023"});
        let title = parse(&row, Media::Series).unwrap();
        assert_eq!(title.year, "2019");
        assert!(title.poster.is_none());
        let mut picker = Picker::default();
        picker.select(title.clone());
        picker.reset_if_changed("Example", Media::Series, true);
        assert!(picker.chosen.is_some());
        picker.reset_if_changed("Example", Media::Series, false);
        assert!(picker.chosen.is_none());
        picker.select(title);
        picker.reset_if_changed("Other", Media::Series, true);
        assert!(picker.chosen.is_none());
        row["releaseInfo"] = Value::Null;
        row["year"] = json!("2026");
        assert_eq!(parse(&row, Media::Movie).unwrap().year, "2026");
        row["id"] = json!("tt1234567&extra=1");
        assert!(parse(&row, Media::Movie).is_none());
    }
}
