//! Only a complete release name can link a local video to a subtitle listing.
//! This is evidence for choosing a download. Timing is checked after download.
use crate::{
    language,
    model::{Media, Subtitle},
    pairing,
    result_tree::{self, Group},
    video::Video,
};

fn separator(c: char) -> bool {
    !c.is_alphanumeric()
}

// OpenSubtitles can return both a release label and a filename. A shorter
// filename may omit details, but must not introduce a different cut or year.
fn consistent_name(name: &str, key: &str, lang: &str) -> bool {
    if name.trim().is_empty() {
        return true;
    }
    if let Some(other) = pairing::signature(name, lang) {
        return other == key;
    }
    let lower = name.to_lowercase();
    let mut expected = key.split(separator);
    let mut tokens = lower.split(separator).filter(|s| !s.is_empty()).peekable();
    while let Some(token) = tokens.next() {
        if tokens.peek().is_none() && matches!(token, "srt" | "ass" | "ssa" | "vtt" | "zip") {
            break;
        }
        if language::code(token) != Some(lang) && !expected.any(|s| s == token) {
            return false;
        }
    }
    true
}

pub(crate) fn exact(video: &Video, row: &Subtitle) -> bool {
    if row.rank_conflict || row.media != video.media {
        return false;
    }
    let episode = match (video.media, video.season, video.episode) {
        (Media::Movie, None, None) if video.year.is_some() => {
            if row.season.unwrap_or(0) != 0 || row.episode.unwrap_or(0) != 0 {
                return false;
            }
            None
        }
        (Media::Series, Some(s), Some(e)) if e > 0 => {
            if row.season.is_some_and(|n| n != s) || row.episode.is_some_and(|n| n != e) {
                return false;
            }
            Some((s, Group::Episode(e)))
        }
        _ => return false,
    };
    if result_tree::parse_name(&video.release) != episode || result_tree::classify(row) != episode {
        return false;
    }
    let Some(lang) = language::code(&row.language) else {
        return false;
    };
    let Some(key) = pairing::signature(&video.release, "") else {
        return false;
    };
    if video.year.is_some_and(|y| {
        !key.split(separator)
            .any(|s| s.parse::<u32>().ok() == Some(y))
    }) {
        return false;
    }
    let release = if row.release_name.trim().is_empty() {
        &row.name
    } else {
        &row.release_name
    };
    if pairing::signature(release, lang).as_deref() != Some(key.as_str()) {
        return false;
    }
    for name in [release, &row.name] {
        if result_tree::parse_name(name).is_some_and(|parsed| Some(parsed) != episode)
            || name
                .split(separator)
                .any(|s| s.eq_ignore_ascii_case("pack") || s.eq_ignore_ascii_case("complete"))
        {
            return false;
        }
    }
    release == &row.name || consistent_name(&row.name, &key, lang)
}

// A provider may advertise one release but deliver another in its archive.
// Verify the saved name before preselecting a timing change. A generic name
// still opens the normal review, where the user can check it themselves.
pub(crate) fn consistent_file(video: &Video, path: &std::path::Path, lang: &str) -> bool {
    let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    let Some(key) = pairing::signature(&video.release, "") else {
        return false;
    };
    let matches = |s: &str| {
        pairing::signature(s, lang).as_ref() == Some(&key)
            && result_tree::parse_name(s) == result_tree::parse_name(&video.release)
    };
    matches(name) || name.strip_prefix("sub-").is_some_and(matches)
}

pub(crate) fn suggested(
    video: &Video,
    subs: &[Subtitle],
    matching: &[usize],
) -> Option<[usize; 2]> {
    let mut candidates = Vec::new();
    for &index in matching {
        if exact(video, subs.get(index)?) {
            candidates.push(index);
        }
    }
    // Preserve original row indices and the existing language/pack/ID checks.
    let pair = pairing::suggested(subs, &candidates)?;
    let ids = [
        pairing::download_id(&subs[pair[0]])?,
        pairing::download_id(&subs[pair[1]])?,
    ];
    // An incompatible listing pointing to the same archive makes it ambiguous.
    if matching.iter().any(|&i| {
        !pair.contains(&i) && pairing::download_id(&subs[i]).is_some_and(|id| ids.contains(&id))
    }) {
        return None;
    }
    Some(pair)
}

pub(crate) fn rank(video: &Video, rows: &mut [Subtitle]) {
    const LABEL: &str = "Video release";
    // Preserve provider ranking inside both groups. Do not assign a made-up score.
    rows.sort_by_cached_key(|row| !exact(video, row));
    for row in rows.iter_mut().take_while(|row| exact(video, row)) {
        if row.evidence.is_empty() {
            row.evidence = LABEL.into();
        } else if !row.evidence.starts_with(LABEL) {
            row.evidence.insert_str(0, "Video release · ");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const CUT: &str = "Example.2024.1080p.WEB-DL.x264-GroupA";
    const EXTENDED: &str = "Example.2024.Extended.1080p.WEB-DL.x264-GroupA";

    fn movie() -> Video {
        Video {
            title: "Example".into(),
            year: Some(2024),
            media: Media::Movie,
            season: None,
            episode: None,
            release: CUT.into(),
        }
    }
    fn sub(id: u64, language: &str, release: &str) -> Subtitle {
        Subtitle {
            os_id: Some(id),
            media: Media::Movie,
            release_name: release.into(),
            language: language.into(),
            ..Default::default()
        }
    }

    #[test]
    fn two_cuts_choose_only_the_video_release_and_keep_indices() {
        let mut rows = [
            sub(1, "AR", EXTENDED),
            sub(2, "AR", &format!("{CUT}.ara.srt")),
            sub(3, "DE", EXTENDED),
            sub(
                4,
                "DE",
                "Example 2024 1080p WEB-DL x264-GroupA_track9_[ger].srt",
            ),
        ];
        let mut video = movie();
        assert_eq!(suggested(&video, &rows, &[0, 1, 2, 3]), Some([3, 1]));
        assert_eq!(suggested(&video, &rows, &[0, 2]), None);
        video.release = EXTENDED.into();
        assert_eq!(suggested(&video, &rows, &[0, 1, 2, 3]), Some([2, 0]));
        rows[0].evidence = "Year".into();
        rank(&video, &mut rows);
        assert_eq!(rows.each_ref().map(|r| r.os_id.unwrap()), [1, 3, 2, 4]);
        assert_eq!(rows[0].evidence, "Video release · Year");
        assert!(rows[2].evidence.is_empty());
    }

    #[test]
    fn ambiguous_releases_or_archives_require_review() {
        let rows = [
            sub(1, "DE", CUT),
            sub(2, "AR", CUT),
            sub(3, "DE", CUT),
            sub(1, "AR", EXTENDED),
            sub(1, "AR", CUT),
        ];
        for scope in [&[0, 1, 2][..], &[0, 1, 3], &[0, 4], &[0, 1, 99]] {
            assert_eq!(suggested(&movie(), &rows, scope), None);
        }
    }

    #[test]
    fn conflicting_or_weak_evidence_cannot_be_promoted() {
        let video = movie();
        for other in [
            CUT.replace("2024", "1984"),
            CUT.replace("GroupA", "GroupB"),
            "Example.2024.1080p.WEB-DL".into(),
            EXTENDED.into(),
        ] {
            assert!(!exact(&video, &sub(1, "DE", &other)));
        }
        let mut row = sub(1, "DE", CUT);
        for name in [
            "Example.1984.srt",
            "Example.extended.srt",
            "Episode.S02E01",
            "Example.ar.srt",
        ] {
            row.name = name.into();
            assert!(!exact(&video, &row));
        }
        row.name = "Example.2024.de.srt".into();
        assert!(exact(&video, &row));
        row.rank_conflict = true;
        assert!(!exact(&video, &row));
        row.rank_conflict = false;
        row.media = Media::Series;
        assert!(!exact(&video, &row));
        assert!(!exact(
            &Video {
                year: None,
                ..movie()
            },
            &sub(1, "DE", CUT)
        ));
    }

    #[test]
    fn episode_requires_consistent_file_and_provider_numbers() {
        let video = Video {
            release: CUT.replace("2024", "S02E03"),
            year: None,
            media: Media::Series,
            season: Some(2),
            episode: Some(3),
            ..movie()
        };
        let mut row = sub(1, "AR", &video.release);
        row.media = Media::Series;
        assert!(exact(&video, &row));
        row.episode = Some(4);
        assert!(!exact(&video, &row));
        row.episode = Some(3);
        row.name = "Example.S02E04".into();
        assert!(!exact(&video, &row));
    }

    #[test]
    fn verify_the_actual_srt_before_auto_alignment() {
        let v = movie();
        let check = |name: &str| consistent_file(&v, std::path::Path::new(name), "DE");
        assert!(check(&format!("sub-{CUT}.de.srt")));
        assert!(check(&format!("{CUT}.ger.srt")));
        assert!(!check(&format!("sub-{EXTENDED}.de.srt")));
        assert!(!check(&format!("{CUT}.ar.srt")));
        assert!(!check("subtitle.srt"));
        let series = Video {
            release: CUT.replace("2024", "S02E03"),
            year: None,
            media: Media::Series,
            season: Some(2),
            episode: Some(3),
            ..v
        };
        assert!(!consistent_file(
            &series,
            std::path::Path::new(&format!("sub-{}.de.srt", CUT.replace("2024", "S02E04"))),
            "DE"
        ));
    }
}
