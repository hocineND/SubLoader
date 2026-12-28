use crate::model::Media;
use crate::{model::Subtitle, offline, storage::handle_archive};
use reqwest::blocking::Client;
use serde::Deserialize;
use std::{time::Duration,sync::atomic::{AtomicBool,Ordering}};
#[derive(Deserialize)]
struct SearchResponse {
    status: bool,
    #[serde(default)]
    subtitles: Vec<serde_json::Value>,
}
fn client() -> Result<Client, String> {
    Client::builder().timeout(Duration::from_secs(30)).build().map_err(|e| e.to_string())
}
fn search(media:Media, imdb:Option<&str>, key: &str, title: &str, lang: &str, season: &str, episode: &str) -> Result<Vec<Subtitle>, String> {
    let c = client()?;
    let mut q = c.get("https://api.subdl.com/api/v1/subtitles")
        .query(&[("api_key", key), imdb.map_or(("film_name", title), |id| ("imdb_id",id)), ("languages", lang), ("subs_per_page", "30")]);
    q = q.query(&[("type", if media==Media::Movie {"movie"} else {"tv"})]);
    if !season.is_empty() { q = q.query(&[("season_number", season)]); }
    if !episode.is_empty() { q = q.query(&[("episode_number", episode)]); }
    // Avoid exposing the API key in error messages.
    let response = q
        .send()
        .map_err(|_| "Search request failed".to_owned())?
        .error_for_status()
        .map_err(|e| format!("Search HTTP error: {:?}", e.status()))?
        .json::<SearchResponse>()
        .map_err(|_| "Invalid provider response".to_owned())?;
    if !response.status {
        return Err("Provider rejected search; check API key and query".into());
    }
    response
        .subtitles
        .into_iter()
        .map(|raw| {
            let metadata = crate::inventory::provider_fields(&raw);
            let mut sub: Subtitle =
                serde_json::from_value(raw).map_err(|_| "Invalid subtitle listing".to_string())?;
            sub.metadata = metadata;
            sub.os_id = None;
            sub.offline_id = None;
            sub.media = media;
            sub.language = lang.to_ascii_uppercase();
            Ok(sub)
        })
        .collect()
}
pub(crate) fn download(sub: Subtitle, path: std::path::PathBuf, provider_key: &str, blob: Option<std::path::PathBuf>, extract_archives: bool,cancel:&AtomicBool) -> Result<crate::storage::Saved, String> {
    checkpoint(cancel)?;
    if let Some(file) = sub.local {
        crate::extension_registry::ordinary(&file, false)?;
        return Ok(crate::storage::Saved {
            origins: vec![],
            message: "Using existing local subtitle".into(),
            files: vec![file.clone()],
            tracks: vec![file],
        });
    }
    if let Some(id) = sub.offline_id { return offline::extract(&blob.ok_or("Select the archive database first")?, id, &path, extract_archives,cancel); }
    if let Some(id)=sub.ss_id{return crate::subsource::download(id,provider_key,&path,extract_archives,cancel);}
    if let Some(id) = sub.os_id { return download_os(provider_key, id, &path, extract_archives,cancel); }
    let url = reqwest::Url::parse("https://dl.subdl.com").map_err(|e| e.to_string())?
        .join(&sub.url).map_err(|e| e.to_string())?;
    if url.scheme() != "https" || url.host_str() != Some("dl.subdl.com") {
        return Err("Unexpected download host".into());
    }
    let response = client()?.get(url).send().map_err(|e| e.to_string())?
        .error_for_status().map_err(|e| e.to_string())?;
    let bytes=receive(response,25*1024*1024,cancel)?;
    if bytes.len() > 25 * 1024 * 1024 { return Err("Download exceeds 25 MiB".into()); }
    if !bytes.starts_with(b"PK") { return Err("Provider did not return a ZIP archive".into()); }
    handle_archive(&bytes, &path, &sub.name, extract_archives)
}
#[derive(Deserialize)]
struct OsResponse { data: Vec<OsItem>, #[serde(default)] total_pages: Option<u32> }
#[derive(Deserialize)]
struct OsItem { attributes: OsAttributes }
#[derive(Deserialize)]
struct OsAttributes {
    #[serde(flatten)]
    extra: serde_json::Value,
    #[serde(default)]
    release: String,
    files: Vec<OsFile>,
    #[serde(default)]
    feature_details: Option<OsFeature>,
}
#[derive(Deserialize)]
struct OsFeature {
    #[serde(flatten)]
    extra: serde_json::Value,
    #[serde(default)]
    season_number: Option<u32>,
    #[serde(default)]
    episode_number: Option<u32>,
}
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
fn os_title<'a>(media:Media, imdb:Option<&'a str>, title:&'a str)->(&'static str,&'a str) {
    match imdb {
        Some(id) => (if media==Media::Series {"parent_imdb_id"} else {"imdb_id"},id.trim_start_matches("tt")),
        None => ("query",title),
    }
}
#[test]
fn series_selection_targets_the_parent() {
    assert_eq!(os_title(Media::Series,Some("tt1234567"),"Show"),("parent_imdb_id","1234567"));
    assert_eq!(os_title(Media::Movie,Some("tt1234567"),"Film"),("imdb_id","1234567"));
    assert_eq!(os_title(Media::Series,None,"Show"),("query","Show"));
}
fn search_os(media:Media, imdb:Option<&str>, key: &str, title: &str, lang: &str, season: &str, episode: &str, cancel: &AtomicBool) -> Result<(Vec<Subtitle>,String), String> {
    let c = os_client()?;
    let language = lang.to_ascii_lowercase();
    let mut q = c.get("https://api.opensubtitles.com/api/v1/subtitles")
        .header("Api-Key", key).query(&[os_title(media,imdb,title), ("languages", language.as_str()), ("type", if media==Media::Movie {"movie"} else {"episode"})]);
    if !season.is_empty() { q = q.query(&[("season_number", season)]); }
    if !episode.is_empty() { q = q.query(&[("episode_number", episode)]); }
    let mut rows=Vec::new();
    let mut seen=std::collections::HashSet::new();
    // Bound network work per language; report partial coverage rather than pretending completeness.
    for page in 1..=5u32{
        if cancel.load(Ordering::Acquire) {break;}
        let request=q.try_clone().ok_or("Cannot clone search request")?.query(&[("page",page)]);
        let response=match request.send(){
            Ok(r) if r.status().is_success()=>r,
            Ok(r)=>return if rows.is_empty(){Err(format!("OpenSubtitles HTTP {}",r.status()))}else{Ok((rows,format!("Stopped at page {page}: HTTP {}",r.status())))},
            Err(_)=>return if rows.is_empty(){Err("OpenSubtitles request failed".into())}else{Ok((rows,format!("Stopped at page {page}: request failed")))},
        };
        use std::io::Read;
        let mut bytes=Vec::new();
        if response.take(8*1024*1024+1).read_to_end(&mut bytes).is_err()||bytes.len()>8*1024*1024{
            return if rows.is_empty(){Err("Invalid or oversized OpenSubtitles response".into())}else{Ok((rows,"Stopped at invalid or oversized page".into()))};
        }
        let response:OsResponse=match serde_json::from_slice(&bytes){
            Ok(r)=>r,
            Err(_)=>return if rows.is_empty(){Err("Invalid OpenSubtitles response".into())}else{Ok((rows,"Stopped at invalid page".into()))},
        };
        let total_pages = response.total_pages;
        if response.data.is_empty() {
            return Ok((rows, String::new()));
        }
        let before = rows.len();
        for item in response.data {
            let mut metadata = crate::inventory::provider_fields(&item.attributes.extra);
            if let Some(feature) = &item.attributes.feature_details {
                metadata.push_str(&crate::inventory::provider_fields(&feature.extra));
            }
            let release = item.attributes.release;
            let season = item
                .attributes
                .feature_details
                .as_ref()
                .and_then(|f| f.season_number);
            let episode = item
                .attributes
                .feature_details
                .as_ref()
                .and_then(|f| f.episode_number);
            for file in item.attributes.files {
                if seen.insert(file.file_id) {
                    rows.push(Subtitle {
                        metadata: metadata.clone(),
                        media,
                        release_name: release.clone(),
                        season,
                        episode,
                        language: lang.to_ascii_uppercase(),
                        name: file.file_name,
                        url: String::new(),
                        os_id: Some(file.file_id),
                        offline_id: None,
                        ..Default::default()
                    });
                }
            }
        }
        if total_pages.is_some_and(|n|page>=n){return Ok((rows,String::new()));}
        if before==rows.len(){return Ok((rows,"Provider returned repeated page; coverage may be incomplete".into()));}
    }
    Ok((rows,"OpenSubtitles search capped at 5 pages per language; try a more specific title".into()))
}

pub(crate) fn search_all(ss:&str,local:Option<std::path::PathBuf>,year:&str,media:Media, imdb:Option<&str>, subdl: &str, os: &str, index: Option<std::path::PathBuf>, title: &str, lang: &str, season: &str, episode: &str, cancel: &AtomicBool) -> Result<(Vec<Subtitle>, String), String> {
    let languages=crate::search_ui::language_codes(lang);
    if languages.is_empty(){return Err("Select at least one language".into());}
    let mut results = Vec::new();
    let mut errors = Vec::new();
    let mut successes = 0;
    // A provider can return only its first matching title for an untyped query.
    // Keep requests sequential within each source to limit concurrency.
    let kinds = match media {
        Media::All => vec![Media::Movie, Media::Series],
        kind => vec![kind],
    };
    let queries: Vec<_> = kinds.iter().flat_map(|&kind|
        languages.iter().map(move |&language| (kind, language))
    ).collect();
    let (season, episode) = if media == Media::Series { (season, episode) } else { ("", "") };
    // At most three simultaneous provider workers. Each uses the existing single-language query.
    std::thread::scope(|scope| {
        let a = scope.spawn(|| queries.iter().take_while(|_|!cancel.load(Ordering::Acquire)).filter(|_|!subdl.is_empty()).map(|&(kind,l)|(l,search(kind,imdb,subdl,title,l,season,episode).map(|r|{let warning=if r.len()>=30{"SubDL result limit reached; try a more specific title".into()}else{String::new()};(r,warning)}))).collect::<Vec<_>>());
        let b = scope.spawn(|| queries.iter().take_while(|_|!cancel.load(Ordering::Acquire)).filter(|_|!os.is_empty()).map(|&(kind,l)|(l,search_os(kind,imdb,os,title,l,season,episode,cancel))).collect::<Vec<_>>());
        let c = scope.spawn(|| languages.iter().take_while(|_|!cancel.load(Ordering::Acquire)).filter_map(|l|index.as_ref().map(|p|(*l,offline::search(p,title,l,season,episode).map(|r|{let warning=if r.len()>=2000{"Offline result limit reached; try a more specific title".into()}else{String::new()};(r,warning)})))).collect::<Vec<_>>());
        for (name, outcome) in [("SubDL",a.join()),("OpenSubtitles",b.join()),("Offline",c.join())] {
            match outcome {
                Ok(rows)=>for (lang,outcome) in rows{match outcome{
                    Ok((mut rows,warning))=>{successes+=1;results.append(&mut rows);if !warning.is_empty(){errors.push(format!("{name}/{lang}: {warning}"));}}
                    Err(e)=>errors.push(format!("{name}/{lang}: {e}")),
                }},
                Err(_) => errors.push(format!("{name}: worker failed")),
            }
        }
    });
    let mut seen = std::collections::HashSet::new();
    results.retain(|row| {
        if row.offline_id.is_some() {
            // The offline index has no reliable movie type. Keep ambiguous
            // rows in All and label non-episodic movie candidates in the UI.
            let episodic = crate::result_tree::classify(row).is_some();
            return media == Media::All || episodic == (media == Media::Series);
        }
        let id = match row.os_id {
            Some(id) => format!("os:{id}"),
            None if !row.url.is_empty() => format!("subdl:{}",row.url),
            None => return true,
        };
        seen.insert((row.language.clone(),id))
    });
    if !ss.is_empty(){
        match crate::subsource::search(ss,media,imdb,title,&languages,season,episode,cancel){
            Ok((rows,warning))=>{results.extend(rows);successes+=1;if !warning.is_empty(){errors.push(warning);}},
            Err(e)=>errors.push(format!("SubSource: {e}")),
        }
    }
    if let Some(root)=local{
        match crate::catalog::folder(&root,title,&languages,media,season,episode,cancel){
            Ok((rows,partial))=>{results.extend(rows);successes+=1;if partial{errors.push("Local folder search incomplete".into());}},
            Err(e)=>errors.push(format!("Local folder: {e}")),
        }
    }
    crate::catalog::rank(&mut results,&format!("{title} {year}"),imdb,season,episode);
    let warning = errors.join("; ");
    if successes == 0 { Err(if warning.is_empty() { "No provider configured".into() } else { warning }) }
    else { Ok((results,warning)) }
}
fn download_os(key: &str, id: u64, folder: &std::path::Path, extract_archives: bool,cancel:&AtomicBool) -> Result<crate::storage::Saved, String> {
    use std::io::Write;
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
    checkpoint(cancel)?;
    let file_client = Client::builder().timeout(Duration::from_secs(30)).redirect(reqwest::redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() >= 5 || !allowed(attempt.url()) { attempt.error("Unexpected redirect") } else { attempt.follow() }
    })).build().map_err(|_| "Download client failed".to_owned())?;
    let response = file_client.get(url).send().map_err(|_| "Subtitle file request failed".to_owned())?
        .error_for_status().map_err(|_| "Subtitle file HTTP error".to_owned())?;
    let data=receive(response,4*1024*1024,cancel)?;
    if data.len()>4*1024*1024 || data.is_empty() { return Err("Invalid subtitle file size".into()); }
    if data.starts_with(b"PK") { return handle_archive(&data,folder,&format!("opensubtitles-{id}"),extract_archives); }
    if !data.windows(3).any(|w| w == b"-->") { return Err("Response does not look like SRT".into()); }
    for n in 0..1000 {
        let name = format!("opensubtitles-{id}-{n}.srt");
        match std::fs::OpenOptions::new().write(true).create_new(true).open(folder.join(&name)) {
            Ok(mut file) => {
                let path=folder.join(&name);
                if let Err(e)=file.write_all(&data) {
                    drop(file);
                    let _=std::fs::remove_file(&path);
                    return Err(e.to_string());
                }
                return Ok(crate::storage::Saved {
                    origins: vec![],
                    message: format!("Saved {name}"),
                    files: vec![path.clone()],
                    tracks: vec![path],
                });
            }
            Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("Could not allocate filename".into())
}


pub(crate) fn checkpoint(cancel:&AtomicBool)->Result<(),String>{
 if cancel.load(Ordering::Acquire){Err("Cancelled".into())}else{Ok(())}
}
pub(crate) fn receive(mut reader:impl std::io::Read,limit:usize,cancel:&AtomicBool)->Result<Vec<u8>,String>{
 let mut data=Vec::new();let mut buf=[0;32768];
 loop{
 checkpoint(cancel)?;
 let n=reader.read(&mut buf).map_err(|_|"Download interrupted")?;
 checkpoint(cancel)?;
 if n==0{return Ok(data)}
 if data.len()+n>limit{return Err("Subtitle download too large".into())}
 data.extend_from_slice(&buf[..n]);
 }
}
#[test]
fn cancel_during_read_discards_partial_data(){
 let flag=AtomicBool::new(false);
 struct Stop<'a>(&'a AtomicBool);
 impl std::io::Read for Stop<'_>{fn read(&mut self,buf:&mut[u8])->std::io::Result<usize>{buf[0]=1;self.0.store(true,Ordering::Release);Ok(1)}}
 assert_eq!(receive(Stop(&flag),8,&flag).unwrap_err(),"Cancelled");
}

#[test]
fn local_search_survives_an_unavailable_database(){
 let folder=std::env::temp_dir().join(format!("subloader-source-test-{}",std::process::id()));
 std::fs::create_dir(&folder).unwrap();
 let file=folder.join("Sky.2025.de.srt");
 std::fs::write(&file,"test").unwrap();
 let (rows,notice)=search_all("",Some(folder.clone()),"2025",Media::Movie,None,"","",Some(folder.join("missing.db")),"Sky","DE","","",&AtomicBool::new(false)).unwrap();
 assert!(notice.contains("Offline"));assert_eq!(rows.len(),1);assert_eq!(rows[0].local.as_ref(),Some(&file));
 std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn cancel_then_retry_preserves_other_language(){
 use std::io::{Cursor,Write};
 let root=std::env::temp_dir().join(format!("subloader-retry-{}",std::process::id()));
 std::fs::create_dir(&root).unwrap();
 let de=root.join("Sky.de.srt");
 std::fs::write(&de,"Hallo").unwrap();
 let db=root.join("pack.sqlite");
 let mut zip=zip::ZipWriter::new(Cursor::new(Vec::new()));
 zip.start_file("Sky.ar.srt",zip::write::SimpleFileOptions::default()).unwrap();
 let text="1\n00:00:00,000 --> 00:00:01,000\nمرحبا\n";
 zip.write_all(text.as_bytes()).unwrap();
 let bytes=zip.finish().unwrap().into_inner();
 let c=rusqlite::Connection::open(&db).unwrap();
 c.execute_batch("CREATE TABLE subz (num INTEGER PRIMARY KEY,file BLOB)").unwrap();
 c.execute("INSERT INTO subz VALUES(17,?1)",[bytes]).unwrap();drop(c);
 let ar=Subtitle{offline_id:Some(17),language:"AR".into(),..Default::default()};
 let attempt=|cancel|download(ar.clone(),root.clone(),"",Some(db.clone()),true,&AtomicBool::new(cancel));
 assert!(attempt(true).is_err());assert!(!root.join("sub-Sky.ar.srt").exists());
 let result=attempt(false).unwrap();
 assert_eq!(result.files.len(),1);assert_eq!(std::fs::read_to_string(&result.files[0]).unwrap(),text);
 assert_eq!(std::fs::read_to_string(de).unwrap(),"Hallo");
 assert_eq!(std::fs::read_dir(&root).unwrap().count(),3);
 std::fs::remove_dir_all(root).unwrap();
}
