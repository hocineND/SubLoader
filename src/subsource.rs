//! Optional SubSource v1 adapter. Only our own numeric ids may form download URLs.
use crate::{
    model::{Media, Subtitle},
    providers::{checkpoint, receive},
    result_tree::{parse_name, Group},
};
use serde_json::Value;
use std::{
    collections::{HashSet, VecDeque},
    sync::{atomic::AtomicBool, Mutex},
    time::{Duration, Instant},
};

fn get(
    key: &str,
    path: &str,
    params: &[(&str, &str)],
    limit: usize,
    cancel: &AtomicBool,
) -> Result<Vec<u8>, String> {
    checkpoint(cancel)?;
    if key.is_empty() {
        return Err("SubSource API key required".into());
    }
    // Conservative shared limit for all searches, retries and downloads in this process.
    static CALLS: Mutex<VecDeque<Instant>> = Mutex::new(VecDeque::new());
    {
        let mut calls = CALLS.lock().map_err(|_| "Request counter unavailable")?;
        while calls.front().is_some_and(|t| t.elapsed().as_secs() >= 86400) {
            calls.pop_front();
        }
        if [(60, 60), (3600, 1800), (86400, 7200)]
            .iter()
            .any(|&(span, count)| {
                calls
                    .iter()
                    .rev()
                    .take_while(|t| t.elapsed().as_secs() < span)
                    .count()
                    >= count
            })
        {
            return Err("SubSource limit reached. Try later.".into());
        }
        calls.push_back(Instant::now());
    }
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "Cannot start SubSource")?;
    let r = client
        .get(format!("https://api.subsource.net/api/v1/{path}"))
        .header("X-API-Key", key)
        .query(params)
        .send()
        .map_err(|_| "SubSource request failed")?;
    if !r.status().is_success() {
        return Err(format!("SubSource HTTP {}", r.status()));
    }
    receive(r, limit, cancel)
}

fn list(key: &str, path: &str, params: &[(&str, &str)], cancel: &AtomicBool) -> Result<Value, String> {
    let v: Value = serde_json::from_slice(&get(key, path, params, 4 * 1024 * 1024, cancel)?)
        .map_err(|_| "Invalid SubSource response")?;
    if !v["data"].is_array() {
        return Err("Missing SubSource results".into());
    }
    Ok(v)
}
fn number(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_str()?.parse().ok())
}
fn row(v: &Value, langs: &[&str], kind: Media, season: &str, episode: &str) -> Option<Subtitle> {
    let id = number(&v["subtitleId"])?;
    let lang = crate::language::code(v["language"].as_str()?)?;
    if !langs.contains(&lang) {
        return None;
    }
    let info = &v["releaseInfo"];
    let name = info
        .as_str()
        .or_else(|| info.as_array()?.iter().find_map(Value::as_str))
        .filter(|n| !n.trim().is_empty())
        .map(String::from)
        .unwrap_or_else(|| format!("SubSource {id}"));
    let parsed = parse_name(&name);
    let s = parsed
        .as_ref()
        .map(|p| p.0)
        .or_else(|| number(&v["seasonNumber"])?.try_into().ok());
    let e = if let Some((_, Group::Episode(n))) = parsed {
        Some(n)
    } else {
        number(&v["episodeNumber"]).and_then(|n| n.try_into().ok())
    };
    let media = if s.is_some() || e.is_some() {
        Media::Series
    } else {
        kind
    };
    if kind == Media::Movie && media == Media::Series
        || s.is_some_and(|n| season.parse::<u32>().is_ok_and(|x| x != n))
        || e.is_some_and(|n| episode.parse::<u32>().is_ok_and(|x| x != n))
    {
        return None;
    }
    Some(Subtitle {
        ss_id: Some(id),
        metadata:crate::inventory::provider_fields(v),
        language: lang.into(),
        media,
        season: s,
        episode: e,
        release_name: name.clone(),
        name,
        ..Default::default()
    })
}

pub fn search(
    key: &str,
    media: Media,
    imdb: Option<&str>,
    title: &str,
    langs: &[&str],
    season: &str,
    episode: &str,
    cancel: &AtomicBool,
) -> Result<(Vec<Subtitle>, String), String> {
    let mut q = if let Some(id) = imdb {
        vec![("searchType", "imdb"), ("imdb", id)]
    } else {
        vec![("searchType", "text"), ("q", title)]
    };
    if !season.is_empty() {
        q.push(("season", season));
    }
    let reply = list(key, "movies/search", &q, cancel)?;
    let languages = crate::language::SUPPORTED
        .iter()
        .filter(|(l, _)| langs.contains(l))
        .map(|(_, n)| n.to_ascii_lowercase())
        .collect::<Vec<_>>()
        .join(",");
    let mut out = vec![];
    let mut seen = HashSet::new();
    let mut limited = false;
    let mut ids = HashSet::new();
    for m in reply["data"].as_array().unwrap() {
        let kind = match m["type"]
            .as_str()
            .or_else(|| m["movieType"].as_str())
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "tv" | "series" | "tvseries" | "tv_series" => Media::Series,
            "movie" | "film" => Media::Movie,
            _ if number(&m["seasonNumber"]).is_some() => Media::Series,
            _ if imdb.is_some() => media,
            _ => Media::All,
        };
        if media != Media::All && kind != Media::All && media != kind {
            continue;
        }
        let Some(id) = number(&m["movieId"]) else { continue };
        if !ids.insert(id) {
            continue;
        }
        if ids.len() > 4 {
            limited = true;
            break;
        }
        let id = id.to_string();
        let mut params = vec![
            ("movieId", id.as_str()),
            ("language", languages.as_str()),
            ("limit", "100"),
            ("page", "1"),
        ];
        if !season.is_empty() {
            params.push(("seasonNumber", season));
        }
        if !episode.is_empty() {
            params.push(("episodeNumber", episode));
        }
        let page = match list(key, "subtitles", &params, cancel) {
            Ok(v) => v,
            Err(e) if !out.is_empty() => return Ok((out, e)),
            Err(e) => return Err(e),
        };
        limited |= number(&page["pagination"]["pages"]).unwrap_or(1) > 1;
        for v in page["data"].as_array().unwrap() {
            if let Some(mut item) = row(v, langs, kind, season, episode) {
                if media != Media::All && item.media != Media::All && item.media != media {
                    continue;
                }
                if item.media == Media::All && media == Media::Movie {
                    item.media = Media::Movie;
                }
                if seen.insert(item.ss_id) {
                    out.push(item)
                }
            }
        }
    }
    Ok((
        out,
        if limited {
            "SubSource results capped. Narrow the title or episode.".into()
        } else {
            String::new()
        },
    ))
}

pub fn download(
    id: u64,
    key: &str,
    path: &std::path::Path,
    extract: bool,
    cancel: &AtomicBool,
) -> Result<crate::storage::Saved, String> {
    let data = get(
        key,
        &format!("subtitles/{id}/download"),
        &[],
        25 * 1024 * 1024,
        cancel,
    )?;
    if !data.starts_with(b"PK") {
        return Err("SubSource returned an invalid archive".into());
    }
    checkpoint(cancel)?;
    crate::storage::handle_archive(&data, path, &format!("SubSource-{id}"), extract)
}
#[test]
fn respects_episode_language_and_provider_identity() {
    let v =
        serde_json::json!({"subtitleId":77,"language":"arabic","releaseInfo":["Test.S02E03.WEB-DL-Group"]});
    let r = row(&v, &["AR"], Media::Series, "2", "3").unwrap();
    assert_eq!(crate::pairing::download_id(&r).as_deref(), Some("ss:77"));
    assert!(row(&v, &["DE"], Media::Series, "2", "3").is_none());
    assert!(row(&v, &["AR"], Media::Series, "2", "4").is_none());
    assert!(row(&v, &["AR"], Media::Movie, "", "").is_none());
}
