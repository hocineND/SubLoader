use crate::icons::Icon;
use crate::{preferences, settings_ui, icons::navigation_button, model::Subtitle, workers::{PendingQuery,SearchResult,DownloadResult},feedback::Feedback, theme::apply_theme};
use eframe::egui;
use std::{sync::mpsc::{self,Receiver},time::{Duration,Instant}};
// Shared by the sidebar and the focused workspace. Two existing deep links
// remain available without repeating nested destinations in the sidebar.
const NAVIGATION:[(usize,&str,Icon,egui::Key,u8);8]=[
    (0,"Search",Icon::Search,egui::Key::Num1,1),
    (1,"Library",Icon::Library,egui::Key::Num2,2),
    (7,"Downloads",Icon::ArrowDownload,egui::Key::Num8,8),
    (3,"Editor",Icon::Edit,egui::Key::Num3,3),
    (4,"Translation",Icon::Translate,egui::Key::Num4,4),
    (6,"Dual subtitles",Icon::Merge,egui::Key::Num7,7),
    (5,"Extensions",Icon::PuzzlePiece,egui::Key::Num5,5),
    (2,"Settings",Icon::Settings,egui::Key::Num6,6),
];

pub(crate) struct App {
    pub(crate) video:Option<crate::search_ui::video_input::Draft>,
    pub(crate) video_error:String,
    pub(crate) recent:crate::recent_tracks::RecentTracks,
    pub(crate) posters:crate::posters::Picker,
    pub(crate) dual:crate::tools_ui::Tools,
    pub(crate) tools:crate::tools_ui::Tools,
    batch:crate::tools_ui::Tools,
    extensions:crate::extensions_ui::Extensions,
    pub(crate) downloads:crate::downloads::Downloads,
    pub(crate) translation:crate::translation_ui::Translation,
    pub(crate) library:crate::library_ui::Library,
    pub(crate) saved:crate::saved_ui::Saved,
    close_confirm:bool,
    pub(crate) mica_active:bool,backdrop_state:Option<(bool,bool)>,
    pub(crate) media:crate::model::Media, pub(crate) result_media:crate::model::Media,
    pub(crate) search_generation:u64,pub(crate) focus_search:bool, pub(crate) search_running:bool, pub(crate) search_provider:crate::search_ui::Provider, pub(crate) result_language:String,
    pub(crate) settings: bool, pub(crate) sidebar_collapsed: bool, pub(crate) result_language_filter:String, pub(crate) dark: bool, pub(crate) styled: bool, pub(crate) searched: bool, pub(crate) result_filter: String,
    pub(crate) prefs: preferences::Preferences, pub(crate) saved_prefs: preferences::Preferences, pub(crate) settings_page: usize, pub(crate) page: usize, pub(crate) saved_key: String, pub(crate) saved_os_key: String,
    pub(crate) index: Option<std::path::PathBuf>, pub(crate) blob: Option<std::path::PathBuf>,
    pub(crate) key: String, pub(crate) os_key: String, pub(crate) ss_key:String,saved_ss_key:String, pub(crate) title: String, pub(crate) lang: String, pub(crate) season: String, pub(crate) episode: String,
    pub(crate) result_title: String, pub(crate) result_season: String, pub(crate) result_episode: String,
    pub(crate) updater:crate::updates::Updater,
    pub(crate) results: Vec<Subtitle>,pub(crate) results_view:crate::results_ui::ResultsView, pub(crate) search_pending: Option<PendingQuery<SearchResult>>,pub(crate) download_pending:Option<Receiver<DownloadResult>>,pub(crate) search_feedback:Feedback,pub(crate) download_feedback:Feedback,pub(crate) credential_feedback:Feedback,preference_feedback:Feedback,prefs_observed:preferences::Preferences,prefs_changed_at:Instant,
}
impl Default for App {
    fn default() -> Self {
        let prefs=preferences::load();
        let key=preferences::load_key("SubDL");
        let ss_key=preferences::load_key("SubSource");let os_key=preferences::load_key("OpenSubtitles");
        Self {saved:Default::default(),video:None,video_error:String::new(),downloads:crate::downloads::Downloads::load(),recent:Default::default(),posters:Default::default(),dual:crate::tools_ui::Tools::dual(),tools:crate::tools_ui::Tools::studio(),batch:crate::tools_ui::Tools::default(),extensions:crate::extensions_ui::Extensions::default(),translation:crate::translation_ui::Translation::default(),library:crate::library_ui::Library::default(),close_confirm:false,mica_active:false,backdrop_state:None,media:Default::default(),result_media:Default::default(),search_generation:0,focus_search:true,search_running:false,search_provider:crate::search_ui::Provider::All,result_language:String::new(),settings:false,sidebar_collapsed:false,result_language_filter:String::new(),dark:prefs.theme!="Light",styled:false,searched:false,result_filter:String::new(),
            settings_page:0,page:0,saved_key:key.clone(),saved_os_key:os_key.clone(),saved_ss_key:ss_key.clone(),ss_key,
            index:prefs.index.clone(),blob:prefs.blob.clone(),lang:crate::search_ui::normalized_languages(&prefs.language),prefs:prefs.clone(),saved_prefs:prefs.clone(),prefs_observed:prefs,prefs_changed_at:Instant::now(),
            key,os_key,title:String::new(),season:String::new(),episode:String::new(),
            updater:Default::default(),
            result_title:String::new(),result_season:String::new(),result_episode:String::new(),results:vec![],results_view:Default::default(),search_pending:None,download_pending:None,search_feedback:Feedback::Idle,download_feedback:Feedback::Idle,credential_feedback:Feedback::Idle,preference_feedback:Feedback::Idle}
    }
}
impl App {
    fn navigate(&mut self, i:usize){
        if self.settings && i!=2 {self.persist_keys();}
        self.settings=i==2;
        if i==1 && self.page==1 {self.saved.to_grid();}
        if i!=2 {self.page=i;}
        if i==0 && !self.searched {self.focus_search=true;}
    }
    pub(crate) fn poll_search(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.search_pending else { return };
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Disconnected) => Err("Search worker stopped. Try searching again.".into()),
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(100));
                return;
            }
        };
        self.search_pending = None;
        self.search_running = false;
        match result {
            Ok(crate::workers::SearchOutput { rows, warning, video_pair }) => {
                let found = format!("{} subtitles found", rows.len());
                self.search_feedback = if warning.is_empty() {
                    Feedback::Success(found)
                } else {
                    Feedback::Partial(format!("{found}. {warning}"))
                };
                self.results_view.reset(&rows);
                if self.video.is_some() {
                    self.results_view.for_video(video_pair);
                }
                self.results = rows;
            }
            Err(e) => self.search_feedback = Feedback::Error(e),
        }
    }

    fn update_blocked(&self) -> bool {
        !self.downloads.pending.is_empty() || self.download_pending.is_some() || self.search_pending.is_some()
            || self.translation.active() || !self.batch.can_load_downloads() || !self.tools.can_load_downloads() || !self.dual.can_load_downloads()
            || self.extensions.busy() || self.library.busy() || self.close_confirm
    }

    fn persist(&mut self,force:bool,ctx:Option<&egui::Context>){
        self.prefs.language=self.lang.clone();self.prefs.index=self.index.clone();self.prefs.blob=self.blob.clone();
        if self.prefs!=self.prefs_observed{
            self.prefs_observed=self.prefs.clone();self.prefs_changed_at=Instant::now();
        }
        if self.prefs!=self.saved_prefs{
            let delay=Duration::from_millis(500);
            if force||self.prefs_changed_at.elapsed()>=delay{
                match preferences::save(&self.prefs){
                    Ok(())=>{self.saved_prefs=self.prefs.clone();self.preference_feedback=Feedback::Idle;}
                    Err(e)=>{self.preference_feedback=Feedback::Error(format!("Settings could not be saved: {e}"));self.prefs_changed_at=Instant::now();}
                }
            }
            if self.prefs!=self.saved_prefs{if let Some(ctx)=ctx{ctx.request_repaint_after(delay.saturating_sub(self.prefs_changed_at.elapsed()));}}
        }
    }
    pub(crate) fn persist_keys(&mut self){
        let mut errors=Vec::new();
        if self.key!=self.saved_key {match preferences::save_key("SubDL",self.key.trim()){Ok(())=>self.saved_key=self.key.clone(),Err(e)=>errors.push(e)}}
        if self.ss_key!=self.saved_ss_key {match preferences::save_key("SubSource",self.ss_key.trim()){Ok(())=>self.saved_ss_key=self.ss_key.clone(),Err(e)=>errors.push(e)}}
        if self.os_key!=self.saved_os_key {match preferences::save_key("OpenSubtitles",self.os_key.trim()){Ok(())=>self.saved_os_key=self.os_key.clone(),Err(e)=>errors.push(e)}}
        self.credential_feedback=if errors.is_empty(){Feedback::Success("Credentials saved locally.".into())}else{Feedback::Error(format!("Credential save failed: {}",errors.join("; ")))};
    }
}
impl eframe::App for App {
    fn clear_color(&self,_:&egui::Visuals)->[f32;4]{if self.mica_active{[0.0,0.0,0.0,0.0]}else if self.dark{[0.10,0.10,0.10,1.0]}else{[0.98,0.98,0.98,1.0]}}
    fn ui(&mut self, root: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx=&root.ctx().clone();
        if ctx.input(|i|i.viewport().close_requested()) && !self.downloads.pending.is_empty(){ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);self.settings=false;self.page=7;}
        self.updater.schedule(ctx, self.prefs.check_updates_on_startup, self.prefs.automatic_updates, self.prefs.update_channel);
        self.updater.poll(ctx);
        self.updater.install_blocked = self.update_blocked();
        if ctx.input(|i|i.viewport().close_requested()) && !self.tools.has_unsaved_edits()
            && !self.translation.active() && self.updater.defer_exit()
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        if ctx.input(|i|i.viewport().close_requested())&&self.translation.active(){self.translation.cancel();ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);self.settings=false;self.page=4;}
        if ctx.input(|i|i.viewport().close_requested()){
            if let Some(cancel)=&self.dual.model_cancel{
                cancel.store(true,std::sync::atomic::Ordering::Release);
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.settings=false;self.page=6;
            }
        }
        let opening=!self.close_confirm && ctx.input(|i|i.viewport().close_requested()) && self.tools.has_unsaved_edits();
        if ctx.input(|i|i.viewport().close_requested())&&self.tools.has_unsaved_edits(){ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);self.close_confirm=true;}
        if self.close_confirm {
            let dialog=egui::Modal::new(egui::Id::new("unsaved_edits")).show(ctx,|ui|{
                ui.set_max_width(340.);
                ui.heading("Unsaved subtitle edits");
                ui.label("Closing now will discard your changes.");
                ui.horizontal_wrapped(|ui|{
                    let resume=ui.button("Return to editor");
                    if opening {resume.request_focus();}
                    if resume.clicked() {ui.close();}
                    if ui.button("Save a copy and exit").clicked() {
                        if self.tools.save_editor_copy() {
                            crate::saved_ui::remember_editor(self);
                            self.close_confirm=false;
                            if !self.updater.defer_exit() {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        } else {ui.close();}
                    }
                    if ui.button("Discard and exit").clicked() {
                        self.tools.discard_edits();
                        self.close_confirm=false;
                        if !self.updater.defer_exit() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                });
            });
            if self.close_confirm && dialog.should_close() {
                self.close_confirm=false;
                self.settings=false;
                self.page=3;
            }
        }
        let system_dark=ctx.system_theme().map(|t|t==egui::Theme::Dark).unwrap_or(true);
        let desired_dark=match self.prefs.theme.as_str(){"Light"=>false,"Dark"=>true,_=>system_dark};
        if self.dark!=desired_dark{self.dark=desired_dark;self.styled=false;}
        if let Some(rect)=ctx.input(|i|i.viewport().inner_rect){let size=[rect.width(),rect.height()];if size[0]>0.0&&size[1]>0.0{self.prefs.window_size=size;}}
        self.persist(false,Some(ctx));
        self.poll_search(ctx);
        if let Some(rx)=&self.download_pending{
            match rx.try_recv(){
                Ok(result)=>{
                    crate::downloads::complete(self,result,ctx);
                }
                Err(mpsc::TryRecvError::Disconnected)=>{self.download_pending=None;self.downloads.pending.clear();self.downloads.pair=None;self.download_feedback=Feedback::Error("Download worker stopped. Check the destination before retrying.".into());}
                Err(mpsc::TryRecvError::Empty)=>ctx.request_repaint_after(Duration::from_millis(100)),
            }
        }
        let requested=(self.prefs.mica_alt,self.dark);
        if self.backdrop_state!=Some(requested){
            self.mica_active=crate::backdrop::apply(frame,requested.0,requested.1);
            self.backdrop_state=Some(requested);self.styled=false;
        }
        if !self.styled {
            apply_theme(ctx,self.dark,self.prefs.compact,self.prefs.touch);
            self.styled=true;
        }
        let theme=if self.dark {egui::Theme::Dark} else {egui::Theme::Light};
        root.set_style(ctx.style_of(theme));
        if self.settings || self.page!=1 {self.saved.leave();}
        let busy=self.search_pending.is_some()||!self.downloads.pending.is_empty();
        let narrow=root.available_width()<640.0;
        let compact_sidebar=narrow || self.sidebar_collapsed;
        let sidebar_width=if compact_sidebar{68.0}else{184.0};
        let shortcut=if !self.close_confirm && ctx.memory(|m|m.top_modal_layer().is_none()){
            NAVIGATION.iter().find(|(_,_,_,key,_)|ctx.input_mut(|input|
                input.consume_key(egui::Modifiers::COMMAND,*key))).map(|entry|entry.0)
        }else{None};
        if let Some(page)=shortcut{self.navigate(page);}
        if self.settings || self.page!=3 || self.close_confirm {self.tools.suspend_editor(&ctx);}
        let studio=!self.settings && self.page==3 && self.tools.editor_active();
        if !studio {
        egui::Panel::left("sidebar").resizable(false).default_size(sidebar_width).size_range(sidebar_width..=sidebar_width).frame(egui::Frame::default().fill(if self.mica_active{egui::Color32::TRANSPARENT}else{ctx.style_of(theme).visuals.panel_fill}).inner_margin(egui::Margin::same(10))).show(root,|ui|{
            egui::ScrollArea::vertical().id_salt("navigation").auto_shrink([false,false]).show(ui,|ui|{
                if !narrow {
                    let tip=if compact_sidebar {"Expand navigation"}else{"Collapse navigation"};
                    if navigation_button(ui,Icon::Navigation,None,false,ui.available_width().min(48.),tip).clicked(){
                        self.sidebar_collapsed=!self.sidebar_collapsed;
                    }
                    ui.add_space(6.);
                }
                for (i,label,icon,_,number) in NAVIGATION {
                    if matches!(i,4|6){continue;}
                    if i==2 {ui.separator();}
                    let selected=if self.settings {i==2}else{self.page==i || (i==3 && matches!(self.page,4|6|8))};
                    let text=if compact_sidebar{None}else{Some(label)};
                    let tip=format!("{label} (Ctrl+{number})");
                    let response=navigation_button(ui,icon,text,selected,ui.available_width(),&tip);
                    if response.clicked(){self.navigate(i);}
                    if shortcut==Some(i){response.request_focus();response.scroll_to_me(None);}
                }
            });
        });
        }
        egui::CentralPanel::default().frame(egui::Frame::default().fill(if self.mica_active{egui::Color32::TRANSPARENT}else{ctx.style_of(theme).visuals.extreme_bg_color}).inner_margin(egui::Margin::same(if studio{8}else if narrow{12}else{22}))).show(root, |ui| {
            if !self.prefs.online { self.posters=Default::default(); }
            self.preference_feedback.show(ui);
            if !(self.settings && self.settings_page == settings_ui::ABOUT) && self.updater.show_notice(ui) {
                self.settings = true;
                self.settings_page = settings_ui::ABOUT;
            }
            if (self.page!=0||self.settings)&&!matches!(self.download_feedback,Feedback::Success(_)){self.download_feedback.show(ui);}
            if self.settings {settings_ui::show(self,ui,busy);return;}
            if self.page==7 {crate::downloads::page(self,ui);return;}
            if self.page==6 {
                if crate::saved_ui::review_header(self,ui) {return;}
                ui.push_id("dual_workspace",|ui|self.dual.show(ui,&mut self.recent));
                if let Some((path,german))=self.dual.gap_translation.take(){
                    if self.translation.load_download(path,if german{"DE"}else{"EN"}){self.page=4;}
                    else{self.download_feedback=Feedback::Error("Gap file saved. Finish your current translation before opening it.".into());}
                }
                return;
            }
            if self.page==3 {
                crate::saved_ui::show_tools(self, ui);
                return;
            }
            if self.page==8 {ui.push_id("file_utilities",|ui|self.batch.show(ui,&mut self.recent));return;}
            if self.page==4 {crate::theme::page_scroll(ui,"translate_page",|ui|self.translation.show(ui));return;}
            if self.page==5 {crate::theme::page_scroll(ui,"extensions_page",|ui|self.extensions.show(ui));return;}
            if self.page==1 {
                crate::saved_ui::show(self,ui);
                return;
            }
            if crate::saved_ui::search_back(self,ui) {return;}
            crate::search_ui::show(self,ui);
        });
        // Recheck after handling input. A user may have started work this frame.
        let hold = self.update_blocked() || self.batch.has_preview() || self.tools.has_preview() || self.dual.has_preview()
            || self.translation.has_preview() || self.prefs != self.saved_prefs
            || self.key != self.saved_key || self.os_key != self.saved_os_key || self.ss_key != self.saved_ss_key;
        self.updater.prompt(ctx, hold);
    }
}
impl Drop for App {fn drop(&mut self){self.persist(true,None);self.persist_keys();}}

#[test]
fn destination_shortcuts_are_unique(){
    for (i,(page,label,_,key,number)) in NAVIGATION.iter().enumerate(){
        assert_eq!(format!("{key:?}"),format!("Num{number}"));
        for other in &NAVIGATION[..i] {
            assert_ne!(other.0,*page);
            assert_ne!(other.1,*label);
            assert_ne!(other.3,*key);
        }
    }
}
