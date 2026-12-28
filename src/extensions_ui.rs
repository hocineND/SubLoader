use eframe::egui;
use std::sync::mpsc::{self,Receiver};
use crate::{extension_registry::{self,Inventory},theme::surface};
#[derive(Default)]
pub(crate) struct Extensions{
    browser_status:String,
    inventory:Option<Inventory>,pending:Option<Receiver<Result<Inventory,String>>>,status:String,
    approval:Option<String>,test:Option<Receiver<Result<(),String>>>,cancel:Option<crate::extension_worker::Cancel>,test_status:String,
    package:Option<std::path::PathBuf>,checksum:String,package_job:Option<Receiver<Result<String,String>>>,package_status:String,remove_confirm:Option<String>,
    url:String,download_cancel:Option<crate::extension_worker::Cancel>,download_progress:std::sync::Arc<std::sync::atomic::AtomicU64>,
}
impl Extensions{
    pub(crate) fn busy(&self)->bool {
        self.pending.is_some() || self.test.is_some() || self.package_job.is_some()
    }
    fn refresh(&mut self,ctx:&egui::Context){
        let (tx,rx)=mpsc::channel();self.pending=Some(rx);self.status="Scanning local extensions…".into();
        let ctx=ctx.clone();std::thread::spawn(move||{
            let result=extension_registry::root().and_then(|p|extension_registry::discover(&p));
            let _=tx.send(result);ctx.request_repaint();
        });
    }
    fn start_test(&mut self,id:String,ctx:&egui::Context){
        let (tx,rx)=mpsc::channel();
        let cancel=std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.cancel=Some(cancel.clone());self.test=Some(rx);self.test_status="Testing worker protocol…".into();
        let ctx=ctx.clone();std::thread::spawn(move||{let _=tx.send(crate::extension_worker::handshake(&id,cancel));ctx.request_repaint();});
    }
    pub(crate) fn show(&mut self,ui:&mut egui::Ui){
        if let Some(rx)=&self.package_job{match rx.try_recv(){
            Ok(result)=>{self.package_job=None;self.download_cancel=None;self.package_status=result.unwrap_or_else(|e|e);self.refresh(ui.ctx());}
            Err(mpsc::TryRecvError::Disconnected)=>{self.package_job=None;self.download_cancel=None;self.package_status="Package task stopped".into();}
            Err(mpsc::TryRecvError::Empty)=>ui.ctx().request_repaint_after(std::time::Duration::from_millis(100)),
        }}
        if let Some(rx)=&self.test{match rx.try_recv(){
            Ok(result)=>{self.test=None;self.cancel=None;self.test_status=match result{Ok(())=>"Protocol handshake passed; worker stopped.".into(),Err(e)=>e};}
            Err(mpsc::TryRecvError::Disconnected)=>{self.test=None;self.cancel=None;self.test_status="Test stopped".into();}
            Err(mpsc::TryRecvError::Empty)=>{ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));}
        }}
        if let Some(rx)=&self.pending{match rx.try_recv(){
            Ok(result)=>{self.pending=None;match result{
                Ok(inv)=>{self.status=format!("{} discovered · {} rejected",inv.entries.len(),inv.rejected.len());self.inventory=Some(inv);}
                Err(e)=>{self.inventory=None;self.status=e;}
            }}
            Err(mpsc::TryRecvError::Disconnected)=>{self.pending=None;self.status="Scan stopped".into();}
            Err(mpsc::TryRecvError::Empty)=>{ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));}
        }}
        crate::theme::page_heading(ui,"Extensions");
        surface(ui,|ui|{
            ui.strong("Browser subtitles · Edge and Chrome");
            ui.label("Play one or two local SRT or WebVTT files on a video. The page can read the captions you add.");
            if ui.button("Save browser extension ZIP…").clicked(){
                if let Some(path)=rfd::FileDialog::new().set_file_name("SubLoader-Browser.zip").add_filter("ZIP",&["zip"]).save_file(){
                    self.browser_status=match crate::browser::save(&path){
                        Ok(())=>"Saved. Extract the ZIP and use Load unpacked in your browser.".into(),
                        Err(e)=>format!("Could not save browser extension. {e}"),
                    };
                }
            }
            ui.collapsing("How to install",|ui|{
                ui.label("Extract to a permanent folder. Visit edge://extensions or chrome://extensions, enable Developer mode, then choose Load unpacked and select that folder.");
                ui.label("Open a video and choose SubLoader from the browser toolbar. This ZIP is for your browser only.");
            });
            crate::theme::task_status(ui,&self.browser_status);
        });
        ui.heading("Translation workers");
        ui.label("Discovery never starts a worker.");
        surface(ui,|ui|{
            ui.strong("Extension directory");
            match extension_registry::root(){Ok(p)=>{ui.label(p.display().to_string());}Err(e)=>{ui.label(e);}}
            if ui.add_enabled(self.pending.is_none(),egui::Button::new("Scan local extensions")).clicked(){self.refresh(ui.ctx());}
            if self.pending.is_some(){ui.spinner();}
            crate::theme::task_status(ui,&self.status);
        });
        surface(ui,|ui|{
            ui.strong("Install local extension package");
            ui.label("Use a trusted ZIP containing manifest.json, worker.exe and optional model files. Verify its SHA-256 from the publisher separately.");
            ui.add_enabled_ui(self.package_job.is_none()&&self.test.is_none(),|ui|{
                if ui.button("Select ZIP…").clicked(){self.package=rfd::FileDialog::new().add_filter("Extension ZIP",&["zip"]).pick_file();}
                if let Some(path)=&self.package{ui.label(path.display().to_string());}
                crate::theme::text_field(ui,&mut self.checksum,"Expected SHA-256 (64 hexadecimal digits)");
                if ui.add_enabled(self.package.is_some()&&self.checksum.len()==64,egui::Button::new("Verify and install")).clicked(){
                    let path=self.package.clone().unwrap();let sum=self.checksum.clone();let (tx,rx)=mpsc::channel();self.package_job=Some(rx);
                    self.package_status="Verifying and importing…".into();let ctx=ui.ctx().clone();
                    std::thread::spawn(move||{let _=tx.send(crate::extension_packages::install(&path,&sum).map(|id|format!("Installed {id}")));ctx.request_repaint();});
                }
            });crate::theme::task_status(ui,&self.package_status);
        });
        surface(ui,|ui|{
            ui.strong("Download extension package");
            ui.label("Enter a trusted publisher's HTTPS ZIP link and independently verified SHA-256. No official engine package is published yet.");
            ui.add_enabled_ui(self.package_job.is_none()&&self.test.is_none(),|ui|{
                crate::theme::text_field(ui,&mut self.url,"https://…/extension.zip");
                crate::theme::text_field(ui,&mut self.checksum,"Expected SHA-256");
                if ui.add_enabled(self.url.starts_with("https://")&&self.checksum.len()==64,egui::Button::new("Download and verify")).clicked(){
                    let url=self.url.clone();let sum=self.checksum.clone();let cancel=std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                    self.download_cancel=Some(cancel.clone());let progress=self.download_progress.clone();progress.store(0,std::sync::atomic::Ordering::Release);
                    let (tx,rx)=mpsc::channel();self.package_job=Some(rx);self.package_status="Downloading and verifying…".into();let ctx=ui.ctx().clone();
                    std::thread::spawn(move||{let _=tx.send(crate::extension_packages::download_install(&url,&sum,cancel,progress).map(|id|format!("Installed {id}")));ctx.request_repaint();});
                }
            });
            if let Some(cancel)=&self.download_cancel{
                crate::theme::task_progress(ui,&format!("{:.1} MiB downloaded",self.download_progress.load(std::sync::atomic::Ordering::Acquire) as f64/1048576.0),cancel);
            }
        });
        let mut remove=None;
        let mut requested=None;
        ui.scope(|ui|{
            if let Some(inv)=&self.inventory{
                if inv.entries.is_empty(){ui.label("No compatible extensions discovered.");}
                for entry in &inv.entries{surface(ui,|ui|{
                    ui.strong(&entry.manifest.name);ui.label(format!("{} · protocol {}",entry.manifest.id,entry.manifest.protocol_version));
                    ui.label(format!("Worker: {}",entry.executable.display()));
                    ui.label("Translation capability · Discovered, not verified or running");
                    if ui.add_enabled(self.test.is_none()&&self.package_job.is_none(),egui::Button::new("Test worker…")).clicked(){requested=Some(entry.manifest.id.clone());}
                    if ui.add_enabled(self.test.is_none()&&self.package_job.is_none(),egui::Button::new("Remove…")).clicked(){remove=Some(entry.manifest.id.clone());}
                });}
                for rejected in &inv.rejected{ui.label(egui::RichText::new(rejected).color(ui.visuals().warn_fg_color));}
            }
            surface(ui,|ui|{ui.strong("Offline translation");ui.label("Local package import and protocol testing are available. Model files may be included in a trusted worker package. No official engine package is published yet.");});
        });
        if let Some(id)=remove{self.remove_confirm=Some(id);}
        if let Some(id)=self.remove_confirm.clone(){surface(ui,|ui|{
            ui.label(format!("Remove {id} from active extensions? Files will be moved to removed-extensions."));
            if ui.button("Keep").clicked(){self.remove_confirm=None;}
            if ui.add_enabled(self.package_job.is_none()&&self.test.is_none(),egui::Button::new("Remove extension")).clicked(){
                self.remove_confirm=None;self.package_status=crate::extension_packages::remove(&id).unwrap_or_else(|e|e);self.refresh(ui.ctx());
            }
        });}
        if let Some(id)=requested{self.approval=Some(id);}
        if let Some(id)=self.approval.clone(){
            surface(ui,|ui|{
                ui.strong(format!("Run worker for {id}?"));
                ui.label("Only run code you trust. This executable has your user permissions. It is not sandboxed. The test sends only a protocol handshake.");
                ui.horizontal(|ui|{
                    if ui.button("Cancel").clicked(){self.approval=None;}
                    if ui.add_enabled(self.test.is_none(),egui::Button::new("Run trusted worker test")).clicked(){self.approval=None;self.start_test(id,ui.ctx());}
                });
            });
        }
        if let Some(cancel)=&self.cancel{crate::theme::task_progress(ui,"Testing worker protocol…",cancel);}
        crate::theme::task_status(ui,&self.test_status);
    }
}
impl Drop for Extensions{fn drop(&mut self){if let Some(c)=&self.download_cancel{c.store(true,std::sync::atomic::Ordering::Release);}if let Some(c)=&self.cancel{c.store(true,std::sync::atomic::Ordering::Release);}}}
