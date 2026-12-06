#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
use eframe::egui;
use reqwest::blocking::Client;
use serde::Deserialize;
use std::{sync::mpsc::{self, Receiver}, time::Duration};

#[derive(Clone, Deserialize)]
struct Subtitle {
    release_name: String,
    #[serde(default)]
    name: String,
    url: String,
}
#[derive(Deserialize)]
struct SearchResponse {
    status: bool,
    #[serde(default)]
    subtitles: Vec<Subtitle>,
}
enum Event { Search(Result<Vec<Subtitle>, String>), Download(Result<String, String>) }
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
fn download(sub: Subtitle, path: std::path::PathBuf) -> Result<String, String> {
    use std::io::Read;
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
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(format!("Saved {}", path.display()))
}
struct App {
    key: String, title: String, lang: String, season: String, episode: String,
    results: Vec<Subtitle>, pending: Option<Receiver<Event>>, status: String,
}
impl Default for App {
    fn default() -> Self { Self { key: String::new(), title: String::new(), lang: "DE".into(),
        season: String::new(), episode: String::new(), results: vec![], pending: None,
        status: "Enter a SubDL API key and a title.".into() } }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(event) => {
                    self.pending = None;
                    match event {
                        Event::Search(Ok(v)) => { self.status = format!("{} results", v.len()); self.results = v; }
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
            ui.hyperlink_to("Get an API key", "https://subdl.com/");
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
            let valid = !self.key.trim().is_empty() && !self.title.trim().is_empty() &&
                [&self.season, &self.episode].iter().all(|v| v.is_empty() || v.parse::<u32>().is_ok());
            if ui.add_enabled(valid && self.pending.is_none(), egui::Button::new("Search subtitles")).clicked() {
                let (tx, rx) = mpsc::channel();
                let (k,t,l,s,e) = (self.key.clone(),self.title.clone(),self.lang.clone(),self.season.clone(),self.episode.clone());
                self.results.clear(); self.pending = Some(rx); self.status = "Searching...".into();
                std::thread::spawn(move || { let _ = tx.send(Event::Search(search(k.trim(),t.trim(),&l,&s,&e))); });
            }
            ui.label(&self.status);
            ui.separator();
            let mut selected = None;
            egui::ScrollArea::vertical().show(ui, |ui| {
                for sub in &self.results {
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(self.pending.is_none(), egui::Button::new("Save ZIP")).clicked() { selected = Some(sub.clone()); }
                        ui.label(if sub.release_name.is_empty() { &sub.name } else { &sub.release_name });
                    });
                    ui.separator();
                }
            });
            if let Some(sub) = selected {
                if let Some(path) = rfd::FileDialog::new().set_file_name("subtitle.zip").add_filter("ZIP archive", &["zip"]).save_file() {
                    let (tx,rx) = mpsc::channel(); self.pending = Some(rx); self.status = "Downloading...".into();
                    std::thread::spawn(move || { let _ = tx.send(Event::Download(download(sub,path))); });
                }
            }
        });
    }
}
fn main() -> eframe::Result<()> {
    eframe::run_native("SubHunter RS", eframe::NativeOptions::default(), Box::new(|_| Ok(Box::new(App::default()))))
}
