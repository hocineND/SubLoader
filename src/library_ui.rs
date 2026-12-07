//! Guided, read-only database detection. Never creates or modifies a database.
use eframe::egui;
use std::{path::{Path,PathBuf},sync::mpsc::{self,Receiver}};
use crate::theme::{surface,database_picker};
#[derive(Default)]
pub(crate) struct Library{
    job:Option<Receiver<Result<Found,String>>>,found:Option<Found>,status:String,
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
    pub(crate) fn show(&mut self,ui:&mut egui::Ui,index:&mut Option<PathBuf>,blob:&mut Option<PathBuf>,busy:bool){
        if let Some(rx)=&self.job{match rx.try_recv(){
            Ok(result)=>{self.job=None;match result{Ok(found)=>{self.status=format!("{} compatible search indexes · {} archive databases",found.index.len(),found.archive.len());self.found=Some(found);}Err(e)=>self.status=e}}
            Err(mpsc::TryRecvError::Disconnected)=>{self.job=None;self.status="Detection stopped".into();}
            Err(mpsc::TryRecvError::Empty)=>ui.ctx().request_repaint_after(std::time::Duration::from_millis(100)),
        }}
        ui.heading("Local library");
        surface(ui,|ui|{
            ui.strong("Get the offline library");
            ui.hyperlink_to("Database and index setup instructions","https://github.com/Lowitle/opensubs-db-search");
            ui.label("Download the archive and prepare a compatible FTS5 index using the upstream instructions. Then detect or select the files.");
        });
        surface(ui,|ui|{
            ui.strong("Detect existing files");
            if ui.add_enabled(self.job.is_none()&&!busy,egui::Button::new("Scan database folder…")).clicked(){
                if let Some(folder)=rfd::FileDialog::new().pick_folder(){
                    self.found=None;self.status="Inspecting database schemas…".into();
                    let (tx,rx)=mpsc::channel();self.job=Some(rx);let ctx=ui.ctx().clone();
                    std::thread::spawn(move||{let _=tx.send(scan(&folder));ctx.request_repaint();});
                }
            }
            ui.label(&self.status);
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
