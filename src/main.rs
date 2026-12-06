#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod offline;
mod preferences;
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
fn download(sub: Subtitle, path: std::path::PathBuf, os_key: &str, blob: Option<std::path::PathBuf>, extract_archives: bool) -> Result<String, String> {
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
fn download_folder(base:&std::path::Path,title:&str,season:&str,episode:&str)->std::path::PathBuf{
    let clean:String=title.chars().map(|c|if c.is_control()||matches!(c,'/'|'\\'|':'|'*'|'?'|'"'|'<'|'>'|'|'){'_'}else{c}).take(100).collect();
    let clean=clean.trim_matches(|c|c==' '||c=='.');
    let clean=if clean.is_empty(){"Subtitles"}else{clean};
    let mut name=clean.to_owned();
    if let Ok(n)=season.parse::<u32>(){name.push_str(&format!(" S{n:02}"));}
    if let Ok(n)=episode.parse::<u32>(){if season.parse::<u32>().is_ok(){name.push_str(&format!("E{n:02}"));}else{name.push_str(&format!(" E{n:02}"));}}
    let stem=name.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    if matches!(stem.as_str(),"CON"|"PRN"|"AUX"|"NUL"|"COM1"|"COM2"|"COM3"|"COM4"|"COM5"|"COM6"|"COM7"|"COM8"|"COM9"|"LPT1"|"LPT2"|"LPT3"|"LPT4"|"LPT5"|"LPT6"|"LPT7"|"LPT8"|"LPT9"){name.insert(0,'_');}
    base.join(name)
}
#[cfg(test)]
mod folder_tests{
    use super::*;
    #[test]fn groups_by_title_and_season(){
        let base=std::path::Path::new("Downloads");
        assert_eq!(download_folder(base,"Westworld","1",""),base.join("Westworld S01"));
        assert_eq!(download_folder(base,"Westworld","1","2"),base.join("Westworld S01E02"));
        assert_eq!(download_folder(base,"Interstellar","",""),base.join("Interstellar"));
        assert_eq!(download_folder(base,"../..","",""),base.join("_"));
        assert_eq!(download_folder(base,"CON","",""),base.join("_CON"));
    }
}
fn handle_archive(bytes: &[u8], folder: &std::path::Path, name: &str, extract: bool) -> Result<String,String> {
    use std::io::{Cursor,Write};
    if extract {return extract_subtitles(bytes,folder);}
    // Validate the archive structure without decompressing or altering the original bytes.
    zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e|format!("Invalid ZIP archive: {e}"))?;
    let stem=std::path::Path::new(name).file_stem().and_then(|s|s.to_str()).unwrap_or("subtitle");
    let stem:String=stem.chars().map(|c|if c.is_alphanumeric()||matches!(c,' '|'-'|'_'|'.'){c}else{'_'}).take(100).collect();
    let stem=stem.trim_matches(|c|c=='.'||c==' ');
    let stem=if stem.is_empty(){"subtitle"}else{stem};
    for n in 0..1000 {
        let filename=if n==0{format!("sub-{stem}.zip")}else{format!("sub-{stem}-{n}.zip")};
        let path=folder.join(&filename);
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path){
            Ok(mut file)=>{
                if let Err(e)=file.write_all(bytes){drop(file);let _=std::fs::remove_file(&path);return Err(e.to_string());}
                return Ok(format!("Saved original archive: {}",path.display()));
            }
            Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>continue,
            Err(e)=>return Err(e.to_string()),
        }
    }
    Err("Could not allocate a unique archive filename".into())
}
#[cfg(test)]
mod archive_tests {
    use super::*;
    use std::io::{Cursor,Write};
    #[test]
    fn original_archive_is_preserved_and_extraction_is_optional(){
        let folder=std::env::temp_dir().join(format!("subhunter-archive-test-{}",std::process::id()));
        let _=std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let mut writer=zip::ZipWriter::new(Cursor::new(Vec::new()));
        writer.start_file("sample.srt",zip::write::SimpleFileOptions::default()).unwrap();
        writer.write_all(b"1\n00:00:00,000 --> 00:00:01,000\nHello\n").unwrap();
        let bytes=writer.finish().unwrap().into_inner();
        handle_archive(&bytes,&folder,"sample.zip",false).unwrap();
        assert_eq!(std::fs::read(folder.join("sub-sample.zip")).unwrap(),bytes);
        handle_archive(&bytes,&folder,"sample.zip",false).unwrap();
        assert!(folder.join("sub-sample-1.zip").exists());
        assert!(!folder.join("sub-sample.srt").exists());
        handle_archive(&bytes,&folder,"sample.zip",true).unwrap();
        assert!(folder.join("sub-sample.srt").exists());
        std::fs::remove_dir_all(folder).unwrap();
    }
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

struct App {
    settings: bool, sidebar_collapsed: bool, compact_results: bool, dark: bool, styled: bool, searched: bool, result_filter: String,
    prefs: preferences::Preferences, saved_prefs: preferences::Preferences, settings_page: usize, page: usize, saved_key: String, saved_os_key: String,
    index: Option<std::path::PathBuf>, blob: Option<std::path::PathBuf>,
    key: String, os_key: String, title: String, lang: String, season: String, episode: String,
    result_title: String, result_season: String, result_episode: String,
    results: Vec<Subtitle>, pending: Option<Receiver<Event>>, status: String,
}
impl Default for App {
    fn default() -> Self {
        let prefs=preferences::load();
        let key=preferences::load_key("SubDL");
        let os_key=preferences::load_key("OpenSubtitles");
        Self {settings:false,sidebar_collapsed:false,compact_results:false,dark:prefs.theme!="Light",styled:false,searched:false,result_filter:String::new(),
            settings_page:0,page:0,saved_key:key.clone(),saved_os_key:os_key.clone(),
            index:prefs.index.clone(),blob:prefs.blob.clone(),lang:prefs.language.clone(),prefs:prefs.clone(),saved_prefs:prefs,
            key,os_key,title:String::new(),season:String::new(),episode:String::new(),
            result_title:String::new(),result_season:String::new(),result_episode:String::new(),results:vec![],pending:None,status:"Ready. Configure a local database or enable online providers.".into()}
    }
}
impl App {
    fn persist(&mut self){
        self.prefs.language=self.lang.clone();self.prefs.index=self.index.clone();self.prefs.blob=self.blob.clone();
        if self.prefs!=self.saved_prefs {
            match preferences::save(&self.prefs){Ok(())=>self.saved_prefs=self.prefs.clone(),Err(e)=>self.status=format!("Settings save failed: {e}")}
        }
    }
    fn persist_keys(&mut self){
        let mut errors=Vec::new();
        if self.key!=self.saved_key {match preferences::save_key("SubDL",self.key.trim()){Ok(())=>self.saved_key=self.key.clone(),Err(e)=>errors.push(e)}}
        if self.os_key!=self.saved_os_key {match preferences::save_key("OpenSubtitles",self.os_key.trim()){Ok(())=>self.saved_os_key=self.os_key.clone(),Err(e)=>errors.push(e)}}
        self.status=if errors.is_empty(){"Credentials saved locally.".into()}else{format!("Credential save failed: {}",errors.join("; "))};
    }
}
impl eframe::App for App {
    fn ui(&mut self, root: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx=&root.ctx().clone();
        let system_dark=ctx.system_theme().map(|t|t==egui::Theme::Dark).unwrap_or(true);
        let desired_dark=match self.prefs.theme.as_str(){"Light"=>false,"Dark"=>true,_=>system_dark};
        if self.dark!=desired_dark{self.dark=desired_dark;self.styled=false;}
        if let Some(rect)=ctx.input(|i|i.viewport().inner_rect){let size=[rect.width(),rect.height()];if size[0]>0.0&&size[1]>0.0{self.prefs.window_size=size;}}
        self.persist();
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
        if !self.styled {
            apply_theme(ctx,self.dark,self.prefs.compact);
            self.styled=true;
        }
        let theme=if self.dark {egui::Theme::Dark} else {egui::Theme::Light};
        root.set_style(ctx.style_of(theme));
        let busy=self.pending.is_some();
        let providers=usize::from(self.prefs.online&&!self.key.trim().is_empty())+usize::from(self.prefs.online&&!self.os_key.trim().is_empty())+usize::from(self.index.is_some());
        egui::Panel::top("navigation").frame(egui::Frame::default().fill(ctx.style_of(if self.dark {egui::Theme::Dark} else {egui::Theme::Light}).visuals.panel_fill).inner_margin(egui::Margin::symmetric(22,14))).show(root,|ui|{
            ui.horizontal(|ui|{
                ui.label(egui::RichText::new("SUB").strong().size(22.0).color(accent(self.dark)));
                ui.label(egui::RichText::new("Hunter").strong().size(22.0));
                ui.label(egui::RichText::new("RS").weak().size(12.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                    if ui.button(if self.settings {"Back to search"} else {"Settings"}).clicked(){if self.settings {self.persist_keys();} self.settings=!self.settings;}
                    if ui.button(if self.dark {"Light"} else {"Dark"}).clicked(){self.prefs.theme=if self.dark {"Light".into()}else{"Dark".into()};self.styled=false;}
                });
            });
        });
        egui::Panel::bottom("status").frame(egui::Frame::default().fill(ctx.style_of(if self.dark {egui::Theme::Dark} else {egui::Theme::Light}).visuals.panel_fill).inner_margin(egui::Margin::symmetric(22,10))).show(root, |ui|{
            ui.horizontal_wrapped(|ui|{
                if busy {ui.spinner();}
                ui.label(egui::RichText::new(&self.status).size(12.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{ui.label(egui::RichText::new(env!("CARGO_PKG_VERSION")).weak().size(12.0));});
            });
        });
        let sidebar_width=if self.sidebar_collapsed{56.0}else{166.0};
        egui::Panel::left("sidebar").resizable(false).default_size(sidebar_width).size_range(sidebar_width..=sidebar_width).frame(egui::Frame::default().fill(ctx.style_of(theme).visuals.panel_fill).inner_margin(egui::Margin::same(10))).show(root,|ui|{
            if icon_button(ui,"menu",None,false,38.0,"Toggle navigation").clicked(){self.sidebar_collapsed=!self.sidebar_collapsed;}
            ui.add_space(8.0);
            for (i,label,icon) in [(0,"Search","search"),(1,"Library","library"),(3,"Tools","tools"),(2,"Settings","settings")]{
                let selected=if self.settings {i==2}else{self.page==i};
                let label_text=if self.sidebar_collapsed{None}else{Some(label)};
                if icon_button(ui,icon,label_text,selected,ui.available_width(),label).clicked(){
                    if self.settings && i!=2 {self.persist_keys();}
                    self.settings=i==2;if i!=2{self.page=i;}
                }
            }
            ui.add_space(14.0);ui.separator();
            if !self.sidebar_collapsed{ui.label(if self.prefs.online {"Local + online"}else{"Local only"});}

        });
        egui::CentralPanel::default().frame(egui::Frame::default().fill(ctx.style_of(if self.dark {egui::Theme::Dark} else {egui::Theme::Light}).visuals.extreme_bg_color).inner_margin(egui::Margin::same(22))).show(root, |ui| {
            if self.settings {
                ui.heading("Settings");
                ui.horizontal_wrapped(|ui|{
                    for (i,name) in ["General","Appearance","Providers","Downloads","Offline library","Advanced","About"].iter().enumerate(){
                        if ui.selectable_label(self.settings_page==i,*name).clicked(){self.settings_page=i;}
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical().show(ui,|ui|{
                    ui.add_enabled_ui(!busy,|ui|{
                        surface(ui,|ui|{
                            match self.settings_page{
                                0=>{ui.heading("General");ui.checkbox(&mut self.prefs.online,"Enable online providers");ui.label("Online searches are opt-in. Local database access works offline.");ui.hyperlink_to("Check for updates","https://github.com/hocineND/SubHunter-RS/releases");}
                                1=>{ui.heading("Appearance");ui.horizontal(|ui|{for t in ["System","Light","Dark"]{if ui.selectable_value(&mut self.prefs.theme,t.into(),t).changed(){self.styled=false;}}});if ui.checkbox(&mut self.prefs.compact,"Compact controls").changed(){self.styled=false;}}
                                2=>{ui.heading("Providers");ui.checkbox(&mut self.prefs.online,"Enable online search");ui.label("SubDL API key");ui.add(egui::TextEdit::singleline(&mut self.key).password(true).hint_text("API key").desired_width(f32::INFINITY));ui.hyperlink_to("Get a SubDL key","https://subdl.com/panel/api");ui.label("OpenSubtitles API key");ui.add(egui::TextEdit::singleline(&mut self.os_key).password(true).hint_text("API key").desired_width(f32::INFINITY));ui.hyperlink_to("Get an OpenSubtitles key","https://www.opensubtitles.com/");if ui.button("Save credentials").clicked(){self.persist_keys();}ui.label("Windows Credential Manager; no plaintext keys in settings.json.");}
                                3=>{ui.heading("Downloads");ui.label("Archive handling");ui.radio_value(&mut self.prefs.extract_archives,true,"Extract subtitle files automatically");ui.radio_value(&mut self.prefs.extract_archives,false,"Keep original ZIP archive");ui.label("Already uncompressed subtitles are saved directly in either mode.");ui.separator();ui.label("Default destination (optional)");if ui.button("Choose folder").clicked(){if let Some(p)=rfd::FileDialog::new().pick_folder(){self.prefs.destination=Some(p);}}if ui.button("Ask every time").clicked(){self.prefs.destination=None;}ui.label(self.prefs.destination.as_ref().map(|p|p.display().to_string()).unwrap_or("Ask every time".into()));}
                                4=>{ui.heading("Offline library");database_picker(ui,"Search index",&mut self.index);database_picker(ui,"Archive database",&mut self.blob);ui.label("Read-only access. Select subtitles.db and opensubs.db.");}
                                5=>{ui.heading("Advanced");ui.label("Local data only. No telemetry or background service.");ui.label("Network timeout: 30 seconds. Archive safety limits enabled.");}
                                _=>{ui.heading("SubHunter RS");ui.label(format!("Version {}",env!("CARGO_PKG_VERSION")));ui.label("Native Rust • Fluent-egui • SQLite • GPL-3.0");ui.hyperlink_to("Source code","https://github.com/hocineND/SubHunter-RS");ui.hyperlink_to("Report an issue","https://github.com/hocineND/SubHunter-RS/issues");ui.hyperlink_to("Fluent-egui","https://github.com/laststudio/fluent-egui");}
                            }
                        });
                    });
                });
                return;
            }
            if self.page==3 {
                ui.heading("Subtitle tools");
                ui.label("The workspace for subtitle editing and processing.");
                surface(ui,|ui|{ui.label("Timing correction, encoding conversion and bilingual subtitles are planned for the next stage. No tools are installed yet.");});
                return;
            }
            if self.page==1 {
                ui.heading("Local library");
                surface(ui,|ui|{database_picker(ui,"Search index",&mut self.index);database_picker(ui,"Archive database",&mut self.blob);ui.label("Search your local library from Search. No network required.");});
                return;
            }
            ui.heading(egui::RichText::new("Find subtitles").size(30.0).strong());
            ui.label(egui::RichText::new("Movies and TV shows, all in one place.").weak());
            ui.add_space(18.0);
            surface(ui,|ui|{
                ui.label(egui::RichText::new("Movie or series").strong());
                let response=ui.add_sized([ui.available_width(),40.0],egui::TextEdit::singleline(&mut self.title).hint_text("Search by title…"));
                let enter=response.lost_focus() && ui.input(|i|i.key_pressed(egui::Key::Enter));
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui|{
                    egui::ComboBox::from_id_salt("language").selected_text(language_name(&self.lang)).width(130.0).show_ui(ui,|ui|{
                        for (code,name) in [("DE","German"),("EN","English"),("AR","Arabic"),("FR","French"),("ES","Spanish"),("IT","Italian"),("PT","Portuguese"),("PL","Polish")]{
                            ui.selectable_value(&mut self.lang,code.into(),name);
                        }
                    });
                    ui.label("Season");
                    ui.add(egui::TextEdit::singleline(&mut self.season).desired_width(42.0).hint_text("All"));
                    ui.label("Episode");
                    ui.add(egui::TextEdit::singleline(&mut self.episode).desired_width(42.0).hint_text("All"));
                });
                ui.add_space(10.0);
                let valid=providers>0 && !self.title.trim().is_empty() && [&self.season,&self.episode].iter().all(|v|v.is_empty()||v.parse::<u32>().is_ok());
                let search_button=egui::Button::new(egui::RichText::new("Search subtitles").strong().color(egui::Color32::WHITE)).fill(egui::Color32::from_rgb(35,104,220)).min_size(egui::vec2(ui.available_width(),38.0));
                if ui.add_enabled(valid&&!busy,search_button).clicked() || (enter&&valid&&!busy){
                    let (tx,rx)=mpsc::channel();
                    let (k,o,t,l,s,e)=(if self.prefs.online {self.key.clone()}else{String::new()},if self.prefs.online{self.os_key.clone()}else{String::new()},self.title.clone(),self.lang.clone(),self.season.clone(),self.episode.clone());
                    let index=self.index.clone();
                    self.result_title=t.trim().to_owned();self.result_season=s.clone();self.result_episode=e.clone();
                    self.results.clear();self.result_filter.clear();self.pending=Some(rx);self.searched=true;self.status="Searching…".into();
                    std::thread::spawn(move||{let _=tx.send(Event::Search(search_all(k.trim(),o.trim(),index,t.trim(),&l,&s,&e)));});
                }
                ui.add_space(7.0);
                ui.horizontal_wrapped(|ui|{
                    ui.label(egui::RichText::new(format!("{providers} configured provider(s)")).weak().size(12.0));
                    if ui.link("Configure providers").clicked(){self.settings_page=2;self.settings=true;}
                    if providers>0 {
                        if self.prefs.online&&!self.key.trim().is_empty(){ui.label(egui::RichText::new("SubDL").color(accent(self.dark)));}
                        if self.prefs.online&&!self.os_key.trim().is_empty(){ui.label(egui::RichText::new("OpenSubtitles").color(accent(self.dark)));}
                        if self.index.is_some(){ui.label(egui::RichText::new("Offline").color(accent(self.dark)));}
                    }
                });
            });
            ui.add_space(18.0);
            ui.horizontal_wrapped(|ui|{
                ui.heading("Results");
                ui.label(egui::RichText::new(format!("{}",self.results.len())).weak());
                if icon_button(ui,"list",None,self.compact_results,32.0,"Compact results").clicked(){self.compact_results=true;}
                if icon_button(ui,"cards",None,!self.compact_results,32.0,"Card results").clicked(){self.compact_results=false;}
                if !self.results.is_empty(){ui.add(egui::TextEdit::singleline(&mut self.result_filter).hint_text("Filter results…").desired_width(180.0));}
            });
            ui.add_space(6.0);
            if self.results.is_empty(){
                surface(ui,|ui|{
                    ui.vertical_centered(|ui|{
                        ui.add_space(22.0);
                        ui.heading(if busy {"Searching providers…"} else if self.searched {"No results to display"} else {"Your subtitles will appear here"});
                        ui.label(egui::RichText::new(if self.searched {"Check the status below or try another search."} else {"Enter a title and select a language to begin."}).weak());
                        ui.add_space(22.0);
                    });
                });
                return;
            }
            let filter=self.result_filter.to_lowercase();
            let mut selected=None;
            egui::ScrollArea::vertical().auto_shrink([false,false]).show(ui,|ui|{
                for sub in &self.results {
                    let provider=if sub.offline_id.is_some(){"Offline"}else if sub.os_id.is_some(){"OpenSubtitles"}else{"SubDL"};
                    let label=if sub.release_name.is_empty(){&sub.name}else{&sub.release_name};
                    if !filter.is_empty() && !format!("{label} {} {provider}",sub.name).to_lowercase().contains(&filter){continue;}
                    let result_frame=egui::Frame::default().fill(ui.visuals().panel_fill).stroke(ui.visuals().widgets.noninteractive.bg_stroke).corner_radius(8).inner_margin(egui::Margin::same(if self.compact_results{6}else{14}));
                    result_frame.show(ui,|ui|{
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui|{
                            let width=(ui.available_width()-52.0).max(80.0);
                            ui.allocate_ui_with_layout(egui::vec2(width,0.0),egui::Layout::top_down(egui::Align::Min),|ui|{
                                ui.label(egui::RichText::new(provider).color(accent(self.dark)).size(12.0).strong());
                                ui.label(egui::RichText::new(label).size(15.0));
                                if !self.compact_results&&!sub.name.is_empty()&&sub.name!=*label {ui.label(egui::RichText::new(&sub.name).weak().size(12.0));}
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                                let ready=!busy&&if sub.offline_id.is_some(){self.blob.is_some()}else{self.prefs.online};
                                ui.add_enabled_ui(ready,|ui|{if icon_button(ui,"download",None,false,38.0,"Download subtitle").clicked(){selected=Some(sub.clone());}});
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
            if let Some(sub)=selected{
                if let Some(path)=self.prefs.destination.clone().or_else(||rfd::FileDialog::new().pick_folder()){
                    let (tx,rx)=mpsc::channel();self.pending=Some(rx);self.status="Downloading…".into();
                    let key=self.os_key.clone();let blob=self.blob.clone();let extract_archives=self.prefs.extract_archives;
                    let folder=download_folder(&path,&self.result_title,&self.result_season,&self.result_episode);
                    std::thread::spawn(move||{let result=std::fs::create_dir_all(&folder).map_err(|e|format!("Cannot create subtitle folder: {e}")).and_then(|_|download(sub,folder,key.trim(),blob,extract_archives));let _=tx.send(Event::Download(result));});
                }
            }
        });
    }
}
// Small native vector icons: no icon font, image loader or additional runtime.
fn icon_button(ui:&mut egui::Ui,icon:&str,label:Option<&str>,selected:bool,width:f32,tooltip:&str)->egui::Response{
    let (rect,response)=ui.allocate_exact_size(egui::vec2(width.max(30.0),34.0),egui::Sense::click());
    let visuals=ui.visuals();
    let fill=if selected{visuals.selection.bg_fill}else if response.hovered(){visuals.widgets.hovered.bg_fill}else{egui::Color32::TRANSPARENT};
    let painter=ui.painter();
    painter.rect_filled(rect,6,fill);
    let color=if selected{visuals.selection.stroke.color}else{visuals.text_color()};
    let center=egui::pos2(if label.is_some(){rect.left()+17.0}else{rect.center().x},rect.center().y);
    let stroke=egui::Stroke::new(1.6,color);
    let p=|x:f32,y:f32|center+egui::vec2(x,y);
    let line=|x:f32,y:f32,a:f32,b:f32|{painter.line_segment([p(x,y),p(a,b)],stroke);};
    match icon{
        "menu"=>{for y in [-5.0,0.0,5.0]{line(-7.0,y,7.0,y);}},
        "search"=>{painter.circle_stroke(p(-2.0,-2.0),5.0,stroke);line(2.0,2.0,7.0,7.0);},
        "library"=>{for x in [-6.0,-1.0,4.0]{line(x,-7.0,x,7.0);}line(-8.0,7.0,8.0,7.0);},
        "tools"=>{line(-6.0,6.0,4.0,-4.0);line(-3.0,7.0,6.0,-2.0);line(4.0,-4.0,1.0,-7.0);line(6.0,-2.0,8.0,-5.0);},
        "settings"=>{painter.circle_stroke(center,5.5,stroke);painter.circle_stroke(center,2.0,stroke);for i in 0..8{let a=i as f32*std::f32::consts::FRAC_PI_4;line(a.cos()*5.5,a.sin()*5.5,a.cos()*8.0,a.sin()*8.0);}},
        "download"=>{line(0.0,-7.0,0.0,3.0);line(-4.0,-1.0,0.0,3.0);line(4.0,-1.0,0.0,3.0);line(-7.0,4.0,-7.0,7.0);line(-7.0,7.0,7.0,7.0);line(7.0,7.0,7.0,4.0);},
        "list"=>{for y in [-5.0,0.0,5.0]{painter.circle_filled(p(-6.0,y),1.0,color);line(-2.0,y,7.0,y);}},
        "cards"=>{for y in [-6.0,1.0]{for x in [-6.0,1.0]{let r=egui::Rect::from_min_size(p(x,y),egui::vec2(5.0,5.0));painter.rect_stroke(r,1,stroke,egui::StrokeKind::Inside);}}},
        _=>{}
    }
    if let Some(label)=label{painter.text(egui::pos2(rect.left()+34.0,rect.center().y),egui::Align2::LEFT_CENTER,label,egui::FontId::proportional(14.0),color);}
    response.on_hover_text(tooltip)
}
fn accent(dark:bool)->egui::Color32{if dark{egui::Color32::from_rgb(130,180,255)}else{egui::Color32::from_rgb(30,90,190)}}
fn apply_theme(ctx:&egui::Context,dark:bool,compact:bool){
    use fluent_egui::winui::{self,FluentTheme,ThemeConfig};
    winui::apply_theme(ctx,ThemeConfig::new(if dark{FluentTheme::Dark}else{FluentTheme::Light}).with_animations(false));
    let theme=if dark {egui::Theme::Dark} else {egui::Theme::Light};
    let mut style=(*ctx.style_of(theme)).clone();
    // Fluent provides widget styling; enforce opaque, consistent application surfaces.
    style.visuals.dark_mode=dark;
    style.visuals.panel_fill=if dark {egui::Color32::from_rgb(32,32,32)} else {egui::Color32::WHITE};
    style.visuals.extreme_bg_color=if dark {egui::Color32::from_rgb(25,25,25)} else {egui::Color32::from_rgb(250,250,250)};
    style.visuals.window_fill=style.visuals.panel_fill;
    style.visuals.override_text_color=Some(if dark {egui::Color32::from_rgb(240,240,240)} else {egui::Color32::from_rgb(27,27,27)});
    ctx.set_theme(theme);
    style.spacing.interact_size.y=if compact{26.0}else{34.0};
    style.spacing.item_spacing=egui::vec2(8.0,if compact{4.0}else{8.0});
    ctx.set_style_of(theme,style);
}
fn surface(ui:&mut egui::Ui,add:impl FnOnce(&mut egui::Ui)){
    let fill=ui.visuals().panel_fill;
    let stroke=ui.visuals().widgets.noninteractive.bg_stroke;
    egui::Frame::default().fill(fill).stroke(stroke).corner_radius(10).inner_margin(egui::Margin::same(14)).show(ui,|ui|{
        ui.set_min_width(ui.available_width());add(ui);
    });
}
fn database_picker(ui:&mut egui::Ui,label:&str,path:&mut Option<std::path::PathBuf>){
    ui.label(egui::RichText::new(label).strong());
    ui.horizontal_wrapped(|ui|{
        if ui.button("Browse…").clicked(){
            if let Some(p)=rfd::FileDialog::new().add_filter("SQLite database",&["db","sqlite","sqlite3"]).pick_file(){*path=Some(p);}
        }
        if ui.button("Clear").clicked(){*path=None;}
        ui.label(path.as_ref().map(|p|p.display().to_string()).unwrap_or("Not selected".into()));
    });
}
fn language_name(code:&str)->&str{match code{"DE"=>"German","EN"=>"English","AR"=>"Arabic","FR"=>"French","ES"=>"Spanish","IT"=>"Italian","PT"=>"Portuguese","PL"=>"Polish",_=>code}}
impl Drop for App {fn drop(&mut self){self.persist();self.persist_keys();}}
fn main()->eframe::Result<()>{
    let prefs=preferences::load();
    let size=[prefs.window_size[0].clamp(420.0,3000.0),prefs.window_size[1].clamp(460.0,2000.0)];
    let options=eframe::NativeOptions{viewport:egui::ViewportBuilder::default().with_inner_size(size).with_min_inner_size([420.0,460.0]),..Default::default()};
    eframe::run_native("SubHunter RS",options,Box::new(|_|Ok(Box::new(App::default()))))
}
