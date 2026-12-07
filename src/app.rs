use crate::{preferences, settings_ui, icons::icon_button, model::Subtitle, workers::Event, theme::{accent,apply_theme,surface,database_picker}};
use eframe::egui;
use std::{sync::mpsc::{self,Receiver},time::Duration};
pub(crate) struct App {
    pub(crate) tools:crate::tools_ui::Tools,
    close_confirm:bool,
    pub(crate) search_expanded:bool, pub(crate) search_running:bool, pub(crate) search_provider:crate::search_ui::Provider, pub(crate) result_language:String, pub(crate) result_provider:crate::search_ui::Provider,
    pub(crate) settings: bool, pub(crate) sidebar_collapsed: bool, pub(crate) compact_results: bool, pub(crate) dark: bool, pub(crate) styled: bool, pub(crate) searched: bool, pub(crate) result_filter: String,
    pub(crate) prefs: preferences::Preferences, pub(crate) saved_prefs: preferences::Preferences, pub(crate) settings_page: usize, pub(crate) page: usize, pub(crate) saved_key: String, pub(crate) saved_os_key: String,
    pub(crate) index: Option<std::path::PathBuf>, pub(crate) blob: Option<std::path::PathBuf>,
    pub(crate) key: String, pub(crate) os_key: String, pub(crate) title: String, pub(crate) lang: String, pub(crate) season: String, pub(crate) episode: String,
    pub(crate) result_title: String, pub(crate) result_season: String, pub(crate) result_episode: String,
    pub(crate) update_token:String, pub(crate) update_status:String, pub(crate) update_pending:Option<Receiver<Result<crate::updates::Outcome,String>>>,
    pub(crate) results: Vec<Subtitle>, pub(crate) pending: Option<Receiver<Event>>, pub(crate) status: String,
}
impl Default for App {
    fn default() -> Self {
        let prefs=preferences::load();
        let key=preferences::load_key("SubDL");
        let os_key=preferences::load_key("OpenSubtitles");
        Self {tools:crate::tools_ui::Tools::default(),close_confirm:false,search_expanded:true,search_running:false,search_provider:crate::search_ui::Provider::All,result_language:String::new(),result_provider:crate::search_ui::Provider::All,settings:false,sidebar_collapsed:false,compact_results:false,dark:prefs.theme!="Light",styled:false,searched:false,result_filter:String::new(),
            settings_page:0,page:0,saved_key:key.clone(),saved_os_key:os_key.clone(),
            index:prefs.index.clone(),blob:prefs.blob.clone(),lang:prefs.language.clone(),prefs:prefs.clone(),saved_prefs:prefs,
            key,os_key,title:String::new(),season:String::new(),episode:String::new(),
            update_token:String::new(),update_status:String::new(),update_pending:None,
            result_title:String::new(),result_season:String::new(),result_episode:String::new(),results:vec![],pending:None,status:"Ready. Configure a local database or enable online providers.".into()}
    }
}
impl App {
    fn persist(&mut self){
        self.prefs.language=self.lang.clone();self.prefs.index=self.index.clone();self.prefs.blob=self.blob.clone();
        if self.prefs!=self.saved_prefs {
            match preferences::save(&self.prefs){Ok(())=>self.saved_prefs=self.prefs.clone(),Err(e)=>self.status=format!("Settings save failed: {e}")}
        }
    }
    pub(crate) fn persist_keys(&mut self){
        let mut errors=Vec::new();
        if self.key!=self.saved_key {match preferences::save_key("SubDL",self.key.trim()){Ok(())=>self.saved_key=self.key.clone(),Err(e)=>errors.push(e)}}
        if self.os_key!=self.saved_os_key {match preferences::save_key("OpenSubtitles",self.os_key.trim()){Ok(())=>self.saved_os_key=self.os_key.clone(),Err(e)=>errors.push(e)}}
        self.status=if errors.is_empty(){"Credentials saved locally.".into()}else{format!("Credential save failed: {}",errors.join("; "))};
    }
}
impl eframe::App for App {
    fn ui(&mut self, root: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx=&root.ctx().clone();
        if ctx.input(|i|i.viewport().close_requested())&&self.tools.has_unsaved_edits(){ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);self.close_confirm=true;}
        if self.close_confirm{
            egui::Window::new("Unsaved subtitle edits").collapsible(false).resizable(false).show(ctx,|ui|{
                ui.label("Your subtitle has unsaved changes.");
                ui.horizontal(|ui|{
                    if ui.button("Return to editor").clicked(){self.close_confirm=false;self.settings=false;self.page=3;}
                    if ui.button("Discard and exit").clicked(){self.tools.discard_edits();self.close_confirm=false;ctx.send_viewport_cmd(egui::ViewportCommand::Close);}
                });
            });
        }
        let system_dark=ctx.system_theme().map(|t|t==egui::Theme::Dark).unwrap_or(true);
        let desired_dark=match self.prefs.theme.as_str(){"Light"=>false,"Dark"=>true,_=>system_dark};
        if self.dark!=desired_dark{self.dark=desired_dark;self.styled=false;}
        if let Some(rect)=ctx.input(|i|i.viewport().inner_rect){let size=[rect.width(),rect.height()];if size[0]>0.0&&size[1]>0.0{self.prefs.window_size=size;}}
        self.persist();
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(event) => {
                    self.pending = None;
                    match event {
                        Event::Search(Ok((v,w))) => { self.search_running=false; self.search_expanded=v.is_empty(); self.status = format!("{} results. {}", v.len(), w); self.results = v; }
                        Event::Download(Ok(s)) => self.status = s,
                        Event::Search(Err(e)) => {self.search_running=false;self.search_expanded=true;self.status=e;}
                        Event::Download(Err(e)) => self.status = e,
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => { self.pending = None; if self.search_running {self.search_running=false;self.search_expanded=true;} self.status = "Worker stopped".into(); }
                Err(mpsc::TryRecvError::Empty) => { ctx.request_repaint_after(Duration::from_millis(100)); }
            }
        }
        if let Some(rx)=&self.update_pending{
            match rx.try_recv(){
                Ok(result)=>{self.update_pending=None;self.update_status=match result{
                    Ok(crate::updates::Outcome::Current)=>"You are up to date.".into(),
                    Ok(crate::updates::Outcome::Available(tag))=>format!("Update available: {tag}. Open releases to download."),
                    Ok(crate::updates::Outcome::NoCompatibleRelease)=>"No compatible release found for this channel.".into(),
                    Err(e)=>e,
                };}
                Err(mpsc::TryRecvError::Disconnected)=>{self.update_pending=None;self.update_status="Update worker stopped".into();}
                Err(mpsc::TryRecvError::Empty)=>{ctx.request_repaint_after(Duration::from_millis(100));}
            }
        }
        if !self.styled {
            apply_theme(ctx,self.dark,self.prefs.compact);
            self.styled=true;
        }
        let theme=if self.dark {egui::Theme::Dark} else {egui::Theme::Light};
        root.set_style(ctx.style_of(theme));
        let busy=self.pending.is_some();
        let providers=usize::from(self.prefs.online&&!self.key.trim().is_empty())+usize::from(self.prefs.online&&!self.os_key.trim().is_empty())+usize::from(self.index.is_some());
        egui::Panel::top("navigation").frame(egui::Frame::default().fill(ctx.style_of(if self.dark {egui::Theme::Dark} else {egui::Theme::Light}).visuals.panel_fill).inner_margin(egui::Margin::symmetric(22,14))).show(root,|ui|{
            ui.horizontal(|ui|{
                ui.label(egui::RichText::new("SUB").strong().size(22.0).color(accent(self.dark)));
                ui.label(egui::RichText::new("Hunter").strong().size(22.0));
                ui.label(egui::RichText::new("RS").weak().size(12.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                    if ui.button(if self.settings {"Back to search"} else {"Settings"}).clicked(){if self.settings {self.persist_keys();} self.settings=!self.settings;}
                    if ui.button(if self.dark {"Light"} else {"Dark"}).clicked(){self.prefs.theme=if self.dark {"Light".into()}else{"Dark".into()};self.styled=false;}
                });
            });
        });
        egui::Panel::bottom("status").frame(egui::Frame::default().fill(ctx.style_of(if self.dark {egui::Theme::Dark} else {egui::Theme::Light}).visuals.panel_fill).inner_margin(egui::Margin::symmetric(22,10))).show(root, |ui|{
            ui.horizontal_wrapped(|ui|{
                if busy {ui.spinner();}
                ui.label(egui::RichText::new(&self.status).size(12.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{ui.label(egui::RichText::new(env!("CARGO_PKG_VERSION")).weak().size(12.0));});
            });
        });
        let sidebar_width=if self.sidebar_collapsed{56.0}else{166.0};
        egui::Panel::left("sidebar").resizable(false).default_size(sidebar_width).size_range(sidebar_width..=sidebar_width).frame(egui::Frame::default().fill(ctx.style_of(theme).visuals.panel_fill).inner_margin(egui::Margin::same(10))).show(root,|ui|{
            if icon_button(ui,"menu",None,false,38.0,"Toggle navigation").clicked(){self.sidebar_collapsed=!self.sidebar_collapsed;}
            ui.add_space(8.0);
            for (i,label,icon) in [(0,"Search","search"),(1,"Library","library"),(3,"Tools","tools"),(4,"Translate","globe"),(5,"Extensions","cpu"),(2,"Settings","settings")]{
                let selected=if self.settings {i==2}else{self.page==i};
                let label_text=if self.sidebar_collapsed{None}else{Some(label)};
                if icon_button(ui,icon,label_text,selected,ui.available_width(),label).clicked(){
                    if self.settings && i!=2 {self.persist_keys();}
                    self.settings=i==2;if i!=2{self.page=i;}
                }
            }
            ui.add_space(14.0);ui.separator();
            if !self.sidebar_collapsed{ui.label(if self.prefs.online {"Local + online"}else{"Local only"});}

        });
        egui::CentralPanel::default().frame(egui::Frame::default().fill(ctx.style_of(if self.dark {egui::Theme::Dark} else {egui::Theme::Light}).visuals.extreme_bg_color).inner_margin(egui::Margin::same(22))).show(root, |ui| {
            if self.settings {settings_ui::show(self,ui,busy);return;}
            if self.page==3 {
                self.tools.show(ui);
                return;
            }
            if self.page==4 {crate::coming_soon::translation(ui);return;}
            if self.page==5 {crate::coming_soon::extensions(ui);return;}
            if self.page==1 {
                ui.heading("Local library");
                surface(ui,|ui|{database_picker(ui,"Search index",&mut self.index);database_picker(ui,"Archive database",&mut self.blob);ui.label("Search your local library from Search. No network required.");});
                return;
            }
            crate::search_ui::show(self,ui,busy,providers);
        });
    }
}
impl Drop for App {fn drop(&mut self){self.persist();self.persist_keys();}}
