//! Bounded, local cue editor. Draft changes must be applied before export.
use crate::subtitle_text::{Cue,timestamp,format_time};
use eframe::egui;
#[derive(Default)]
pub(crate) struct Editor{
    selected:Option<usize>,start:String,end:String,text:String,filter:String,page:usize,
    dirty:bool,error:String,changed:bool,
}
fn validated(start:&str,end:&str,text:&str)->Result<Cue,String>{
    let start_ms=timestamp(start.trim())?;let end_ms=timestamp(end.trim())?;
    if end_ms<=start_ms{return Err("End must be after start.".into());}
    let text=text.replace("\r\n","\n").replace('\r',"\n");
    if text.len()>64*1024{return Err("A cue exceeds 64 KiB.".into());}
    if text.trim().is_empty()||text.lines().any(|l|l.trim().is_empty())||text.ends_with('\n')||text.contains('\0'){return Err("Use nonempty subtitle lines without blank lines or NUL characters.".into());}
    Ok(Cue{start_ms,end_ms,text})
}
impl Editor{
    pub(crate) fn reset(&mut self){*self=Self::default();}
    pub(crate) fn can_export(&self)->bool{!self.dirty}
    pub(crate) fn has_edits(&self)->bool{self.changed||self.dirty}
    pub(crate) fn mark_saved(&mut self){self.changed=false;}
    fn select(&mut self,i:usize,c:&Cue){
        self.selected=Some(i);self.start=format_time(c.start_ms);self.end=format_time(c.end_ms);self.text=c.text.clone();self.dirty=false;self.error.clear();
    }
    pub(crate) fn show(&mut self,ui:&mut egui::Ui,cues:&mut Vec<Cue>){
        ui.horizontal_wrapped(|ui|{
            ui.label(format!("{} cues",cues.len()));
            if ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text("Find text…").desired_width(150.0)).changed(){self.page=0;}
            if self.changed{ui.label("Unsaved changes");}
        });
        if let Some(i)=self.selected.filter(|&i|i<cues.len()){
            ui.group(|ui|{
                ui.strong(format!("Edit cue {}",i+1));
                ui.horizontal_wrapped(|ui|{
                    ui.label("Start");self.dirty|=ui.add(egui::TextEdit::singleline(&mut self.start).desired_width(110.0)).changed();
                    ui.label("End");self.dirty|=ui.add(egui::TextEdit::singleline(&mut self.end).desired_width(110.0)).changed();
                });
                self.dirty|=ui.add(egui::TextEdit::multiline(&mut self.text).desired_rows(3).desired_width(f32::INFINITY)).changed();
                if crate::subtitle_display::needs_rtl(&self.text){ui.label("Rendered preview (the text field uses logical character order)");crate::subtitle_display::show(ui,&self.text,false);}
                ui.horizontal_wrapped(|ui|{
                    if ui.add_enabled(self.dirty,egui::Button::new("Apply")).clicked(){
                        match validated(&self.start,&self.end,&self.text){Ok(c)=>{let bytes=cues.iter().map(|c|c.text.len()).sum::<usize>().saturating_sub(cues[i].text.len()).saturating_add(c.text.len());if bytes>16*1024*1024{self.error="Edited subtitle exceeds 16 MiB.".into();}else{cues[i]=c;self.dirty=false;self.changed=true;self.error.clear();}}Err(e)=>self.error=e}
                    }
                    if ui.button("Revert draft").clicked(){self.select(i,&cues[i]);}
                    if ui.add_enabled(!self.dirty,egui::Button::new("Previous")).clicked()&&i>0{self.select(i-1,&cues[i-1]);}
                    if ui.add_enabled(!self.dirty,egui::Button::new("Next")).clicked()&&i+1<cues.len(){self.select(i+1,&cues[i+1]);}
                });
                if !self.error.is_empty(){ui.colored_label(ui.visuals().error_fg_color,&self.error);}
                if self.dirty{ui.label("Apply or revert the draft before selecting another cue or saving.");}
            });
        }
        let query=self.filter.to_lowercase();
        let indices:Vec<usize>=cues.iter().enumerate().filter(|(_,c)|query.is_empty()||c.text.to_lowercase().contains(&query)).map(|(i,_)|i).collect();
        let pages=indices.len().div_ceil(50).max(1);self.page=self.page.min(pages-1);
        ui.horizontal(|ui|{
            if ui.add_enabled(self.page>0,egui::Button::new("‹")).clicked(){self.page-=1;}
            ui.label(format!("Page {} / {} · {} matches",self.page+1,pages,indices.len()));
            if ui.add_enabled(self.page+1<pages,egui::Button::new("›")).clicked(){self.page+=1;}
        });
        egui::ScrollArea::vertical().id_salt("cue_editor_list").auto_shrink([false,false]).show(ui,|ui|{
            for &i in indices.iter().skip(self.page*50).take(50){
                let c=&cues[i];let rtl=crate::subtitle_display::needs_rtl(&c.text);let label=if rtl{format!("#{}  {} → {}",i+1,format_time(c.start_ms),format_time(c.end_ms))}else{format!("#{}  {} → {}\n{}",i+1,format_time(c.start_ms),format_time(c.end_ms),c.text)};
                if ui.add_enabled(!self.dirty,egui::Button::new(label).selected(self.selected==Some(i))).clicked(){self.select(i,c);}
                if rtl{crate::subtitle_display::show(ui,&c.text,false);ui.separator();}
            }
        });
    }
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn validates_edits(){assert_eq!(validated("00:00:01,000","00:00:02,000","Hallo\nمرحبا").unwrap().end_ms,2000);assert!(validated("00:00:02,000","00:00:01,000","x").is_err());assert!(validated("00:00:01,000","00:00:02,000","a\n\nb").is_err());}
}
