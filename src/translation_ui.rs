//! Translation orchestration; worker packages supply the neural engine.
use crate::{subtitle_text::{Cue,parse_srt,write_srt},extension_worker::{self,Cancel},subtitle_encoding::{self,Encoding},theme::surface};
use eframe::egui;
use std::{path::PathBuf,io::{Read,Write},sync::{mpsc::{self,Receiver},Arc,atomic::{AtomicBool,Ordering}}};
fn assemble(cues:&[Cue],translated:Vec<String>,bilingual:bool)->Result<Vec<Cue>,String>{
    if cues.len()!=translated.len(){return Err("Translation cue count mismatch".into());}
    cues.iter().zip(translated).map(|(c,t)|{
        let text=if bilingual{format!("{}\n{}",c.text,t)}else{t};
        if text.len()>65536||text.trim().is_empty()||text.contains(['\0','\r'])||text.ends_with('\n')||text.lines().any(|l|l.trim().is_empty()){return Err("Invalid translated dialogue".into());}
        Ok(Cue{start_ms:c.start_ms,end_ms:c.end_ms,text})
    }).collect()
}
fn run(path:PathBuf,id:String,german:bool,bilingual:bool,encoding:Encoding,cancel:Cancel,progress:Arc<std::sync::atomic::AtomicUsize>)->Result<Vec<Cue>,String>{
    let mut bytes=Vec::new();std::fs::File::open(path).map_err(|e|e.to_string())?.take(4*1024*1024+1).read_to_end(&mut bytes).map_err(|e|e.to_string())?;
    if bytes.len()>4*1024*1024{return Err("Input exceeds 4 MiB".into());}
    let (text,_)=subtitle_encoding::decode(&bytes,encoding)?;
    let cues=parse_srt(&text)?;
    if cues.is_empty()||cues.len()>5000||cues.iter().any(|c|c.text.len()>4096){return Err("Translation supports 1–5000 cues, each up to 4096 bytes".into());}
    let mut session=extension_worker::Session::start(&id,cancel.clone())?;
    let mut translated=Vec::new();let mut size=0usize;
    for chunk in cues.chunks(32){
        if cancel.load(Ordering::Acquire){return Err("Cancelled".into());}
        let input=chunk.iter().map(|c|c.text.clone()).collect();
        let english=if german{session.translate("de","en",input)?}else{input};
        let arabic=session.translate("en","ar",english)?;
        size+=arabic.iter().map(String::len).sum::<usize>();
        if size>16*1024*1024{return Err("Translated dialogue exceeds 16 MiB".into());}
        translated.extend(arabic);progress.store(translated.len(),Ordering::Release);
    }
    assemble(&cues,translated,bilingual)
}
#[derive(Default)]
pub(crate) struct Translation{
    source:Option<PathBuf>,id:String,german:bool,bilingual:bool,encoding:Encoding,
    pending:Option<Receiver<Result<Vec<Cue>,String>>>,cancel:Option<Cancel>,progress:Arc<std::sync::atomic::AtomicUsize>,
    output:Vec<Cue>,status:String,approved:bool,
}
impl Translation{
    pub(crate) fn load_download(&mut self,path:PathBuf,german:bool)->bool{
        if self.active()||!self.output.is_empty(){return false;}
        self.source=Some(path); self.german=german; self.approved=false; self.status.clear(); self.encoding=Encoding::Auto; true
    }
    pub(crate) fn active(&self)->bool{self.pending.is_some()}
    pub(crate) fn cancel(&self){if let Some(c)=&self.cancel{c.store(true,Ordering::Release);}}
    pub(crate) fn show(&mut self,ui:&mut egui::Ui){
        if let Some(rx)=&self.pending{match rx.try_recv(){
            Ok(result)=>{self.pending=None;self.cancel=None;match result{Ok(cues)=>{self.status=format!("{} cues translated",cues.len());self.output=cues;}Err(e)=>self.status=e}}
            Err(mpsc::TryRecvError::Disconnected)=>{self.pending=None;self.cancel=None;self.status="Translation worker stopped".into();}
            Err(mpsc::TryRecvError::Empty)=>ui.ctx().request_repaint_after(std::time::Duration::from_millis(100)),
        }}
        crate::theme::page_heading(ui,"Offline translation");
        surface(ui,|ui|{
            ui.label("Requires a trusted protocol-v1 translation worker with local models. No engine is bundled.");
            ui.hyperlink_to("CTranslate2 runtime documentation","https://github.com/OpenNMT/CTranslate2");
            ui.hyperlink_to("OPUS-MT model catalogue","https://huggingface.co/Helsinki-NLP");
        });
        let busy=self.active();
        ui.add_enabled_ui(!busy,|ui|{
            surface(ui,|ui|{
                let mut changed=false;
                if ui.button("Select SRT…").clicked(){if let Some(p)=rfd::FileDialog::new().add_filter("SubRip",&["srt"]).pick_file(){self.source=Some(p);changed=true;}}
                ui.label(self.source.as_ref().map(|p|p.display().to_string()).unwrap_or("No file selected".into()));
                ui.horizontal_wrapped(|ui|{
                    if crate::language_ui::route(ui, &["EN","AR"], !self.german) {
                        self.german = false;
                        changed = true;
                    }
                    if crate::language_ui::route(ui, &["DE","EN","AR"], self.german) {
                        self.german = true;
                        changed = true;
                    }
                });
                changed|=ui.checkbox(&mut self.bilingual,"Keep original dialogue (bilingual SRT)").changed();
                egui::ComboBox::from_id_salt("translation_encoding").selected_text(self.encoding.label()).show_ui(ui,|ui|{
                    for mode in Encoding::ALL{changed|=ui.selectable_value(&mut self.encoding,mode,mode.label()).changed();}
                });
                ui.label("Installed extension ID");changed|=crate::theme::text_field(ui,&mut self.id,"Extension ID").changed();
                if changed{self.output.clear();self.approved=false;self.status.clear();}
                ui.label("Only run trusted workers. Workers run with your user permissions and receive subtitle text.");
                ui.checkbox(&mut self.approved,"I authorize this worker to process the selected subtitle.");
                if ui.add_enabled(self.approved&&self.source.is_some()&&!self.id.trim().is_empty(),egui::Button::new("Translate")).clicked(){
                    self.approved=false;self.output.clear();self.status="Translating…".into();
                    let cancel=Arc::new(AtomicBool::new(false));self.cancel=Some(cancel.clone());
                    let progress=self.progress.clone();progress.store(0,Ordering::Release);
                    let path=self.source.clone().unwrap();let id=self.id.trim().to_owned();let german=self.german;let bilingual=self.bilingual;let encoding=self.encoding;
                    let (tx,rx)=mpsc::channel();self.pending=Some(rx);let ctx=ui.ctx().clone();
                    std::thread::spawn(move||{let _=tx.send(run(path,id,german,bilingual,encoding,cancel,progress));ctx.request_repaint();});
                }
            });
        });
        if let Some(cancel)=&self.cancel{crate::theme::task_progress(ui,&format!("{} cues processed",self.progress.load(Ordering::Acquire)),cancel);}
        crate::theme::task_status(ui,&self.status);
        if !self.output.is_empty(){
            if ui.button("Save translated SRT…").clicked(){if let Some(path)=rfd::FileDialog::new().add_filter("SubRip",&["srt"]).set_file_name("translated.srt").save_file(){
                let result=(||->Result<(),String>{
                    if path.extension().and_then(|e|e.to_str()).is_none_or(|e|!e.eq_ignore_ascii_case("srt")){return Err("Choose an SRT filename".into());}
                    let mut file=std::fs::OpenOptions::new().create_new(true).write(true).open(&path).map_err(|e|e.to_string())?;
                    let result=file.write_all(write_srt(&self.output).as_bytes()).and_then(|_|file.sync_all());drop(file);
                    if let Err(e)=result{let _=std::fs::remove_file(path);return Err(e.to_string());}Ok(())
                })();
                self.status=result.map(|_|"Saved new SRT".to_owned()).unwrap_or_else(|e|e);
            }}
            ui.scope(|ui|{for c in self.output.iter().take(100){crate::subtitle_display::show(ui,&c.text,false);ui.separator();}});
        }
    }
}
impl Drop for Translation{fn drop(&mut self){self.cancel();}}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn bilingual_preserves_times(){let c=Cue{start_ms:100,end_ms:200,text:"Hello".into()};let out=assemble(&[c],vec!["مرحبا".into()],true).unwrap();assert_eq!((out[0].start_ms,out[0].end_ms),(100,200));assert_eq!(out[0].text,"Hello\nمرحبا");}
    #[test]fn mismatched_count(){assert!(assemble(&[],vec!["x".into()],false).is_err());}
}
