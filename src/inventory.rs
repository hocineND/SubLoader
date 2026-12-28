//! Local provenance keyed by the extracted file, independent of download history.
//! The index stores facts and hashes only. Archive members and NFO fields never
//! become filesystem destinations or network requests.
use crate::{
    collection::{split_year, Hint, Title},
    language,
    model::{Media, Subtitle},
    result_tree::{parse_name, Group},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Context {
    pub imdb: String,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub series: bool,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Note {
    file: String,
    archive: String,
    title: String,
    lang: String,
    release: String,
    imdb: String,
    info: Vec<String>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Origin {
    pub member: String,
    pub archive_path: String,
    pub note: Note,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Entry {
    ctx: Context,
    origin: Origin,
    title: String,
    release: String,
    language: String,
    source: String,
    archive: String,
    hash: String,
    added: u64,
    alias: String,
    facts: String,
    size: u64,
    modified: u64,
}
type Store = HashMap<PathBuf, Entry>;
static LOCK: Mutex<()> = Mutex::new(());
fn ms(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}
pub fn forget() -> Result<(), String> {
    let _guard = LOCK.lock().map_err(|_| "Index busy")?;
    match fs::remove_file(location()?) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}
fn location() -> Result<PathBuf, String> {
    Ok(crate::preferences::path()?.with_file_name("subtitle-index.json"))
}
fn load() -> Result<Store, String> {
    match fs::read(location()?) {
        Ok(data) => serde_json::from_slice(&data).map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Store::new()),
        Err(e) => Err(e.to_string()),
    }
}
fn store(data: &Store) -> Result<(), String> {
    let path = location()?;
    let tmp = path.with_extension("tmp");
    let bytes = serde_json::to_vec(data).map_err(|e| e.to_string())?;
    fs::create_dir_all(path.parent().unwrap())
        .and_then(|_| fs::write(&tmp, bytes))
        .and_then(|_| fs::rename(tmp, path))
        .map_err(|e| e.to_string())
}
pub fn read(path: &Path, max: u64) -> Option<Vec<u8>> {
    let file = fs::File::open(path).ok()?;
    if file.metadata().ok()?.len() > max {
        return None;
    }
    let mut buf = vec![];
    file.take(max + 1).read_to_end(&mut buf).ok()?;
    (buf.len() as u64 <= max).then_some(buf)
}
pub fn note(text: &str) -> Note {
    let mut n = Note::default();
    for line in text.lines() {
        let line = line.trim_matches(|c: char| {
            c.is_whitespace() || matches!(c, 'Û' | '�' | '█' | '|' | '\u{feff}')
        });
        if let Some((t, y)) = line.split_once(" (") {
            if y.contains("CD subtitle") && y.get(..4).is_some_and(|s| s.parse::<u32>().is_ok()) {
                n.title = clean(&format!("{} ({})", t, &y[..4]));
            }
        }
        if let Some((_, tail)) = line.split_once("imdb.com/title/tt") {
            let id = tail
                .chars()
                .take_while(char::is_ascii_digit)
                .take(12)
                .collect::<String>();
            if id.len() >= 6 {
                n.imdb = format!("tt{id}");
            }
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let v = value.trim();
        if v.len() > 380 || v.is_empty() || v.contains("://") {
            continue;
        }
        match key.trim().to_lowercase().as_str() {
            "filename" if !v.to_lowercase().ends_with(".zip") => n.file = v.into(),
            "filename" => n.archive = v.into(),
            "language" => n.lang = v.into(),
            "release name" => n.release = v.into(),
            "title" | "movie title" => n.title = v.into(),
            "fps" if n.info.len() < 16 && v.parse::<f32>().is_ok_and(|f| f > 0. && f <= 240.) => {
                n.info.push(format!("FPS · {v}"))
            }
            "author/uploader" | "uploaded" | "audio language" | "tmdb id" | "episode title"
            | "duration" | "md5"
                if n.info.len() < 16 =>
            {
                n.info.push(format!("{} · {v}", key.trim()))
            }
            _ => (),
        }
    }
    n
}
pub fn matching_note(notes: &[Note], file: &str) -> Option<Note> {
    let mut hits = notes.iter().filter(|n| {
        !n.file.is_empty()
            && (n.file.eq_ignore_ascii_case(file)
                || file
                    .strip_prefix("sub-")
                    .is_some_and(|f| n.file.eq_ignore_ascii_case(f)))
    });
    let n = hits.next()?;
    hits.next().is_none().then(|| n.clone())
}
fn ep(name: &str) -> Option<(u32, u32)> {
    match parse_name(name) {
        Some((s, Group::Episode(e))) => Some((s, e)),
        _ => None,
    }
}
fn compact(name: &str) -> Option<(String, u32, u32)> {
    let lower = name.to_lowercase();
    let base = lower.rsplit_once('.')?.0.trim_end_matches(')');
    let base = base
        .rsplit_once('(')
        .filter(|(_, t)| t.parse::<u32>().is_ok())
        .map_or(base, |(s, _)| s);
    let base = base.strip_suffix("-rp").unwrap_or(base);
    let (prefix, n) = base.rsplit_once(['-', '.', '_', ' '])?;
    if prefix.len() < 4 || n.len() != 3 {
        return None;
    }
    let num = n.parse::<u32>().ok()?;
    (num >= 101 && num % 100 != 0 && !matches!(num, 264 | 265 | 480 | 720))
        .then(|| (prefix.into(), num / 100, num % 100))
}
pub fn provider_fields(v: &serde_json::Value) -> String {
    let mut details = String::new();
    for (key, label) in [
        ("fps", "FPS"),
        ("frameRate", "FPS"),
        ("duration", "Duration"),
        ("hearing_impaired", "SDH"),
        ("hi", "SDH"),
        ("author_name", "Author"),
        ("hearingImpaired", "SDH"),
        ("foreign_parts_only", "Forced"),
        ("forced", "Forced"),
        ("upload_date", "Uploaded"),
        ("uploadDate", "Uploaded"),
        ("title", "Title"),
        ("movie_name", "Movie"),
        ("year", "Year"),
        ("imdb_id", "IMDb ID"),
        ("parent_imdb_id", "Series IMDb"),
        ("tmdb_id", "TMDb ID"),
        ("parent_tmdb_id", "Series TMDb"),
        ("episode_title", "Episode title"),
        ("audio_language", "Audio language"),
        ("uploader", "Uploader"),
        ("author", "Author"),
    ] {
        let raw = &v[key];
        let value = match raw {
            serde_json::Value::String(s) => clean(s),
            serde_json::Value::Number(n) => n.to_string(),
            serde_json::Value::Bool(true) => "Yes".to_string(),
            serde_json::Value::Object(_) if key == "uploader" => {
                clean(raw["name"].as_str().unwrap_or_default())
            }
            _ => continue,
        };
        if value.trim().is_empty() || value == "0" || value.contains(['\n', '\r']) {
            continue;
        }
        details.push_str(&format!("\n{label} · {value}"));
    }
    details
}
fn member_language(name: &str) -> Option<&'static str> {
    let p = Path::new(name);
    if let Some(c) = language::file_code(p) {
        return Some(c);
    }
    let stem = p.file_stem()?.to_str()?;
    let mut parts = stem
        .split(|c: char| !c.is_alphanumeric())
        .rev()
        .filter(|x| {
            !x.is_empty()
                && !x.bytes().all(|b| b.is_ascii_digit())
                && !matches!(
                    x.to_ascii_lowercase().as_str(),
                    "sdh" | "cc" | "forced" | "hi"
                )
        });
    let last = parts.next()?;
    let code = language::code(last)?;
    let prev = parts.next();
    if prev.and_then(language::code).is_some() || stem.eq_ignore_ascii_case(last) {
        None
    } else {
        Some(code)
    }
}
fn clean(s: &str) -> String {
    if s.contains("://") || s.contains('?') {
        String::new()
    } else {
        s.chars().take(350).collect()
    }
}
fn inspect(entry: &mut Entry, path: &Path) {
    let Ok(m) = path.metadata() else { return };
    let modified = ms(m.modified().unwrap_or(UNIX_EPOCH));
    if modified != 0
        && entry.modified == modified
        && entry.size == m.len()
        && !entry.hash.is_empty()
    {
        return;
    }
    let Some(data) = read(path, 8 * 1024 * 1024) else {
        entry.hash.clear();
        entry.facts.clear();
        return;
    };
    entry.hash = format!("{:x}", Sha256::digest(&data));
    entry.size = m.len();
    entry.modified = modified;
    let text = String::from_utf8_lossy(&data);
    let mut flags = Vec::new();
    if text.contains("{\\an") {
        flags.push("Positioned".to_owned())
    }
    if text.contains("color=") || text.contains("\\1c&") || text.contains("\\c&") {
        flags.push("Colour tags".into())
    }
    if text.contains("<i>") || text.contains("\\i1") {
        flags.push("Italics".into())
    }
    let parsed = match crate::subtitle_formats::Format::from_path(path) {
        Ok(crate::subtitle_formats::Format::Srt) => crate::subtitle_text::parse_srt(&text),
        Ok(format) => crate::subtitle_formats::parse(&text, format),
        Err(error) => Err(error),
    };
    if let Ok(rows) = parsed {
        let mut votes = [0usize; 4];
        for word in text.split(|c: char| !c.is_alphabetic()).take(12000) {
            let lang = match word.to_lowercase().as_str() {
                "the" | "and" | "you" | "she" | "he" | "was" | "what" | "with" | "this" => 0,
                "ich" | "du" | "wir" | "dass" | "nicht" | "der" | "und" | "ist" | "das" => 1,
                "je" | "il" | "est" | "que" | "pas" | "nous" | "vous" | "avec" => 2,
                "في" | "من" | "على" | "هذا" | "لم" | "ما" | "أنا" | "أن" | "هل" => {
                    3
                }
                _ => continue,
            };
            votes[lang] += 1;
        }
        if let Some((i, &count)) = votes.iter().enumerate().max_by_key(|(_, n)| *n) {
            if count >= 15 && count * 4 > votes.iter().sum::<usize>() * 3 {
                flags.push(format!("Likely language · {}", ["EN", "DE", "FR", "AR"][i]));
            }
        }
        let mut sounds = 0;
        let mut speakers = 0;
        let mut music = 0;
        for c in &rows {
            let (k, sp) = crate::editor_ui::accessibility(&c.text);
            match k {
                1 => sounds += 1,
                2 => music += 1,
                _ => (),
            };
            if sp {
                speakers += 1
            }
        }
        if sounds + music + speakers > 0 {
            flags.insert(
                0,
                format!("SDH clues · {sounds} sounds · {music} music · {speakers} speaker labels"),
            )
        }
        if let Some(t) = rows.iter().map(|c| c.end_ms).max() {
            flags.push(format!(
                "{} cues · Last cue ends {}",
                rows.len(),
                crate::subtitle_text::format_time(t)
            ))
        }
    }
    entry.facts = flags.join(" · ");
}
pub fn capture(
    title: &str,
    context: &Context,
    sub: &Subtitle,
    saved: &crate::storage::Saved,
) -> Result<(), String> {
    let mut rows = Store::new();
    if sub.local.is_some() || (saved.origins.is_empty() && saved.tracks.is_empty()) {
        return Ok(());
    }
    let now = ms(SystemTime::now());
    let mut siblings = HashMap::<_, HashSet<u32>>::new();
    for o in &saved.origins {
        if let Some((pre, s, e)) = compact(&o.member) {
            siblings.entry((pre, s)).or_default().insert(e);
        }
    }
    let provider_id = sub
        .os_id
        .or(sub.ss_id)
        .map(|id| id.to_string())
        .or_else(|| sub.offline_id.map(|i| i.to_string()))
        .or_else(|| {
            let id = crate::pairing::download_id(sub)?;
            let id = id
                .strip_prefix("subdl:")?
                .rsplit('/')
                .next()?
                .trim_end_matches(".zip");
            (id.len() <= 32 && !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
                .then(|| id.to_owned())
        })
        .unwrap_or_else(|| crate::downloads::key(sub));
    for (i, p) in saved.files.iter().enumerate() {
        let origin = saved.origins.get(i).cloned().unwrap_or_else(|| Origin {
            member: clean(&sub.name),
            ..Default::default()
        });
        let mut ctx = context.clone();
        let mut lang = sub.language.clone();
        if !origin.member.is_empty() {
            if let Some(code) = language::code(&origin.note.lang)
                .filter(|_| saved.files.len() > 1 || lang.is_empty())
                .or_else(|| {
                    member_language(&origin.member)
                        .filter(|_| saved.files.len() > 1 || lang.is_empty())
                })
            {
                lang = code.into();
            }
            if let Some((s, e)) = ep(&origin.member) {
                if saved.files.len() > 1 || ctx.episode.is_none() {
                    ctx.season = Some(s);
                    ctx.episode = Some(e);
                    ctx.series = true
                }
            } else if let Some((pre, s, e)) = compact(&origin.member) {
                let pack = siblings
                    .get(&(pre, s))
                    .is_some_and(|set| set.contains(&(e + 1)) || set.contains(&(e - 1)));
                if (pack || ctx.season == Some(s)) && (pack || ctx.episode.is_none()) {
                    ctx.season = Some(s);
                    ctx.series = true;
                    ctx.episode = Some(e)
                }
            }
        }
        let mut record = Entry {
            ctx,
            origin,
            title: title.into(),
            language: lang,
            release: clean(&sub.release_name),
            source: crate::search_ui::Provider::for_subtitle(sub).label().into(),
            archive: format!("{} · {}{}", clean(&sub.name), provider_id, sub.metadata),
            added: now,
            ..Default::default()
        };
        inspect(&mut record, p);
        rows.insert(p.clone(), record);
    }
    let _guard = LOCK.lock().map_err(|_| "Index busy")?;
    let mut db = load()?;
    db.extend(rows);
    store(&db)
}
pub struct Index {
    moved: Vec<PathBuf>,
    data: Store,
    updates: Store,
    persist: bool,
    groups: HashMap<(PathBuf, String, u32), HashSet<u32>>,
    lost: HashMap<String, Vec<PathBuf>>,
}
impl Index {
    pub fn open(persist: bool) -> Self {
        Self {
            moved: Vec::new(),
            data: if persist {
                load().unwrap_or_default()
            } else {
                Store::new()
            },
            persist,
            updates: Store::new(),
            groups: HashMap::new(),
            lost: HashMap::new(),
        }
    }
    pub fn prepare<'a>(&mut self, files: impl Iterator<Item = &'a PathBuf>) {
        for p in files {
            if let Some((pre, s, e)) = compact(&p.file_name().unwrap_or_default().to_string_lossy())
            {
                self.groups
                    .entry((p.parent().unwrap().into(), pre, s))
                    .or_default()
                    .insert(e);
            }
        }
        for (p, r) in &self.data {
            if !r.hash.is_empty() && !p.exists() {
                self.lost.entry(r.hash.clone()).or_default().push(p.clone());
            }
        }
    }
    pub fn save(self) -> Result<(), String> {
        if !self.persist || self.updates.is_empty() {
            return Ok(());
        }
        let _guard = LOCK.lock().map_err(|_| "Index busy")?;
        let mut db = load()?;
        for p in self.moved {
            if !p.exists() && db.get(&p).map(|r| &r.hash) == self.data.get(&p).map(|r| &r.hash) {
                db.remove(&p);
            }
        }
        for (p, r) in self.updates {
            if db.get(&p).map(|r| r.added) == self.data.get(&p).map(|r| r.added) {
                db.insert(p, r);
            }
        }
        store(&db)
    }
    pub fn enrich(
        &mut self,
        p: &Path,
        h: &Hint,
        t: &mut Title,
        notes: &[Note],
        fallback: SystemTime,
        seen: &mut HashMap<String, PathBuf>,
    ) -> SystemTime {
        let mut r = self.data.get(p).cloned().unwrap_or_default();
        inspect(&mut r, p);
        if let Some(lost) = self
            .lost
            .get(&r.hash)
            .filter(|v| r.added == 0 && v.len() == 1)
        {
            let old = &self.data[&lost[0]];
            r = old.clone();
            self.moved.push(lost[0].clone());
            self.lost.remove(&old.hash);
            if r.alias.is_empty() {
                r.alias = format!("file:{:?}", self.moved.last());
            }
        }
        if r.added == 0 {
            r.added = ms(SystemTime::now())
        }
        let name = p.file_name().unwrap_or_default().to_string_lossy();
        if let Some(n) = matching_note(notes, &name) {
            r.origin.note = n
        }
        if r.origin.member.is_empty() {
            r.origin.member = name.to_string();
        }
        let n = &r.origin.note;
        let track = &mut t.files[0];
        let chosen = if !r.title.is_empty() {
            &r.title
        } else if !h.title.is_empty() {
            &h.title
        } else {
            &n.title
        };
        let known_movie = !r.title.is_empty() && !r.ctx.series;
        let mut pair = if known_movie {
            None
        } else {
            r.ctx
                .season
                .zip(r.ctx.episode)
                .or(h.episode)
                .or_else(|| ep(&name))
                .or(track.season.zip(track.episode))
        };
        if let Some((prefix, s, e)) = compact(&name).filter(|_| !known_movie) {
            let k = (p.parent().unwrap().to_owned(), prefix.clone(), s);
            if p.parent()
                .and_then(Path::file_name)
                .and_then(|x| x.to_str())
                .and_then(crate::collection::season_number)
                == Some(s)
                || self
                    .groups
                    .get(&k)
                    .is_some_and(|set| set.contains(&(e + 1)) || set.contains(&(e - 1)))
            {
                pair = pair.or(Some((s, e)));
                if chosen.is_empty()
                    && t.media == Media::All
                    && p.parent()
                        .and_then(Path::file_name)
                        .and_then(|v| v.to_str())
                        .and_then(crate::collection::season_number)
                        == Some(s)
                {
                    if let Some(parent) = p
                        .parent()
                        .and_then(Path::parent)
                        .and_then(Path::file_name)
                        .and_then(|v| v.to_str())
                        .filter(|v| !crate::collection::generic(v))
                    {
                        let (show, year) = split_year(parent);
                        t.title = show.into();
                        t.year = year;
                        t.media = Media::Series;
                    }
                }
                if chosen.is_empty() && t.media == Media::All {
                    t.title = format!("{} · Season {s:02}", prefix.trim_start_matches("sub-"));
                    track.identity = format!("pack:{k:?}");
                }
            }
        }
        if !chosen.is_empty()
            && (r.ctx.series || pair.is_some() || !r.title.is_empty() || !n.title.is_empty())
            && h.source != "Edited copy"
        {
            let (title, y) = split_year(chosen);
            t.title = title.into();
            t.year = y.or_else(|| split_year(&n.title).1);
            t.media = if r.ctx.series || pair.is_some() {
                Media::Series
            } else {
                Media::Movie
            };
        }
        if let Some((s, e)) = pair {
            track.season = Some(s);
            track.episode = Some(e);
        } else if known_movie {
            track.season = None;
            track.episode = None;
        } else if r.ctx.series {
            track.season = r.ctx.season;
        }
        if track.identity.is_empty() {
            track.identity = r.alias.clone();
        } else {
            r.alias = track.identity.clone();
        }
        if t.media == Media::All && !r.alias.is_empty() {
            track.identity = r.alias.clone();
        }
        if r.title.is_empty() && t.media != Media::All && h.source != "Edited copy" {
            r.title = t
                .year
                .map_or_else(|| t.title.clone(), |y| format!("{} ({y})", t.title));
            r.ctx.series = t.media == Media::Series;
        }
        if let Some((s, e)) = pair {
            r.ctx.season = Some(s);
            r.ctx.episode = Some(e);
        }
        if !r.language.is_empty() {
            track.language = r.language.clone()
        } else if track.language.is_empty() {
            track.language = language::code(&n.lang)
                .or_else(|| member_language(&r.origin.member))
                .unwrap_or_default()
                .into()
        }
        if track.language.is_empty() {
            track.language = r
                .facts
                .split("Likely language · ")
                .nth(1)
                .and_then(|v| v.get(..2))
                .unwrap_or_default()
                .into();
        }
        if r.language.is_empty() {
            r.language = track.language.clone()
        }
        if !r.source.is_empty() {
            track.source = r.source.clone()
        } else {
            r.source = track.source.clone()
        }
        let release = if r.release.is_empty() {
            &n.release
        } else {
            &r.release
        };
        if !release.is_empty() {
            track.release = release.clone()
        }
        let mut info = vec![format!(
            "Original · {}",
            if r.origin.member.is_empty() {
                name.as_ref()
            } else {
                &r.origin.member
            }
        )];
        info.push(format!(
            "Subtitle language · {} · {}",
            track.language, track.format
        ));
        let days = ms(SystemTime::now()).saturating_sub(r.added) / 86400000;
        info.push(if days == 0 {
            "Added within 24 hours".into()
        } else {
            format!("Added {days} days ago")
        });
        if !n.archive.is_empty() {
            info.push(format!("Archive · {}", n.archive))
        }
        if !r.origin.archive_path.is_empty() && r.origin.archive_path != r.origin.member {
            info.push(format!("Inside ZIP · {}", r.origin.archive_path))
        }
        if let Some((s, e)) = track.season.zip(track.episode) {
            info.push(format!("S{s:02}E{e:02}"))
        }
        if !n.release.is_empty() && n.release != track.release {
            info.push(format!("NFO release · {}", n.release))
        }
        if !r.archive.is_empty() {
            info.push(format!("Download · {}", r.archive))
        }
        let imdb = if r.ctx.imdb.is_empty() {
            &n.imdb
        } else {
            &r.ctx.imdb
        };
        if !imdb.is_empty() {
            info.push(format!("IMDb · {imdb}"))
        }
        info.extend(n.info.clone());
        let tags = crate::compatibility::tags(&format!("{} {} {}", name, release, r.origin.member));
        if !tags.is_empty() {
            info.push(tags.join(" · "))
        }
        let mut badges = vec![];
        if !r.hash.is_empty() {
            if let Some(old) = seen.get(&r.hash) {
                badges.push("Duplicate");
                info.push(format!("Same bytes as {}", old.display()));
            } else {
                seen.insert(r.hash.clone(), p.into());
            }
        }
        if tags.contains(&"Forced") || r.archive.contains("Forced · Yes") {
            badges.push("Forced")
        }
        if r.facts.contains("SDH clues") || tags.contains(&"SDH") || r.archive.contains("SDH · Yes")
        {
            badges.push("SDH")
        }
        if r.facts.contains("Colour") {
            badges.push("Colour")
        }
        if !badges.is_empty() {
            track.badges = badges.join(" · ")
        }
        info.push(r.facts.clone());
        if !r.hash.is_empty() {
            info.push(format!("SHA-256 · {}", r.hash));
        }
        track.metadata = info.join("\n");
        let date = if self.persist {
            UNIX_EPOCH + Duration::from_millis(r.added)
        } else {
            fallback
        };
        if self.persist {
            self.updates.insert(p.into(), r);
        }
        date
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zip_associates_notes_by_member_even_after_renaming() {
        use std::io::{Cursor, Write};
        let dir =
            std::env::temp_dir().join(format!("subloader-archive-note-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name,body) in [("nested/1.eng-SDH.srt","1\n00:00:00,000 --> 00:00:02,000\n[Rain]\n"),("other.ar.srt","1\n00:00:00,000 --> 00:00:02,000\nنعم\n"),("report.nfo","Sample (2024) ENGLISH 1CD subtitles\nIMDB Link : https://www.imdb.com/title/tt1234567/\nLanguage : English\nFilename : example.zip\nFilename : 1.eng-SDH.srt\nFPS : 0.000\nAuthor/Uploader : Sample\nRelease Name : Sample BluRay")]{
 writer.start_file(name,zip::write::SimpleFileOptions::default()).unwrap();
 writer.write_all(body.as_bytes()).unwrap();
 }
        let bytes = writer.finish().unwrap().into_inner();
        let result = crate::storage::handle_archive(&bytes, &dir, "examples.zip", true).unwrap();
        assert_eq!(result.files.len(), 2);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        let n = &result.origins[0].note;
        assert_eq!(n.imdb, "tt1234567");
        assert_eq!(n.title, "Sample (2024)");
        assert_eq!(n.info.len(), 1);
        assert!(result.origins[1].note.title.is_empty());
        assert_eq!(member_language(&result.origins[0].member), Some("EN"));
        assert_eq!(member_language("Sample DE CC.srt"), Some("DE"));
        assert_eq!(member_language("Sample _Arabic_(1).srt"), Some("AR"));
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn compact_pack_needs_sibling_evidence() {
        let dir = std::env::temp_dir().join(format!("subloader-pack-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        for file in [
            "sub-series-dd51-x264-101-rp(1).srt",
            "sub-series-dd51-x264-102.srt",
            "sub-unrelated-101.srt",
        ] {
            fs::write(dir.join(file), "test").unwrap()
        }
        let data = crate::collection::scan(vec![dir.clone()], vec![]);
        assert_eq!(data.titles.len(), 2);
        let pack = data.titles.iter().find(|t| t.files.len() == 2).unwrap();
        assert_eq!(pack.files[0].episode, Some(1));
        assert_eq!(pack.files[1].episode, Some(2));
        assert!(data
            .titles
            .iter()
            .find(|t| t.files.len() == 1)
            .unwrap()
            .files[0]
            .episode
            .is_none());
        assert!(!pack.files[1].badges.is_empty());
        fs::remove_dir_all(dir).unwrap();
    }
}
