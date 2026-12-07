use eframe::egui;
use std::{path::PathBuf,io::{Read,Write},sync::mpsc::{self,Receiver}};
use crate::{subtitle_text::{Cue,parse_srt,write_srt},subtitle_ops,theme::surface};
#[derive(Default)]
pub(crate) struct Tools{
    page:usize,primary:Option<PathBuf>,secondary:Option<PathBuf>,offset:i64,output:Vec<Cue>,status:String,
    pending:Option<Receiver<Result<Vec<Cue>,String>>>,
}
fn read(path:&PathBuf)->Result<Vec<Cue>,String>{
    let mut bytes=Vec::new();
    std::fs::File::open(path).map_err(|e|e.to_string())?.take(4*1024*1024+1).read_to_end(&mut bytes).map_err(|e|e.to_string())?;
    if bytes.len()>4*1024*1024{return Err("SRT exceeds 4 MiB".into());}
    let s=String::from_utf8(bytes).map_err(|_|"This tool currently requires UTF-8 SRT. Encoding conversion is coming soon.")?;
    parse_srt(&s)
}
fn picker(ui:&mut egui::Ui,label:&str,path:&mut Option<PathBuf>)->bool{
    let mut changed=false;
    ui.label(label);
    ui.horizontal_wrapped(|ui|{
        if ui.button("Browse…").clicked(){if let Some(p)=rfd::FileDialog::new().add_filter("SubRip", &["srt"]).pick_file(){*path=Some(p);changed=true;}}
        if path.is_some()&&ui.button("Clear").clicked(){*path=None;changed=true;}
        ui.label(path.as_ref().map(|p|p.display().to_string()).unwrap_or("No subtitle selected".into()));
    });
    changed
}
impl Tools{
    pub(crate) fn show(&mut self,ui:&mut egui::Ui){
        if let Some(rx)=&self.pending{
            match rx.try_recv(){
                Ok(result)=>{self.pending=None;match result{Ok(cues)=>{self.status=format!("{} cues ready.",cues.len());self.output=cues;}Err(e)=>{self.status=e;self.output.clear();}}}
                Err(mpsc::TryRecvError::Disconnected)=>{self.pending=None;self.status="Worker stopped".into();}
                Err(mpsc::TryRecvError::Empty)=>{ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));}
            }
        }
        ui.heading("Subtitle tools");
        let busy=self.pending.is_some();
        let mut changed=false;
        ui.add_enabled_ui(!busy,|ui|{
            ui.horizontal_wrapped(|ui|{
                changed|=ui.selectable_value(&mut self.page,0,"Timing").changed();
                changed|=ui.selectable_value(&mut self.page,1,"Bilingual merge").changed();
                changed|=ui.selectable_value(&mut self.page,2,"Coming soon").changed();
            });
            if self.page==2{ui.label("Encoding conversion · Preview/editor · Format conversion · Cleaning · Synchronization");return;}
            surface(ui,|ui|{
                changed|=picker(ui,if self.page==0{"Subtitle file"}else{"Top subtitle track"},&mut self.primary);
                if self.page==1{changed|=picker(ui,"Bottom subtitle track",&mut self.secondary);ui.label("Merge by timestamp overlap. Both tracks are retained, including unmatched cues.");}
                else{
                    ui.horizontal_wrapped(|ui|{ui.label("Offset (ms)");changed|=ui.add(egui::DragValue::new(&mut self.offset).speed(10.0)).changed();if ui.button("−500").clicked(){self.offset=self.offset.saturating_sub(500);changed=true;}if ui.button("+500").clicked(){self.offset=self.offset.saturating_add(500);changed=true;}});
                    ui.label("Positive delays subtitles; negative advances them. Cues before zero are clipped or removed.");
                }
            });
        });
        if changed{self.output.clear();self.status.clear();}
        if self.page==2{return;}
        let ready=self.primary.is_some()&&(self.page==0||self.secondary.is_some());
        if ui.add_enabled(ready&&!busy,egui::Button::new("Generate preview")).clicked(){
            self.output.clear();self.status="Processing…".into();
            let a=self.primary.clone().unwrap();let b=self.secondary.clone();let page=self.page;let offset=self.offset;
            let (tx,rx)=mpsc::channel();self.pending=Some(rx);let ctx=ui.ctx().clone();
            std::thread::spawn(move||{
                let result=read(&a).and_then(|first|if page==0{subtitle_ops::shift(&first,offset)}else{let second=read(&b.ok_or("Select second track")?)?;subtitle_ops::merge(&first,&second)});
                let _=tx.send(result);ctx.request_repaint();
            });
        }
        if busy{ui.spinner();}
        ui.label(&self.status);
        if !self.output.is_empty(){
            if ui.button("Save as SRT…").clicked(){
                if let Some(path)=rfd::FileDialog::new().add_filter("SubRip",&["srt"]).set_file_name(if self.page==0{"shifted.srt"}else{"bilingual.srt"}).save_file(){
                    let result=std::fs::OpenOptions::new().write(true).create_new(true).open(path).and_then(|mut f|f.write_all(write_srt(&self.output).as_bytes()));
                    self.status=match result{Ok(())=>"Saved new SRT file.".into(),Err(e)=>format!("Save failed (existing files are never overwritten): {e}")};
                }
            }
            ui.heading("Preview");
            egui::ScrollArea::vertical().auto_shrink([false,false]).show_rows(ui,76.0,self.output.len(),|ui,range|{
                for i in range{
                    let c=&self.output[i];ui.label(egui::RichText::new(format!("{:.3} – {:.3} s",c.start_ms as f64/1000.0,c.end_ms as f64/1000.0)).weak());
                    ui.label(&c.text);ui.separator();
                }
            });
        }
    }
}
