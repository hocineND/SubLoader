//! Infer a search from a local basename. Do not retain the path or read video contents.
use crate::{
    extension_registry,
    model::Media,
    result_tree::{self, Group},
};
use std::path::Path;

pub(crate) const EXTENSIONS: &[&str] = &[
    "mkv", "mp4", "m4v", "avi", "mov", "webm", "wmv", "mpg", "mpeg", "m2ts", "mts", "ts", "ogv",
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Video {
    pub title: String,
    pub year: Option<u32>,
    pub media: Media,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    /// Exact stem for local release comparisons only. Never use as a provider query.
    pub release: String,
}

pub(crate) fn identify(path: &Path) -> Result<Video, String> {
    if !path
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| EXTENSIONS.iter().any(|ext| s.eq_ignore_ascii_case(ext)))
    {
        return Err("Choose a video file such as MKV, MP4 or AVI.".into());
    }
    extension_registry::ordinary(path, false)
        .map_err(|_| "Choose an accessible video file, not a folder or shortcut.")?;
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.chars().any(char::is_control))
        .ok_or("Cannot read this filename. Search by title instead.")?;
    parse(stem)
}

const SINGLE: &str = "Choose one episode with a name like Show.S02E03.mkv, or search by title.";

fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit())
}

fn release_tag(s: &str) -> bool {
    matches!(
        s,
        "480p"
            | "576p"
            | "720p"
            | "1080p"
            | "1080i"
            | "2160p"
            | "4320p"
            | "4k"
            | "webdl"
            | "webrip"
            | "bluray"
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
            | "16x9"
            | "4x3"
    ) || s
        .split_once('x')
        .is_some_and(|(w, h)| w.len() >= 3 && digits(w) && digits(h))
        || s.strip_prefix("tt")
            .is_some_and(|id| id.len() >= 7 && digits(id))
}

pub(crate) fn parse(stem: &str) -> Result<Video, String> {
    // Keep offsets into the original stem. ASCII case folding preserves UTF-8 byte positions.
    let lower = stem.to_ascii_lowercase();
    let mut tokens = Vec::new();
    let mut start = 0;
    for (end, ch) in lower.char_indices() {
        if !ch.is_alphanumeric() {
            if end > start {
                tokens.push((start, &lower[start..end]));
            }
            start = end + ch.len_utf8();
        }
    }
    if start < lower.len() {
        tokens.push((start, &lower[start..]));
    }

    let mut cut = stem.len();
    let mut year = None;
    let mut episode = None;
    for (i, &(at, token)) in tokens.iter().enumerate() {
        let next = tokens.get(i + 1).map(|p| p.1).unwrap_or_default();
        // Reuse result grouping's SxxExx and NxNN bounds. A separated Sxx.Eyy
        // is parsed as one marker, while packs and ranges require manual review.
        let split = token.strip_prefix('s').is_some_and(digits) && next.starts_with('e');
        let marker = if split {
            result_tree::parse_name(&format!("{token}.{next}"))
        } else {
            result_tree::parse_name(token)
        };
        if let Some((season, group)) = marker {
            let Group::Episode(number) = group else {
                return Err(SINGLE.into());
            };
            let after = i + if split { 2 } else { 1 };
            if episode.is_some()
                || tokens.get(after).is_some_and(|&(_, suffix)| {
                    digits(suffix) || suffix.strip_prefix(['e', 'x']).is_some_and(digits)
                })
            {
                return Err(SINGLE.into());
            }
            episode = Some((season, number));
            cut = cut.min(at);
        } else if token
            .strip_prefix('s')
            .and_then(|s| s.split_once('e'))
            .is_some_and(|(s, e)| digits(s) && digits(e))
            || token.split_once('x').is_some_and(|(s, rest)| {
                digits(s)
                    && rest
                        .split_once('x')
                        .is_some_and(|(a, b)| digits(a) && digits(b))
            })
        {
            return Err(SINGLE.into());
        }
        if release_tag(token) || matches!((token, next), ("web", "dl" | "rip") | ("blu", "ray")) {
            cut = cut.min(at);
        }
        // A numeric title can itself look like a year, e.g. 1917.2019.1080p.
        if at < cut && i > 0 && token.len() == 4 && digits(token) {
            if let Ok(n @ 1888..=2100) = token.parse::<u32>() {
                year = Some((at, n));
            }
        }
    }
    let end = year.map_or(cut, |(at, _)| at);
    let title = stem[..end]
        .trim_matches(|c: char| c.is_whitespace() || "._-()[]{}".contains(c))
        .replace(['.', '_'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if !title.chars().any(char::is_alphanumeric) || title.chars().count() > 160 {
        return Err("Could not identify a title. Search by name instead.".into());
    }
    Ok(Video {
        title,
        year: year.map(|(_, n)| n),
        media: if episode.is_some() {
            Media::Series
        } else {
            Media::Movie
        },
        season: episode.map(|(s, _)| s),
        episode: episode.map(|(_, e)| e),
        release: stem.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keeps_numbers_and_unicode_in_titles() {
        for (name, title, year) in [
            ("1917.2019.1080p.BluRay-Team", "1917", Some(2019)),
            (
                "Blade.Runner.2049.2017.WEB-DL",
                "Blade Runner 2049",
                Some(2017),
            ),
            (
                "2001.A.Space.Odyssey.1968.720p",
                "2001 A Space Odyssey",
                Some(1968),
            ),
            ("ليلة_هادئة (2025) [2160p]", "ليلة هادئة", Some(2025)),
            ("Spider-Man.1920x1080", "Spider-Man", None),
            ("Dune.16x9.WEB-DL", "Dune", None),
            ("1984", "1984", None),
            ("غدًا.2024", "غدًا", Some(2024)),
            ("La.vie!.2022", "La vie!", Some(2022)),
        ] {
            let v = parse(name).unwrap();
            assert_eq!(v.media, Media::Movie);
            assert_eq!((v.title.as_str(), v.year), (title, year));
            assert_eq!(v.release, name);
            assert_eq!((v.season, v.episode), (None, None));
        }
    }

    #[test]
    fn identifies_episodes_and_specials_without_episode_titles() {
        for (marker, season, episode) in [("S02E03", 2, 3), ("2x04", 2, 4), ("s00.e01", 0, 1)] {
            let v = parse(&format!(
                "Nørth.Lights.(2025).{marker}.Pilot.1080p.WEB-DL-Group"
            ))
            .unwrap();
            assert_eq!(v.media, Media::Series);
            assert_eq!(v.title, "Nørth Lights");
            assert_eq!(v.year, Some(2025));
            assert_eq!((v.season, v.episode), (Some(season), Some(episode)));
        }
    }

    #[test]
    fn rejects_missing_titles_packs_and_multi_episode_names() {
        for name in [
            "S01E02.1080p",
            "1080p.WEB-DL",
            "Show.S01",
            "Show.S01E00",
            "Show.S01E01E02",
            "Show.S01E01-E02",
            "Show.S01E01-02",
            "Show.S01E01.S02E03",
            "Show.2x01-02",
            "Show.2x01x02",
        ] {
            assert!(parse(name).is_err(), "{name}");
        }
    }

    #[test]
    fn only_ordinary_files_and_never_parent_folder_metadata() {
        let dir = std::env::temp_dir().join(format!("Private.S08E04.{}.mkv", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("Dune.2021.MKV");
        assert!(identify(&dir).is_err());
        assert!(identify(&path).is_err());
        std::fs::File::create_new(&path).unwrap();
        let v = identify(&path).unwrap();
        assert_eq!(v.release, "Dune.2021");
        assert_eq!(v.title, "Dune");
        assert_eq!(v.media, Media::Movie);
        let other = dir.join("Dune.mkv.txt");
        std::fs::rename(&path, &other).unwrap();
        assert!(identify(&other).is_err());
        std::fs::remove_file(other).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}
