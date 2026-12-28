//! Local subtitle inventory. Run on a worker; bounded local reads only, no network requests. History enriches files, but does not define the library.
use crate::{
    extension_registry::ordinary,
    language,
    model::Media,
    pairing,
    result_tree::{self, Group},
    video,
};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    fs,
    path::{Component, Path, PathBuf},
    time::SystemTime,
};

const MAX_ENTRIES: usize = 10_000;
const MAX_DEPTH: usize = 5;

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Hint {
    pub path: PathBuf,
    pub title: String,
    pub language: String,
    pub source: String,
    #[serde(default)]
    pub episode: Option<(u32, u32)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<PathBuf>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Collection {
    pub titles: Vec<Title>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Title {
    pub title: String,
    pub year: Option<u32>,
    // All represents an unmatched, individually accessible file.
    pub media: Media,
    pub files: Vec<Track>,
}

impl Title {
    pub fn key(&self) -> String {
        if self.media == Media::All {
            if let Some(id) = self
                .files
                .first()
                .map(|f| &f.identity)
                .filter(|k| !k.is_empty())
            {
                return id.clone();
            }
            return format!("file:{:?}", self.files.first().map(|t| &t.path));
        }
        Self::key_for(&self.title, self.year, self.media)
    }

    pub fn key_for(name: &str, year: Option<u32>, media: Media) -> String {
        format!("{media:?}:{year:?}:{}", name.trim().to_lowercase())
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Track {
    pub path: PathBuf,
    pub language: String,
    pub source: String,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub release: String,
    pub details: String,
    pub format: String,
    pub signature: Option<String>,
    pub metadata: String,
    pub identity: String,
    pub badges: String,
}

/// The suggested files still need a timing review. Never silently choose
/// between different copies in the same language or competing cuts.
pub(crate) fn pair<'a>(tracks: &[&'a Track]) -> Option<(&'a Track, &'a Track)> {
    let mut groups = HashMap::<_, Vec<&Track>>::new();
    for &track in tracks {
        if let Some(signature) = track.signature.as_deref() {
            if track.format == "SRT" && !track.language.is_empty() {
                groups
                    .entry((track.season, track.episode, signature))
                    .or_default()
                    .push(track);
            }
        }
    }
    let mut candidate = None;
    for group in groups.values() {
        if group.iter().all(|t| t.language == group[0].language) {
            continue;
        }
        let &[a, b] = group.as_slice() else {
            return None;
        };
        if candidate.is_some() || a.path == b.path {
            return None;
        }
        candidate = Some(if b.language == "DE" || a.language == "AR" {
            (b, a)
        } else {
            (a, b)
        });
    }
    candidate
}

fn subtitle(path: &Path) -> bool {
    path.extension().is_some_and(|ext| {
        ["srt", "ass", "ssa", "vtt", "sub"]
            .iter()
            .any(|e| ext.eq_ignore_ascii_case(e))
    })
}

// A remembered file can be outside every configured root. Check its ancestors
// independently so a replaced folder cannot route history through a junction.
fn safe_directory(dir: &Path) -> bool {
    dir.is_absolute()
        && !dir.components().any(|c| c == Component::ParentDir)
        && dir
            .ancestors()
            .all(|ancestor| ordinary(ancestor, true).is_ok())
}

/// Exact paths from the newest history records take precedence. Never scan
/// a whole directory merely because one file in it appeared in history.
#[cfg(test)]
pub(crate) fn scan(roots: Vec<PathBuf>, history: Vec<Hint>) -> Collection {
    gather(roots, history, false)
}
pub(crate) fn scan_indexed(roots: Vec<PathBuf>, history: Vec<Hint>) -> Collection {
    gather(roots, history, true)
}
fn gather(roots: Vec<PathBuf>, history: Vec<Hint>, persist: bool) -> Collection {
    let mut warnings = Vec::new();
    let mut files = HashMap::<PathBuf, (Option<Hint>, bool)>::new();
    let mut parents = HashMap::new();
    let mut skipped = false;
    let mut truncated = history.len() > MAX_ENTRIES || roots.len() > MAX_ENTRIES;
    for hint in history.into_iter().take(MAX_ENTRIES) {
        if !subtitle(&hint.path) {
            continue;
        }
        let Some(dir) = hint.path.parent() else {
            continue;
        };
        if *parents
            .entry(dir.to_owned())
            .or_insert_with(|| safe_directory(dir))
        {
            files
                .entry(hint.path.clone())
                .or_insert((Some(hint), false));
        }
    }

    // Breadth first so adding an overlapping folder never costs it depth.
    let mut seen = HashSet::new();
    let mut todo = VecDeque::new();
    let mut count = 0;
    let mut notes = HashMap::<PathBuf, Vec<crate::inventory::Note>>::new();
    for root in roots.into_iter().take(MAX_ENTRIES) {
        if !safe_directory(&root) {
            skipped = true;
            continue;
        }
        if seen.insert(root.clone()) {
            todo.push_back((root, 0));
        }
    }
    'walk: while let Some((dir, depth)) = todo.pop_front() {
        if ordinary(&dir, true).is_err() {
            skipped = true;
            continue;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            skipped = true;
            continue;
        };
        for item in entries {
            count += 1;
            if count > MAX_ENTRIES {
                truncated = true;
                break 'walk;
            }
            let Ok(item) = item else {
                skipped = true;
                continue;
            };
            let Ok(kind) = item.file_type() else {
                skipped = true;
                continue;
            };
            let path = item.path();
            if kind.is_dir() {
                if depth == MAX_DEPTH {
                    truncated = true;
                } else if seen.insert(path.clone()) {
                    todo.push_back((path, depth + 1));
                }
            } else if path
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("nfo"))
                && ordinary(&path, false).is_ok()
            {
                let found = notes.entry(dir.clone()).or_default();
                if found.len() < 128 {
                    if let Some(raw) = crate::inventory::read(&path, 65536) {
                        found.push(crate::inventory::note(&String::from_utf8_lossy(&raw)));
                    }
                }
            } else if kind.is_file() && subtitle(&path) {
                // The root itself can be e.g. Downloads. Never turn its name into a movie.
                files.entry(path).or_default().1 = depth > 0;
            }
        }
    }

    let mut by_title = HashMap::new();
    let mut index = crate::inventory::Index::open(persist);
    index.prepare(files.keys());
    let mut seen_hash = HashMap::new();
    let mut entries: Vec<_> = files.into_iter().collect();
    entries.sort_by(|x, y| x.0.cmp(&y.0));
    for (path, (hint, nested)) in entries {
        if ordinary(&path, false).is_err() {
            continue;
        }
        let date = fs::symlink_metadata(&path)
            .and_then(|m| m.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        let hint = hint.unwrap_or_default();
        let mut item = classify(path.clone(), hint.clone(), nested);
        let date = index.enrich(
            &path,
            &hint,
            &mut item,
            notes
                .get(path.parent().unwrap())
                .map(Vec::as_slice)
                .unwrap_or_default(),
            date,
            &mut seen_hash,
        );
        by_title
            .entry(item.key())
            .and_modify(|(title, modified): &mut (Title, SystemTime)| {
                *modified = (*modified).max(date);
                title.files.append(&mut item.files);
            })
            .or_insert((item, date));
    }
    if let Err(e) = index.save() {
        warnings.push(format!("Could not update Library metadata · {e}"));
    }
    let mut grouped: Vec<_> = by_title.into_iter().collect();
    grouped.sort_unstable_by(|(a, (_, x)), (b, (_, y))| y.cmp(x).then_with(|| a.cmp(b)));
    let titles = grouped
        .into_iter()
        .map(|(_, (mut title, _))| {
            title.files.sort_by(|a, b| {
                (a.season, a.episode, &a.language, &a.release, &a.path).cmp(&(
                    b.season,
                    b.episode,
                    &b.language,
                    &b.release,
                    &b.path,
                ))
            });
            // Distinguish identical filenames saved to different folders too.
            for versions in title.files.chunk_by_mut(|a, b| {
                (a.season, a.episode, &a.language, &a.release)
                    == (b.season, b.episode, &b.language, &b.release)
            }) {
                if versions.len() > 1 {
                    for (i, file) in versions.iter_mut().enumerate() {
                        file.release.push_str(&format!(" · {}", i + 1));
                    }
                }
            }
            title
        })
        .collect();
    if skipped {
        warnings.push("Some folders were inaccessible or linked and were skipped.".into());
    }
    if truncated {
        warnings.push(format!("Partial library. Scans are limited to {MAX_ENTRIES} entries and {MAX_DEPTH} folder levels."));
    }
    Collection { titles, warnings }
}

// SubLoader writes "Title (year)/Season 01/S01E02/sub-...". Prefer that
// structure over guessing from a generic archive entry such as "English.srt".
pub(crate) fn split_year(s: &str) -> (&str, Option<u32>) {
    let s = s.trim();
    if let Some((title, year)) = s.strip_suffix(')').and_then(|s| s.rsplit_once(" (")) {
        if let Ok(year @ 1888..=2100) = year.parse() {
            return (title.trim_end(), Some(year));
        }
    }
    (s, None)
}

fn folder_name(dir: &Path) -> &str {
    dir.file_name().and_then(|s| s.to_str()).unwrap_or_default()
}

pub(crate) fn season_number(name: &str) -> Option<u32> {
    let (word, n) = name.split_once(' ')?;
    word.eq_ignore_ascii_case("season")
        .then(|| n.parse().ok())
        .flatten()
}

fn folder_episode(name: &str) -> Option<(u32, u32)> {
    let (s, e) = name.strip_prefix(['S', 's'])?.split_once(['E', 'e'])?;
    Some((s.parse().ok()?, e.parse().ok()?))
}

pub(crate) fn generic(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "sub"
            | "subs"
            | "subtitle"
            | "subtitles"
            | "untitled"
            | "unknown"
            | "edited"
            | "track"
            | "sample"
            | "video"
            | "captions"
            | "downloads"
            | "movies"
            | "videos"
    ) || name.trim().is_empty()
}

// An absent match must never discard a file. Ambiguous season packs, ranges,
// contradictory episode tags and unknown filenames each get their own row.
fn identify(
    path: &Path,
    stem: &str,
    hint: &Hint,
    tagged: bool,
    nested: bool,
) -> Option<(String, Option<u32>, Option<(u32, u32)>)> {
    let dir = path.parent()?;
    let episode_dir = folder_episode(folder_name(dir));
    let season_dir = if episode_dir.is_some() {
        dir.parent()?
    } else {
        dir
    };
    let season = season_number(folder_name(season_dir));
    let folder = if season.is_some() {
        season_dir.parent()?
    } else {
        season_dir
    };
    let (folder_title, folder_year) = split_year(folder_name(folder));
    let (record_title, record_year) = split_year(&hint.title);
    if hint.source == "Edited copy" && !record_title.is_empty() {
        return Some((record_title.to_owned(), record_year, hint.episode));
    }

    // Prefix just for parsing bare episode tags. Do not treat this prefix as a title.
    let parsed = video::parse(stem).ok();
    let file_episode = match result_tree::parse_name(stem) {
        Some((s, Group::Episode(e))) => {
            if parsed.is_none() && video::parse(&format!("Episode.{stem}")).is_err() {
                return None;
            }
            Some((s, e))
        }
        Some(_) => return None,
        None => None,
    };
    let episode = hint.episode.or(episode_dir).or(file_episode);
    if file_episode.is_some_and(|p| Some(p) != episode)
        || episode_dir.is_some_and(|p| Some(p) != episode)
        || season.is_some_and(|s| episode.map(|p| p.0) != Some(s))
        || episode.is_some_and(|(_, e)| e == 0)
    {
        return None;
    }
    // Older layouts can have just E02. Do not silently turn one into a movie
    // when neither a season nor a full episode identifier is available.
    if episode.is_none()
        && folder_name(dir)
            .strip_prefix(['E', 'e'])
            .is_some_and(|n| n.parse::<u32>().is_ok())
    {
        return None;
    }
    let saved_movie = nested
        && episode.is_none()
        && path.file_stem()?.to_str()?.starts_with("sub-")
        && parsed.as_ref().is_none_or(|v| v.year.is_none());
    let known_folder =
        season.is_some() || episode_dir.is_some() || folder_year.is_some() || saved_movie;
    let (name, year) = if !record_title.is_empty() {
        (record_title, record_year)
    } else if known_folder && !generic(folder_title) {
        (folder_title, folder_year)
    } else {
        let v = parsed.as_ref()?;
        if generic(&v.title)
            || (v.year.is_none() && episode.is_none() && !tagged && stem == v.title)
        {
            return None;
        }
        (v.title.as_str(), v.year)
    };
    let file_year = parsed.as_ref().and_then(|v| v.year);
    if year.zip(file_year).is_some_and(|(a, b)| a != b) {
        return None;
    }
    Some((name.to_owned(), year.or(file_year), episode))
}

fn strip_copy(stem: &str) -> (&str, Option<&str>) {
    if let Some((base, suffix)) = stem.rsplit_once('-') {
        if suffix.len() <= 3
            && !suffix.starts_with('0')
            && suffix.parse::<u32>().is_ok()
            && !matches!(
                result_tree::parse_name(stem),
                Some((_, Group::MultiEpisode))
            )
        {
            return (base, Some(suffix));
        }
    }
    (stem, None)
}

fn split_language(stem: &str) -> (&str, Option<&'static str>) {
    let parts = stem
        .strip_suffix(']')
        .and_then(|s| s.rsplit_once('['))
        .or_else(|| stem.rsplit_once('.'));
    if let Some((base, suffix)) = parts {
        if let Some(language) = language::code(suffix) {
            return (base.trim_end_matches(['.', '_', ' ']), Some(language));
        }
    }
    (stem, None)
}

fn release_label(stem: &str) -> (String, String) {
    let stem = stem
        .rsplit_once("_track")
        .filter(|(_, track)| !track.is_empty() && track.bytes().all(|b| b.is_ascii_digit()))
        .map_or(stem, |(name, _)| name);
    let group = stem.rsplit_once('-').filter(|(_, group)| {
        group.len() >= 2
            && group.bytes().all(|b| b.is_ascii_alphanumeric())
            && group.bytes().any(|b| b.is_ascii_alphabetic())
            && !matches!(
                group.to_ascii_lowercase().as_str(),
                "dl" | "rip" | "ray" | "x264" | "x265" | "h264" | "h265" | "hevc" | "av1"
            )
    });
    let base = group.map_or(stem, |(s, _)| s);
    // Keep service/cut/codec qualifiers following the first video marker.
    let details = base
        .split(['.', ' ', '_'])
        .filter(|v| !v.is_empty())
        .skip_while(|v| {
            !matches!(
                v.to_ascii_lowercase().as_str(),
                "480p"
                    | "576p"
                    | "720p"
                    | "1080p"
                    | "1080i"
                    | "2160p"
                    | "4320p"
                    | "4k"
                    | "web-dl"
                    | "webdl"
                    | "webrip"
                    | "web-rip"
                    | "bluray"
                    | "blu-ray"
                    | "bdrip"
                    | "hdtv"
                    | "dvdrip"
                    | "bdremux"
                    | "x264"
                    | "x265"
                    | "h264"
                    | "h265"
                    | "hevc"
                    | "av1"
                    | "extended"
                    | "uncut"
                    | "remastered"
                    | "theatrical"
                    | "forced"
                    | "sdh"
            )
        })
        .collect::<Vec<_>>()
        .join(" ");
    if let Some((_, group)) = group.filter(|_| !details.is_empty()) {
        (group.to_owned(), details)
    } else if !details.is_empty() {
        (details, String::new())
    } else {
        (stem.to_owned(), String::new())
    }
}

fn classify(path: PathBuf, hint: Hint, nested: bool) -> Title {
    let original = path.file_stem().unwrap_or_default().to_string_lossy();
    let raw = original.strip_prefix("sub-").unwrap_or(&original);
    let (base, suffix) = if original.starts_with("sub-") {
        strip_copy(raw)
    } else {
        (raw, None)
    };
    let clean = base.strip_suffix(".edited").unwrap_or(base);
    let (stem, lang) = split_language(clean);
    let (single, second) = split_language(stem);
    let stem = single.strip_suffix(".edited").unwrap_or(single);
    let saved_lang = language::code(&hint.language);
    // Single language archive entries are common. The prefix is important:
    // a bare “It.srt” might be the film title, not a language.
    let lang = lang.or_else(|| {
        (original.starts_with("sub-") && nested)
            .then(|| language::code(stem))
            .flatten()
    });
    let bilingual = second.is_some();
    let ambiguous = bilingual || (saved_lang.is_some() && lang.is_some() && saved_lang != lang);
    let language = if hint.source == "Edited copy" {
        saved_lang.or(lang).unwrap_or_default()
    } else if bilingual {
        ""
    } else {
        lang.or(saved_lang).unwrap_or_default()
    };
    let edited = clean != base || stem != single || hint.source == "Edited copy";
    let identified = identify(&path, stem, &hint, lang.is_some(), nested);
    let (title, year, episode, media) = match identified {
        Some((name, year, episode)) => (
            name,
            year,
            episode,
            if episode.is_some() {
                Media::Series
            } else {
                Media::Movie
            },
        ),
        None => (
            path.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string(),
            None,
            None,
            Media::All,
        ),
    };
    let (mut release, mut details) = release_label(stem);
    if release.is_empty() {
        release = raw.to_owned();
    }
    if let Some(n) = suffix {
        release.push_str(&format!(" ({n})"));
    }
    if edited && hint.source != "Edited copy" {
        if !details.is_empty() {
            details.push_str(" · ");
        }
        details.push_str("Edited copy");
    }
    let format = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_uppercase();
    let signature = if media != Media::All
        && !language.is_empty()
        && !ambiguous
        && !edited
        && format == "SRT"
    {
        pairing::signature(base, language)
    } else {
        None
    };
    let track = Track {
        path,
        language: language.to_owned(),
        source: if hint.source.is_empty() {
            "Local folder".into()
        } else {
            hint.source
        },
        season: episode.map(|p| p.0),
        episode: episode.map(|p| p.1),
        release,
        details,
        format,
        signature,
        badges: String::new(),
        metadata: String::new(),
        identity: String::new(),
    };
    Title {
        title,
        year,
        media,
        files: vec![track],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "subloader-collection-{}-{:?}",
                std::process::id(),
                std::thread::current().id()
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }

        fn put(&self, name: &str) -> PathBuf {
            let path = self.0.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, b"").unwrap();
            path
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn folders_and_history_deduplicate_without_importing_neighbors() {
        let temp = Temp::new();
        let folder = temp.0.join("library");
        let p = temp.put("library/Northern Lights (2026)/Season 01/S01E01/sub-Northern.Lights.S01E01.1080p.WEB-DL.x264-Atlas.de.srt");
        temp.put("library/Northern Lights (2026)/Season 01/S01E01/sub-Northern.Lights.S01E01.1080p.WEB-DL.x264-Atlas.ar.srt");
        temp.put("library/Northern Lights (2026)/Season 01/S01E02/sub-track.srt");
        temp.put("library/Northern Lights (2026)/Season 00/S00E02/sub-track.ass");
        temp.put("library/Northern Lights (2026)/sub-film.de.srt");
        temp.put("library/Northern Lights (1995)/sub-film.de.srt");
        temp.put("library/unrelated.zip");
        let external = temp.put("misc/track.srt");
        temp.put("misc/private.srt");
        let hints = vec![
            Hint {
                path: p.clone(),
                source: "SubDL".into(),
                language: "DE".into(),
                title: "Northern Lights (2026)".into(),
                ..Default::default()
            },
            Hint {
                path: p,
                source: "Older".into(),
                ..Default::default()
            },
            Hint {
                path: external,
                source: "SubDL".into(),
                language: "eng".into(),
                title: "1917 (2019)".into(),
                ..Default::default()
            },
        ];
        let result = scan(
            vec![folder.clone(), folder.join("Northern Lights (2026)")],
            hints,
        );
        assert!(result.warnings.is_empty());
        assert_eq!(result.titles.len(), 4);
        let series = result
            .titles
            .iter()
            .find(|t| t.media == Media::Series)
            .unwrap();
        assert_eq!(
            series.key(),
            Title::key_for(" northern lights ", Some(2026), Media::Series)
        );
        assert_eq!(series.files.len(), 4);
        assert_eq!(series.files[0].season, Some(0));
        let tracks: Vec<_> = series
            .files
            .iter()
            .filter(|t| t.episode == Some(1))
            .collect();
        let (de, ar) = pair(&tracks).unwrap();
        assert_eq!(de.language, "DE");
        assert_eq!(ar.language, "AR");
        assert_eq!(de.source, "SubDL");
        assert_eq!(de.release, "Atlas");
        assert_eq!(de.details, "1080p WEB-DL x264");
        let external = result.titles.iter().find(|t| t.title == "1917").unwrap();
        assert_eq!(external.year, Some(2019));
        assert_eq!(external.files[0].language, "EN");
        // Clearing transfer history does not remove any files in configured folders.
        assert_eq!(scan(vec![folder], vec![]).titles.len(), 3);
    }

    #[test]
    fn unmatched_paths_remain_separate_and_missing_files_are_ignored() {
        let temp = Temp::new();
        temp.put("a/unknown.srt");
        temp.put("b/unknown.srt");
        temp.put("a/Show.S01E02E03.ar.srt");
        temp.put("Show/Season 02/S02E01/sub-Show.S02E02.DE.srt");
        temp.put("Show/Season 02/sub-anything.AR.srt");
        temp.put("Show/E02/sub-anything.AR.srt");
        let result = scan(
            vec![temp.0.clone()],
            vec![Hint {
                path: temp.0.join("deleted.srt"),
                ..Default::default()
            }],
        );
        assert_eq!(result.titles.len(), 6);
        assert!(result
            .titles
            .iter()
            .all(|t| t.media == Media::All && t.files.len() == 1));
        assert_eq!(
            result
                .titles
                .iter()
                .map(Title::key)
                .collect::<HashSet<_>>()
                .len(),
            6
        );
    }

    #[test]
    fn ambiguous_versions_and_bilingual_exports_are_not_guessed() {
        let get = |name: &str| {
            classify(PathBuf::from(name), Hint::default(), false)
                .files
                .remove(0)
        };
        let a = get("sub-Show.S01E02.1080p.WEB-DL-Atlas.de.SRT");
        let b = get("sub-Show.S01E02.1080p.WEB-DL-Atlas.ar.srt");
        let c = get("sub-Show.S01E02.1080p.WEB-DL-Atlas.ar-1.srt");
        let d = get("sub-Show.S01E02.1080p.WEB-DL-Atlas.de.ar.srt");
        let e = get("sub-Show.S01E02.1080p.WEB-DL-Atlas.de.edited.srt");
        assert!(pair(&[&a, &b]).is_some());
        assert_ne!(b.release, c.release);
        assert!(pair(&[&a, &b, &c]).is_none());
        assert!(d.language.is_empty());
        assert!(d.signature.is_none());
        assert_eq!(e.language, "DE");
        assert!(e.signature.is_none());
        let mismatch = classify(
            b.path.clone(),
            Hint {
                language: "DE".into(),
                ..Default::default()
            },
            false,
        );
        assert!(pair(&[&a, &mismatch.files[0]]).is_none());
    }

    #[test]
    fn version_labels_distinguish_same_language_paths_and_service_names() {
        let temp = Temp::new();
        let name = "Dune.2021.1080p.AMZN.WEB-DL.x264-Atlas_track9_[ger].srt";
        temp.put(&format!("one/{name}"));
        temp.put(&format!("two/{name}"));
        temp.put("Arrival/sub-English.srt");
        let collection = scan(vec![temp.0.clone()], vec![]);
        assert_eq!(collection.titles.len(), 2);
        let dune = &collection
            .titles
            .iter()
            .find(|t| t.title == "Dune")
            .unwrap()
            .files;
        assert_eq!(dune.len(), 2);
        assert!(dune[0].release.starts_with("Atlas"));
        assert_ne!(dune[0].release, dune[1].release);
        assert_eq!(dune[0].language, "DE");
        assert_eq!(dune[0].details, "1080p AMZN WEB-DL x264");
        let movie = collection
            .titles
            .iter()
            .find(|t| t.title == "Arrival")
            .unwrap();
        assert_eq!(movie.files[0].language, "EN");
    }

    #[test]
    fn edited_copy_keeps_episode_even_outside_collection() {
        let temp = Temp::new();
        let copy = temp.put("my edit.srt");
        let hint = Hint {
            path: copy,
            title: "Nørth Lights (2026)".to_string(),
            language: "AR".into(),
            source: "Edited copy".into(),
            episode: Some((3, 4)),
            ..Default::default()
        };
        let result = scan(vec![], vec![hint]);
        let title = &result.titles[0];
        assert_eq!(title.title, "Nørth Lights");
        assert_eq!(title.media, Media::Series);
        assert_eq!(
            (title.files[0].season, title.files[0].episode),
            (Some(3), Some(4))
        );
    }

    #[test]
    fn stops_at_depth_limit_and_ignores_non_subtitles() {
        let temp = Temp::new();
        temp.put("a/b/c/d/e/f/too-deep.srt");
        temp.put("a/b/c/d/e/subtitle.VTT");
        temp.put("a/b/c/d/e/subtitle.MKV");
        let result = scan(vec![temp.0.clone()], vec![]);
        assert_eq!(result.titles.len(), 1);
        assert!(!result.warnings.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn ignores_linked_files_and_directories_even_in_history() {
        use std::os::unix::fs::symlink;
        let temp = Temp::new();
        let outside = temp.put("outside/movie.srt");
        let library = temp.0.join("library");
        fs::create_dir(&library).unwrap();
        symlink(&outside, library.join("shortcut.srt")).unwrap();
        symlink(outside.parent().unwrap(), library.join("external")).unwrap();
        let hint = Hint {
            path: library.join("external/movie.srt"),
            ..Default::default()
        };
        assert!(scan(vec![library], vec![hint]).titles.is_empty());
    }
}
