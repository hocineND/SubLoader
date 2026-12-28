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
    collections::{BTreeMap, HashMap, HashSet},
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
    pub archive_name: String,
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
    provider_id: String,
    provider_facts: String,
    language_evidence: Option<crate::metadata::Evidence>,
    episode_evidence: Option<crate::metadata::Evidence>,
    overrides: BTreeMap<String, String>,
    derived_from: String,
    timing_reference: String,
    sync_history: Vec<String>,
    encoding: Option<crate::subtitle_encoding::Detected>,
    encoding_issue: String,
    encoding_version: u8,
    source_encoding: Option<crate::subtitle_encoding::Detected>,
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
        ("language", "Language"),
        ("lang", "Language"),
        ("language_code", "Language"),
        ("release", "Release"),
        ("release_name", "Release"),
        ("download_count", "Downloads"),
        ("downloads", "Downloads"),
        ("ratings", "Rating"),
        ("rating", "Rating"),
        ("votes", "Votes"),
        ("format", "Provider format"),
        ("video_source", "Video source"),
        ("resolution", "Resolution"),
        ("video_codec", "Video codec"),
        ("audio_codec", "Audio"),
        ("edition", "Edition"),
        ("release_group", "Release group"),
    ] {
        let raw = &v[key];
        let value = match raw {
            serde_json::Value::String(s) => clean(s),
            serde_json::Value::Number(n) => n.to_string(),
            serde_json::Value::Bool(b) => if *b { "Yes" } else { "No" }.to_string(),
            serde_json::Value::Object(_) if key == "uploader" => {
                clean(raw["name"].as_str().unwrap_or_default())
            }
            _ => continue,
        };
        if value.trim().is_empty() || value.contains(['\n', '\r']) {
            continue;
        }
        details.push_str(&format!("\n{label} · {value}"));
    }
    details
}
pub(crate) fn member_language(name: &str) -> Option<&'static str> {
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
        && entry.encoding_version == 1
    {
        return;
    }
    let Some(data) = read(path, 8 * 1024 * 1024) else {
        entry.hash.clear();
        entry.facts.clear();
        entry.encoding = None;
        entry.encoding_version = 0;
        entry.encoding_issue.clear();
        return;
    };
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let hint = language_hint(entry, &name, None);
    let hash = format!("{:x}", Sha256::digest(&data));
    let mode = remembered_mode(entry, &hash, crate::subtitle_encoding::Encoding::Auto);
    let decoded = crate::subtitle_encoding::detect(&data, mode, hint.as_deref());
    update_decoding(entry, path, hash, m.len(), modified, &decoded);
}
fn language_hint(entry: &Entry, name: &str, explicit: Option<&str>) -> Option<String> {
    [
        entry.overrides.get("Language").map(String::as_str),
        explicit,
        (!entry.language.is_empty()).then_some(entry.language.as_str()),
        language::code(&entry.origin.note.lang),
        member_language(&entry.origin.member),
        member_language(name),
    ]
    .into_iter()
    .flatten()
    .find_map(language::code)
    .map(str::to_owned)
}
fn remembered_mode(
    entry: &Entry,
    hash: &str,
    mode: crate::subtitle_encoding::Encoding,
) -> crate::subtitle_encoding::Encoding {
    use crate::subtitle_encoding::{Encoding, Method};
    if mode == Encoding::Auto && entry.hash == hash {
        if let Some(info) = entry.encoding.filter(|e| e.method == Method::Manual) {
            return info.encoding;
        }
    }
    mode
}
fn update_decoding(
    entry: &mut Entry,
    path: &Path,
    hash: String,
    size: u64,
    modified: u64,
    decoded: &Result<(String, crate::subtitle_encoding::Detected), String>,
) {
    entry.hash = hash;
    entry.size = size;
    entry.modified = modified;
    entry.encoding_version = 1;
    entry.encoding = decoded.as_ref().ok().map(|(_, i)| *i);
    entry.encoding_issue = decoded.as_ref().err().cloned().unwrap_or_default();
    entry.facts.clear();
    let Ok((text, _)) = decoded else { return };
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
/// Decode exactly the bytes opened by the caller, using the existing per-file
/// record. A manual selection is reusable only for the same SHA-256; editing
/// or replacing the file causes a fresh detection.
pub(crate) fn decode_subtitle(
    path: &Path,
    bytes: &[u8],
    mode: crate::subtitle_encoding::Encoding,
    hint: Option<&str>,
) -> Result<(String, crate::subtitle_encoding::Detected), String> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let hash = format!("{:x}", Sha256::digest(bytes));
    let decode = |r: &Entry| {
        let lang = language_hint(r, &name, hint);
        crate::subtitle_encoding::detect(bytes, remembered_mode(r, &hash, mode), lang.as_deref())
    };
    let Ok(_guard) = LOCK.lock() else {
        return decode(&Entry::default());
    };
    let Ok(mut db) = load() else {
        return decode(&Entry::default());
    };
    let mut r = db.get(path).cloned().unwrap_or_default();
    let result = decode(&r);
    // Keep an existing valid selection if an attempted alternate fails.
    if result.is_err() && mode != crate::subtitle_encoding::Encoding::Auto {
        return result;
    }
    let next = result.as_ref().ok().map(|(_, i)| *i);
    let issue = result
        .as_ref()
        .err()
        .map(String::as_str)
        .unwrap_or_default();
    if r.hash != hash || r.encoding_version != 1 || r.encoding != next || r.encoding_issue != issue
    {
        let modified = path
            .metadata()
            .ok()
            .filter(|m| m.len() == bytes.len() as u64)
            .and_then(|m| m.modified().ok())
            .map(ms)
            .unwrap_or(0);
        update_decoding(&mut r, path, hash, bytes.len() as u64, modified, &result);
        if r.added == 0 {
            r.added = ms(SystemTime::now());
        }
        db.insert(path.to_owned(), r);
        // Reading must still work when config is unavailable/read-only.
        let _ = store(&db);
    }
    result
}
pub(crate) fn forget_encoding(path: &Path) -> Result<(), String> {
    let _guard = LOCK.lock().map_err(|_| "Index busy")?;
    let mut db = load()?;
    if let Some(r) = db.get_mut(path) {
        r.encoding = None;
        r.encoding_version = 0;
        r.encoding_issue.clear();
        store(&db)?;
    }
    Ok(())
}
pub fn capture(
    title: &str,
    context: &Context,
    sub: &Subtitle,
    saved: &crate::storage::Saved,
) -> Result<(), String> {
    let mut rows = Store::new();
    if sub.local.is_some() || saved.files.is_empty() {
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
        let mut language_evidence = crate::metadata::Evidence::Provider;
        let mut episode_evidence = crate::metadata::Evidence::Provider;
        if !origin.member.is_empty() {
            if saved.files.len() > 1 || lang.is_empty() {
                if let Some(code) = language::code(&origin.note.lang) {
                    lang = code.into();
                    language_evidence = crate::metadata::Evidence::Archive;
                } else if let Some(code) = member_language(&origin.member) {
                    lang = code.into();
                    language_evidence = crate::metadata::Evidence::Filename;
                }
            }
            if let Some((s, e)) = ep(&origin.member) {
                if saved.files.len() > 1 || ctx.episode.is_none() {
                    ctx.season = Some(s);
                    ctx.episode = Some(e);
                    ctx.series = true;
                    episode_evidence = crate::metadata::Evidence::Filename;
                }
            } else if let Some((pre, s, e)) = compact(&origin.member) {
                let pack = siblings
                    .get(&(pre, s))
                    .is_some_and(|set| set.contains(&(e + 1)) || set.contains(&(e - 1)));
                if (pack || ctx.season == Some(s)) && (pack || ctx.episode.is_none()) {
                    ctx.season = Some(s);
                    ctx.series = true;
                    ctx.episode = Some(e);
                    episode_evidence = crate::metadata::Evidence::Filename;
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
            provider_id: provider_id.clone(),
            provider_facts: sub.metadata.clone(),
            language_evidence: Some(language_evidence),
            episode_evidence: Some(episode_evidence),
            added: now,
            ..Default::default()
        };
        if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) {
            record.origin.archive_name = p.file_name().unwrap_or_default().to_string_lossy().into();
        } else {
            inspect(&mut record, p);
        }
        rows.insert(p.clone(), record);
    }
    let _guard = LOCK.lock().map_err(|_| "Index busy")?;
    let mut db = load()?;
    db.extend(rows);
    store(&db)
}
/// The same record is used by Library, Editor and exported copies.
fn properties_from(p: &Path, r: &Entry) -> crate::metadata::Properties {
    use crate::metadata::{Evidence::*, Properties};
    let mut m = Properties::new(p);
    let name = p.file_name().unwrap_or_default().to_string_lossy();
    m.infer_name(&name, Filename);
    m.add(
        "Format",
        p.extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_uppercase(),
        Content,
    );
    let n = &r.origin.note;
    let downloaded = !r.archive.is_empty();
    if !r.origin.member.is_empty() {
        m.add(
            "Original member",
            &r.origin.member,
            if downloaded { Archive } else { Filename },
        );
        m.infer_name(&r.origin.member, Filename);
    }
    m.add("ZIP member", &r.origin.archive_path, Archive);
    m.add("Archive", &n.archive, Archive);
    m.add("Archive", &r.origin.archive_name, Archive);
    if downloaded {
        m.add("Provider", &r.source, Provider);
        m.add("Provider subtitle ID", &r.provider_id, Provider);
        m.add(
            "Download record",
            r.archive.lines().next().unwrap_or_default(),
            Provider,
        );
        m.pairs(
            if r.provider_facts.is_empty() {
                &r.archive
            } else {
                &r.provider_facts
            },
            Provider,
        );
    }
    if !r.title.is_empty() {
        let (title, year) = split_year(&r.title);
        let source = if downloaded { Provider } else { Filename };
        m.add("Title", title, source);
        if let Some(y) = year {
            m.add("Year", y.to_string(), source);
        }
        m.add(
            "Type",
            if r.ctx.series { "TV series" } else { "Movie" },
            source,
        );
    }
    if !n.title.is_empty() {
        let (t, y) = split_year(&n.title);
        m.add("Title", t, Archive);
        if let Some(y) = y {
            m.add("Year", y.to_string(), Archive);
        }
    }
    m.add(
        "IMDb ID",
        &r.ctx.imdb,
        if downloaded { Provider } else { Filename },
    );
    m.add("IMDb ID", &n.imdb, Archive);
    for (field, value) in [("Season", r.ctx.season), ("Episode", r.ctx.episode)] {
        if let Some(v) = value {
            m.add(
                field,
                v.to_string(),
                r.episode_evidence
                    .unwrap_or(if downloaded { Provider } else { Filename }),
            );
        }
    }
    m.add(
        "Language",
        &r.language,
        r.language_evidence
            .unwrap_or(if downloaded { Provider } else { Filename }),
    );
    m.add(
        "Language",
        language::code(&n.lang).unwrap_or(&n.lang),
        Archive,
    );
    m.add(
        "Release",
        &r.release,
        if downloaded { Provider } else { Filename },
    );
    m.add("Release", &n.release, Archive);
    m.infer_name(&r.release, Filename);
    m.infer_name(&n.release, Filename);
    m.pairs(&n.info.join("\n"), Archive);
    if let Some(v) = r
        .facts
        .split("Likely language · ")
        .nth(1)
        .and_then(|v| v.get(..2))
    {
        m.add("Language", v, Content);
    }
    if let Some(info) = r.encoding {
        let evidence = if info.method == crate::subtitle_encoding::Method::Manual {
            User
        } else {
            Content
        };
        m.add("Encoding", info.encoding.label(), evidence);
        m.add("Encoding evidence", info.method.label(), evidence);
    } else if !r.encoding_issue.is_empty() {
        m.add("Encoding", "Needs selection", Content);
        m.add("Encoding issue", &r.encoding_issue, Content);
    }
    if let Some(info) = r.source_encoding {
        m.add("Original encoding", info.encoding.label(), Content);
    }
    m.add("Content analysis", &r.facts, Content);
    m.add("SHA-256", &r.hash, Content);
    m.add("Derived from", &r.derived_from, Content);
    m.add("Timing reference", &r.timing_reference, Content);
    for v in &r.sync_history {
        m.add("Applied sync", v, Content);
    }
    if !r.derived_from.is_empty() && !r.sync_history.is_empty() {
        m.source_clock_only();
    }
    m.apply_overrides(&r.overrides);
    m
}
fn prepare_record(p: &Path, mut r: Entry) -> Entry {
    if r.origin.note.file.is_empty() {
        let mut notes = Vec::new();
        if let Some(dir) = p.parent() {
            if let Ok(entries) = fs::read_dir(dir) {
                for f in entries
                    .take(256)
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("nfo")))
                {
                    if crate::extension_registry::ordinary(&f, false).is_ok() {
                        if let Some(bytes) = read(&f, 65536) {
                            notes.push(note(&String::from_utf8_lossy(&bytes)));
                        }
                    }
                }
            }
        }
        let name = p.file_name().unwrap_or_default().to_string_lossy();
        if let Some(n) = matching_note(&notes, &name) {
            r.origin.note = n;
        }
    }
    if crate::extension_registry::ordinary(p, false).is_ok() {
        inspect(&mut r, p);
    }
    r
}
pub fn properties(p: &Path) -> crate::metadata::Properties {
    // When the index cannot be read, still display local guesses; don't replace a damaged index.
    let Ok(_guard) = LOCK.lock() else {
        return properties_from(p, &prepare_record(p, Entry::default()));
    };
    let Ok(mut db) = load() else {
        return properties_from(p, &prepare_record(p, Entry::default()));
    };
    let existing = db.get(p).cloned().unwrap_or_default();
    let mut r = prepare_record(p, existing.clone());
    if !r.hash.is_empty()
        && (existing.hash != r.hash
            || existing.added == 0
            || existing.encoding_version != r.encoding_version
            || existing.encoding != r.encoding
            || existing.encoding_issue != r.encoding_issue)
    {
        if r.added == 0 {
            r.added = ms(SystemTime::now());
        }
        db.insert(p.into(), r.clone());
        // A read-only view can function in a read-only configuration directory.
        let _ = store(&db);
    }
    properties_from(p, &r)
}
pub fn correct(p: &Path, mut values: BTreeMap<String, String>) -> Result<(), String> {
    use crate::metadata::EDITABLE;
    crate::extension_registry::ordinary(p, false)?;
    for (k, v) in &mut values {
        *v = v.trim().to_owned();
        if !EDITABLE.contains(&k.as_str()) || v.len() > 350 || v.chars().any(char::is_control) {
            return Err(format!("Invalid {k}"));
        }
        if k == "FPS"
            && !v
                .parse::<f64>()
                .is_ok_and(|f| f.is_finite() && (10. ..=120.).contains(&f))
        {
            return Err("FPS must be 10–120.".into());
        }
        if k == "Language" && v != "Bilingual" {
            *v = language::code(v)
                .ok_or("Use a supported language code or name.")?
                .into();
        }
        if k == "Type" && !matches!(v.as_str(), "Movie" | "TV series") {
            return Err("Type must be Movie or TV series.".into());
        }
        if matches!(k.as_str(), "Season" | "Episode" | "Year") && v.parse::<u32>().is_err() {
            return Err(format!("Enter a numeric {k}."));
        }
        if matches!(k.as_str(), "SDH" | "Forced") && !matches!(v.as_str(), "Yes" | "No") {
            return Err(format!("Use Yes or No for {k}."));
        }
    }
    let _guard = LOCK.lock().map_err(|_| "Index busy")?;
    let mut db = load()?;
    let mut r = prepare_record(p, db.remove(p).unwrap_or_default());
    if r.added == 0 {
        r.added = ms(SystemTime::now());
    }
    if r.overrides.get("Language") != values.get("Language") {
        r.encoding_version = 0;
    }
    r.overrides = values;
    db.insert(p.into(), r);
    store(&db)
}
/// Keep original release provenance on a new file without inheriting its old hash.
pub fn inherit(
    source: &Path,
    dest: &Path,
    reference: Option<&Path>,
    sync: &[String],
    bilingual: bool,
    language_override: Option<&str>,
) -> Result<(), String> {
    if source == dest {
        return Ok(());
    }
    let _guard = LOCK.lock().map_err(|_| "Index busy")?;
    let mut db = load()?;
    let mut r = prepare_record(source, db.get(source).cloned().unwrap_or_default());
    if r.origin.member.is_empty() {
        r.origin.member = source
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into();
    }
    let original_properties = properties_from(source, &r);
    if r.title.is_empty() {
        if let Some(title) = original_properties.get("Title") {
            r.title = original_properties
                .get("Year")
                .map_or_else(|| title.to_owned(), |y| format!("{title} ({y})"));
            r.ctx.series = original_properties.get("Type") == Some("TV series");
            r.ctx.season = original_properties
                .get("Season")
                .and_then(|v| v.parse().ok());
            r.ctx.episode = original_properties
                .get("Episode")
                .and_then(|v| v.parse().ok());
        }
    }
    r.derived_from = source.display().to_string();
    r.timing_reference = reference.map_or_else(String::new, |p| p.display().to_string());
    if !sync.is_empty() {
        r.overrides.remove("FPS");
    }
    r.sync_history.extend(sync.iter().cloned());
    if r.sync_history.len() > 32 {
        r.sync_history.drain(..r.sync_history.len() - 32);
    }
    r.source_encoding = r.source_encoding.or(r.encoding);
    r.encoding = None;
    r.encoding_version = 0;
    r.encoding_issue.clear();
    r.hash.clear();
    r.modified = 0;
    r.alias.clear();
    r.added = ms(SystemTime::now());
    if bilingual {
        r.overrides.insert("Language".into(), "Bilingual".into());
    } else if let Some(lang) = language_override.filter(|v| !v.is_empty()) {
        r.overrides.insert("Language".into(), lang.into());
    }
    inspect(&mut r, dest);
    db.insert(dest.into(), r);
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
            if db.get(&p).map(|r| {
                (
                    r.added,
                    &r.overrides,
                    &r.hash,
                    r.encoding,
                    r.encoding_version,
                    &r.encoding_issue,
                )
            }) == self.data.get(&p).map(|r| {
                (
                    r.added,
                    &r.overrides,
                    &r.hash,
                    r.encoding,
                    r.encoding_version,
                    &r.encoding_issue,
                )
            }) {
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
        let name = p.file_name().unwrap_or_default().to_string_lossy();
        if let Some(n) = matching_note(notes, &name) {
            r.origin.note = n;
        }
        if r.language.is_empty() && !h.language.is_empty() {
            r.language = language::code(&h.language)
                .unwrap_or(&h.language)
                .to_owned();
        }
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
            r.language = track.language.clone();
            r.language_evidence = Some(
                if r.facts
                    .contains(&format!("Likely language · {}", track.language))
                    && member_language(&name).is_none()
                {
                    crate::metadata::Evidence::Content
                } else if language::code(&n.lang).is_some() {
                    crate::metadata::Evidence::Archive
                } else {
                    crate::metadata::Evidence::Filename
                },
            );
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
        let properties = properties_from(p, &r);
        if let Some(v) = r.overrides.get("Title") {
            t.title = v.clone();
        }
        if let Some(v) = r.overrides.get("Type") {
            t.media = if v == "TV series" {
                Media::Series
            } else {
                Media::Movie
            };
        }
        t.year = r
            .overrides
            .get("Year")
            .and_then(|v| v.parse().ok())
            .or(t.year);
        track.season = r
            .overrides
            .get("Season")
            .and_then(|v| v.parse().ok())
            .or(track.season);
        track.episode = r
            .overrides
            .get("Episode")
            .and_then(|v| v.parse().ok())
            .or(track.episode);
        if let Some(v) = r.overrides.get("Language") {
            track.language = v.clone();
        }
        if let Some(v) = r.overrides.get("Release") {
            track.release = v.clone();
        }
        if properties.get("SDH") == Some("No") {
            badges.retain(|v| *v != "SDH");
        }
        if properties.get("SDH") == Some("Yes") && !badges.contains(&"SDH") {
            badges.push("SDH");
        }
        if properties.get("Forced") == Some("No") {
            badges.retain(|v| *v != "Forced");
        }
        if properties.get("Forced") == Some("Yes") && !badges.contains(&"Forced") {
            badges.push("Forced");
        }
        track.badges = badges.join(" · ");
        if !r.overrides.is_empty() && !properties.technical().is_empty() {
            track.details = properties.technical();
        }
        info = info
            .into_iter()
            .flat_map(|v| {
                v.lines()
                    .filter(|l| !l.starts_with("FPS · ") && !l.starts_with("Duration · "))
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            })
            .collect();
        if let Some(enc) = properties.get("Encoding") {
            info.insert(0, format!("Encoding · {enc}"));
        }
        if let Some(fps) = properties.fps() {
            info.insert(0, format!("FPS · {fps}"));
        }
        if let Some(d) = properties.get("Duration") {
            info.insert(0, format!("Duration · {d}"));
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
    fn encoding_metadata_retains_manual_choice_only_for_identical_bytes() {
        use crate::subtitle_encoding::{Detected, Encoding, Method};
        let path = Path::new("Film__ger.srt");
        let text = b"1\n00:00:01,000 --> 00:00:02,000\nGr\xfc\xdfe!\n";
        let hash = format!("{:x}", Sha256::digest(text));
        let detected = crate::subtitle_encoding::detect(text, Encoding::Windows1252, Some("DE"));
        let mut r = Entry::default();
        update_decoding(&mut r, path, hash.clone(), text.len() as u64, 1, &detected);
        let record = r.encoding.unwrap();
        assert_eq!(
            record,
            Detected {
                encoding: Encoding::Windows1252,
                method: Method::Manual
            }
        );
        let p = properties_from(path, &r);
        assert_eq!(p.get("Encoding"), Some("Windows-1252 (Western Europe)"));
        assert_eq!(p.get("Encoding evidence"), Some("Manually selected"));
        assert_eq!(
            remembered_mode(&r, &hash, Encoding::Auto),
            Encoding::Windows1252
        );
        assert_eq!(
            remembered_mode(&r, "new content", Encoding::Auto),
            Encoding::Auto
        );
        let utf8 = b"1\n00:00:01,000 --> 00:00:02,000\nHello!\n";
        let result = crate::subtitle_encoding::detect(utf8, Encoding::Auto, None);
        r.source_encoding = r.encoding;
        update_decoding(
            &mut r,
            path,
            format!("{:x}", Sha256::digest(utf8)),
            utf8.len() as u64,
            2,
            &result,
        );
        let p = properties_from(path, &r);
        assert_eq!(p.get("Encoding"), Some("UTF-8"));
        assert_eq!(
            p.get("Original encoding"),
            Some("Windows-1252 (Western Europe)")
        );
        assert_eq!(
            serde_json::from_str::<Entry>(&serde_json::to_string(&r).unwrap())
                .unwrap()
                .encoding,
            r.encoding
        );
    }
    #[test]
    fn actual_user_fixture_uses_shared_path_and_records_encoding_if_supplied() {
        let Some(p) = std::env::var_os("SUBLOADER_ENCODING_TEST_FILE").map(PathBuf::from) else {
            return;
        };
        let bytes = fs::read(&p).unwrap();
        let (text, encoding) =
            crate::tools_ui::read_text(&p, crate::subtitle_encoding::Encoding::Auto).unwrap();
        assert_eq!(encoding, crate::subtitle_encoding::Encoding::Windows1252);
        assert_eq!(crate::subtitle_text::parse_srt(&text).unwrap().len(), 1112);
        let metadata = properties(&p);
        assert_eq!(
            metadata.get("Encoding"),
            Some("Windows-1252 (Western Europe)")
        );
        assert_eq!(fs::read(&p).unwrap(), bytes);
    }
    #[test]
    fn properties_merge_zip_provider_filename_and_corrections() {
        let p = Path::new("renamed.srt");
        let mut r = Entry {
            title: "Dune (2021)".into(),
            release: "Dune.2021.2160p.BluRay.x265.Atmos-GROUP".into(),
            language: "DE".into(),
            ctx: Context {
                imdb: "tt1160419".into(),
                ..Default::default()
            },
            archive: "download.zip · 123".into(),
            provider_id: "123".into(),
            provider_facts: provider_fields(
                &serde_json::json!({"fps":25,"hearing_impaired":false,"rating":8,"tmdb_id":438631}),
            ),
            origin: Origin {
                member: "Dune.2021.25fps.de.srt".into(),
                archive_name: "download.zip".into(),
                archive_path: "Dune/de/Dune.2021.25fps.de.srt".into(),
                note: Note {
                    info: vec!["FPS · 23.976".into()],
                    ..Default::default()
                },
            },
            ..Default::default()
        };
        let m = properties_from(p, &r);
        assert_eq!(m.get("Title"), Some("Dune"));
        assert_eq!(m.get("Provider subtitle ID"), Some("123"));
        assert_eq!(m.get("TMDb ID"), Some("438631"));
        assert_eq!(m.get("Archive"), Some("download.zip"));
        assert_eq!(m.get("SDH"), Some("No"));
        assert!(m.contested("FPS"));
        assert!(m.fps().is_none());
        r.overrides.insert("FPS".into(), "25".into());
        assert_eq!(properties_from(p, &r).fps(), Some(25.));
        r.derived_from = "original.srt".into();
        r.sync_history.push("Applied a timing change".into());
        r.overrides.remove("FPS");
        let copy = properties_from(p, &r);
        assert_eq!(copy.get("Source release FPS"), Some("25"));
        assert_eq!(copy.fps(), None);
        // Old JSON index records remain readable.
        let old: Entry = serde_json::from_str(r#"{"release":"Film","language":"DE"}"#).unwrap();
        assert_eq!(old.language, "DE");
        assert!(old.overrides.is_empty());
    }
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
