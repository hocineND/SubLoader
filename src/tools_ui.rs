use eframe::egui;
use std::{path::PathBuf,io::{Read,Write},sync::mpsc::{self,Receiver}};
use crate::{subtitle_text::{Cue,parse_srt,write_srt},subtitle_ops,subtitle_encoding::{self,Encoding},theme::surface};
#[derive(Default)]
pub(crate) struct Tools{
    editor:crate::editor_ui::Editor,sync_drift:bool,validation:Option<crate::subtitle_validate::Report>,clean_options:crate::subtitle_clean::Options,format:crate::subtitle_formats::Format,page:usize,encoding:Encoding,secondary_encoding:Encoding,primary:Option<PathBuf>,secondary:Option<PathBuf>,offset:i64,output:Vec<Cue>,status:String,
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
enum Preview{Synced(Vec<Cue>,crate::subtitle_sync::Estimate),Validated(crate::subtitle_validate::Report),Cues(Vec<Cue>),Cleaned(Vec<Cue>,crate::subtitle_clean::Stats),Converted{original:String,encoding:Encoding,cues:Vec<Cue>}}
fn read_text(path:&PathBuf,encoding:Encoding)->Result<(String,Encoding),String>{
    let mut bytes=Vec::new();
    std::fs::File::open(path).map_err(|e|e.to_string())?.take(4*1024*1024+1).read_to_end(&mut bytes).map_err(|e|e.to_string())?;
    if bytes.len()>4*1024*1024{return Err("Subtitle exceeds 4 MiB".into());}
    subtitle_encoding::decode(&bytes,encoding)
}
fn read(path:&PathBuf,encoding:Encoding)->Result<Vec<Cue>,String>{
    if crate::subtitle_formats::Format::from_path(path)?!=crate::subtitle_formats::Format::Srt{return Err("This tool requires an SRT file.".into());}
    let (text,_)=read_text(path,encoding)?;parse_srt(&text)
}
fn encoding_picker(ui:&mut egui::Ui,id:&str,value:&mut Encoding)->bool{
    let old=*value;
    ui.horizontal_wrapped(|ui|{ui.label("Source encoding");egui::ComboBox::from_id_salt(id).selected_text(value.label()).show_ui(ui,|ui|{for mode in Encoding::ALL{ui.selectable_value(value,mode,mode.label());}});});
    old!=*value
}
fn picker(ui:&mut egui::Ui,label:&str,path:&mut Option<PathBuf>,all_formats:bool)->bool{
    let mut changed=false;
    ui.strong(label);
    ui.horizontal_wrapped(|ui|{
        if ui.button("Browse…").clicked(){if let Some(p)=rfd::FileDialog::new().add_filter("Subtitles",if all_formats{&["srt","vtt","ass","ssa"][..]}else{&["srt"][..]}).pick_file(){*path=Some(p);changed=true;}}
        if path.is_some()&&ui.button("Clear").clicked(){*path=None;changed=true;}
        if let Some(file)=path.as_ref() {
            let name=file.file_name().unwrap_or_default().to_string_lossy();
            ui.add(egui::Label::new(name.as_ref()).truncate()).on_hover_text(file.display().to_string());
        } else {
            ui.weak("Choose a subtitle file");
        }
    });
    changed
}
impl Tools{
    pub(crate) fn has_unsaved_edits(&self)->bool{self.editor.has_edits()}
    pub(crate) fn discard_edits(&mut self){self.editor.reset();self.output.clear();self.discard_confirm=false;self.status="Edits discarded. Reload the source file.".into();}
    pub(crate) fn show(&mut self,ui:&mut egui::Ui){
        if let Some(rx)=&self.pending{
            match rx.try_recv(){
                Ok(result)=>{self.pending=None;match result{Ok(Preview::Synced(cues,e))=>{self.status=format!("{} cues · offset {:+.0} ms · speed factor {:.5} · {}/{} consistent matches · median residual {:.0} ms",cues.len(),e.offset_ms,e.scale,e.anchors,e.matched,e.residual_ms);self.output=cues;}
                    Ok(Preview::Validated(report))=>{self.status=format!("{} blocks · {} errors · {} warnings",report.cues,report.errors,report.warnings);self.validation=Some(report);}
                    Ok(Preview::Cues(cues))=>{self.status=format!("{} cues ready.",cues.len());self.output=cues;}
                    Ok(Preview::Cleaned(cues,stats))=>{self.status=format!("{} cues · {} trimmed · {} duplicates removed{}",cues.len(),stats.trimmed,stats.duplicates,if stats.reordered{" · sorted by start time"}else{""});self.output=cues;}
                    Ok(Preview::Converted{original,encoding,cues})=>{self.status=format!("{} cues · {} → UTF-8",cues.len(),encoding.label());self.converted=Some(original);self.output=cues;}Err(e)=>{self.status=e;self.output.clear();}}}
                Err(mpsc::TryRecvError::Disconnected)=>{self.pending=None;self.status="Worker stopped".into();}
                Err(mpsc::TryRecvError::Empty)=>{ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));}
            }
        }
        crate::theme::page_heading(ui,"Subtitle tools");
        let busy=self.pending.is_some();
        let mut changed=false;
        let editing=self.page==3&&self.editor.has_edits();
        ui.add_enabled_ui(!busy&&!editing,|ui|{
            ui.horizontal_wrapped(|ui|{
                changed|=ui.selectable_value(&mut self.page,0,"Timing").changed();
                changed|=ui.selectable_value(&mut self.page,1,"Bilingual merge").changed();
                changed|=ui.selectable_value(&mut self.page,2,"Encoding").changed();
                changed|=ui.selectable_value(&mut self.page,3,"Editor").changed();
                changed|=ui.selectable_value(&mut self.page,4,"Format").changed();
                changed|=ui.selectable_value(&mut self.page,5,"Cleaning").changed();
                changed|=ui.selectable_value(&mut self.page,6,"Validation").changed();
                changed|=ui.selectable_value(&mut self.page,7,"Sync").changed();
            });
            surface(ui,|ui|{
                if self.page==1 {
                    let mut track = |ui:&mut egui::Ui, top:bool| {
                        if top {
                            changed |= picker(ui,"Top track",&mut self.primary,false);
                            changed |= encoding_picker(ui,"primary_encoding",&mut self.encoding);
                        } else {
                            changed |= picker(ui,"Bottom track",&mut self.secondary,false);
                            changed |= encoding_picker(ui,"secondary_encoding",&mut self.secondary_encoding);
                        }
                    };
                    if ui.available_width()>=700.0 {
                        ui.columns(2,|cols| {
                            track(&mut cols[0],true);
                            track(&mut cols[1],false);
                        });
                    } else {
                        track(ui,true);
                        ui.separator();
                        track(ui,false);
                    }
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Swap tracks").clicked() {
                            std::mem::swap(&mut self.primary,&mut self.secondary);
                            std::mem::swap(&mut self.encoding,&mut self.secondary_encoding);
                            changed=true;
                        }
                        ui.weak("Both tracks keep unmatched dialogue.");
                    });
                } else {
                    changed|=picker(ui,if self.page==7{"Subtitle to synchronize"}else{"Subtitle file"},&mut self.primary,self.page==4);
                    changed|=encoding_picker(ui,"primary_encoding",&mut self.encoding);
                }
                if self.page==7{
                    changed|=picker(ui,"Correctly timed reference (same language)",&mut self.secondary,false);
                    changed|=encoding_picker(ui,"reference_encoding",&mut self.secondary_encoding);
                    changed|=crate::theme::toggle(ui,&mut self.sync_drift).changed();
                    ui.label("Correct gradual timing drift (optional; otherwise offset only)");
                    ui.label("Matches unique dialogue across both SRT files. Requires the same dialogue and edition; inconsistent matches are rejected. No audio analysis.");
                }
                else if self.page==0{
                    ui.horizontal_wrapped(|ui|{ui.label("Offset (ms)");changed|=ui.add(egui::DragValue::new(&mut self.offset).speed(10.0)).changed();if ui.button("−500").clicked(){self.offset=self.offset.saturating_sub(500);changed=true;}if ui.button("+500").clicked(){self.offset=self.offset.saturating_add(500);changed=true;}});
                    ui.label("Positive delays subtitles; negative advances them. Cues before zero are clipped or removed.");
                }else if self.page==2{ui.label("Convert to UTF-8 without changing timestamps, cue numbering or line endings. Choose the source encoding manually if Auto fails.");}else if self.page==4{
                    ui.label("Converts dialogue and timing only. Styles, positioning, effects and metadata are discarded. ASS/SSA uses centisecond timestamps.");
                    egui::ComboBox::from_id_salt("target_format").selected_text(self.format.label()).show_ui(ui,|ui|{
                        for f in crate::subtitle_formats::Format::ALL{changed|=ui.selectable_value(&mut self.format,f,f.label()).changed();}
                    });
                }else if self.page==5{
                    ui.label("Clean an SRT without guessing which dialogue should be removed. Cue numbers are regenerated on export.");
                    ui.horizontal(|ui|{changed|=crate::theme::toggle(ui,&mut self.clean_options.trim).changed();ui.label("Trim trailing spaces and tabs");});
                    ui.horizontal(|ui|{changed|=crate::theme::toggle(ui,&mut self.clean_options.duplicates).changed();ui.label("Remove exact duplicate cues");});
                    ui.horizontal(|ui|{changed|=crate::theme::toggle(ui,&mut self.clean_options.sort).changed();ui.label("Sort by start time (optional)");});
                    ui.label("Repeated dialogue with different timing is retained. Accessibility captions and formatting are preserved.");
                }else if self.page==6{ui.weak("Check timing, formatting and readability without changing the file."); ui.collapsing("Readability limits",|ui|{ui.label("Warnings flag cues outside 0.5–7 seconds or above 20 characters per second, including markup.");});}else if self.page==3{ui.label("Load an SRT and select a cue to edit its text and timestamps.");}
            });
        });
        if changed{self.validation=None;self.editor.reset();self.output.clear();self.converted=None;self.status.clear();}
        let valid_srt=|p:&PathBuf|crate::subtitle_formats::Format::from_path(p)==Ok(crate::subtitle_formats::Format::Srt);
        let ready=self.primary.as_ref().is_some_and(|p|if self.page==4{crate::subtitle_formats::Format::from_path(p).is_ok()}else{valid_srt(p)})&&(![1,7].contains(&self.page)||self.secondary.as_ref().is_some_and(valid_srt));
        if self.primary.is_some()&&!ready&&!busy{ui.label("Select supported source files for this tool.");}
        if editing&&ui.button("Discard edits…").clicked(){self.discard_confirm=true;}
        if self.discard_confirm{ui.group(|ui|{ui.label("Discard all unsaved changes?");ui.horizontal(|ui|{
            if ui.button("Keep editing").clicked(){self.discard_confirm=false;}
            if ui.button("Discard changes").clicked(){self.discard_edits();}
        });});}
        if ui.add_enabled(ready&&!busy&&!editing,crate::icons::primary(ui,if self.page==3{"Load subtitle"}else if self.page==6{"Validate subtitle"}else{"Generate preview"})).clicked(){
            self.validation=None;self.editor.reset();
            self.output.clear();self.converted=None;self.status="Processing…".into();
            let a=self.primary.clone().unwrap();let b=self.secondary.clone();let page=self.page;let offset=self.offset;let encoding=self.encoding;let secondary_encoding=self.secondary_encoding;let clean_options=self.clean_options;let sync_drift=self.sync_drift;
            let (tx,rx)=mpsc::channel();self.pending=Some(rx);let ctx=ui.ctx().clone();
            std::thread::spawn(move||{
                let result=if page==7{read(&a,encoding).and_then(|source|{let reference=read(&b.ok_or("Select reference subtitle")?,secondary_encoding)?;crate::subtitle_sync::synchronize(&source,&reference,sync_drift).map(|(cues,e)|Preview::Synced(cues,e))})}else if page==6{read_text(&a,encoding).map(|(text,_)|Preview::Validated(crate::subtitle_validate::validate(&text)))}else if page==5{read(&a,encoding).map(|cues|{let (cues,stats)=crate::subtitle_clean::clean(cues,clean_options);Preview::Cleaned(cues,stats)})}else if page==4{read_text(&a,encoding).and_then(|(text,_)|crate::subtitle_formats::parse(&text,crate::subtitle_formats::Format::from_path(&a)?)).map(Preview::Cues)}else if page==3{read(&a,encoding).map(Preview::Cues)}else if page==2{read_text(&a,encoding).and_then(|(original,encoding)|{let cues=parse_srt(&original)?;Ok(Preview::Converted{original,encoding,cues})})}else{read(&a,encoding).and_then(|first|if page==0{subtitle_ops::shift(&first,offset)}else{let second=read(&b.ok_or("Select second track")?,secondary_encoding)?;subtitle_ops::merge(&first,&second)}).map(Preview::Cues)};
                let _=tx.send(result);ctx.request_repaint();
            });
        }
        if busy{ui.spinner();}
        if !self.status.is_empty(){ui.label(&self.status);}
        if self.page==6{
            if let Some(report)=&self.validation{
                if report.errors==0&&report.warnings==0{ui.label("No issues detected by the implemented checks.");}
                if report.errors+report.warnings>report.issues.len(){ui.label("Showing first 2,000 findings; summary counts include all detected findings.");}
                egui::ScrollArea::vertical().auto_shrink([false,false]).show(ui,|ui|{
                    for issue in &report.issues{
                        let error=issue.severity==crate::subtitle_validate::Severity::Error;
                        ui.horizontal_wrapped(|ui|{
                            ui.label(egui::RichText::new(if error{"Error"}else{"Warning"}).strong().color(if error{ui.visuals().error_fg_color}else{ui.visuals().warn_fg_color}));
                            ui.label(format!("Block {} · line {} · {}",issue.cue,issue.line,issue.message));
                        });ui.separator();
                    }
                });
            }
            return;
        }
        if !self.output.is_empty()||self.converted.is_some(){
            if ui.add_enabled(!busy&&(self.page!=3||self.editor.can_export()),egui::Button::new(if self.page==4{"Save converted subtitle…"}else{"Save as SRT…"})).clicked(){
                let ext=if self.page==4{self.format.ext()}else{"srt"};
                let filename=if self.page==4{format!("converted.{ext}")}else{match self.page{0=>"shifted.srt",1=>"bilingual.srt",3=>"edited.srt",5=>"cleaned.srt",7=>"synchronized.srt",_=>"converted-utf8.srt"}.to_owned()};
                if let Some(path)=rfd::FileDialog::new().add_filter("Subtitle",&[ext]).set_file_name(filename).save_file(){
                    if path.extension().and_then(|e|e.to_str()).is_none_or(|e|!e.eq_ignore_ascii_case(ext)){self.status=format!("Choose a .{ext} filename.");return;}
                    let text=if self.page==4{match crate::subtitle_formats::write(&self.output,self.format){Ok(t)=>t,Err(e)=>{self.status=e;return;}}}else{self.converted.clone().unwrap_or_else(||write_srt(&self.output))};
                    let result=save_new(&path,text.as_bytes());
                    self.status=match result{Ok(())=>{self.editor.mark_saved();"Saved new subtitle file.".into()},Err(e)=>format!("Save failed (existing files are never overwritten): {e}")};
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
