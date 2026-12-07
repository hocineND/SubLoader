use crate::{app::App,workers::{self,SearchJob,DownloadJob},storage::download_folder,icons::icon_button,theme::{surface,language_name}};
use eframe::egui;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum Provider{All,SubDL,OpenSubtitles,Offline}
impl Provider{
    const ALL:[Self;4]=[Self::All,Self::SubDL,Self::OpenSubtitles,Self::Offline];
    fn label(self)->&'static str{match self{Self::All=>"All providers",Self::SubDL=>"SubDL",Self::OpenSubtitles=>"OpenSubtitles",Self::Offline=>"Offline"}}
    fn includes(self,p:Self)->bool{self==Self::All||self==p}
    fn available(self,subdl:bool,os:bool,offline:bool)->bool{(self.includes(Self::SubDL)&&subdl)||(self.includes(Self::OpenSubtitles)&&os)||(self.includes(Self::Offline)&&offline)}
}
fn number_filter(ui:&mut egui::Ui,id:&str,value:&mut String,max:u32){
    egui::ComboBox::from_id_salt(id).selected_text(if value.is_empty(){"All"}else{value.as_str()}).width(120.0).show_ui(ui,|ui|{
        ui.selectable_value(value,String::new(),"All");
        egui::ScrollArea::vertical().max_height(240.0).show_rows(ui,34.0,(max+1) as usize,|ui,range|{
            for n in range{let s=n.to_string();ui.selectable_value(value,s.clone(),s);}
        });
    });
}
fn start_search(app:&mut App,ui:&egui::Ui){
    let provider=app.search_provider;
    let job=SearchJob{
        subdl:if app.prefs.online&&provider.includes(Provider::SubDL){app.key.clone()}else{String::new()},
        os:if app.prefs.online&&provider.includes(Provider::OpenSubtitles){app.os_key.clone()}else{String::new()},
        index:if provider.includes(Provider::Offline){app.index.clone()}else{None},
        title:app.title.clone(),language:app.lang.clone(),season:app.season.clone(),episode:app.episode.clone(),
    };
    app.result_title=job.title.trim().to_owned();app.result_language=job.language.clone();
    app.result_season=job.season.clone();app.result_episode=job.episode.clone();app.result_provider=provider;
    app.results.clear();app.result_filter.clear();app.searched=true;app.search_running=true;app.status="Searching…".into();
    let wake=ui.ctx().clone();app.pending=Some(workers::search(job,move||wake.request_repaint()));
}
pub(crate) fn show(app:&mut App,ui:&mut egui::Ui,busy:bool,providers:usize){
    let subdl=app.prefs.online&&!app.key.trim().is_empty();
    let os=app.prefs.online&&!app.os_key.trim().is_empty();
    let offline=app.index.is_some();
    let mut focus_search=false;
    ui.horizontal(|ui|{
        ui.heading(egui::RichText::new("Search").size(24.0).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
            if icon_button(ui,if app.search_expanded{"chevron-up"}else{"search"},None,false,34.0,if app.search_expanded{"Collapse search"}else{"Expand search"}).clicked(){
                app.search_expanded=!app.search_expanded;focus_search=app.search_expanded;
            }
        });
    });
    if app.search_expanded{
        egui::Frame::default().fill(ui.visuals().panel_fill).stroke(ui.visuals().widgets.noninteractive.bg_stroke).corner_radius(8).inner_margin(egui::Margin::same(8)).show(ui,|ui|{
            let mut requested=false;
            ui.add_enabled_ui(!busy,|ui|{
                ui.horizontal(|ui|{
                    let width=(ui.available_width()-42.0).max(40.0);
                    let response=ui.add_sized([width,34.0],egui::TextEdit::singleline(&mut app.title).vertical_align(egui::Align::Center).margin(egui::Margin::symmetric(10,4)).hint_text("Search movies or series…"));
                    if focus_search{response.request_focus();}
                    requested=response.lost_focus()&&ui.input(|i|i.key_pressed(egui::Key::Enter));
                    if app.search_provider.available(subdl,os,offline)&&!app.title.trim().is_empty()&&[&app.season,&app.episode].iter().all(|v|v.is_empty()||v.parse::<u32>().is_ok()){
                        if icon_button(ui,"search",None,true,34.0,"Search subtitles (Enter)").clicked(){requested=true;}
                    }else{ui.add_enabled_ui(false,|ui|{icon_button(ui,"search",None,false,34.0,"Enter a title and select an available provider");});}
                });
                ui.horizontal_wrapped(|ui|{
                    ui.label("Language");
                    egui::ComboBox::from_id_salt("language").selected_text(language_name(&app.lang)).width(120.0).show_ui(ui,|ui|{
                        for (code,name) in [("DE","German"),("EN","English"),("AR","Arabic"),("FR","French"),("ES","Spanish"),("IT","Italian"),("PT","Portuguese"),("PL","Polish")]{ui.selectable_value(&mut app.lang,code.into(),name);}
                    });
                    ui.label("Season");number_filter(ui,"season",&mut app.season,100);
                    ui.label("Episode");number_filter(ui,"episode",&mut app.episode,1000);
                    ui.label("Provider");
                    egui::ComboBox::from_id_salt("search_provider").selected_text(app.search_provider.label()).width(120.0).show_ui(ui,|ui|{
                        for p in Provider::ALL{ui.add_enabled_ui(p.available(subdl,os,offline),|ui|{ui.selectable_value(&mut app.search_provider,p,p.label());});}
                    });
                });
            });
            if app.search_running{ui.horizontal(|ui|{ui.spinner();ui.label("Searching providers…");});}
            if providers==0||!app.search_provider.available(subdl,os,offline){
                ui.horizontal_wrapped(|ui|{ui.label("No selected provider is available.");if ui.link("Configure providers").clicked(){app.settings_page=2;app.settings=true;}});
            }
            if requested&&!busy&&app.search_provider.available(subdl,os,offline)&&!app.title.trim().is_empty()&&[&app.season,&app.episode].iter().all(|v|v.is_empty()||v.parse::<u32>().is_ok()){start_search(app,ui);}
        });
    }
    if app.searched{
        ui.horizontal_wrapped(|ui|{
            ui.strong(&app.result_title);
            let mut summary=format!("{} · {}",language_name(&app.result_language),app.result_provider.label());
            if !app.result_season.is_empty(){summary.push_str(&format!(" · S{}",app.result_season));}
            if !app.result_episode.is_empty(){summary.push_str(&format!(" · E{}",app.result_episode));}
            summary.push_str(&format!(" · {} results",app.results.len()));
            ui.label(egui::RichText::new(summary).weak().size(12.0));
            if icon_button(ui,"list",None,app.compact_results,32.0,"Compact results").clicked(){app.compact_results=true;}
            if icon_button(ui,"cards",None,!app.compact_results,32.0,"Card results").clicked(){app.compact_results=false;}
            if !app.results.is_empty(){ui.add(egui::TextEdit::singleline(&mut app.result_filter).hint_text("Filter results…").desired_width(125.0));}
        });
    }
    if app.searched&&!app.search_running&&!app.status.is_empty(){ui.label(egui::RichText::new(&app.status).weak().size(12.0));}
    if busy&&!app.search_running{ui.horizontal(|ui|{ui.spinner();ui.label("Downloading…");});}
    if app.results.is_empty(){
        surface(ui,|ui|{ui.vertical_centered(|ui|{
            ui.add_space(12.0);
            if app.search_running{ui.spinner();}
            ui.heading(if app.search_running{"Searching…"}else if app.searched{"No results to display"}else{"Find your subtitles"});
            ui.label(egui::RichText::new(if app.searched{"Change your search or provider and try again."}else{"Enter a title and select a language."}).weak());
            ui.add_space(12.0);
        });});
        return;
    }
            let filter=app.result_filter.to_lowercase();
            let mut selected=None;
            egui::ScrollArea::vertical().auto_shrink([false,false]).show(ui,|ui|{
                for sub in &app.results {
                    let provider=if sub.offline_id.is_some(){"Offline"}else if sub.os_id.is_some(){"OpenSubtitles"}else{"SubDL"};
                    let label=if sub.release_name.is_empty(){&sub.name}else{&sub.release_name};
                    if !filter.is_empty() && !format!("{label} {} {provider}",sub.name).to_lowercase().contains(&filter){continue;}
                    let ready=!busy&&if sub.offline_id.is_some(){app.blob.is_some()}else{app.prefs.online};
                    let mut draw=|ui:&mut egui::Ui,card:bool|{
                        ui.horizontal(|ui|{
                            let width=(ui.available_width()-44.0).max(40.0);
                            ui.allocate_ui_with_layout(egui::vec2(width,0.0),egui::Layout::top_down(egui::Align::Min),|ui|{
                                if card{
                                    ui.label(egui::RichText::new(label).size(15.0).strong());
                                    ui.horizontal_wrapped(|ui|{
                                        ui.label(egui::RichText::new(provider).weak().size(11.0));
                                        if !sub.name.is_empty()&&sub.name!=*label{ui.label(egui::RichText::new(&sub.name).weak().size(12.0));}
                                    });
                                }else{
                                    ui.horizontal_wrapped(|ui|{
                                        ui.label(egui::RichText::new(provider).weak().size(11.0));
                                        ui.label(egui::RichText::new(label).size(13.0));
                                    });
                                }
                            });
                            ui.add_enabled_ui(ready,|ui|{if icon_button(ui,"download",None,false,34.0,"Download subtitle").clicked(){selected=Some(sub.clone());}});
                        });
                    };
                    if app.compact_results{
                        draw(ui,false);ui.separator();
                    }else{surface(ui,|ui|draw(ui,true));ui.add_space(4.0);}

                }
            });
            if let Some(sub)=selected{
                if let Some(path)=app.prefs.destination.clone().or_else(||rfd::FileDialog::new().pick_folder()){
                    app.status="Downloading…".into();
                    let key=app.os_key.clone();let blob=app.blob.clone();let extract_archives=app.prefs.extract_archives;
                    let folder=download_folder(&path,&app.result_title,&app.result_season,&app.result_episode);
                    let wake=ui.ctx().clone();
                    app.pending=Some(workers::save(DownloadJob{subtitle:sub,folder,os_key:key,blob,extract_archives},move||wake.request_repaint()));
                }
            }
}
