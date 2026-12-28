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

#[derive(Clone, Default)]
struct Details {
    genres: Vec<String>,
    facts: String,
    synopsis: String,
    cast: String,
    directors: String,
}

fn field(value: &Value, limit: usize) -> String {
    value
        .as_str()
        .unwrap_or_default()
        .chars()
        .take(limit)
        .filter(|c| !c.is_control() || c.is_whitespace())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn details(row: &Value) -> Option<Details> {
    let names = |key: &str, count| -> Vec<String> {
        row[key]
            .as_array()
            .into_iter()
            .flatten()
            .take(count)
            .map(|v| field(v, 64))
            .filter(|s| !s.is_empty())
            .collect()
    };
    let genres = names("genres", 6);
    let mut facts = Vec::new();
    if !genres.is_empty() {
        facts.push(genres.join(", "));
    }
    let runtime = field(&row["runtime"], 32);
    if !runtime.is_empty() {
        facts.push(runtime);
    }
    if let Some(score) = row["imdbRating"]
        .as_f64()
        .or_else(|| field(&row["imdbRating"], 10).parse().ok())
        .filter(|n| (0.0..=10.0).contains(n))
    {
        facts.push(format!("IMDb {score:.1}/10"));
    }
    let info = Details {
        genres,
        facts: facts.join(" · "),
        synopsis: field(&row["description"], 650),
        cast: names("cast", 4).join(", "),
        directors: names("director", 2).join(", "),
    };
    (!info.facts.is_empty()
        || !info.synopsis.is_empty()
        || !info.cast.is_empty()
        || !info.directors.is_empty())
    .then_some(info)
}

fn category(media: Media) -> &'static str {
    if media == Media::Movie {
        "movie"
    } else {
        "series"
    }
}

fn matched_details(row: &Value, imdb: &str, media: Media) -> Option<Details> {
    if row["id"].as_str()? != imdb || row["type"].as_str()? != category(media) {
        return None;
    }
    details(row)
}

fn fetch_details(imdb: String, media: Media) -> Option<Details> {
    let kind = category(media);
    let url = Url::parse(&format!(
        "https://v3-cinemeta.strem.io/meta/{kind}/{imdb}.json"
    ))
    .ok()?;
    let bytes = get(&client(trusted_metadata)?, url, 2 * 1024 * 1024)?;
    let data: Value = serde_json::from_slice(&bytes).ok()?;
    matched_details(&data["meta"], &imdb, media)
}

#[derive(Clone)]
pub(crate) struct Title {
    pub name: String,
    pub media: Media,
    pub imdb: String,
    pub year: String,
    pub(crate) poster: Option<Url>,
    pub(crate) backdrop: Option<Url>,
    requested: bool,
    details: Option<Details>,
}

impl Title {
    fn matches(&self, year: &str, genre: &str) -> bool {
        (year.is_empty() || self.year == year)
            && (genre.is_empty()
                || self
                    .details
                    .as_ref()
                    .is_some_and(|d| d.genres.iter().any(|g| g == genre)))
    }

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

    fn preview(&self) -> String {
        match &self.details {
            Some(info) if !info.facts.is_empty() => format!("{}\n{}", self.label(), info.facts),
            _ => self.label(),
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

// Cinemeta's manifest host redirects popular catalogs to its catalog host and
// title details to its live API. Keep this policy separate from artwork URLs.
fn trusted_metadata(url: &Url) -> bool {
    url.scheme() == "https"
        && url.port_or_known_default() == Some(443)
        && url.username().is_empty()
        && url.password().is_none()
        && url.path().ends_with(".json")
        && match url.host_str() {
            Some("v3-cinemeta.strem.io" | "cinemeta-live.strem.io") =>
                url.path().starts_with("/catalog/") || url.path().starts_with("/meta/"),
            Some("cinemeta-catalogs.strem.io") =>
                url.path().starts_with("/top/catalog/") || url.path().starts_with("/catalog/"),
            _ => false,
        }
}

pub(crate) fn parse(row: &Value, media: Media) -> Option<Title> {
    if row["type"]
        .as_str()
        .is_some_and(|kind| kind != category(media))
    {
        return None;
    }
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
        backdrop: row["background"]
            .as_str()
            .and_then(|s| Url::parse(s).ok())
            .filter(trusted),
        requested: false,
        details: details(row),
    })
}

fn client(allow_redirect: fn(&Url) -> bool) -> Option<Client> {
    Client::builder()
        .user_agent(concat!("SubLoader/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(8))
        .redirect(reqwest::redirect::Policy::custom(move |attempt| {
            if attempt.previous().len() <= 2 && allow_redirect(attempt.url()) {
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
    let kind = category(media);
    if query.is_empty() {
        return Url::parse(&format!(
            "https://v3-cinemeta.strem.io/catalog/{kind}/top.json"
        ))
        .ok();
    }
    // Stremio extras are form fields in a path segment. Protect &, + and /.
    let mut encoder = Url::parse("https://v3-cinemeta.strem.io/").ok()?;
    encoder.query_pairs_mut().append_pair("search", query);
    let extras = encoder.query()?.replace('+', "%20");
    Url::parse(&format!(
        "https://v3-cinemeta.strem.io/catalog/{kind}/top/{extras}.json"
    ))
    .ok()
}

// The main search shows a short mixed gallery. Library can page through every
// valid title in the same bounded metadata response, including older releases.
const MATCH_PAGE: usize = 24;

fn catalog_rows(data: &Value, media: Media, library: bool) -> Option<Vec<Title>> {
    let rows = data["metas"].as_array()?;
    let limit = if library { rows.len() } else { 12 };
    Some(
        rows.iter()
            .filter_map(|row| parse(row, media))
            .take(limit)
            .collect(),
    )
}

fn catalog(client: &Client, query: &str, media: Media, library: bool) -> Option<Vec<Title>> {
    let bytes = get(client, catalog_url(query, media)?, 2 * 1024 * 1024)?;
    let data: Value = serde_json::from_slice(&bytes).ok()?;
    catalog_rows(&data, media, library)
}

// Disk-backed cache shared by the search picker and Library. Keys are hashes
// of validated artwork URLs and size class, so all episodes reuse the same art.
// A generation prevents an in-flight download from repopulating a cleared cache.
static ARTWORK_LOCK: std::sync::Mutex<u64> = std::sync::Mutex::new(0);
fn cache_root() -> Option<std::path::PathBuf> {
    if cfg!(test) {
        return None;
    }
    Some(
        crate::preferences::path()
            .ok()?
            .parent()?
            .join("artwork-cache"),
    )
}
fn cache_path(root: &std::path::Path, url: &Url, wide: bool) -> std::path::PathBuf {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update(url.as_str().as_bytes());
    hash.update([u8::from(wide)]);
    root.join(format!("{:x}.png", hash.finalize()))
}
fn decode_picture(bytes: Vec<u8>, wide: bool) -> Option<image::RgbaImage> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(3000);
    limits.max_image_height = Some(4500);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let (w, h) = if wide { (1024, 480) } else { (192, 288) };
    let decoded = reader.decode().ok()?;
    // Cached thumbnails are already size-bounded; never resample them.
    Some(if decoded.width() <= w && decoded.height() <= h {
        decoded.into_rgba8()
    } else {
        decoded.thumbnail(w, h).into_rgba8()
    })
}
fn pixels(image: &image::RgbaImage) -> egui::ColorImage {
    egui::ColorImage::from_rgba_unmultiplied(
        [image.width() as usize, image.height() as usize],
        image.as_raw(),
    )
}
fn cached(path: &std::path::Path, wide: bool) -> Option<image::RgbaImage> {
    let f = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    f.take(4 * 1024 * 1024 + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() > 4 * 1024 * 1024 {
        return None;
    }
    decode_picture(bytes, wide)
}
pub(crate) fn artwork_bytes() -> u64 {
    cache_root()
        .and_then(|p| std::fs::read_dir(p).ok())
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|e| e.metadata().ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum()
}
pub(crate) fn clear_artwork() -> Result<(), String> {
    let mut generation = ARTWORK_LOCK
        .lock()
        .map_err(|_| "Artwork cache unavailable")?;
    *generation = generation.wrapping_add(1);
    if let Some(root) = cache_root() {
        match std::fs::remove_dir_all(root) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(())
}
pub(crate) fn picture_mode(url: Url, wide: bool, online: bool) -> Option<egui::ColorImage> {
    if !trusted(&url) {
        return None;
    }
    let path = cache_root().map(|root| cache_path(&root, &url, wide));
    let generation = {
        let guard = ARTWORK_LOCK.lock().ok()?;
        if let Some(image) = path.as_ref().and_then(|path| cached(path, wide)) {
            return Some(pixels(&image));
        }
        *guard
    };
    if !online {
        return None;
    }
    let image = decode_picture(get(&client(trusted)?, url, 4 * 1024 * 1024)?, wide)?;
    if let (Some(path), Ok(guard)) = (path, ARTWORK_LOCK.lock()) {
        if *guard == generation && artwork_bytes() < 256 * 1024 * 1024 {
            if let Some(parent) = path.parent() {
                if std::fs::create_dir_all(parent).is_ok() {
                    let tmp = path.with_extension("tmp");
                    if image
                        .save_with_format(&tmp, image::ImageFormat::Png)
                        .is_ok()
                    {
                        let _ = std::fs::rename(&tmp, &path);
                    }
                    let _ = std::fs::remove_file(tmp);
                }
            }
        }
    }
    Some(pixels(&image))
}
pub(crate) fn picture(url: Url, wide: bool) -> Option<egui::ColorImage> {
    picture_mode(url, wide, true)
}

fn worker<T: Send + 'static>(
    ctx: &egui::Context,
    job: impl FnOnce() -> T + Send + 'static,
) -> Receiver<T> {
    let (tx, rx) = mpsc::channel();
    let wake = ctx.clone();
    std::thread::spawn(move || {
        let _ = tx.send(job());
        wake.request_repaint();
    });
    rx
}

/// Keep the provider's ranking intact so switching back never needs a request.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum PosterOrder {
    #[default]
    Catalog,
    Newest,
    Oldest,
    Alphabetical,
}

impl PosterOrder {
    fn label(self, popular: bool) -> &'static str {
        match self {
            Self::Catalog if popular => "Popularity",
            Self::Catalog => "Relevance",
            Self::Newest => "Year · newest first",
            Self::Oldest => "Year · oldest first",
            Self::Alphabetical => "Alphabetical",
        }
    }

    fn indices(self, cards: &[(Title, Option<egui::TextureHandle>)]) -> Vec<usize> {
        let mut order: Vec<_> = (0..cards.len()).collect();
        match self {
            Self::Catalog => (),
            Self::Alphabetical => order.sort_by_cached_key(|&i| cards[i].0.name.to_lowercase()),
            Self::Newest | Self::Oldest => order.sort_by_key(|&i| {
                let year = cards[i].0.year.parse::<u32>().ok();
                // Unknown years always follow known years, whatever the direction.
                (year.is_none(), year.map(|y| if self == Self::Newest { u32::MAX - y } else { y }))
            }),
        }
        order
    }
}

#[derive(Default)]
pub(crate) struct Picker {
    lookup: Option<PendingQuery<(Vec<Title>, bool)>>,
    images: Vec<(usize, Receiver<Option<egui::ColorImage>>)>,
    cards: Vec<(Title, Option<egui::TextureHandle>)>,
    limited: bool,
    library: bool,
    page: usize,
    query: String,
    kind: Media,
    list: bool,
    year_filter: String,
    back: bool,
    pub chosen: Option<Title>,
    info_open: bool,
    info_pending: Option<Receiver<Option<Details>>>,
    info_failed: bool,
    genre: String,
    pub popular_failed: bool,
    popular_dismissed: bool,
    order: PosterOrder,
}

impl Picker {
    pub fn select(&mut self, title: Title) {
        self.info_pending = None;
        self.info_open = false;
        self.info_failed = false;
        if self.cards.is_empty() {
            // A match can come directly from Library without a gallery.
            self.query = title.name.clone();
            self.kind = title.media;
        }
        self.chosen = Some(title);
    }

    pub fn title_details(&mut self, ui: &mut egui::Ui, online: bool) {
        let Some(title) = self.chosen.as_mut() else {
            return;
        };
        if !online && title.details.is_none() {
            self.info_pending = None;
            self.info_open = false;
            return;
        }
        let label = if self.info_open {
            "Hide details"
        } else {
            "Title details"
        };
        if ui
            .link(label)
            .on_hover_text("View title information from Cinemeta")
            .clicked()
        {
            self.info_open = !self.info_open;
            self.info_failed = false;
        }
        if !self.info_open {
            return;
        }
        if let Some(rx) = &self.info_pending {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => (),
                result => {
                    self.info_pending = None;
                    title.details = result.ok().flatten();
                    self.info_failed = title.details.is_none();
                    if let Some((card, _)) = self
                        .cards
                        .iter_mut()
                        .find(|(t, _)| t.imdb == title.imdb && t.media == title.media)
                    {
                        card.details = title.details.clone();
                    }
                }
            }
        }
        if let Some(info) = &title.details {
            if !info.facts.is_empty() {
                ui.strong(&info.facts);
            }
            if !info.synopsis.is_empty() {
                ui.label(&info.synopsis);
            }
            if !info.directors.is_empty() {
                ui.weak(format!("Director · {}", info.directors));
            }
            if !info.cast.is_empty() {
                ui.weak(format!("Cast · {}", info.cast));
            }
        } else if self.info_failed {
            ui.weak("Details unavailable. Close and reopen to retry.");
        } else if online {
            if self.info_pending.is_none() {
                let (id, media) = (title.imdb.clone(), title.media);
                self.info_pending = Some(worker(ui.ctx(), move || fetch_details(id, media)));
            }
            ui.weak("Loading details from Cinemeta…");
        }
    }

    pub fn back_to_titles(&mut self) {
        self.back = self.chosen.is_some();
    }

    pub fn take_back(&mut self) -> Option<(String, Media)> {
        if !std::mem::take(&mut self.back) {
            return None;
        }
        self.info_pending = None;
        self.chosen = None;
        Some((self.query.clone(), self.kind))
    }

    pub fn browsing(&self) -> bool {
        self.chosen.is_none() && (self.lookup.is_some() || !self.cards.is_empty())
    }

    pub(crate) fn has_titles(&self) -> bool {
        self.chosen.is_none() && !self.cards.is_empty()
    }

    pub(crate) fn should_load_popular(&self) -> bool {
        !self.browsing() && !self.popular_failed && !self.popular_dismissed
    }

    /// The Search toolbar owns all gallery display controls. Library retains its
    /// existing inline controls and pagination.
    pub(crate) fn options(&mut self, ui: &mut egui::Ui, order: &mut PosterOrder) {
        self.order = *order;
        let label = format!("Poster preferences · {}", order.label(self.query.is_empty()));
        let trigger = icons::action(ui, Icon::Options, None, &label, crate::theme::height(ui).max(40.), true);
        let popup = egui::Popup::menu(&trigger)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_min_width(190.);
                ui.strong("Sort by");
                for choice in [PosterOrder::Catalog, PosterOrder::Newest, PosterOrder::Oldest, PosterOrder::Alphabetical] {
                    if ui.selectable_value(order, choice, choice.label(self.query.is_empty())).clicked() {
                        ui.close();
                    }
                }
                let mut years: Vec<_> = self.cards.iter().map(|(t, _)| t.year.clone())
                    .filter(|s| !s.is_empty()).collect();
                years.sort_unstable_by(|a, b| b.cmp(a));
                years.dedup();
                if years.len() > 1 {
                    ui.separator();
                    let current = if self.year_filter.is_empty() { "All years" } else { &self.year_filter };
                    egui::ComboBox::from_id_salt("poster_year_options")
                        .selected_text(current)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.year_filter, String::new(), "All years");
                            for year in years {
                                ui.selectable_value(&mut self.year_filter, year.clone(), year);
                            }
                        });
                }
                if self.query.is_empty() {
                    let mut genres: Vec<_> = self.cards.iter().filter_map(|(t, _)| t.details.as_ref())
                        .flat_map(|d| d.genres.iter().cloned()).collect();
                    genres.sort_unstable();
                    genres.dedup();
                    if genres.len() > 1 {
                        let current = if self.genre.is_empty() { "All genres" } else { &self.genre };
                        egui::ComboBox::from_id_salt("poster_genre_options")
                            .selected_text(current)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut self.genre, String::new(), "All genres");
                                for genre in genres {
                                    ui.selectable_value(&mut self.genre, genre.clone(), genre);
                                }
                            });
                    }
                }
                ui.separator();
                ui.checkbox(&mut self.list, "List view");
            });
        self.order = *order;
        ui.ctx().accesskit_node_builder(trigger.id, |node| node.set_expanded(popup.is_some()));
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
        self.lookup_for(ui, text, media, false)
    }

    pub(crate) fn lookup_library(&mut self, ui: &egui::Ui, text: &str, media: Media) {
        self.lookup_for(ui, text, media, true)
    }

    pub(crate) fn pending(&self) -> bool {
        self.lookup.is_some()
    }

    pub(crate) fn match_message(&self) -> Option<&'static str> {
        if !self.library || self.pending() || !self.cards.is_empty() {
            return None;
        }
        Some(if self.limited {
            "Cinemeta is unavailable. Try again or use the local title."
        } else {
            "No matching titles. Check the name and type, or use the local title."
        })
    }

    #[cfg(test)]
    pub(crate) fn match_fixture(cards: Vec<Title>, limited: bool) -> Self {
        Self {
            query: "Test series".into(),
            kind: Media::Series,
            library: true,
            limited,
            cards: cards.into_iter().map(|t| (t, None)).collect(),
            ..Default::default()
        }
    }

    fn lookup_for(&mut self, ui: &egui::Ui, text: &str, media: Media, library: bool) {
        let query = text.trim();
        if self.lookup.is_none() {
            *self = Self {
                query: query.into(),
                kind: media,
                library,
                ..Default::default()
            };
            let query = query.to_owned();
            let wake = ui.ctx().clone();
            self.lookup = Some(PendingQuery::start(
                move |cancel| {
                    let Some(http) = client(trusted_metadata) else {
                        return (Vec::new(), true);
                    };
                    let mut limited = false;
                    let mut fetch = |kind| {
                        if (media != Media::All && kind != media)
                            || cancel.load(std::sync::atomic::Ordering::Acquire)
                        {
                            return Vec::new();
                        }
                        catalog(&http, &query, kind, library).unwrap_or_else(|| {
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
            ui.ctx().request_repaint();
            if self.cards.is_empty() {
                if self.library {
                    // The matching form keeps the reason visible until the next search.
                    ui.ctx().request_repaint();
                    return None;
                }
                if self.query.is_empty() {
                    self.popular_failed = true;
                    ui.ctx().request_repaint();
                    return None;
                }
                ui.weak(if limited {
                    "Catalog unavailable. Searching by text…"
                } else {
                    "No catalog matches. Searching by text…"
                });
                return None;
            }
        }

        // Failed images leave a selectable card. Never retry a failed image.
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
                    && icons::action(ui, Icon::ChevronLeft, None, "Back to titles", 38., true)
                        .clicked()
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

        let popular = self.query.is_empty();
        let mut genres: Vec<_> = self
            .cards
            .iter()
            .filter(|_| popular)
            .filter_map(|(t, _)| t.details.as_ref())
            .flat_map(|d| d.genres.iter())
            .collect();
        genres.sort_unstable();
        genres.dedup();
        let mut years: Vec<_> = self
            .cards
            .iter()
            .map(|(t, _)| t.year.as_str())
            .filter(|s| !s.is_empty())
            .collect();
        years.sort_unstable_by(|a, b| b.cmp(a));
        years.dedup();
        let mut close = false;
        let previous_filter = self.year_filter.clone();
        let count = self
            .cards
            .iter()
            .filter(|(t, _)| t.matches(&self.year_filter, &self.genre))
            .count();
        ui.horizontal_wrapped(|ui| {
            if popular {
                ui.strong(format!("Popular · {count}"));
            } else {
                ui.strong(if count == 1 {
                    "1 title".to_owned()
                } else {
                    format!("{count} titles")
                });
            }
            if self.library && popular && genres.len() > 1 {
                let current = if self.genre.is_empty() {
                    "All genres"
                } else {
                    &self.genre
                };
                let menu = egui::ComboBox::from_id_salt("poster_genre")
                    .selected_text(current.to_owned())
                    .width(120.)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.genre, String::new(), "All genres");
                        for genre in genres {
                            ui.selectable_value(&mut self.genre, genre.clone(), genre.as_str());
                        }
                    });
                icons::named(ui, &menu.response, "Filter popular titles by genre");
            }
            if self.library && years.len() > 1 {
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
            if self.library && icons::action(ui, icon, None, action, 38., true).clicked() {
                self.list = !self.list;
            }
            if self.library {
                if self.year_filter != previous_filter {
                    self.page = 0;
                }
                let pages = count.div_ceil(MATCH_PAGE);
                self.page = self.page.min(pages.saturating_sub(1));
                if pages > 1 {
                    if icons::action(
                        ui,
                        Icon::ChevronLeft,
                        None,
                        "Previous matches",
                        38.,
                        self.page > 0,
                    )
                    .clicked()
                    {
                        self.page -= 1;
                    }
                    ui.label(format!("Page {} of {pages}", self.page + 1));
                    if icons::action(
                        ui,
                        Icon::ChevronRight,
                        None,
                        "Next matches",
                        38.,
                        self.page + 1 < pages,
                    )
                    .clicked()
                    {
                        self.page += 1;
                    }
                }
            }
            close = ui
                .link(if self.library {
                    "Close results"
                } else if popular {
                    "Close"
                } else {
                    "Search by text"
                })
                .clicked();
        });
        if close {
            let kind = self.kind;
            *self = Self::default();
            if popular {
                self.kind = kind;
                self.popular_dismissed = true;
            }
            return None;
        }
        if self.limited {
            ui.weak("Some catalog results are unavailable.");
        }
        ui.add_space(6.);

        let mut picked = None;
        let year = &self.year_filter;
        let genre = &self.genre;
        let mut index = 0;
        let library = self.library;
        let page = self.page;
        let mut visible = |t: &Title| {
            if !t.matches(year, genre) {
                return false;
            }
            let include = !library || index / MATCH_PAGE == page;
            index += 1;
            include
        };
        if count == 0 {
            ui.weak("No titles match. Try another genre or year.");
            return None;
        }
        let ordered = self.order.indices(&self.cards);
        if self.list {
            for &i in &ordered {
                let (title, _) = &self.cards[i];
                if !visible(title) {
                    continue;
                }
                let row = ui.selectable_label(false, title.label());
                icons::focus(ui, &row);
                if row.gained_focus() {
                    row.scroll_to_me(None);
                }
                if row
                    .on_hover_text(format!("{}\n{}", title.preview(), title.imdb))
                    .clicked()
                {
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
        egui::Grid::new((
            "posters",
            &self.query,
            self.kind.label(),
            year,
            genre,
            columns,
            page,
        ))
        .spacing(egui::vec2(gap, 18.))
        .show(ui, |ui| {
            for i in ordered {
                let (title, texture) = &mut cards[i];
                if !visible(title) {
                    // Bound decoded Library textures to the active page. Metadata
                    // remains local and revisiting does not repeat the search.
                    if library && texture.take().is_some() {
                        title.requested = false;
                    }
                    continue;
                }
                let tile = ui.vertical(|ui| {
                    ui.set_width(card);
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(card, card * 1.5), egui::Sense::hover());
                    let fill = if library {
                        ui.visuals().extreme_bg_color
                    } else {
                        ui.visuals().widgets.inactive.bg_fill
                    };
                    ui.painter().rect_filled(rect, 6, fill);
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
                            if let Some(url) =
                                title.poster.as_ref().filter(|_| !title.requested).cloned()
                            {
                                title.requested = true;
                                images.push((i, worker(ui.ctx(), move || picture(url, false))));
                            }
                        }
                        let loading = (title.poster.is_some() && !title.requested)
                            || images.iter().any(|(idx, _)| *idx == i);
                        let label = if library {
                            let color = crate::theme::secondary(ui.visuals().dark_mode);
                            ui.painter().rect_stroke(
                                rect,
                                6,
                                ui.visuals().widgets.noninteractive.bg_stroke,
                                egui::StrokeKind::Inside,
                            );
                            Icon::Image.paint(ui, rect.center() - egui::vec2(0., 12.), color);
                            rect.center() + egui::vec2(0., 12.)
                        } else {
                            rect.center()
                        };
                        ui.painter().text(
                            label,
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
                    egui::WidgetInfo::labeled(
                        egui::WidgetType::Button,
                        ui.is_enabled(),
                        label.as_str(),
                    )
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
                if response.on_hover_text(title.preview()).clicked() {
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
    #[test]
    fn persistent_artwork_key_and_png_round_trip() {
        let root =
            std::env::temp_dir().join(format!("subloader-artwork-test-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let url = Url::parse("https://images.metahub.space/poster/small/tt1234567/img").unwrap();
        let path = cache_path(&root, &url, false);
        assert_ne!(path, cache_path(&root, &url, true));
        assert_eq!(path, cache_path(&root, &url, false));
        let image = image::RgbaImage::from_pixel(100, 150, image::Rgba([1, 2, 3, 255]));
        image
            .save_with_format(&path, image::ImageFormat::Png)
            .unwrap();
        let restored = cached(&path, false).unwrap();
        assert_eq!(restored.dimensions(), image.dimensions());
        assert!(restored.as_raw() == image.as_raw());
        std::fs::write(&path, b"not an image").unwrap();
        assert!(cached(&path, false).is_none());
        std::fs::remove_dir_all(root).unwrap();
    }

    use super::*;
    use serde_json::json;

    #[test]
    fn library_matching_pages_all_titles_without_expanding_main_search() {
        let rows: Vec<_> = (1..=31)
            .map(|i| {
                json!({
                    "id":format!("tt{i:07}"), "type":"series", "name":format!("Series {i}"),
                    "year": if i % 2 == 0 { 2025 } else { 2026 }
                })
            })
            .collect();
        let data = json!({"metas":rows});
        assert_eq!(catalog_rows(&data, Media::Series, false).unwrap().len(), 12);
        let all = catalog_rows(&data, Media::Series, true).unwrap();
        assert_eq!(all.len(), 31);
        assert_eq!(all[30].name, "Series 31");
        let mut picker = Picker::match_fixture(all, false);
        picker.page = 1;
        let ctx = egui::Context::default();
        let render = |picker: &mut Picker| {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(870., 800.),
                    )),
                    ..Default::default()
                },
                |ui| {
                    picker.show(ui);
                },
            )
        };
        render(&mut picker);
        let out = render(&mut picker);
        let shown = |s: &str| {
            out.shapes
                .iter()
                .any(|clip| matches!(&clip.shape,egui::Shape::Text(t) if t.galley.text()==s))
        };
        assert!(shown("Series 25") && shown("Series 31") && !shown("Series 1"));
        assert!(picker.images.is_empty());
        picker.year_filter = "2026".to_owned();
        render(&mut picker);
        assert_eq!(picker.page, 0);
    }

    #[test]
    fn library_matching_keeps_empty_results_and_failures_distinct() {
        assert_eq!(Picker::default().match_message(), None);
        for (limited, reason) in [(true, "unavailable"), (false, "No matching titles")] {
            let picker = Picker::match_fixture(vec![], limited);
            assert!(!picker.browsing());
            assert!(picker.match_message().unwrap().contains(reason));
        }
    }

    #[test]
    fn both_catalogs_share_the_first_row_without_losing_unpaired_matches() {
        let title = |name, media| {
            parse(&json!({"name":name, "id":"tt1234567", "year":2024}), media).unwrap()
        };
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
    fn metadata_redirects_follow_official_catalog_and_live_hosts_only() {
        for url in [
            "https://v3-cinemeta.strem.io/catalog/movie/top.json",
            "https://cinemeta-catalogs.strem.io/top/catalog/movie/top.json",
            "https://cinemeta-catalogs.strem.io/top/catalog/series/top.json",
            "https://cinemeta-live.strem.io/meta/movie/tt1234567.json",
        ] {
            let url = Url::parse(url).unwrap();
            assert!(trusted_metadata(&url), "{url}");
            assert!(!trusted(&url), "Metadata is not an artwork source");
        }
        for url in [
            "http://cinemeta-catalogs.strem.io/top/catalog/movie/top.json",
            "https://cinemeta-catalogs.strem.io.evil.test/top/catalog/movie/top.json",
            "https://cinemeta-live.strem.io:8443/meta/movie/tt1234567.json",
            "https://user@cinemeta-live.strem.io/meta/movie/tt1234567.json",
            "https://cinemeta-catalogs.strem.io/stream/movie/tt1234567.json",
            "https://images.metahub.space/poster/small/tt1234567/img",
            "https://127.0.0.1/catalog/movie/top.json",
        ] {
            assert!(!trusted_metadata(&Url::parse(url).unwrap()), "{url}");
        }
    }

    #[test]
    fn query_is_one_path_segment() {
        let url = catalog_url("A/B #1?", Media::Movie).unwrap();
        assert_eq!(url.path(), "/catalog/movie/top/search=A%2FB%20%231%3F.json");
        assert!(url.query().is_none());
        let encoded = catalog_url("A&B + C", Media::Series).unwrap();
        assert_eq!(
            encoded.path(),
            "/catalog/series/top/search=A%26B%20%2B%20C.json"
        );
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

    #[test]
    fn poster_order_is_stable_and_unknown_years_are_last() {
        let cards: Vec<_> = [
            ("Zulu", "2024"), ("Alpha", "2014"), ("Beta", ""), ("Gamma", "2024")
        ].into_iter().enumerate().map(|(i, (name, year))| {
            (parse(&json!({"id":format!("tt{:07}", i+1),"name":name,"year":year}), Media::Movie).unwrap(), None)
        }).collect();
        assert_eq!(PosterOrder::Catalog.indices(&cards), [0,1,2,3]);
        assert_eq!(PosterOrder::Newest.indices(&cards), [0,3,1,2]);
        assert_eq!(PosterOrder::Oldest.indices(&cards), [1,0,3,2]);
        assert_eq!(PosterOrder::Alphabetical.indices(&cards), [1,2,3,0]);
        // Original indices still identify artwork requests after sorting.
        assert_eq!(cards[0].0.name, "Zulu");
    }

    #[test]
    fn popular_load_is_not_restarted_after_close_or_failure() {
        let mut picker = Picker::default();
        assert!(picker.should_load_popular());
        picker.popular_dismissed = true;
        assert!(!picker.should_load_popular());
        picker.reset_if_changed("", Media::All, true);
        assert!(!picker.should_load_popular());
        picker.reset_if_changed("", Media::Series, true);
        assert!(picker.should_load_popular());
        picker.popular_failed = true;
        assert!(!picker.should_load_popular());
    }

    #[test]
    fn popular_uses_catalog_without_blank_search() {
        for (media, path) in [
            (Media::Movie, "/catalog/movie/top.json"),
            (Media::Series, "/catalog/series/top.json"),
        ] {
            assert_eq!(catalog_url("", media).unwrap().path(), path);
        }
    }

    #[test]
    fn details_require_matching_id_and_type_and_bound_text() {
        let row = json!({"id":"tt1234567", "type":"movie", "name":"Test",
            "genres":["Drama", null, "History"], "runtime":"90 min", "imdbRating":"8.5",
            "description":"أ".repeat(900), "cast":["A","B","C","D","E"]});
        let info = matched_details(&row, "tt1234567", Media::Movie).unwrap();
        assert_eq!(info.facts, "Drama, History · 90 min · IMDb 8.5/10");
        assert_eq!(info.synopsis.chars().count(), 650);
        assert_eq!(info.cast, "A, B, C, D");
        assert!(matched_details(&row, "tt1234568", Media::Movie).is_none());
        assert!(matched_details(&row, "tt1234567", Media::Series).is_none());
        assert!(parse(&row, Media::Series).is_none());
        assert!(details(&json!({"imdbRating": 12, "description":null})).is_none());
    }

    #[test]
    fn popular_filters_survive_back_and_clear_on_typing() {
        let title = parse(
            &json!({"id":"tt1234567","name":"Test","year":2024,
            "genres":["Crime","Drama"]}),
            Media::Movie,
        )
        .unwrap();
        assert!(title.matches("2024", "Drama"));
        assert!(!title.matches("2023", "Drama"));
        assert!(!title.matches("", "Comedy"));
        let mut picker = Picker {
            cards: vec![(title.clone(), None)],
            genre: "Drama".into(),
            year_filter: "2024".into(),
            ..Default::default()
        };
        picker.select(title);
        picker.back_to_titles();
        assert_eq!(picker.take_back(), Some((String::new(), Media::All)));
        picker.reset_if_changed("", Media::All, true);
        assert!(picker.browsing());
        assert_eq!(picker.genre, "Drama");
        assert_eq!(picker.year_filter, "2024");
        picker.reset_if_changed("new", Media::All, true);
        assert!(!picker.browsing());
        assert!(picker.genre.is_empty());
    }

    #[test]
    fn offline_title_view_does_not_dispatch_metadata_request() {
        let mut picker = Picker::default();
        picker.select(parse(&json!({"id":"tt1234567","name":"Test"}), Media::Movie).unwrap());
        picker.info_open = true;
        let _ = egui::Context::default().run_ui(Default::default(), |ui| {
            picker.title_details(ui, false);
        });
        assert!(!picker.info_open && picker.info_pending.is_none());
    }

    #[test]
    fn unavailable_popular_catalog_leaves_a_retry_instead_of_a_selection() {
        let (tx, rx) = mpsc::channel();
        let mut picker = Picker {
            lookup: Some(PendingQuery::start(
                |_| (Vec::new(), true),
                move || {
                    let _ = tx.send(());
                },
            )),
            ..Default::default()
        };
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let _ = egui::Context::default().run_ui(Default::default(), |ui| {
            assert!(picker.show(ui).is_none());
        });
        assert!(picker.popular_failed && !picker.browsing());
        assert!(picker.chosen.is_none());
    }

    #[test]
    fn selecting_another_title_drops_pending_details() {
        let mut picker = Picker::default();
        let (tx, rx) = mpsc::channel();
        picker.info_pending = Some(rx);
        picker.info_open = true;
        picker.select(parse(&json!({"id":"tt1234567","name":"Other"}), Media::Series).unwrap());
        assert!(tx.send(Some(Details::default())).is_err());
        assert!(!picker.info_open);
        assert!(picker.chosen.unwrap().details.is_none());
    }
}
