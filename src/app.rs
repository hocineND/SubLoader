use crate::{preferences, settings_ui, icons::icon_button, model::Subtitle, providers::{search_all,download}, storage::download_folder, theme::{accent,apply_theme,surface,database_picker,language_name}};
use eframe::egui;
use std::{sync::mpsc::{self,Receiver},time::Duration};
enum Event { Search(Result<(Vec<Subtitle>, String), String>), Download(Result<String, String>) }
pub(crate) struct App {
    pub(crate) settings: bool, pub(crate) sidebar_collapsed: bool, pub(crate) compact_results: bool, pub(crate) dark: bool, pub(crate) styled: bool, pub(crate) searched: bool, pub(crate) result_filter: String,
    pub(crate) prefs: preferences::Preferences, pub(crate) saved_prefs: preferences::Preferences, pub(crate) settings_page: usize, pub(crate) page: usize, pub(crate) saved_key: String, pub(crate) saved_os_key: String,
    pub(crate) index: Option<std::path::PathBuf>, pub(crate) blob: Option<std::path::PathBuf>,
    pub(crate) key: String, pub(crate) os_key: String, pub(crate) title: String, pub(crate) lang: String, pub(crate) season: String, pub(crate) episode: String,
    pub(crate) result_title: String, pub(crate) result_season: String, pub(crate) result_episode: String,
    pub(crate) results: Vec<Subtitle>, pub(crate) pending: Option<Receiver<Event>>, pub(crate) status: String,
}
impl Default for App {
    fn default() -> Self {
        let prefs=preferences::load();
        let key=preferences::load_key("SubDL");
        let os_key=preferences::load_key("OpenSubtitles");
        Self {settings:false,sidebar_collapsed:false,compact_results:false,dark:prefs.theme!="Light",styled:false,searched:false,result_filter:String::new(),
            settings_page:0,page:0,saved_key:key.clone(),saved_os_key:os_key.clone(),
            index:prefs.index.clone(),blob:prefs.blob.clone(),lang:prefs.language.clone(),prefs:prefs.clone(),saved_prefs:prefs,
            key,os_key,title:String::new(),season:String::new(),episode:String::new(),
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
                        Event::Search(Ok((v,w))) => { self.status = format!("{} results. {}", v.len(), w); self.results = v; }
                        Event::Download(Ok(s)) => self.status = s,
                        Event::Search(Err(e)) | Event::Download(Err(e)) => self.status = e,
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => { self.pending = None; self.status = "Worker stopped".into(); }
                Err(mpsc::TryRecvError::Empty) => { ctx.request_repaint_after(Duration::from_millis(100)); }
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
                ui.heading("Subtitle tools");
                ui.label("The workspace for subtitle editing and processing.");
                crate::coming_soon::tools(ui);
                return;
            }
            if self.page==4 {crate::coming_soon::translation(ui);return;}
            if self.page==5 {crate::coming_soon::extensions(ui);return;}
            if self.page==1 {
                ui.heading("Local library");
                surface(ui,|ui|{database_picker(ui,"Search index",&mut self.index);database_picker(ui,"Archive database",&mut self.blob);ui.label("Search your local library from Search. No network required.");});
                return;
            }
            ui.heading(egui::RichText::new("Find subtitles").size(30.0).strong());
            ui.label(egui::RichText::new("Movies and TV shows, all in one place.").weak());
            ui.add_space(18.0);
            surface(ui,|ui|{
                ui.label(egui::RichText::new("Movie or series").strong());
                let response=ui.add_sized([ui.available_width(),40.0],egui::TextEdit::singleline(&mut self.title).hint_text("Search by title…"));
                let enter=response.lost_focus() && ui.input(|i|i.key_pressed(egui::Key::Enter));
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui|{
                    egui::ComboBox::from_id_salt("language").selected_text(language_name(&self.lang)).width(130.0).show_ui(ui,|ui|{
                        for (code,name) in [("DE","German"),("EN","English"),("AR","Arabic"),("FR","French"),("ES","Spanish"),("IT","Italian"),("PT","Portuguese"),("PL","Polish")]{
                            ui.selectable_value(&mut self.lang,code.into(),name);
                        }
                    });
                    ui.label("Season");
                    ui.add(egui::TextEdit::singleline(&mut self.season).desired_width(42.0).hint_text("All"));
                    ui.label("Episode");
                    ui.add(egui::TextEdit::singleline(&mut self.episode).desired_width(42.0).hint_text("All"));
                });
                ui.add_space(10.0);
                let valid=providers>0 && !self.title.trim().is_empty() && [&self.season,&self.episode].iter().all(|v|v.is_empty()||v.parse::<u32>().is_ok());
                let search_button=egui::Button::new(egui::RichText::new("Search subtitles").strong().color(egui::Color32::WHITE)).fill(egui::Color32::from_rgb(35,104,220)).min_size(egui::vec2(ui.available_width(),38.0));
                if ui.add_enabled(valid&&!busy,search_button).clicked() || (enter&&valid&&!busy){
                    let (tx,rx)=mpsc::channel();
                    let (k,o,t,l,s,e)=(if self.prefs.online {self.key.clone()}else{String::new()},if self.prefs.online{self.os_key.clone()}else{String::new()},self.title.clone(),self.lang.clone(),self.season.clone(),self.episode.clone());
                    let index=self.index.clone();
                    self.result_title=t.trim().to_owned();self.result_season=s.clone();self.result_episode=e.clone();
                    self.results.clear();self.result_filter.clear();self.pending=Some(rx);self.searched=true;self.status="Searching…".into();
                    std::thread::spawn(move||{let _=tx.send(Event::Search(search_all(k.trim(),o.trim(),index,t.trim(),&l,&s,&e)));});
                }
                ui.add_space(7.0);
                ui.horizontal_wrapped(|ui|{
                    ui.label(egui::RichText::new(format!("{providers} configured provider(s)")).weak().size(12.0));
                    if ui.link("Configure providers").clicked(){self.settings_page=2;self.settings=true;}
                    if providers>0 {
                        if self.prefs.online&&!self.key.trim().is_empty(){ui.label(egui::RichText::new("SubDL").color(accent(self.dark)));}
                        if self.prefs.online&&!self.os_key.trim().is_empty(){ui.label(egui::RichText::new("OpenSubtitles").color(accent(self.dark)));}
                        if self.index.is_some(){ui.label(egui::RichText::new("Offline").color(accent(self.dark)));}
                    }
                });
            });
            ui.add_space(18.0);
            ui.horizontal_wrapped(|ui|{
                ui.heading("Results");
                ui.label(egui::RichText::new(format!("{}",self.results.len())).weak());
                if icon_button(ui,"list",None,self.compact_results,32.0,"Compact results").clicked(){self.compact_results=true;}
                if icon_button(ui,"cards",None,!self.compact_results,32.0,"Card results").clicked(){self.compact_results=false;}
                if !self.results.is_empty(){ui.add(egui::TextEdit::singleline(&mut self.result_filter).hint_text("Filter results…").desired_width(180.0));}
            });
            ui.add_space(6.0);
            if self.results.is_empty(){
                surface(ui,|ui|{
                    ui.vertical_centered(|ui|{
                        ui.add_space(22.0);
                        ui.heading(if busy {"Searching providers…"} else if self.searched {"No results to display"} else {"Your subtitles will appear here"});
                        ui.label(egui::RichText::new(if self.searched {"Check the status below or try another search."} else {"Enter a title and select a language to begin."}).weak());
                        ui.add_space(22.0);
                    });
                });
                return;
            }
            let filter=self.result_filter.to_lowercase();
            let mut selected=None;
            egui::ScrollArea::vertical().auto_shrink([false,false]).show(ui,|ui|{
                for sub in &self.results {
                    let provider=if sub.offline_id.is_some(){"Offline"}else if sub.os_id.is_some(){"OpenSubtitles"}else{"SubDL"};
                    let label=if sub.release_name.is_empty(){&sub.name}else{&sub.release_name};
                    if !filter.is_empty() && !format!("{label} {} {provider}",sub.name).to_lowercase().contains(&filter){continue;}
                    let result_frame=egui::Frame::default().fill(ui.visuals().panel_fill).stroke(ui.visuals().widgets.noninteractive.bg_stroke).corner_radius(8).inner_margin(egui::Margin::same(if self.compact_results{6}else{14}));
                    result_frame.show(ui,|ui|{
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui|{
                            let width=(ui.available_width()-52.0).max(80.0);
                            ui.allocate_ui_with_layout(egui::vec2(width,0.0),egui::Layout::top_down(egui::Align::Min),|ui|{
                                ui.label(egui::RichText::new(provider).color(accent(self.dark)).size(12.0).strong());
                                ui.label(egui::RichText::new(label).size(15.0));
                                if !self.compact_results&&!sub.name.is_empty()&&sub.name!=*label {ui.label(egui::RichText::new(&sub.name).weak().size(12.0));}
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                                let ready=!busy&&if sub.offline_id.is_some(){self.blob.is_some()}else{self.prefs.online};
                                ui.add_enabled_ui(ready,|ui|{if icon_button(ui,"download",None,false,38.0,"Download subtitle").clicked(){selected=Some(sub.clone());}});
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
            if let Some(sub)=selected{
                if let Some(path)=self.prefs.destination.clone().or_else(||rfd::FileDialog::new().pick_folder()){
                    let (tx,rx)=mpsc::channel();self.pending=Some(rx);self.status="Downloading…".into();
                    let key=self.os_key.clone();let blob=self.blob.clone();let extract_archives=self.prefs.extract_archives;
                    let folder=download_folder(&path,&self.result_title,&self.result_season,&self.result_episode);
                    std::thread::spawn(move||{let result=std::fs::create_dir_all(&folder).map_err(|e|format!("Cannot create subtitle folder: {e}")).and_then(|_|download(sub,folder,key.trim(),blob,extract_archives));let _=tx.send(Event::Download(result));});
                }
            }
        });
    }
}
impl Drop for App {fn drop(&mut self){self.persist();self.persist_keys();}}
