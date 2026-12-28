use crate::icons::{self,Icon};
use eframe::egui;
use std::{path::PathBuf,io::{Read,Write},sync::mpsc::{self,Receiver}};
use crate::{subtitle_text::{Cue,parse_srt},subtitle_encoding::Encoding};
mod dual;
mod sync_panel;
mod editor_session;
mod workspace;
#[cfg(test)] mod drop_tests;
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
    destination:Option<crate::editor_ui::Destination>,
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
    editor:crate::editor_ui::Editor,sync_drift:bool,validation:Option<crate::subtitle_validate::Report>,page:usize,encoding:Encoding,secondary_encoding:Encoding,primary:Option<PathBuf>,secondary:Option<PathBuf>,output:Vec<Cue>,status:String,
    inspect_open:bool,
    import_open:bool,
    import_path:Option<PathBuf>,
    import_message:String,
    library_edit:bool,editor_back:bool,saved_copy:Option<PathBuf>,editor_reference:Option<PathBuf>,
    pending:Option<Receiver<Result<Preview,String>>>,
}
pub(crate) fn save_new(path:&std::path::Path,bytes:&[u8])->std::io::Result<()>{
    let mut file=std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    let result=file.write_all(bytes).and_then(|_|file.sync_all());
    drop(file);
    if result.is_err(){let _=std::fs::remove_file(path);}
    else if crate::subtitle_formats::Format::from_path(path).is_ok() {
        let _=crate::inventory::decode_subtitle(path,bytes,Encoding::Auto,None);
    }
    result
}
enum Preview{Timing(Box<sync_panel::Inspection>),Transferred(String),Editor(Box<crate::editor_ui::Editor>,String),Semantic(PathBuf,Encoding,Box<crate::dual_subtitles::Review>),Compared(Option<PathBuf>,Vec<(PathBuf,usize,String)>),Merged(Box<crate::dual_subtitles::Review>,PairRequest),Synced(Vec<Cue>,crate::subtitle_sync::Estimate)}
pub(crate) fn read_text(path:&PathBuf,encoding:Encoding)->Result<(String,Encoding),String>{
    read_text_with_language(path,encoding,None)
}
pub(crate) fn read_text_with_language(path:&PathBuf,encoding:Encoding,lang:Option<&str>)->Result<(String,Encoding),String>{
    let mut bytes=Vec::new();
    std::fs::File::open(path).map_err(|e|e.to_string())?.take(4*1024*1024+1).read_to_end(&mut bytes).map_err(|e|e.to_string())?;
    if bytes.len()>4*1024*1024{return Err("Subtitle exceeds 4 MiB".into());}
    crate::inventory::decode_subtitle(path,&bytes,encoding,lang).map(|(text,info)|(text,info.encoding))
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
        self.editor.loaded() || self.review.is_some() || !self.output.is_empty() || self.inspect_open
    }
    pub(crate) fn has_unsaved_edits(&self)->bool{self.editor.has_edits()}
    pub(crate) fn discard_edits(&mut self){self.editor.reset();self.output.clear();self.library_edit=false;self.status="Edits discarded. Reload the source file.".into();}
    pub(crate) fn can_load_downloads(&self) -> bool {
        self.pending.is_none() && !self.editor.busy() && !self.inspect_open && !self.import_open && !self.has_unsaved_edits()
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

    #[cfg(test)]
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
        self.inspect_open=false;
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
                    Ok(Preview::Editor(editor,message))=>{if editor.reference_code().is_none(){self.editor_reference=None;}self.editor=*editor;self.status=message;}
                    Err(e)=>{self.status=e;self.output.clear();}}}
                Err(mpsc::TryRecvError::Disconnected)=>{self.pending=None;self.model_cancel=None;self.status="Worker stopped".into();}
                Err(mpsc::TryRecvError::Empty)=>{ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));}
            }
        }
        if self.page==1 { self.show_dual(ui,recent); }
        else { self.show_editor(ui,recent); }
    }
}

#[cfg(test)]
mod handoff_tests {
    use super::*;
    use crate::subtitle_ops;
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
        tools.output.push(Cue{start_ms:0,end_ms:1,text:"old".into()});
        tools.shifted=true;
        tools.gaps_only=true;
        tools.preview_page=5;
        tools.secondary_encoding=Encoding::Windows1256;
        assert!(tools.load_downloads(&recent));
        assert_eq!(tools.page,1);
        assert_eq!(tools.primary,Some("Film/de.srt".into()));
        assert_eq!(tools.secondary,Some("Film/ar.srt".into()));
        assert_eq!(tools.secondary_encoding,Encoding::Auto);
        assert!(tools.output.is_empty());
        assert!(!tools.shifted && !tools.gaps_only && tools.review.is_none());
        assert_eq!(tools.preview_page,0);
    }
}
