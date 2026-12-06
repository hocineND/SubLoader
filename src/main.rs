#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod offline;
use eframe::egui;
use reqwest::blocking::Client;
use serde::Deserialize;
use std::{sync::mpsc::{self, Receiver}, time::Duration};

#[derive(Clone, Deserialize)]
struct Subtitle {
    release_name: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    os_id: Option<u64>,
    #[serde(default)]
    offline_id: Option<i64>,
}
#[derive(Deserialize)]
struct SearchResponse {
    status: bool,
    #[serde(default)]
    subtitles: Vec<Subtitle>,
}
enum Event { Search(Result<(Vec<Subtitle>, String), String>), Download(Result<String, String>) }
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
    Ok(response.subtitles)
}
fn download(sub: Subtitle, path: std::path::PathBuf, os_key: &str, blob: Option<std::path::PathBuf>) -> Result<String, String> {
    use std::io::Read;
    if let Some(id) = sub.offline_id { return offline::extract(&blob.ok_or("Select the archive database first")?, id, &path); }
    if let Some(id) = sub.os_id { return download_os(os_key, id, &path); }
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
    extract_subtitles(&bytes, &path)
}
fn extract_subtitles(bytes: &[u8], folder: &std::path::Path) -> Result<String, String> {
    use std::io::{Cursor, Read, Write};
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    if archive.len() > 2000 { return Err("Too many archive entries".into()); }
    let mut count = 0;
    let mut total = 0usize;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() { continue; }
        let Some(safe) = entry.enclosed_name() else { continue; };
        let Some(name) = safe.file_name().and_then(|n| n.to_str()) else { continue; };
        let extension = std::path::Path::new(name).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        if !matches!(extension.as_str(), "srt" | "ass" | "ssa" | "vtt" | "sub") { continue; }
        let mut data = Vec::new();
        (&mut entry).take(4 * 1024 * 1024 + 1).read_to_end(&mut data).map_err(|e| e.to_string())?;
        if data.len() > 4 * 1024 * 1024 { return Err("Subtitle exceeds 4 MiB".into()); }
        total += data.len();
        if total > 32 * 1024 * 1024 { return Err("Extracted subtitles exceed 32 MiB".into()); }
        let stem = std::path::Path::new(name).file_stem().and_then(|s| s.to_str()).unwrap_or("subtitle");
        let stem: String = stem.chars().map(|c| if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.') { c } else { '_' }).take(100).collect();
        let stem = stem.trim_matches(|c| c == '.' || c == ' ');
        // Prefix avoids Windows reserved device names; create_new never overwrites.
        let mut saved = false;
        for suffix in 0..1000 {
            let filename = if suffix == 0 { format!("sub-{stem}.{extension}") } else { format!("sub-{stem}-{suffix}.{extension}") };
            match std::fs::OpenOptions::new().write(true).create_new(true).open(folder.join(filename)) {
                Ok(mut file) => { file.write_all(&data).map_err(|e| e.to_string())?; count += 1; saved = true; break; }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.to_string()),
            }
        }
        if !saved { return Err("Could not allocate a unique filename".into()); }
    }
    if count == 0 { return Err("No supported subtitle files in archive".into()); }
    Ok(format!("Saved {count} subtitle(s) to {}", folder.display()))
}

#[derive(Deserialize)]
struct OsResponse { data: Vec<OsItem> }
#[derive(Deserialize)]
struct OsItem { attributes: OsAttributes }
#[derive(Deserialize)]
struct OsAttributes { #[serde(default)] release: String, files: Vec<OsFile> }
#[derive(Deserialize)]
struct OsFile { file_id: u64, #[serde(default)] file_name: String }
#[derive(Deserialize)]
struct OsDownload { link: String }
#[derive(serde::Serialize)]
struct OsDownloadRequest { file_id: u64 }
fn os_client() -> Result<Client, String> {
    Client::builder().user_agent("SubHunter-RS v0.3.0")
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
        item.attributes.files.into_iter().map(move |file| Subtitle {
            release_name: release.clone(), name: file.file_name, url: String::new(), os_id: Some(file.file_id), offline_id: None
        })
    }).collect())
}
fn search_all(subdl: &str, os: &str, index: Option<std::path::PathBuf>, title: &str, lang: &str, season: &str, episode: &str) -> Result<(Vec<Subtitle>, String), String> {
    let mut results = Vec::new();
    let mut errors = Vec::new();
    let mut successes = 0;
    std::thread::scope(|scope| {
        let a = scope.spawn(|| if subdl.is_empty() { None } else { Some(search(subdl,title,lang,season,episode)) });
        let b = scope.spawn(|| if os.is_empty() { None } else { Some(search_os(os,title,lang,season,episode)) });
        let c = scope.spawn(|| index.as_ref().map(|p| offline::search(p,title,lang,season,episode)));
        for (name, outcome) in [("SubDL",a.join()),("OpenSubtitles",b.join()),("Offline",c.join())] {
            match outcome {
                Ok(Some(Ok(mut rows))) => { successes += 1; results.append(&mut rows); }
                Ok(Some(Err(e))) => errors.push(format!("{name}: {e}")),
                Err(_) => errors.push(format!("{name}: worker failed")),
                Ok(None) => {}
            }
        }
    });
    let warning = errors.join("; ");
    if successes == 0 { Err(if warning.is_empty() { "No provider configured".into() } else { warning }) }
    else { Ok((results,warning)) }
}
fn download_os(key: &str, id: u64, folder: &std::path::Path) -> Result<String, String> {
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
    if data.starts_with(b"PK") { return extract_subtitles(&data,folder); }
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

struct App {
    index: Option<std::path::PathBuf>, blob: Option<std::path::PathBuf>,
    key: String, os_key: String, title: String, lang: String, season: String, episode: String,
    results: Vec<Subtitle>, pending: Option<Receiver<Event>>, status: String,
}
impl Default for App {
    fn default() -> Self { Self { index: None, blob: None, key: String::new(), os_key: String::new(), title: String::new(), lang: "DE".into(),
        season: String::new(), episode: String::new(), results: vec![], pending: None,
        status: "Select an offline index or enter a provider API key, then search.".into() } }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(event) => {
                    self.pending = None;
                    match event {
                        Event::Search(Ok((v,w))) => { self.status = format!("{} results. {}", v.len(), w); self.results = v; }
                        Event::Download(Ok(s)) => self.status = s,
                        Event::Search(Err(e)) | Event::Download(Err(e)) => self.status = e,
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => { self.pending = None; self.status = "Worker stopped".into(); }
                Err(mpsc::TryRecvError::Empty) => { ctx.request_repaint_after(Duration::from_millis(100)); }
            }
        }
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("SubHunter RS");
            ui.horizontal(|ui| { ui.label("SubDL API key"); ui.add(egui::TextEdit::singleline(&mut self.key).password(true)); });
            ui.hyperlink_to("SubDL API key", "https://subdl.com/");
            ui.horizontal(|ui| { ui.label("OpenSubtitles API key"); ui.add(egui::TextEdit::singleline(&mut self.os_key).password(true)); });
            ui.hyperlink_to("OpenSubtitles API key", "https://www.opensubtitles.com/");
            ui.collapsing("Offline databases", |ui| {
                ui.horizontal(|ui| {
                    if ui.add_enabled(self.pending.is_none(), egui::Button::new("Select search index")).clicked() {
                        self.index = rfd::FileDialog::new().add_filter("SQLite database", &["db","sqlite","sqlite3"]).pick_file().or_else(||self.index.clone());
                        self.results.clear();
                    }
                    if ui.button("Clear").clicked() { self.index=None; self.results.clear(); }
                    ui.label(self.index.as_ref().map(|p|p.display().to_string()).unwrap_or("No index".into()));
                });
                ui.horizontal(|ui| {
                    if ui.add_enabled(self.pending.is_none(), egui::Button::new("Select archive database")).clicked() {
                        self.blob = rfd::FileDialog::new().add_filter("SQLite database", &["db","sqlite","sqlite3"]).pick_file().or_else(||self.blob.clone());
                        self.results.clear();
                    }
                    if ui.button("Clear").clicked() { self.blob=None; self.results.clear(); }
                    ui.label(self.blob.as_ref().map(|p|p.display().to_string()).unwrap_or("No archive".into()));
                });
                ui.label("Use subtitles.db for search and opensubs.db for extraction. Both are read-only.");
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| { ui.label("Title"); ui.text_edit_singleline(&mut self.title); });
            ui.horizontal(|ui| {
                egui::ComboBox::from_label("Language").selected_text(&self.lang).show_ui(ui, |ui| {
                    for (code, name) in [("DE","German"),("EN","English"),("AR","Arabic"),("FR","French"),("ES","Spanish"),("IT","Italian"),("PT","Portuguese"),("PL","Polish")] {
                        ui.selectable_value(&mut self.lang, code.into(), name);
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.label("Season"); ui.add(egui::TextEdit::singleline(&mut self.season).desired_width(45.0));
                ui.label("Episode"); ui.add(egui::TextEdit::singleline(&mut self.episode).desired_width(45.0));
            });
            let valid = (!self.key.trim().is_empty() || !self.os_key.trim().is_empty() || self.index.is_some()) && !self.title.trim().is_empty() &&
                [&self.season, &self.episode].iter().all(|v| v.is_empty() || v.parse::<u32>().is_ok());
            if ui.add_enabled(valid && self.pending.is_none(), egui::Button::new("Search subtitles")).clicked() {
                let (tx, rx) = mpsc::channel();
                let (k,o,t,l,s,e) = (self.key.clone(),self.os_key.clone(),self.title.clone(),self.lang.clone(),self.season.clone(),self.episode.clone());
                let index = self.index.clone();
                self.results.clear(); self.pending = Some(rx); self.status = "Searching...".into();
                std::thread::spawn(move || { let _ = tx.send(Event::Search(search_all(k.trim(),o.trim(),index,t.trim(),&l,&s,&e))); });
            }
            ui.label(&self.status);
            ui.separator();
            let mut selected = None;
            egui::ScrollArea::vertical().show(ui, |ui| {
                for sub in &self.results {
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(self.pending.is_none(), egui::Button::new("Download subtitles")).clicked() { selected = Some(sub.clone()); }
                        ui.label(if sub.offline_id.is_some() { "Offline" } else if sub.os_id.is_some() { "OpenSubtitles" } else { "SubDL" });
                        ui.label(if sub.release_name.is_empty() { &sub.name } else { &sub.release_name });
                    });
                    ui.separator();
                }
            });
            if let Some(sub) = selected {
                if let Some(path) = rfd::FileDialog::new().pick_folder() {
                    let (tx,rx) = mpsc::channel(); self.pending = Some(rx); self.status = "Downloading...".into();
                    let key = self.os_key.clone();
                    let blob = self.blob.clone();
                    std::thread::spawn(move || { let _ = tx.send(Event::Download(download(sub,path,key.trim(),blob))); });
                }
            }
        });
    }
}
fn main() -> eframe::Result<()> {
    eframe::run_native("SubHunter RS", eframe::NativeOptions::default(), Box::new(|_| Ok(Box::new(App::default()))))
}
