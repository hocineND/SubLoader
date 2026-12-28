use crate::icons::{self,Icon};
use eframe::egui;
use std::{path::PathBuf,io::{Read,Write},sync::mpsc::{self,Receiver}};
use crate::{subtitle_text::{Cue,parse_srt,write_srt},subtitle_ops,subtitle_encoding::{self,Encoding},theme::surface};
mod dual;
mod sync_panel;
mod editor_session;
mod transfer;
#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum PairRequest {
    #[default]
    Manual,
    Preview,
    VideoMatch,
}
#[derive(Default)]
pub(crate) struct Tools{
    sync_panel:sync_panel::Panel,
    pub(crate) gap_translation:Option<(PathBuf,bool)>,
    pub(crate) model_cancel:Option<crate::extension_worker::Cancel>,
    model_progress:crate::neural::Progress,
    comparisons:Vec<(PathBuf,usize,String)>,
    reference:Option<PathBuf>,
    rtl_marks:bool,
    preview_pair:PairRequest,
    review:Option<Box<crate::dual_subtitles::Review>>,
    transfer:transfer::State,
    shifted:bool,
    dual_tab:dual::Tab,
    keep_endings:bool,
    gaps_only:bool,
    preview_page:usize,
    reset_scroll:bool,
    merge_tolerance:Option<u64>,
    merge_format:crate::dual_subtitles::Export,
    editor:crate::editor_ui::Editor,sync_drift:bool,validation:Option<crate::subtitle_validate::Report>,clean_options:crate::subtitle_clean::Options,format:crate::subtitle_formats::Format,page:usize,encoding:Encoding,secondary_encoding:Encoding,primary:Option<PathBuf>,secondary:Option<PathBuf>,offset:i64,output:Vec<Cue>,status:String,
    converted:Option<String>,
    library_edit:bool,editor_back:bool,saved_copy:Option<PathBuf>,editor_reference:Option<PathBuf>,
    pending:Option<Receiver<Result<Preview,String>>>,
}
fn save_new(path:&std::path::Path,bytes:&[u8])->std::io::Result<()>{
    let mut file=std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    let result=file.write_all(bytes).and_then(|_|file.sync_all());
    drop(file);
    if result.is_err(){let _=std::fs::remove_file(path);}
    result
}
enum Preview{Timing(Box<sync_panel::Inspection>),Transferred(String),Editor(Box<crate::editor_ui::Editor>,String),Semantic(PathBuf,Encoding,Box<crate::dual_subtitles::Review>),Compared(Option<PathBuf>,Vec<(PathBuf,usize,String)>),Merged(Box<crate::dual_subtitles::Review>,PairRequest),Synced(Vec<Cue>,crate::subtitle_sync::Estimate),Validated(crate::subtitle_validate::Report),Cues(Vec<Cue>),Cleaned(Vec<Cue>,crate::subtitle_clean::Stats),Converted{original:String,encoding:Encoding,cues:Vec<Cue>}}
pub(crate) fn read_text(path:&PathBuf,encoding:Encoding)->Result<(String,Encoding),String>{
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
    named_encoding_picker(ui,id,value,"Source encoding")
}
fn named_encoding_picker(ui:&mut egui::Ui,id:&str,value:&mut Encoding,name:&str)->bool{
    let old=*value;
    ui.horizontal_wrapped(|ui|{
        let label=ui.label(name);
        let choices=egui::ComboBox::from_id_salt(id).selected_text(value.label()).show_ui(ui,|ui|{
            for mode in Encoding::ALL{ui.selectable_value(value,mode,mode.label());}
        });
        choices.response.labelled_by(label.id);
    });
    old!=*value
}
fn picker(ui:&mut egui::Ui,label:&str,path:&mut Option<PathBuf>,all_formats:bool)->bool{
    let mut changed=false;
    ui.strong(label);
    ui.horizontal_wrapped(|ui|{
        let browse=ui.add(icons::button(ui,Icon::FolderOpen,"Browse…"));
        icons::named(ui,&browse,&format!("Browse for {label}"));
        if browse.clicked(){if let Some(p)=rfd::FileDialog::new().add_filter("Subtitles",if all_formats{&["srt","vtt","ass","ssa"][..]}else{&["srt"][..]}).pick_file(){*path=Some(p);changed=true;}}
        if path.is_some()&&icons::action(ui,Icon::Dismiss,None,&format!("Clear {label}"),crate::theme::height(ui).max(38.),true).clicked(){*path=None;changed=true;}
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
    pub(crate) fn dual()->Self {Self{page:1,rtl_marks:true,..Default::default()}}
    pub(crate) fn dual_paths(&self)->(Option<&PathBuf>,Option<&PathBuf>){(self.primary.as_ref(),self.secondary.as_ref())}

    pub(crate) fn has_preview(&self)->bool {
        self.editor.loaded() || self.review.is_some() || !self.output.is_empty() || self.converted.is_some()
    }
    pub(crate) fn has_unsaved_edits(&self)->bool{self.editor.has_edits()}
    pub(crate) fn discard_edits(&mut self){self.editor.reset();self.output.clear();self.library_edit=false;self.status="Edits discarded. Reload the source file.".into();}
    pub(crate) fn can_load_downloads(&self) -> bool {
        self.pending.is_none() && !self.has_unsaved_edits()
    }

    pub(crate) fn load_downloads(&mut self,recent:&crate::recent_tracks::RecentTracks) -> bool {
        if !self.can_load_downloads() || recent.count()==0 {return false;}
        let (top,bottom)=recent.suggestion();
        self.clear_preview();
        self.page=1;
        self.primary=top;
        if bottom.is_some() {self.preview_pair=PairRequest::Preview;}
        self.secondary=bottom;
        self.encoding=Encoding::Auto;
        self.secondary_encoding=Encoding::Auto;
        self.library_edit=false;
        true
    }

    pub(crate) fn load_video_pair(&mut self, recent:&crate::recent_tracks::RecentTracks) -> bool {
        let (Some(top), Some(bottom)) = recent.suggestion() else { return false };
        if top == bottom || !self.load_downloads(recent) { return false; }
        self.preview_pair = PairRequest::VideoMatch;
        true
    }

    fn clear_preview(&mut self) {
        self.sync_panel.reset();
        self.preview_pair=PairRequest::Manual;
        self.output.clear();
        self.comparisons.clear();self.reference=None;self.review=None;
        self.transfer=Default::default();
        self.dual_tab=Default::default();
        self.shifted=false;
        self.preview_page=0;
        self.reset_scroll=true;
        self.gaps_only=false;
        self.converted=None;
        self.validation=None;
        self.status.clear();
        self.editor.reset();
    }

    pub(crate) fn show(&mut self,ui:&mut egui::Ui,recent:&mut crate::recent_tracks::RecentTracks){
        if let Some(rx)=&self.pending{
            match rx.try_recv(){
                Ok(result)=>{self.pending=None;self.model_cancel=None;match result{Ok(Preview::Synced(cues,e))=>{self.status=format!("{} cues · offset {:+.0} ms · speed factor {:.5} · {}/{} consistent matches · median residual {:.0} ms",cues.len(),e.offset_ms,e.scale,e.anchors,e.matched,e.residual_ms);self.output=cues;}
                    Ok(Preview::Timing(data))=>self.receive_sync(*data),
                    Ok(Preview::Transferred(message))=>self.transfer.saved=Some(message),
                    Ok(Preview::Semantic(path,encoding,review))=>{
                        self.clear_preview();
                        self.transfer.bottom_timing=Some(review.timing.bottom_reference);
                        if review.timing.bottom_reference {
                            self.primary=Some(path); self.encoding=encoding;
                        } else {
                            self.secondary=Some(path); self.secondary_encoding=encoding;
                        }
                        self.review=Some(review);
                    }
                    Ok(Preview::Compared(reference,results))=>{self.reference=reference;self.comparisons=results;self.status.clear();}
                    Ok(Preview::Merged(review,request))=>self.accept_pair(review,request),
                    Ok(Preview::Validated(report))=>{self.status=format!("{} blocks · {} errors · {} warnings",report.cues,report.errors,report.warnings);self.validation=Some(report);}
                    Ok(Preview::Editor(editor,message))=>{self.editor=*editor;self.status=message;}
                    Ok(Preview::Cues(cues))=>{self.status=format!("{} cues ready.",cues.len());self.output=cues;}
                    Ok(Preview::Cleaned(cues,stats))=>{self.status=format!("{} cues · {} trimmed · {} duplicates removed{}",cues.len(),stats.trimmed,stats.duplicates,if stats.reordered{" · sorted by start time"}else{""});self.output=cues;}
                    Ok(Preview::Converted{original,encoding,cues})=>{self.status=format!("{} cues · {} → UTF-8",cues.len(),encoding.label());self.converted=Some(original);self.output=cues;}Err(e)=>{self.status=e;self.output.clear();}}}
                Err(mpsc::TryRecvError::Disconnected)=>{self.pending=None;self.model_cancel=None;self.status="Worker stopped".into();}
                Err(mpsc::TryRecvError::Empty)=>{ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));}
            }
        }
        if self.page==3 && (self.library_edit || self.editor.loaded()) {self.show_editor(ui);return;}
        if self.page==1 {self.show_dual(ui,recent);return;}
        crate::theme::page_heading(ui,"Subtitle tools");
        let valid_srt=|p:&PathBuf|crate::subtitle_formats::Format::from_path(p)==Ok(crate::subtitle_formats::Format::Srt);
        let busy=self.pending.is_some();
        let mut changed=false;
        let reserve=if self.output.is_empty() && self.validation.is_none() {104.0} else {228.0};
        let control_height=(ui.available_height()-reserve).max(112.0);
        egui::ScrollArea::vertical().id_salt("tool_options")
            .max_height(control_height).auto_shrink([false,true]).show(ui,|ui|{
        ui.add_enabled_ui(!busy,|ui|{
            ui.horizontal_wrapped(|ui|{
                for (i,label,icon) in [
                    (0,"Timing",Icon::Clock),
                    (2,"Encoding",Icon::TextFont),(3,"Editor",Icon::Edit),
                    (4,"Format",Icon::DocumentText),(5,"Cleaning",Icon::Broom),
                    (6,"Validation",Icon::ShieldCheckmark),(7,"Sync",Icon::ArrowSync),
                ] {
                    if icons::choice(ui,icon,label,self.page==i).clicked() && self.page!=i {
                        self.page=i;
                        changed=true;
                    }
                }
            });
            surface(ui,|ui|{
                    if self.page==7 {
                        let entering=changed;
                        changed|=self.configure_sync(ui,entering);
                    }else{
                        changed|=picker(ui,"Subtitle file",&mut self.primary,self.page==4);
                        changed|=encoding_picker(ui,"primary_encoding",&mut self.encoding);
                    }
                if self.page==0{
                    ui.horizontal_wrapped(|ui|{let offset_label=ui.label("Offset (ms)");changed|=ui.add(egui::DragValue::new(&mut self.offset).speed(10.0)).labelled_by(offset_label.id).changed();if ui.button("−500").clicked(){self.offset=self.offset.saturating_sub(500);changed=true;}if ui.button("+500").clicked(){self.offset=self.offset.saturating_add(500);changed=true;}});
                    ui.label("Positive delays subtitles; negative advances them. Cues before zero are clipped or removed.");
                }else if self.page==2{ui.label("Convert to UTF-8 without changing timestamps, cue numbering or line endings. Choose the source encoding manually if Auto fails.");}else if self.page==4{
                    ui.label("Converts dialogue and timing only. Styles, positioning, effects and metadata are discarded. ASS/SSA uses centisecond timestamps.");
                    egui::ComboBox::from_id_salt("target_format").selected_text(self.format.label()).show_ui(ui,|ui|{
                        for f in crate::subtitle_formats::Format::ALL{changed|=ui.selectable_value(&mut self.format,f,f.label()).changed();}
                    });
                }else if self.page==5{
                    ui.label("Clean an SRT without guessing which dialogue should be removed. Cue numbers are regenerated on export.");
                    ui.horizontal(|ui|{changed|=crate::theme::toggle(ui,&mut self.clean_options.trim,"Trim trailing spaces and tabs").changed();ui.label("Trim trailing spaces and tabs");});
                    ui.horizontal(|ui|{changed|=crate::theme::toggle(ui,&mut self.clean_options.duplicates,"Remove exact duplicate cues").changed();ui.label("Remove exact duplicate cues");});
                    ui.horizontal(|ui|{changed|=crate::theme::toggle(ui,&mut self.clean_options.sort,"Sort by start time (optional)").changed();ui.label("Sort by start time (optional)");});
                    ui.label("Repeated dialogue with different timing is retained. Accessibility captions and formatting are preserved.");
                }else if self.page==6{ui.weak("Check timing, formatting and readability without changing the file."); ui.collapsing("Readability limits",|ui|{ui.label("Warnings flag cues outside 0.5–7 seconds or above 20 characters per second, including markup.");});}else if self.page==3{
                    changed|=picker(ui,"Read-only SRT reference (optional)",&mut self.editor_reference,false);
                    ui.weak("Match dialogue by time. Save a copy to keep your original file.");
                }
            });
        });
        });
        if changed{self.clear_preview();}
        egui::ScrollArea::vertical().id_salt(("tool_output",self.page))
            .auto_shrink([false,false]).show(ui,|ui|{
        let ready=self.primary.as_ref().is_some_and(|p|if self.page==4{crate::subtitle_formats::Format::from_path(p).is_ok()}else{valid_srt(p)})&&(self.page!=7||self.secondary.as_ref().is_some_and(valid_srt));
        if self.primary.is_some()&&!ready&&!busy{ui.label("Select supported source files for this tool.");}
        let (icon,action)=match self.page {
            3=>(Icon::FolderOpen,"Load subtitle"),
            6=>(Icon::ShieldCheckmark,"Validate subtitle"),
            _=>(Icon::DocumentSearch,"Generate preview"),
        };
        if icons::primary(ui,icon,action,ready&&!busy,0.).clicked(){
            self.clear_preview();
            self.status="Processing…".into();
            let edit_reference=self.editor_reference.clone();
            let a=self.primary.clone().unwrap();let b=self.secondary.clone();let page=self.page;let offset=self.offset;let encoding=self.encoding;let secondary_encoding=self.secondary_encoding;let clean_options=self.clean_options;let sync_drift=self.sync_drift;
            let timing=(page==7 && self.sync_panel.enabled).then(||self.sync_panel.settings.clone());
            let (tx,rx)=mpsc::channel();self.pending=Some(rx);let ctx=ui.ctx().clone();
            std::thread::spawn(move||{
                let result=if page==7{read(&a,encoding).and_then(|source|{let reference=read(&b.ok_or("Select reference subtitle")?,secondary_encoding)?;if let Some(settings)=timing{
                        return Ok(Preview::Timing(Box::new(settings.inspect(source,reference))));
                    }
                    crate::subtitle_sync::synchronize(&source,&reference,sync_drift).map(|(cues,e)|Preview::Synced(cues,e))})}else if page==6{read_text(&a,encoding).map(|(text,_)|Preview::Validated(crate::subtitle_validate::validate(&text)))}else if page==5{read(&a,encoding).map(|cues|{let (cues,stats)=crate::subtitle_clean::clean(cues,clean_options);Preview::Cleaned(cues,stats)})}else if page==4{read_text(&a,encoding).and_then(|(text,_)|crate::subtitle_formats::parse(&text,crate::subtitle_formats::Format::from_path(&a)?)).map(Preview::Cues)}else if page==3{editor_session::standalone(&a,encoding,edit_reference)}else if page==2{read_text(&a,encoding).and_then(|(original,encoding)|{let cues=parse_srt(&original)?;Ok(Preview::Converted{original,encoding,cues})})}else{
                    read(&a,encoding).and_then(|track|subtitle_ops::shift(&track,offset)).map(Preview::Cues)
                };
                let _=tx.send(result);ctx.request_repaint();
            });
        }
        if busy{ui.spinner();}
        if !self.status.is_empty(){ui.label(&self.status);}
        if self.page==6{
            if let Some(report)=&self.validation{
                if report.errors==0&&report.warnings==0{ui.label("No issues detected by the implemented checks.");}
                if report.errors+report.warnings>report.issues.len(){ui.label("Showing first 2,000 findings; summary counts include all detected findings.");}
                ui.scope(|ui|{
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
        if self.page==7 && self.sync_panel.enabled && self.output.is_empty(){self.sync_panel.review(ui);}
        if !self.output.is_empty()||self.converted.is_some(){
            let save=ui.add_enabled(!busy,icons::button(ui,Icon::Save,if self.page==4{"Save subtitle…"}else{"Save as SRT…"})).clicked();
            if save {
                let ext=if self.page==4{self.format.ext()}else{"srt"};
                let filename=if self.page==4{format!("converted.{ext}")}else{match self.page{0=>"shifted.srt",5=>"cleaned.srt",7=>"synchronized.srt",_=>"converted-utf8.srt"}.to_owned()};
                if let Some(path)=rfd::FileDialog::new().add_filter("Subtitle",&[ext]).set_file_name(filename).save_file(){
                    if path.extension().and_then(|e|e.to_str()).is_none_or(|e|!e.eq_ignore_ascii_case(ext)){self.status=format!("Choose a .{ext} filename.");return;}
                    let text=if self.page==4{
                        match crate::subtitle_formats::write(&self.output,self.format){Ok(t)=>t,Err(e)=>{self.status=e;return;}}
                    }else{self.converted.clone().unwrap_or_else(||write_srt(&self.output))};
                    let result=save_new(&path,text.as_bytes());
                    self.status=match result{Ok(())=>"Saved new subtitle file.".into(),Err(e)=>format!("Save failed (existing files are never overwritten): {e}")};
                }
            }
            if self.page==7 && self.sync_panel.enabled{self.sync_panel.review(ui);return;}
            ui.heading("Preview");
            if self.output.len()>200{ui.label("Showing first 200 cues. Export includes all cues.");}
            ui.scope(|ui|{
                for c in self.output.iter().take(200){
                    ui.label(egui::RichText::new(format!("{:.3} – {:.3} s",c.start_ms as f64/1000.0,c.end_ms as f64/1000.0)).weak());
                    crate::subtitle_display::show(ui,&c.text,false);
                    ui.separator();
                }
            });
        }
        });
    }
}

#[cfg(test)]
mod handoff_tests {
    use super::*;
    #[test]
    fn compare_keeps_multiline_text_and_missing_track() {
        let cue=|start_ms,end_ms,text:&str|Cue{start_ms,end_ms,text:text.to_owned()};
        let top=[cue(0,2000,"Guten\nMorgen")];
        let bottom=[cue(1000,2000,"صباح الخير")];
        let output=subtitle_ops::merge_tracks(&top,&bottom).unwrap();
        assert_eq!(output.lines(0),("Guten\nMorgen",""));
        assert_eq!(output.lines(1),("Guten\nMorgen","صباح الخير"));
    }

    #[test]
    fn download_handoff_respects_in_flight_work_and_invalidates_old_output() {
        let mut recent=crate::recent_tracks::RecentTracks::default();
        recent.remember(2,"DE".into(),vec!["Film/de.srt".into()]);
        recent.remember(2,"AR".into(),vec!["Film/ar.srt".into()]);
        let mut tools=Tools::default();
        let (_tx,rx)=mpsc::channel();
        tools.pending=Some(rx);
        assert!(!tools.load_downloads(&recent));
        tools.pending=None;
        tools.converted=Some("previous preview".into());
        tools.shifted=true;
        tools.gaps_only=true;
        tools.preview_page=5;
        tools.secondary_encoding=Encoding::Windows1256;
        assert!(tools.load_downloads(&recent));
        assert_eq!(tools.page,1);
        assert_eq!(tools.primary,Some("Film/de.srt".into()));
        assert_eq!(tools.secondary,Some("Film/ar.srt".into()));
        assert_eq!(tools.secondary_encoding,Encoding::Auto);
        assert!(tools.converted.is_none());
        assert!(!tools.shifted && !tools.gaps_only && tools.review.is_none());
        assert_eq!(tools.preview_page,0);
    }
}
