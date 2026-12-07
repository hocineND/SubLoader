use eframe::egui;
use std::sync::mpsc::{self,Receiver};
use crate::{extension_registry::{self,Inventory},theme::surface};
#[derive(Default)]
pub(crate) struct Extensions{
    inventory:Option<Inventory>,pending:Option<Receiver<Result<Inventory,String>>>,status:String,
}
impl Extensions{
    fn refresh(&mut self,ctx:&egui::Context){
        let (tx,rx)=mpsc::channel();self.pending=Some(rx);self.status="Scanning local extensions…".into();
        let ctx=ctx.clone();std::thread::spawn(move||{
            let result=extension_registry::root().and_then(|p|extension_registry::discover(&p));
            let _=tx.send(result);ctx.request_repaint();
        });
    }
    pub(crate) fn show(&mut self,ui:&mut egui::Ui){
        if let Some(rx)=&self.pending{match rx.try_recv(){
            Ok(result)=>{self.pending=None;match result{
                Ok(inv)=>{self.status=format!("{} discovered · {} rejected",inv.entries.len(),inv.rejected.len());self.inventory=Some(inv);}
                Err(e)=>{self.inventory=None;self.status=e;}
            }}
            Err(mpsc::TryRecvError::Disconnected)=>{self.pending=None;self.status="Scan stopped".into();}
            Err(mpsc::TryRecvError::Empty)=>{ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));}
        }}
        ui.heading("Extensions");
        ui.label("Optional local processing components. Discovery never starts a worker.");
        surface(ui,|ui|{
            ui.strong("Extension directory");
            match extension_registry::root(){Ok(p)=>{ui.label(p.display().to_string());}Err(e)=>{ui.label(e);}}
            if ui.add_enabled(self.pending.is_none(),egui::Button::new("Scan local extensions")).clicked(){self.refresh(ui.ctx());}
            if self.pending.is_some(){ui.spinner();}
            ui.label(&self.status);
        });
        egui::ScrollArea::vertical().show(ui,|ui|{
            if let Some(inv)=&self.inventory{
                if inv.entries.is_empty(){ui.label("No compatible extensions discovered.");}
                for entry in &inv.entries{surface(ui,|ui|{
                    ui.strong(&entry.manifest.name);ui.label(format!("{} · protocol {}",entry.manifest.id,entry.manifest.protocol_version));
                    ui.label(format!("Worker: {}",entry.executable.display()));
                    ui.label("Translation capability · Discovered, not verified or running");
                });}
                for rejected in &inv.rejected{ui.label(egui::RichText::new(rejected).color(ui.visuals().warn_fg_color));}
            }
            surface(ui,|ui|{ui.strong("Offline translation");ui.label("Worker execution, trusted package installation and model downloads are not available yet.");});
        });
    }
}
