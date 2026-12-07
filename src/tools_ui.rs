use eframe::egui;
use std::{path::PathBuf,io::{Read,Write},sync::mpsc::{self,Receiver}};
use crate::{subtitle_text::{Cue,parse_srt,write_srt},subtitle_ops,subtitle_encoding::{self,Encoding},theme::surface};
#[derive(Default)]
pub(crate) struct Tools{
    editor:crate::editor_ui::Editor,page:usize,encoding:Encoding,secondary_encoding:Encoding,primary:Option<PathBuf>,secondary:Option<PathBuf>,offset:i64,output:Vec<Cue>,status:String,
    converted:Option<String>,discard_confirm:bool,
    pending:Option<Receiver<Result<Preview,String>>>,
}
fn save_new(path:&std::path::Path,bytes:&[u8])->std::io::Result<()>{
    let mut file=std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    let result=file.write_all(bytes).and_then(|_|file.sync_all());
    drop(file);
    if result.is_err(){let _=std::fs::remove_file(path);}
    result
}
enum Preview{Cues(Vec<Cue>),Converted{original:String,encoding:Encoding,cues:Vec<Cue>}}
fn read_text(path:&PathBuf,encoding:Encoding)->Result<(String,Encoding),String>{
    let mut bytes=Vec::new();
    std::fs::File::open(path).map_err(|e|e.to_string())?.take(4*1024*1024+1).read_to_end(&mut bytes).map_err(|e|e.to_string())?;
    if bytes.len()>4*1024*1024{return Err("SRT exceeds 4 MiB".into());}
    subtitle_encoding::decode(&bytes,encoding)
}
fn read(path:&PathBuf,encoding:Encoding)->Result<Vec<Cue>,String>{
    let (text,_)=read_text(path,encoding)?;parse_srt(&text)
}
fn encoding_picker(ui:&mut egui::Ui,id:&str,value:&mut Encoding)->bool{
    let old=*value;
    ui.horizontal_wrapped(|ui|{ui.label("Source encoding");egui::ComboBox::from_id_salt(id).selected_text(value.label()).show_ui(ui,|ui|{for mode in Encoding::ALL{ui.selectable_value(value,mode,mode.label());}});});
    old!=*value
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
    pub(crate) fn has_unsaved_edits(&self)->bool{self.editor.has_edits()}
    pub(crate) fn discard_edits(&mut self){self.editor.reset();self.output.clear();self.discard_confirm=false;self.status="Edits discarded. Reload the source file.".into();}
    pub(crate) fn show(&mut self,ui:&mut egui::Ui){
        if let Some(rx)=&self.pending{
            match rx.try_recv(){
                Ok(result)=>{self.pending=None;match result{Ok(Preview::Cues(cues))=>{self.status=format!("{} cues ready.",cues.len());self.output=cues;}
                    Ok(Preview::Converted{original,encoding,cues})=>{self.status=format!("{} cues · {} → UTF-8",cues.len(),encoding.label());self.converted=Some(original);self.output=cues;}Err(e)=>{self.status=e;self.output.clear();}}}
                Err(mpsc::TryRecvError::Disconnected)=>{self.pending=None;self.status="Worker stopped".into();}
                Err(mpsc::TryRecvError::Empty)=>{ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));}
            }
        }
        ui.heading("Subtitle tools");
        let busy=self.pending.is_some();
        let mut changed=false;
        let editing=self.page==3&&self.editor.has_edits();
        ui.add_enabled_ui(!busy&&!editing,|ui|{
            ui.horizontal_wrapped(|ui|{
                changed|=ui.selectable_value(&mut self.page,0,"Timing").changed();
                changed|=ui.selectable_value(&mut self.page,1,"Bilingual merge").changed();
                changed|=ui.selectable_value(&mut self.page,2,"Encoding").changed();
                changed|=ui.selectable_value(&mut self.page,3,"Editor").changed();
                changed|=ui.selectable_value(&mut self.page,4,"Coming soon").changed();
            });
            if self.page==4{ui.label("Format conversion · Cleaning · Synchronization");return;}
            surface(ui,|ui|{
                changed|=picker(ui,if self.page==1{"Top subtitle track"}else{"Subtitle file"},&mut self.primary);
                changed|=encoding_picker(ui,"primary_encoding",&mut self.encoding);
                if self.page==1{changed|=picker(ui,"Bottom subtitle track",&mut self.secondary);changed|=encoding_picker(ui,"secondary_encoding",&mut self.secondary_encoding);ui.label("Merge by timestamp overlap. Both tracks are retained, including unmatched cues.");}
                else if self.page==0{
                    ui.horizontal_wrapped(|ui|{ui.label("Offset (ms)");changed|=ui.add(egui::DragValue::new(&mut self.offset).speed(10.0)).changed();if ui.button("−500").clicked(){self.offset=self.offset.saturating_sub(500);changed=true;}if ui.button("+500").clicked(){self.offset=self.offset.saturating_add(500);changed=true;}});
                    ui.label("Positive delays subtitles; negative advances them. Cues before zero are clipped or removed.");
                }else if self.page==2{ui.label("Convert to UTF-8 without changing timestamps, cue numbering or line endings. Choose the source encoding manually if Auto fails.");}else{ui.label("Load an SRT and select a cue to edit its text and timestamps.");}
            });
        });
        if changed{self.editor.reset();self.output.clear();self.converted=None;self.status.clear();}
        if self.page==4{return;}
        let ready=self.primary.is_some()&&(self.page!=1||self.secondary.is_some());
        if editing&&ui.button("Discard edits…").clicked(){self.discard_confirm=true;}
        if self.discard_confirm{ui.group(|ui|{ui.label("Discard all unsaved changes?");ui.horizontal(|ui|{
            if ui.button("Keep editing").clicked(){self.discard_confirm=false;}
            if ui.button("Discard changes").clicked(){self.discard_edits();}
        });});}
        if ui.add_enabled(ready&&!busy&&!editing,egui::Button::new(if self.page==3{"Load subtitle"}else{"Generate preview"})).clicked(){
            self.editor.reset();
            self.output.clear();self.converted=None;self.status="Processing…".into();
            let a=self.primary.clone().unwrap();let b=self.secondary.clone();let page=self.page;let offset=self.offset;let encoding=self.encoding;let secondary_encoding=self.secondary_encoding;
            let (tx,rx)=mpsc::channel();self.pending=Some(rx);let ctx=ui.ctx().clone();
            std::thread::spawn(move||{
                let result=if page==3{read(&a,encoding).map(Preview::Cues)}else if page==2{read_text(&a,encoding).and_then(|(original,encoding)|{let cues=parse_srt(&original)?;Ok(Preview::Converted{original,encoding,cues})})}else{read(&a,encoding).and_then(|first|if page==0{subtitle_ops::shift(&first,offset)}else{let second=read(&b.ok_or("Select second track")?,secondary_encoding)?;subtitle_ops::merge(&first,&second)}).map(Preview::Cues)};
                let _=tx.send(result);ctx.request_repaint();
            });
        }
        if busy{ui.spinner();}
        ui.label(&self.status);
        if !self.output.is_empty()||self.converted.is_some(){
            if ui.add_enabled(!busy&&(self.page!=3||self.editor.can_export()),egui::Button::new("Save as SRT…")).clicked(){
                if let Some(path)=rfd::FileDialog::new().add_filter("SubRip",&["srt"]).set_file_name(match self.page{0=>"shifted.srt",1=>"bilingual.srt",3=>"edited.srt",_=>"converted-utf8.srt"}).save_file(){
                    let text=self.converted.clone().unwrap_or_else(||write_srt(&self.output));
                    let result=save_new(&path,text.as_bytes());
                    self.status=match result{Ok(())=>{self.editor.mark_saved();"Saved new SRT file.".into()},Err(e)=>format!("Save failed (existing files are never overwritten): {e}")};
                }
            }
            if self.page==3{self.editor.show(ui,&mut self.output);return;}
            ui.heading("Preview");
            if self.output.len()>200{ui.label("Showing first 200 cues. Export includes all cues.");}
            egui::ScrollArea::vertical().auto_shrink([false,false]).show(ui,|ui|{
                for c in self.output.iter().take(200){ui.label(egui::RichText::new(format!("{:.3} – {:.3} s",c.start_ms as f64/1000.0,c.end_ms as f64/1000.0)).weak());
                    ui.label(&c.text);ui.separator();
                }
            });
        }
    }
}
