use crate::icons::{self,Icon};
use eframe::egui;
use std::{path::PathBuf,io::{Read,Write},sync::mpsc::{self,Receiver}};
use crate::{subtitle_text::{Cue,parse_srt,write_srt},subtitle_ops,subtitle_encoding::{self,Encoding},theme::surface};
#[derive(Default)]
pub(crate) struct Tools{
    preview_pair:bool,
    comparison:Vec<(String,String)>,
    stacked:bool,
    gaps_only:bool,
    merge_tolerance:Option<u64>,
    merge_format:crate::subtitle_formats::Format,
    separate_positions:bool,
    tracks:Option<(Vec<Cue>,Vec<Cue>)>,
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
enum Preview{Merged{top:Vec<Cue>,bottom:Vec<Cue>,output:Vec<Cue>,adjusted:usize,comparison:Vec<(String,String)>},Synced(Vec<Cue>,crate::subtitle_sync::Estimate),Validated(crate::subtitle_validate::Report),Cues(Vec<Cue>),Cleaned(Vec<Cue>,crate::subtitle_clean::Stats),Converted{original:String,encoding:Encoding,cues:Vec<Cue>}}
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
    ui.horizontal_wrapped(|ui|{
        let label=ui.label("Source encoding");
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
// Preserve the two sources separately, even for multiline dialogue.
fn comparison_rows(top:&[Cue],bottom:&[Cue],output:&[Cue])->Vec<(String,String)> {
    let count=output.len().min(200);
    let mut rows=vec![(String::new(),String::new());count];
    let intervals=&output[..count];
    for (track,upper) in [(top,true),(bottom,false)] {
        for cue in track {
            let start=intervals.partition_point(|c|c.end_ms<=cue.start_ms);
            for i in start..count {
                if intervals[i].start_ms>=cue.end_ms {break;}
                let cell=if upper {&mut rows[i].0}else{&mut rows[i].1};
                if !cell.is_empty(){cell.push('\n');}
                cell.push_str(&cue.text);
            }
        }
    }
    rows
}

impl Tools{
    pub(crate) fn dual()->Self {Self{page:1,..Default::default()}}

    pub(crate) fn has_unsaved_edits(&self)->bool{self.editor.has_edits()}
    pub(crate) fn discard_edits(&mut self){self.editor.reset();self.output.clear();self.discard_confirm=false;self.status="Edits discarded. Reload the source file.".into();}
    pub(crate) fn can_load_downloads(&self) -> bool {
        self.pending.is_none() && !self.has_unsaved_edits()
    }

    pub(crate) fn load_downloads(&mut self,recent:&crate::recent_tracks::RecentTracks) -> bool {
        if !self.can_load_downloads() || recent.count()==0 {return false;}
        let (top,bottom)=recent.suggestion();
        self.page=1;
        self.primary=top;
        self.preview_pair=bottom.is_some();
        self.secondary=bottom;
        self.encoding=Encoding::Auto;
        self.secondary_encoding=Encoding::Auto;
        self.discard_confirm=false;
        self.clear_preview();
        true
    }

    fn clear_preview(&mut self) {
        self.output.clear();
        self.tracks=None;
        self.comparison.clear();
        self.gaps_only=false;
        self.converted=None;
        self.validation=None;
        self.status.clear();
        self.editor.reset();
    }

    pub(crate) fn show(&mut self,ui:&mut egui::Ui,recent:&mut crate::recent_tracks::RecentTracks){
        if let Some(rx)=&self.pending{
            match rx.try_recv(){
                Ok(result)=>{self.pending=None;match result{Ok(Preview::Synced(cues,e))=>{self.status=format!("{} cues · offset {:+.0} ms · speed factor {:.5} · {}/{} consistent matches · median residual {:.0} ms",cues.len(),e.offset_ms,e.scale,e.anchors,e.matched,e.residual_ms);self.output=cues;}
                    Ok(Preview::Merged{top,bottom,output,adjusted,comparison})=>{
                        self.comparison=comparison;
                        self.status=format!("{} top · {} bottom · {} adjusted · {} preview intervals",
                            top.len(),bottom.len(),adjusted,output.len());
                        self.tracks=Some((top,bottom));
                        self.output=output;
                    }
                    Ok(Preview::Validated(report))=>{self.status=format!("{} blocks · {} errors · {} warnings",report.cues,report.errors,report.warnings);self.validation=Some(report);}
                    Ok(Preview::Cues(cues))=>{self.status=format!("{} cues ready.",cues.len());self.output=cues;}
                    Ok(Preview::Cleaned(cues,stats))=>{self.status=format!("{} cues · {} trimmed · {} duplicates removed{}",cues.len(),stats.trimmed,stats.duplicates,if stats.reordered{" · sorted by start time"}else{""});self.output=cues;}
                    Ok(Preview::Converted{original,encoding,cues})=>{self.status=format!("{} cues · {} → UTF-8",cues.len(),encoding.label());self.converted=Some(original);self.output=cues;}Err(e)=>{self.status=e;self.output.clear();}}}
                Err(mpsc::TryRecvError::Disconnected)=>{self.pending=None;self.status="Worker stopped".into();}
                Err(mpsc::TryRecvError::Empty)=>{ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));}
            }
        }
        crate::theme::page_heading(ui,if self.page==1{"Dual subtitles"}else{"Subtitle tools"});
        let valid_srt=|p:&PathBuf|crate::subtitle_formats::Format::from_path(p)==Ok(crate::subtitle_formats::Format::Srt);
        let busy=self.pending.is_some();
        let mut changed=false;
        let editing=self.page==3&&self.editor.has_edits();
        let reserve=if self.output.is_empty() && self.validation.is_none() {104.0} else {228.0};
        let control_height=(ui.available_height()-reserve).max(112.0);
        egui::ScrollArea::vertical().id_salt("tool_options")
            .max_height(control_height).auto_shrink([false,true]).show(ui,|ui|{
        ui.add_enabled_ui(!busy&&!editing,|ui|{
            if self.page!=1 {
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
            }
            surface(ui,|ui|{
                if self.page==1 {
                    let mut track = |ui:&mut egui::Ui, top:bool| {
                        let (name,path,encoding)=if top {
                            ("Top track",&mut self.primary,&mut self.encoding)
                        }else{
                            ("Bottom track",&mut self.secondary,&mut self.secondary_encoding)
                        };
                        let language=path.as_ref().and_then(|p|recent.language(p));
                        let label=language.map(|s|format!("{name} · {}",crate::theme::language_name(s)))
                            .unwrap_or_else(||name.to_owned());
                        let browsed=picker(ui,&label,path,false);
                        let selected=path.is_none() && recent.picker(ui,top,path);
                        if browsed || selected {
                            *encoding=Encoding::Auto;
                            changed=true;
                            self.preview_pair=true;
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
                        if ui.add_enabled(self.primary.is_some()||self.secondary.is_some(),icons::button(ui,Icon::ArrowSwap,"Swap tracks")).clicked() {
                            std::mem::swap(&mut self.primary,&mut self.secondary);
                            std::mem::swap(&mut self.encoding,&mut self.secondary_encoding);
                            self.preview_pair=true;
                            changed=true;
                        }
                    });
                    ui.collapsing("Timing, encoding and downloads",|ui|{
                        ui.horizontal_wrapped(|ui|{
                        let tolerance_label=ui.label("Timing tolerance (ms)");
                        changed |= ui.add(egui::DragValue::new(self.merge_tolerance.get_or_insert(200)).range(0..=1000)).labelled_by(tolerance_label.id).changed();
                        ui.weak("Top track sets timing. Use 0 for exact timing.");
                        });
                        ui.label("Top track");
                        changed |= encoding_picker(ui,"primary_encoding",&mut self.encoding);
                        ui.label("Bottom track");
                        changed |= encoding_picker(ui,"secondary_encoding",&mut self.secondary_encoding);
                        if recent.count()>0 && ui.button("Clear recent list").clicked(){recent.clear();}
                    });
                    if self.primary.is_none() || self.secondary.is_none() {
                        ui.weak("Choose a top and a bottom SRT file to preview the merge.");
                    }
                    if let (Some(a),Some(b))=(&self.primary,&self.secondary) {
                        if a==b {
                            ui.colored_label(ui.visuals().error_fg_color,"Choose two different files.");
                        } else if !valid_srt(a)||!valid_srt(b) {
                            ui.colored_label(ui.visuals().error_fg_color,"Choose two SRT files.");
                        } else if a.parent()!=b.parent() {
                            ui.colored_label(ui.visuals().warn_fg_color,"Different folders. Check the title and episode.");
                        }
                    }
                    ui.horizontal_wrapped(|ui|{
                        use crate::subtitle_formats::Format;
                        ui.label("Export");
                        for (format,label) in [(Format::Srt,"SRT"),(Format::Vtt,"WebVTT"),(Format::Ass,"ASS")] {
                            ui.selectable_value(&mut self.merge_format,format,label);
                        }
                        if self.merge_format==Format::Ass {
                            ui.checkbox(&mut self.separate_positions,"Separate top and bottom positions");
                        }
                    });
                } else {
                    changed|=picker(ui,if self.page==7{"Subtitle to synchronize"}else{"Subtitle file"},&mut self.primary,self.page==4);
                    changed|=encoding_picker(ui,"primary_encoding",&mut self.encoding);
                }
                if self.page==7{
                    changed|=picker(ui,"Correctly timed reference (same language)",&mut self.secondary,false);
                    changed|=encoding_picker(ui,"reference_encoding",&mut self.secondary_encoding);
                    changed|=crate::theme::toggle(ui,&mut self.sync_drift,"Correct gradual timing drift").changed();
                    ui.label("Correct gradual timing drift (optional; otherwise offset only)");
                    ui.label("Matches unique dialogue across both SRT files. Requires the same dialogue and edition; inconsistent matches are rejected. No audio analysis.");
                }
                else if self.page==0{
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
                }else if self.page==6{ui.weak("Check timing, formatting and readability without changing the file."); ui.collapsing("Readability limits",|ui|{ui.label("Warnings flag cues outside 0.5–7 seconds or above 20 characters per second, including markup.");});}else if self.page==3{ui.label("Load an SRT and select a cue to edit its text and timestamps.");}
            });
        });
        });
        if changed{self.clear_preview();}
        egui::ScrollArea::vertical().id_salt(("tool_output",self.page))
            .auto_shrink([false,false]).show(ui,|ui|{
        let ready=(self.page!=1 || self.primary!=self.secondary) && self.primary.as_ref().is_some_and(|p|if self.page==4{crate::subtitle_formats::Format::from_path(p).is_ok()}else{valid_srt(p)})&&(![1,7].contains(&self.page)||self.secondary.as_ref().is_some_and(valid_srt));
        if self.primary.is_some()&&!ready&&!busy&&self.page!=1{ui.label("Select supported source files for this tool.");}
        if editing&&ui.button("Discard edits…").clicked(){self.discard_confirm=true;}
        if self.discard_confirm{ui.group(|ui|{ui.label("Discard all unsaved changes?");ui.horizontal_wrapped(|ui|{
            if ui.button("Keep editing").clicked(){self.discard_confirm=false;}
            if ui.button("Discard changes").clicked(){self.discard_edits();}
        });});}
        let (icon,action)=match self.page {
            3=>(Icon::FolderOpen,"Load subtitle"),
            6=>(Icon::ShieldCheckmark,"Validate subtitle"),
            _=>(Icon::DocumentSearch,"Generate preview"),
        };
        let automatic=std::mem::take(&mut self.preview_pair) && self.page==1 && ready && !busy;
        let manual=self.page!=1 || (!busy && self.output.is_empty() && !automatic);
        if automatic || (manual && icons::primary(ui,icon,action,ready&&!busy&&!editing,0.).clicked()){
            self.clear_preview();
            self.status="Processing…".into();
            let tolerance=self.merge_tolerance.unwrap_or(200);
            let a=self.primary.clone().unwrap();let b=self.secondary.clone();let page=self.page;let offset=self.offset;let encoding=self.encoding;let secondary_encoding=self.secondary_encoding;let clean_options=self.clean_options;let sync_drift=self.sync_drift;
            let (tx,rx)=mpsc::channel();self.pending=Some(rx);let ctx=ui.ctx().clone();
            std::thread::spawn(move||{
                let result=if page==7{read(&a,encoding).and_then(|source|{let reference=read(&b.ok_or("Select reference subtitle")?,secondary_encoding)?;crate::subtitle_sync::synchronize(&source,&reference,sync_drift).map(|(cues,e)|Preview::Synced(cues,e))})}else if page==6{read_text(&a,encoding).map(|(text,_)|Preview::Validated(crate::subtitle_validate::validate(&text)))}else if page==5{read(&a,encoding).map(|cues|{let (cues,stats)=crate::subtitle_clean::clean(cues,clean_options);Preview::Cleaned(cues,stats)})}else if page==4{read_text(&a,encoding).and_then(|(text,_)|crate::subtitle_formats::parse(&text,crate::subtitle_formats::Format::from_path(&a)?)).map(Preview::Cues)}else if page==3{read(&a,encoding).map(Preview::Cues)}else if page==2{read_text(&a,encoding).and_then(|(original,encoding)|{let cues=parse_srt(&original)?;Ok(Preview::Converted{original,encoding,cues})})}else if page==0 {
                    read(&a,encoding).and_then(|track|subtitle_ops::shift(&track,offset)).map(Preview::Cues)
                } else {
                    read(&a,encoding).and_then(|top|{
                        let mut bottom=read(&b.ok_or("Select second track")?,secondary_encoding)?;
                        let original: Vec<_>=bottom.iter().map(|c|(c.start_ms,c.end_ms)).collect();
                        subtitle_ops::align_bottom(&top,&mut bottom,tolerance)?;
                        let adjusted=bottom.iter().zip(original)
                            .filter(|(cue,t)| (cue.start_ms,cue.end_ms)!=*t).count();
                        let output=subtitle_ops::merge(&top,&bottom)?;
                        let comparison=comparison_rows(&top,&bottom,&output);
                        Ok(Preview::Merged{top,bottom,output,adjusted,comparison})
                    })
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
        if !self.output.is_empty()||self.converted.is_some(){
            let positioned=self.page==1 && self.merge_format==crate::subtitle_formats::Format::Ass && self.separate_positions;
            if positioned {
                ui.weak("Preview shows reading order. ASS players place the two tracks at opposite edges.");
            }
            let save=if self.page==1 {
                icons::primary(ui,Icon::Save,&format!("Export {}…",self.merge_format.ext().to_uppercase()),!busy,0.).clicked()
            } else {
                ui.add_enabled(!busy&&(self.page!=3||self.editor.can_export()),icons::button(ui,Icon::Save,if self.page==4{"Save subtitle…"}else{"Save as SRT…"})).clicked()
            };
            if save {
                let ext=if self.page==4{self.format.ext()}else if self.page==1{self.merge_format.ext()}else{"srt"};
                let filename=if self.page==4{format!("converted.{ext}")}else if self.page==1{format!("bilingual.{ext}")}else{match self.page{0=>"shifted.srt",3=>"edited.srt",5=>"cleaned.srt",7=>"synchronized.srt",_=>"converted-utf8.srt"}.to_owned()};
                if let Some(path)=rfd::FileDialog::new().add_filter("Subtitle",&[ext]).set_file_name(filename).save_file(){
                    if path.extension().and_then(|e|e.to_str()).is_none_or(|e|!e.eq_ignore_ascii_case(ext)){self.status=format!("Choose a .{ext} filename.");return;}
                    let text=if positioned {
                        let Some((top,bottom))=&self.tracks else {self.status="Generate preview again.".into();return;};
                        match crate::subtitle_formats::positioned_ass(top,bottom) {
                            Ok(text)=>text,
                            Err(e)=>{self.status=e;return;}
                        }
                    }else if self.page==4||(self.page==1&&self.merge_format!=crate::subtitle_formats::Format::Srt){let format=if self.page==1{self.merge_format}else{self.format};match crate::subtitle_formats::write(&self.output,format){Ok(t)=>t,Err(e)=>{self.status=e;return;}}}else{self.converted.clone().unwrap_or_else(||write_srt(&self.output))};
                    let result=save_new(&path,text.as_bytes());
                    self.status=match result{Ok(())=>{self.editor.mark_saved();"Saved new subtitle file.".into()},Err(e)=>format!("Save failed (existing files are never overwritten): {e}")};
                }
            }
            if self.page==3{self.editor.show(ui,&mut self.output);return;}
            if self.page==1 {
                let gaps=self.comparison.iter().filter(|(a,b)|a.is_empty()||b.is_empty()).count();
                ui.horizontal_wrapped(|ui|{
                    ui.selectable_value(&mut self.stacked,false,"Compare");
                    ui.selectable_value(&mut self.stacked,true,"Playback preview");
                    if gaps>0 {ui.checkbox(&mut self.gaps_only,format!("One track only ({gaps})"));}
                });
                if !self.stacked && ui.available_width()>=480. {
                    ui.columns(2,|cols|{
                        for (i,path) in [&self.primary,&self.secondary].into_iter().enumerate(){
                            let lang=path.as_ref().and_then(|p|recent.language(p)).map(crate::theme::language_name);
                            cols[i].strong(lang.unwrap_or(if i==0{"Top track"}else{"Bottom track"}));
                        }
                    });
                }
            }else{ui.heading("Preview");}
            if self.output.len()>200{ui.label("Showing first 200 cues. Export includes all cues.");}
            ui.scope(|ui|{
                for (i,c) in self.output.iter().take(200).enumerate(){
                    let pair=self.comparison.get(i);
                    if self.gaps_only && pair.is_some_and(|(a,b)|!a.is_empty()&&!b.is_empty()){continue;}
                    ui.label(egui::RichText::new(format!("{:.3} – {:.3} s",c.start_ms as f64/1000.0,c.end_ms as f64/1000.0)).weak());
                    if let Some((a,b))=pair.filter(|_|!self.stacked){
                        let line=|ui:&mut egui::Ui,text:&str|{
                            if text.is_empty(){ui.colored_label(ui.visuals().warn_fg_color,"No dialogue");}
                            else{crate::subtitle_display::show(ui,text,false);}
                        };
                        if ui.available_width()>=480. {
                            ui.columns(2,|cols|{line(&mut cols[0],a);line(&mut cols[1],b);});
                        }else{
                            ui.weak("Top");line(ui,a);ui.weak("Bottom");line(ui,b);
                        }
                    }else{crate::subtitle_display::show(ui,&c.text,self.page==1);}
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
        let output=subtitle_ops::merge(&top,&bottom).unwrap();
        let rows=comparison_rows(&top,&bottom,&output);
        assert_eq!(rows[0],("Guten\nMorgen".into(),String::new()));
        assert_eq!(rows[1],("Guten\nMorgen".into(),"صباح الخير".into()));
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
        tools.secondary_encoding=Encoding::Windows1256;
        assert!(tools.load_downloads(&recent));
        assert_eq!(tools.page,1);
        assert_eq!(tools.primary,Some("Film/de.srt".into()));
        assert_eq!(tools.secondary,Some("Film/ar.srt".into()));
        assert_eq!(tools.secondary_encoding,Encoding::Auto);
        assert!(tools.converted.is_none());
    }
}
