//! Local files are only accepted from a user-configured root, never remote JSON.
use crate::{
    model::{Media, Subtitle},
    result_tree::{self, Group},
};
use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};
fn words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}
pub fn folder(
    root: &Path,
    title: &str,
    langs: &[&str],
    media: Media,
    season: &str,
    episode: &str,
    cancel: &AtomicBool,
) -> Result<(Vec<Subtitle>, bool), String> {
    crate::extension_registry::ordinary(root, true)?;
    let mut stack = vec![(root.to_owned(), 0)];
    let mut rows = vec![];
    let mut count = 0;
    let terms = words(title);
    if terms.is_empty() {
        return Ok((rows, false));
    }
    let mut partial = false;
    while let Some((dir, depth)) = stack.pop() {
        if crate::extension_registry::ordinary(&dir, true).is_err() {
            partial = true;
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            partial = true;
            continue;
        };
        for entry in entries {
            count += 1;
            if count > 10000 || rows.len() >= 2000 || cancel.load(Ordering::Acquire) {
                return Ok((rows, true));
            }
            let Ok(entry) = entry else {
                partial = true;
                continue;
            };
            let p = entry.path();
            if entry.file_type().is_ok_and(|f| f.is_dir()) {
                if depth < 5 {
                    stack.push((p, depth + 1))
                } else {
                    partial = true
                }
                continue;
            }
            if p.extension().is_none_or(|e| !e.eq_ignore_ascii_case("srt"))
                || crate::extension_registry::ordinary(&p, false).is_err()
            {
                continue;
            }
            let Some(language) = crate::language::file_code(&p) else {
                continue;
            };
            if !langs.contains(&language) {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            let tokens = words(&name);
            if !terms.iter().all(|t| tokens.contains(t)) {
                continue;
            }
            let parsed = result_tree::parse_name(&name);
            let kind = if parsed.is_some() {
                Media::Series
            } else {
                Media::Movie
            };
            if media != Media::All && media != kind {
                continue;
            }
            let s = parsed.as_ref().map(|(s, _)| *s);
            let e = if let Some((_, Group::Episode(e))) = parsed {
                Some(e)
            } else {
                None
            };
            if (!season.is_empty() && season.parse().ok() != s)
                || (!episode.is_empty() && episode.parse().ok() != e)
            {
                continue;
            }
            rows.push(Subtitle {
                media: kind,
                release_name: name.clone(),
                name,
                season: s,
                episode: e,
                language: language.into(),
                local: Some(p),
                ..Default::default()
            });
        }
    }
    Ok((rows, partial))
}

pub fn rank(rows: &mut [Subtitle], title: &str, imdb: Option<&str>, season: &str, episode: &str) {
    let terms = words(title);
    let year = terms
        .iter()
        .rev()
        .find(|t| t.parse::<u32>().is_ok_and(|n| (1888..=2100).contains(&n)));
    let release = |r: &Subtitle| {
        crate::pairing::signature(
            if r.release_name.is_empty() {
                &r.name
            } else {
                &r.release_name
            },
            &r.language,
        )
        .map(|s| (s, result_tree::classify(r), r.media as u8))
    };
    let mut editions = std::collections::HashMap::new();
    for r in rows.iter() {
        if let Some(id) = release(r) {
            editions
                .entry(id)
                .or_insert_with(std::collections::HashSet::new)
                .insert(r.language.clone());
        }
    }
    for row in rows.iter_mut() {
        row.rank_conflict = false;
        let tokens = words(&format!("{} {}", row.release_name, row.name));
        let mut evidence = vec![];
        let mut score = 0;
        if imdb.is_some() && row.offline_id.is_none() && row.local.is_none() {
            score += 4;
            evidence.push("IMDb lookup")
        }
        if !terms.is_empty() && terms.iter().all(|t| tokens.contains(t)) {
            score += 3;
            evidence.push("Title words")
        }
        if let Some(y) = year {
            if tokens.contains(y) {
                score += 4;
                evidence.push("Year")
            } else if tokens
                .iter()
                .any(|t| t.parse::<u32>().is_ok_and(|n| (1888..=2100).contains(&n)))
            {
                row.rank_conflict = true;
                score -= 10;
                evidence.push("Check year")
            }
        }
        if let Some((s, Group::Episode(e))) = result_tree::classify(row) {
            if season.parse().ok() == Some(s) && episode.parse().ok() == Some(e) {
                score += 5;
                evidence.push("Episode")
            } else if season.parse::<u32>().is_ok_and(|v| v != s)
                || episode.parse::<u32>().is_ok_and(|v| v != e)
            {
                row.rank_conflict = true;
                score -= 12;
                evidence.push("Check episode")
            }
        }
        if result_tree::conflict(row).is_some() {
            row.rank_conflict = true;
            score -= 20;
            evidence.push("Conflicting episode")
        }
        if !row.rank_conflict && release(row).is_some_and(|id| editions[&id].len() > 1) {
            score += 3;
            evidence.push("Shared release")
        }
        if row.local.is_some() {
            evidence.push("Local file")
        }
        row.rank = score;
        row.evidence = evidence.join(" · ");
    }
    rows.sort_by_key(|r| std::cmp::Reverse(r.rank));
}

#[test]
fn ranking_keeps_conflicts_but_prefers_the_requested_year() {
    let mut rows = ["Dune.1984", "Dune.2021"].map(|s| Subtitle {
        release_name: s.into(),
        ..Default::default()
    });
    rank(&mut rows, "Dune 2021", None, "", "");
    assert_eq!(rows[0].release_name, "Dune.2021");
    assert!(rows[1].evidence.contains("Check year"));
}
#[test]
fn folder_filters_episode_and_language() {
    let root = std::env::temp_dir().join(format!("subloader-local-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    for name in [
        "Sky.S01E02.ar.srt",
        "Sky.S01E03.ar.srt",
        "Sky.S01E02.de.srt",
        "Sky.S01E02.ar.exe",
    ] {
        std::fs::write(root.join(name), "test").unwrap();
    }
    let (rows, _) = folder(
        &root,
        "Sky",
        &["AR"],
        Media::Series,
        "1",
        "2",
        &AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, "Sky.S01E02.ar.srt");
    std::fs::remove_dir_all(root).unwrap();
}
