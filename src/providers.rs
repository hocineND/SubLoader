use crate::{model::Subtitle, offline, storage::handle_archive};
use reqwest::blocking::Client;
use serde::Deserialize;
use std::time::Duration;
#[derive(Deserialize)]
struct SearchResponse {
    status: bool,
    #[serde(default)]
    subtitles: Vec<Subtitle>,
}
fn client() -> Result<Client, String> {
    Client::builder().timeout(Duration::from_secs(30)).build().map_err(|e| e.to_string())
}
fn search(key: &str, title: &str, lang: &str, season: &str, episode: &str) -> Result<Vec<Subtitle>, String> {
    let c = client()?;
    let mut q = c.get("https://api.subdl.com/api/v1/subtitles")
        .query(&[("api_key", key), ("film_name", title), ("languages", lang), ("subs_per_page", "30")]);
    if !season.is_empty() { q = q.query(&[("season_number", season), ("type", "tv")]); }
    if !episode.is_empty() { q = q.query(&[("episode_number", episode)]); }
    // Avoid exposing the API key in error messages.
    let response = q.send().map_err(|_| "Search request failed".to_owned())?
        .error_for_status().map_err(|e| format!("Search HTTP error: {:?}", e.status()))?
        .json::<SearchResponse>().map_err(|_| "Invalid provider response".to_owned())?;
    if !response.status { return Err("Provider rejected search; check API key and query".into()); }
    Ok(response.subtitles.into_iter().map(|mut sub|{sub.language=lang.to_ascii_uppercase();sub}).collect())
}
pub(crate) fn download(sub: Subtitle, path: std::path::PathBuf, os_key: &str, blob: Option<std::path::PathBuf>, extract_archives: bool) -> Result<String, String> {
    use std::io::Read;
    if let Some(id) = sub.offline_id { return offline::extract(&blob.ok_or("Select the archive database first")?, id, &path, extract_archives); }
    if let Some(id) = sub.os_id { return download_os(os_key, id, &path, extract_archives); }
    let url = reqwest::Url::parse("https://dl.subdl.com").map_err(|e| e.to_string())?
        .join(&sub.url).map_err(|e| e.to_string())?;
    if url.scheme() != "https" || url.host_str() != Some("dl.subdl.com") {
        return Err("Unexpected download host".into());
    }
    let response = client()?.get(url).send().map_err(|e| e.to_string())?
        .error_for_status().map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    response.take(25 * 1024 * 1024 + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    if bytes.len() > 25 * 1024 * 1024 { return Err("Download exceeds 25 MiB".into()); }
    if !bytes.starts_with(b"PK") { return Err("Provider did not return a ZIP archive".into()); }
    handle_archive(&bytes, &path, &sub.name, extract_archives)
}
#[derive(Deserialize)]
struct OsResponse { data: Vec<OsItem> }
#[derive(Deserialize)]
struct OsItem { attributes: OsAttributes }
#[derive(Deserialize)]
struct OsAttributes { #[serde(default)] release: String, files: Vec<OsFile>, #[serde(default)] feature_details:Option<OsFeature> }
#[derive(Deserialize)]
struct OsFeature{#[serde(default)] season_number:Option<u32>,#[serde(default)] episode_number:Option<u32>}
#[derive(Deserialize)]
struct OsFile { file_id: u64, #[serde(default)] file_name: String }
#[derive(Deserialize)]
struct OsDownload { link: String }
#[derive(serde::Serialize)]
struct OsDownloadRequest { file_id: u64 }
fn os_client() -> Result<Client, String> {
    Client::builder().user_agent(concat!("SubLoader v",env!("CARGO_PKG_VERSION")))
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(30)).build().map_err(|_| "OpenSubtitles client failed".into())
}
fn search_os(key: &str, title: &str, lang: &str, season: &str, episode: &str) -> Result<Vec<Subtitle>, String> {
    let c = os_client()?;
    let language = lang.to_ascii_lowercase();
    let mut q = c.get("https://api.opensubtitles.com/api/v1/subtitles")
        .header("Api-Key", key).query(&[("query", title), ("languages", language.as_str())]);
    if !season.is_empty() { q = q.query(&[("season_number", season)]); }
    if !episode.is_empty() { q = q.query(&[("episode_number", episode)]); }
    let response = q.send().map_err(|_| "OpenSubtitles request failed".to_owned())?;
    if !response.status().is_success() { return Err(format!("OpenSubtitles HTTP {}", response.status())); }
    let response = response.json::<OsResponse>().map_err(|_| "Invalid OpenSubtitles response".to_owned())?;
    Ok(response.data.into_iter().flat_map(|item| {
        let release = item.attributes.release;
        let season=item.attributes.feature_details.as_ref().and_then(|f|f.season_number);
        let episode=item.attributes.feature_details.as_ref().and_then(|f|f.episode_number);
        let language=lang.to_ascii_uppercase();
        item.attributes.files.into_iter().map(move |file| Subtitle {
            release_name: release.clone(), season, episode, language:language.clone(), name: file.file_name, url: String::new(), os_id: Some(file.file_id), offline_id: None
        })
    }).collect())
}
pub(crate) fn search_all(subdl: &str, os: &str, index: Option<std::path::PathBuf>, title: &str, lang: &str, season: &str, episode: &str) -> Result<(Vec<Subtitle>, String), String> {
    let languages=crate::search_ui::language_codes(lang);
    if languages.is_empty(){return Err("Select at least one language".into());}
    let mut results = Vec::new();
    let mut errors = Vec::new();
    let mut successes = 0;
    // At most three simultaneous provider workers. Each uses the existing single-language query.
    std::thread::scope(|scope| {
        let a = scope.spawn(|| languages.iter().filter(|_|!subdl.is_empty()).map(|l|(*l,search(subdl,title,l,season,episode))).collect::<Vec<_>>());
        let b = scope.spawn(|| languages.iter().filter(|_|!os.is_empty()).map(|l|(*l,search_os(os,title,l,season,episode))).collect::<Vec<_>>());
        let c = scope.spawn(|| languages.iter().filter_map(|l|index.as_ref().map(|p|(*l,offline::search(p,title,l,season,episode)))).collect::<Vec<_>>());
        for (name, outcome) in [("SubDL",a.join()),("OpenSubtitles",b.join()),("Offline",c.join())] {
            match outcome {
                Ok(rows)=>for (lang,outcome) in rows{match outcome{
                    Ok(mut rows)=>{successes+=1;results.append(&mut rows);}
                    Err(e)=>errors.push(format!("{name}/{lang}: {e}")),
                }},
                Err(_) => errors.push(format!("{name}: worker failed")),
            }
        }
    });
    let warning = errors.join("; ");
    if successes == 0 { Err(if warning.is_empty() { "No provider configured".into() } else { warning }) }
    else { Ok((results,warning)) }
}
fn download_os(key: &str, id: u64, folder: &std::path::Path, extract_archives: bool) -> Result<String, String> {
    use std::io::{Read, Write};
    if key.trim().is_empty() { return Err("OpenSubtitles API key required".into()); }
    let c = os_client()?;
    let response = c.post("https://api.opensubtitles.com/api/v1/download")
        .header("Api-Key",key).json(&OsDownloadRequest { file_id: id }).send()
        .map_err(|_| "OpenSubtitles download request failed".to_owned())?;
    if !response.status().is_success() { return Err(format!("OpenSubtitles HTTP {}",response.status())); }
    let info = response.json::<OsDownload>().map_err(|_| "Invalid download response".to_owned())?;
    let url = reqwest::Url::parse(&info.link).map_err(|_| "Invalid download link".to_owned())?;
    let allowed = |u: &reqwest::Url| u.scheme() == "https" && u.host_str().is_some_and(|h| h == "opensubtitles.com" || h.ends_with(".opensubtitles.com") || h == "opensubtitles.org" || h.ends_with(".opensubtitles.org"));
    if !allowed(&url) { return Err("Unexpected OpenSubtitles download host".into()); }
    // Never forward API credentials to the file host.
    let file_client = Client::builder().timeout(Duration::from_secs(30)).redirect(reqwest::redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() >= 5 || !allowed(attempt.url()) { attempt.error("Unexpected redirect") } else { attempt.follow() }
    })).build().map_err(|_| "Download client failed".to_owned())?;
    let response = file_client.get(url).send().map_err(|_| "Subtitle file request failed".to_owned())?
        .error_for_status().map_err(|_| "Subtitle file HTTP error".to_owned())?;
    let mut data = Vec::new();
    response.take(4*1024*1024+1).read_to_end(&mut data).map_err(|_| "File read failed".to_owned())?;
    if data.len()>4*1024*1024 || data.is_empty() { return Err("Invalid subtitle file size".into()); }
    if data.starts_with(b"PK") { return handle_archive(&data,folder,&format!("opensubtitles-{id}"),extract_archives); }
    if !data.windows(3).any(|w| w == b"-->") { return Err("Response does not look like SRT".into()); }
    for n in 0..1000 {
        let name = format!("opensubtitles-{id}-{n}.srt");
        match std::fs::OpenOptions::new().write(true).create_new(true).open(folder.join(&name)) {
            Ok(mut file) => { file.write_all(&data).map_err(|e| e.to_string())?; return Ok(format!("Saved {name}")); }
            Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("Could not allocate filename".into())
}

