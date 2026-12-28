//! Guided, read-only database detection. Never creates or modifies a database.
use eframe::egui;
use std::{path::{Path,PathBuf},sync::mpsc::{self,Receiver}};
use crate::theme::{surface,database_picker};
#[derive(Default)]
pub(crate) struct Library{
    job:Option<Receiver<Result<Found,String>>>,found:Option<Found>,status:String,
    url:String,checksum:String,download_index:bool,download:Option<Receiver<Result<(PathBuf,bool),String>>>,cancel:Option<crate::extension_worker::Cancel>,progress:std::sync::Arc<std::sync::atomic::AtomicU64>,
}
#[derive(Default)]
struct Found{index:Vec<PathBuf>,archive:Vec<PathBuf>}
fn scan(folder:&Path)->Result<Found,String>{
    let mut found=Found::default();
    for entry in std::fs::read_dir(folder).map_err(|e|e.to_string())?.take(256){
        let Ok(entry)=entry else{continue};
        let path=entry.path();
        if crate::extension_registry::ordinary(&path,false).is_err(){continue;}
        if !path.extension().and_then(|e|e.to_str()).is_some_and(|e|["db","sqlite","sqlite3"].iter().any(|x|e.eq_ignore_ascii_case(x))){continue;}
        let Ok((index,archive))=crate::offline::inspect_database(&path)else{continue;};
        if index{found.index.push(path.clone());}if archive{found.archive.push(path);}
    }
    found.index.sort();found.archive.sort();Ok(found)
}
impl Library{
    pub(crate) fn busy(&self)->bool { self.job.is_some() || self.download.is_some() }
    pub(crate) fn show(&mut self,ui:&mut egui::Ui,index:&mut Option<PathBuf>,blob:&mut Option<PathBuf>,busy:bool){
        if let Some(rx)=&self.job{match rx.try_recv(){
            Ok(result)=>{self.job=None;match result{Ok(found)=>{self.status=format!("{} compatible search indexes · {} archive databases",found.index.len(),found.archive.len());self.found=Some(found);}Err(e)=>self.status=e}}
            Err(mpsc::TryRecvError::Disconnected)=>{self.job=None;self.status="Detection stopped".into();}
            Err(mpsc::TryRecvError::Empty)=>ui.ctx().request_repaint_after(std::time::Duration::from_millis(100)),
        }}
        if let Some(rx)=&self.download{match rx.try_recv(){
            Ok(result)=>{self.download=None;self.cancel=None;match result{
                Ok((path,is_index))=>{self.status=format!("Verified and saved: {}",path.display());self.found.get_or_insert_with(Found::default);if is_index{self.found.as_mut().unwrap().index.push(path);}else{self.found.as_mut().unwrap().archive.push(path);}}
                Err(e)=>self.status=e,
            }}
            Err(mpsc::TryRecvError::Disconnected)=>{self.download=None;self.cancel=None;self.status="Download stopped".into();}
            Err(mpsc::TryRecvError::Empty)=>ui.ctx().request_repaint_after(std::time::Duration::from_millis(100)),
        }}
        crate::theme::page_heading(ui,"Local library");
        surface(ui,|ui|{
            ui.strong("Get the offline library");
            ui.hyperlink_to("Database and index setup instructions","https://github.com/Lowitle/opensubs-db-search");
            ui.label("Download the archive and prepare a compatible FTS5 index using the upstream instructions. Then detect or select the files.");
        });
        surface(ui,|ui|{
            ui.strong("Download a compatible SQLite database");
            ui.label("Use a trusted direct SQLite file URL and SHA-256 from the publisher. A raw dump or torrent is not a compatible index. Downloads may be very large.");
            ui.add_enabled_ui(self.download.is_none()&&self.job.is_none()&&!busy,|ui|{
                ui.horizontal_wrapped(|ui|{
                    ui.selectable_value(&mut self.download_index,true,"Search index");
                    ui.selectable_value(&mut self.download_index,false,"Archive database");
                });
                crate::theme::text_field(ui,&mut self.url,"HTTPS file URL");
                crate::theme::text_field(ui,&mut self.checksum,"Expected SHA-256");
                if ui.add_enabled(self.url.starts_with("https://")&&self.checksum.len()==64,egui::Button::new("Download and verify…")).clicked(){
                    let name=if self.download_index{"subtitles-index.sqlite"}else{"subtitles-archive.sqlite"};
                    if let Some(target)=rfd::FileDialog::new().set_file_name(name).save_file(){
                        let url=self.url.clone();let sum=self.checksum.clone();let is_index=self.download_index;
                        let cancel=std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));self.cancel=Some(cancel.clone());
                        let progress=self.progress.clone();progress.store(0,std::sync::atomic::Ordering::Release);
                        let (tx,rx)=mpsc::channel();self.download=Some(rx);self.status="Downloading database…".into();let ctx=ui.ctx().clone();
                        std::thread::spawn(move||{let _=tx.send(crate::database_download::fetch(&url,&sum,&target,is_index,cancel,progress).map(|p|(p,is_index)));ctx.request_repaint();});
                    }
                }
            });
            if let Some(cancel)=&self.cancel{
                crate::theme::task_progress(ui,&format!("{:.2} GiB downloaded",self.progress.load(std::sync::atomic::Ordering::Acquire) as f64/1073741824.0),cancel);
            }
        });
        surface(ui,|ui|{
            ui.strong("Detect existing files");
            if ui.add_enabled(self.job.is_none()&&self.download.is_none()&&!busy,egui::Button::new("Scan database folder…")).clicked(){
                if let Some(folder)=rfd::FileDialog::new().pick_folder(){
                    self.found=None;self.status="Inspecting database schemas…".into();
                    let (tx,rx)=mpsc::channel();self.job=Some(rx);let ctx=ui.ctx().clone();
                    std::thread::spawn(move||{let _=tx.send(scan(&folder));ctx.request_repaint();});
                }
            }
            crate::theme::task_status(ui,&self.status);
            if let Some(found)=&self.found{
                ui.add_enabled_ui(!busy,|ui|{
                    for path in &found.index{if ui.button(format!("Use index: {}",path.display())).clicked(){*index=Some(path.clone());}}
                    for path in &found.archive{if ui.button(format!("Use archive: {}",path.display())).clicked(){*blob=Some(path.clone());}}
                });
            }
        });
        surface(ui,|ui|{
            ui.add_enabled_ui(!busy,|ui|{database_picker(ui,"Search index",index);database_picker(ui,"Archive database",blob);});
            ui.label("Search your local library from Search. No network required.");
        });
    }
}

impl Drop for Library{fn drop(&mut self){if let Some(c)=&self.cancel{c.store(true,std::sync::atomic::Ordering::Release);}}}
