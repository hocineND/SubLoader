//! Release-name evidence only. Cue timing is unknown before downloading.
use crate::{
    model::{Media, Subtitle},
    result_tree::{self, Group},
};
use std::collections::{HashMap, HashSet};

fn language(token: &str) -> Option<&'static str> {
    Some(match token {
        "de" | "ger" | "deu" | "german" | "deutsch" => "DE",
        "ar" | "ara" | "arabic" | "العربية" => "AR",
        "en" | "eng" | "english" => "EN",
        "fr" | "fre" | "fra" | "french" => "FR",
        "es" | "spa" | "spanish" => "ES",
        "it" | "ita" | "italian" => "IT",
        "pt" | "por" | "portuguese" => "PT",
        "pl" | "pol" | "polish" => "PL",
        _ => return None,
    })
}

fn separator(c: char) -> bool {
    !c.is_alphanumeric()
}

fn stem(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((base, "srt" | "ass" | "ssa" | "vtt" | "zip")) => base,
        _ => name,
    }
    .trim_end_matches(separator)
}

fn signature(name: &str, lang: &str) -> Option<String> {
    let name = name.trim().to_lowercase();
    let mut stem = stem(&name);

    // Remove only a suffix confirmed by the listing, e.g. "_track9_[ger]".
    let suffix = stem.rsplit(separator).next()?;
    if let Some(tag) = language(suffix) {
        if tag != lang {
            return None;
        }
        stem = stem[..stem.len() - suffix.len()].trim_end_matches(separator);
        let track = stem.rsplit(separator).next()?;
        if track
            .strip_prefix("track")
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        {
            stem = stem[..stem.len() - track.len()].trim_end_matches(separator);
        }
    }

    // Keep every edition, codec and cut marker. A bare "WEB-DL" has no group.
    let (release, group) = stem.rsplit_once('-')?;
    if group.len() < 2
        || !group.bytes().all(|b| b.is_ascii_alphanumeric())
        || !group.bytes().any(|b| b.is_ascii_alphabetic())
        || language(group).is_some()
        || matches!(
            group,
            "dl" | "rip" | "ray" | "x264" | "x265" | "h264" | "h265" | "hevc" | "av1"
        )
    {
        return None;
    }
    let tokens: Vec<_> = release.split(separator).filter(|s| !s.is_empty()).collect();
    let resolution = tokens
        .iter()
        .position(|t| matches!(*t, "480p" | "576p" | "720p" | "1080p" | "2160p"))?;
    if resolution == 0
        || !tokens.iter().any(|t| {
            matches!(
                *t,
                "web" | "webdl" | "webrip" | "bluray" | "bdrip" | "hdtv" | "dvdrip" | "bdremux"
            )
        })
    {
        return None;
    }
    Some(format!("{}-{group}", tokens.join(".")))
}

fn download_id(sub: &Subtitle) -> Option<String> {
    match (sub.offline_id, sub.os_id) {
        (Some(id), None) => Some(format!("offline:{id}")),
        (None, Some(id)) => Some(format!("os:{id}")),
        (None, None) => {
            let path = sub.url.trim().split(['?', '#']).next()?;
            let path = path
                .strip_prefix("https://dl.subdl.com")
                .unwrap_or(path)
                .trim_start_matches('/');
            (!path.is_empty()).then(|| format!("subdl:{path}"))
        }
        _ => None,
    }
}

pub(crate) fn suggested(subs: &[Subtitle], matching: &[usize]) -> Option<[usize; 2]> {
    let first = subs.get(*matching.first()?)?;
    let episode = result_tree::classify(first);
    match (&first.media, &episode) {
        (Media::Movie, None) | (Media::Series | Media::All, Some((_, Group::Episode(_)))) => (),
        _ => return None,
    }
    let mut languages = HashSet::new();
    let mut ids = HashSet::new();
    let mut releases = HashMap::<String, Vec<(usize, &str)>>::new();
    for &i in matching {
        let sub = subs.get(i)?;
        let lang = language(&sub.language.trim().to_lowercase())?;
        languages.insert(lang);
        if languages.len() > 2
            || !ids.insert(download_id(sub)?)
            || sub.media != first.media
            || result_tree::classify(sub) != episode
        {
            return None;
        }
        if sub.media == Media::Movie && (sub.season.unwrap_or(0) > 0 || sub.episode.unwrap_or(0) > 0) {
            return None;
        }
        for name in [&sub.release_name, &sub.name] {
            let lower = name.trim().to_lowercase();
            if stem(&lower)
                .rsplit(separator)
                .next()
                .and_then(language)
                .is_some_and(|tag| tag != lang)
            {
                return None;
            }
            if name
                .split(|c: char| !c.is_alphanumeric())
                .any(|token| token.eq_ignore_ascii_case("pack") || token.eq_ignore_ascii_case("complete"))
            {
                return None;
            }
            if let Some(parsed) = result_tree::parse_name(name) {
                if Some(parsed) != episode {
                    return None;
                }
            }
        }
        let name = if sub.release_name.trim().is_empty() {
            &sub.name
        } else {
            &sub.release_name
        };
        if let Some(key) = signature(name, lang) {
            if signature(&sub.name, lang).is_some_and(|other| other != key) {
                return None;
            }
            releases.entry(key).or_default().push((i, lang));
        }
    }

    let mut pair = None;
    for rows in releases.values() {
        if rows.iter().all(|r| r.1 == rows[0].1) {
            continue;
        }
        let &[(a, first), (b, second)] = rows.as_slice() else {
            return None;
        };
        if pair.is_some() {
            return None;
        }
        pair = Some(if (first, second) == ("AR", "DE") {
            [b, a]
        } else {
            [a, b]
        });
    }
    pair
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sub(id: u64, lang: &str, name: &str) -> Subtitle {
        let mut row: Subtitle = serde_json::from_value(serde_json::json!({
            "release_name": name, "language": lang, "os_id": id
        }))
        .unwrap();
        row.media = Media::Movie;
        row
    }

    const CUT: &str = "Example.2024.1080p.WEB-DL.x264-GRP";
    const OTHER: &str = "Example.2024.1080p.WEB-DL.x264-GroupB";

    #[test]
    fn original_indices_and_verified_language_suffixes() {
        let rows = [
            sub(1, "EN", CUT),
            sub(2, "AR", &format!("{CUT}.Arabic.srt")),
            sub(3, "DE", OTHER),
            sub(4, "DE", "Example 2024 1080p WEB-DL x264-GRP_track9_[ger].srt"),
        ];
        assert_eq!(suggested(&rows, &[1, 2, 3]), Some([3, 1]));
        assert_eq!(suggested(&rows, &[0, 1, 2, 3]), None);
        assert_eq!(suggested(&rows, &[1, 2]), None);
        assert_eq!(suggested(&rows, &[1, 99]), None);
        assert!(signature(&format!("{CUT}.ar.srt"), "DE").is_none());
    }

    #[test]
    fn ambiguous_editions_and_duplicate_downloads_are_not_pairs() {
        let rows = [
            sub(1, "DE", CUT),
            sub(2, "AR", CUT),
            sub(3, "AR", OTHER),
            sub(4, "DE", OTHER),
            sub(5, "AR", CUT),
            sub(1, "AR", CUT),
        ];
        for indices in [&[0, 1, 2, 3][..], &[0, 1, 4], &[0, 5], &[0, 3]] {
            assert_eq!(suggested(&rows, indices), None);
        }
        for weak in [
            "Example",
            "Example.1080p.WEB-DL",
            "Example.1080p-GRP",
            "Example.WEB-DL-GRP",
        ] {
            assert_eq!(
                suggested(&[sub(1, "AR", weak), sub(2, "DE", weak)], &[0, 1]),
                None
            );
        }
    }

    #[test]
    fn reject_a_language_conflict_even_when_the_release_name_matches() {
        let mut rows = [sub(1, "DE", CUT), sub(2, "AR", CUT)];
        rows[0].name = format!("{CUT}.ar.srt");
        assert_eq!(suggested(&rows, &[0, 1]), None);
        rows[0].name = "short.[GER].srt".into();
        assert_eq!(suggested(&rows, &[0, 1]), Some([0, 1]));
    }

    #[test]
    fn signed_links_to_the_same_archive_do_not_create_a_pair() {
        let mut rows = [sub(1, "DE", CUT), sub(2, "AR", CUT)];
        for row in &mut rows {
            row.os_id = None;
        }
        rows[0].url = "/subtitle/1.zip".into();
        rows[1].url = "https://dl.subdl.com/subtitle/1.zip?token=other".into();
        assert_eq!(suggested(&rows, &[0, 1]), None);
        rows[1].url = "/subtitle/2.zip".into();
        assert_eq!(suggested(&rows, &[0, 1]), Some([0, 1]));
    }

    #[test]
    fn one_episode_only_and_no_filename_conflict() {
        let mut rows = [sub(1, "DE", CUT), sub(2, "AR", CUT), sub(3, "DE", OTHER)];
        rows[0].media = Media::Series;
        assert_eq!(suggested(&rows, &[0, 1]), None);
        for row in &mut rows {
            row.media = Media::Series;
            row.season = Some(2);
            row.episode = Some(3);
        }
        assert_eq!(suggested(&rows, &[0, 1]), Some([0, 1]));
        rows[2].episode = Some(4);
        assert_eq!(suggested(&rows, &[0, 1, 2]), None);
        for name in [
            "Example.S02E04",
            "Example.S02E03E04",
            "Example.S02",
            "Season Pack",
        ] {
            rows[1].name = name.into();
            assert_eq!(suggested(&rows, &[0, 1]), None);
        }
    }
}
