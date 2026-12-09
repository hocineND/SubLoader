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
pub(crate) const LANGUAGES:[(&str,&str);8]=[("DE","German"),("EN","English"),("AR","Arabic"),("FR","French"),("ES","Spanish"),("IT","Italian"),("PT","Portuguese"),("PL","Polish")];
pub(crate) fn language_codes(value:&str)->Vec<&'static str>{
    LANGUAGES.iter().filter(|(code,_)|value.split(',').any(|v|v.trim().eq_ignore_ascii_case(code))).map(|(code,_)|*code).collect()
}
pub(crate) fn normalized_languages(value:&str)->String{
    let codes=language_codes(value);if codes.is_empty(){"DE".into()}else{codes.join(",")}
}
fn language_summary(value:&str)->String{let codes=language_codes(value);if codes.len()==1{language_name(codes[0]).into()}else{codes.join(", ")}}
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq,serde::Serialize,serde::Deserialize)]
pub enum ResultView{Compact,Cards,Grid,#[default] Tree}
fn columns(width:f32)->usize{if width>=1800.0{4}else if width>=1200.0{3}else if width>=650.0{2}else{1}}
fn filter_columns(width:f32)->usize{if width>=640.0{4}else if width>=310.0{2}else{1}}
fn language_picker(ui:&mut egui::Ui,value:&mut String,width:f32){
    egui::ComboBox::from_id_salt("language").selected_text(language_summary(value)).width(width).show_ui(ui,|ui|{
        let mut codes=language_codes(value);
        for (code,name) in LANGUAGES{
            let mut selected=codes.contains(&code);
            if ui.add_enabled(selected==false||codes.len()>1,egui::Checkbox::new(&mut selected,name)).changed(){
                if selected{codes.push(code);}else{codes.retain(|c|*c!=code);}
                *value=normalized_languages(&codes.join(","));
            }
        }
        ui.label("Select one or more languages.");
    });
}
fn number_filter(ui:&mut egui::Ui,id:&str,value:&mut String,max:u32,width:f32){
    egui::ComboBox::from_id_salt(id).selected_text(if value.is_empty(){"All"}else{value.as_str()}).width(width).show_ui(ui,|ui|{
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
    app.results.clear();app.search_generation=app.search_generation.wrapping_add(1);app.result_filter.clear();app.result_language_filter.clear();app.searched=true;app.search_running=true;app.search_feedback=crate::feedback::Feedback::Running("Searching subtitle sources…".into());
    let wake=ui.ctx().clone();app.search_pending=Some(workers::search(job,move||wake.request_repaint()));
}
pub(crate) fn show(app:&mut App,ui:&mut egui::Ui,providers:usize){
    let busy=app.search_pending.is_some();
    let downloading=app.download_pending.is_some();
    let subdl=app.prefs.online&&!app.key.trim().is_empty();
    let os=app.prefs.online&&!app.os_key.trim().is_empty();
    let offline=app.index.is_some();
    let mut focus_search=false;
    ui.horizontal(|ui|{
        crate::theme::page_heading(ui,"Search");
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
                let count=filter_columns(ui.available_width());
                let gap=ui.spacing().item_spacing.x;
                let width=((ui.available_width()-gap*(count-1) as f32)/count as f32).max(40.0);
                for start in (0..4).step_by(count){
                    ui.horizontal_top(|ui|{
                        for i in start..(start+count).min(4){
                            ui.allocate_ui_with_layout(egui::vec2(width,0.0),egui::Layout::top_down(egui::Align::Min),|ui|{
                                ui.set_width(width);
                                ui.label(["Languages","Season","Episode","Provider"][i]);
                                // Allow room for the combo arrow and frame padding.
                                let w=(width-22.0).max(20.0);
                                match i{
                                    0=>language_picker(ui,&mut app.lang,w),
                                    1=>number_filter(ui,"season",&mut app.season,100,w),
                                    2=>number_filter(ui,"episode",&mut app.episode,1000,w),
                                    _=>{egui::ComboBox::from_id_salt("search_provider").selected_text(app.search_provider.label()).width(w).show_ui(ui,|ui|{
                                        for p in Provider::ALL{ui.add_enabled_ui(p.available(subdl,os,offline),|ui|{ui.selectable_value(&mut app.search_provider,p,p.label());});}
                                    });}
                                }
                            });
                        }
                    });
                }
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
            let mut summary=format!("{} · {}",language_summary(&app.result_language),app.result_provider.label());
            if !app.result_season.is_empty(){summary.push_str(&format!(" · S{}",app.result_season));}
            if !app.result_episode.is_empty(){summary.push_str(&format!(" · E{}",app.result_episode));}
            summary.push_str(&format!(" · {} results",app.results.len()));
            ui.label(egui::RichText::new(summary).weak().size(12.0));
            for (mode,icon,tip) in [(ResultView::Compact,"list","Compact results"),(ResultView::Cards,"card","Full-width cards"),(ResultView::Grid,"cards","Responsive grid"),(ResultView::Tree,"tree","Season and episode tree")]{
                if icon_button(ui,icon,None,app.prefs.result_view==mode,34.0,tip).clicked(){app.prefs.result_view=mode;}
            }
            if !app.results.is_empty(){
                egui::ComboBox::from_id_salt("result_language").selected_text(if app.result_language_filter.is_empty(){"All languages"}else{language_name(&app.result_language_filter)}).show_ui(ui,|ui|{
                    ui.selectable_value(&mut app.result_language_filter,String::new(),"All languages");
                    for code in language_codes(&app.result_language){ui.selectable_value(&mut app.result_language_filter,code.into(),language_name(code));}
                });
            }
            if !app.results.is_empty(){ui.add(egui::TextEdit::singleline(&mut app.result_filter).hint_text("Filter results…").desired_width(125.0));}
        });
    }
    if !app.search_running{app.search_feedback.show(ui);}
    app.download_feedback.show(ui);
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
    let visible:Vec<_>=app.results.iter().filter(|sub|{
        let provider=provider_label(sub);
        let label=if sub.release_name.is_empty(){&sub.name}else{&sub.release_name};
        (app.result_language_filter.is_empty()||sub.language==app.result_language_filter)
            &&(filter.is_empty()||format!("{label} {} {provider} {}",sub.name,language_name(&sub.language)).to_lowercase().contains(&filter))
    }).collect();
    if visible.is_empty(){ui.label("No results match the current filters.");}
    egui::ScrollArea::vertical().auto_shrink([false,false]).show(ui,|ui|{
        let mode=app.prefs.result_view;
        if mode==ResultView::Tree{
            ui.push_id(("series_tree",app.search_generation),|ui|{
                let mut seasons:std::collections::BTreeMap<u32,std::collections::BTreeMap<crate::result_tree::Group,Vec<&crate::model::Subtitle>>>=std::collections::BTreeMap::new();
                let mut unknown=Vec::new();
                for &sub in &visible{
                    match crate::result_tree::classify(sub){
                        Some((season,group))=>seasons.entry(season).or_default().entry(group).or_default().push(sub),
                        None=>unknown.push(sub),
                    }
                }
                let mut draw=|ui:&mut egui::Ui,sub:&crate::model::Subtitle|{
                    let ready=!downloading&&if sub.offline_id.is_some(){app.blob.is_some()}else if sub.os_id.is_some(){app.prefs.online&&!app.os_key.trim().is_empty()}else{app.prefs.online};
                    if result_row(ui,sub,ResultView::Cards,ready){selected=Some(sub.clone());}
                };
                if seasons.is_empty(){
                    // Movie results and unrecognized TV results remain accessible without extra nesting.
                    for sub in unknown{draw(ui,sub);}
                }else{
                    let one_season=seasons.len()==1;
                    for (season,groups) in seasons{
                        let total:usize=groups.values().map(Vec::len).sum();
                        let episodes=groups.keys().filter(|g|matches!(g,crate::result_tree::Group::Episode(_))).count();
                        egui::CollapsingHeader::new(format!("Season {season:02} · {episodes} episodes · {total} subtitles"))
                            .id_salt(("season",season)).default_open(one_season).show(ui,|ui|{
                                let one_group=groups.len()==1;
                                for (group,subs) in groups{
                                    egui::CollapsingHeader::new(format!("{} · {} subtitles",group.label(),subs.len()))
                                        .id_salt((season,&group)).default_open(one_group).show(ui,|ui|{
                                            for sub in subs{draw(ui,sub);}
                                        });
                                }
                            });
                    }
                    if !unknown.is_empty(){
                        egui::CollapsingHeader::new(format!("Unclassified results · {}",unknown.len())).id_salt("unclassified").show(ui,|ui|{for sub in unknown{draw(ui,sub);}});
                    }
                }
            });
        }else{
            let count=if mode==ResultView::Grid{columns(ui.available_width())}else{1};
            let gap=ui.spacing().item_spacing.x;
            let width=((ui.available_width()-gap*(count-1) as f32)/count as f32).max(0.0);
            for chunk in visible.chunks(count){
                ui.horizontal_top(|ui|{
                    for &sub in chunk{
                        let ready=!downloading&&if sub.offline_id.is_some(){app.blob.is_some()}else if sub.os_id.is_some(){app.prefs.online&&!app.os_key.trim().is_empty()}else{app.prefs.online};
                        ui.allocate_ui_with_layout(egui::vec2(width,0.0),egui::Layout::top_down(egui::Align::Min),|ui|{
                            ui.set_width(width);
                            if result_row(ui,sub,mode,ready){selected=Some(sub.clone());}
                        });
                    }
                });
            }
        }
    });
            if let Some(sub)=selected{
                if let Some(path)=app.prefs.destination.clone().or_else(||rfd::FileDialog::new().pick_folder()){
                    app.download_feedback=crate::feedback::Feedback::Running(format!("Downloading {}",if sub.release_name.is_empty(){&sub.name}else{&sub.release_name}));
                    let key=app.os_key.clone();let blob=app.blob.clone();let extract_archives=app.prefs.extract_archives;
                    let classified=crate::result_tree::classify(&sub);
                    let season=classified.as_ref().map(|(s,_)|s.to_string()).unwrap_or_else(||app.result_season.clone());
                    let episode=match classified{Some((_,crate::result_tree::Group::Episode(e)))=>e.to_string(),Some(_)=>String::new(),None=>app.result_episode.clone()};
                    let folder=download_folder(&path,&app.result_title,&season,&episode);
                    let wake=ui.ctx().clone();
                    app.download_pending=Some(workers::save(DownloadJob{subtitle:sub,folder,os_key:key,blob,extract_archives},move||wake.request_repaint()));
                }
            }
}

fn result_row(ui:&mut egui::Ui,sub:&crate::model::Subtitle,mode:ResultView,ready:bool)->bool{
    let mut clicked=false;
    let mut draw=|ui:&mut egui::Ui|{
        let inner=ui.available_width();
        let gap=ui.spacing().item_spacing.x;
        let label=if sub.release_name.is_empty(){&sub.name}else{&sub.release_name};
        let meta=format!("{} · {}",if sub.language.is_empty(){"Unknown language"}else{language_name(&sub.language)},provider_label(sub));
        let hint=format!("{label}\n{meta}\n{}",sub.name);
        let text_width=(inner-34.0-gap).max(0.0);
        ui.horizontal_top(|ui|{
            ui.allocate_ui_with_layout(egui::vec2(text_width,34.0),egui::Layout::top_down(egui::Align::Min),|ui|{
                ui.set_width(text_width);
                ui.spacing_mut().item_spacing.y=0.0;
                // Do not use add_sized for labels: it centers their content.
                if mode==ResultView::Compact{
                    ui.add_space(7.0);
                    ui.add(egui::Label::new(format!("{label}   ·   {meta}")).truncate().selectable(true)).on_hover_text(&hint);
                }else{
                    ui.add(egui::Label::new(egui::RichText::new(label).size(14.0)).truncate().selectable(true)).on_hover_text(&hint);
                    ui.add(egui::Label::new(egui::RichText::new(meta).weak().size(11.0)).truncate()).on_hover_text(&hint);
                }
            });
            ui.add_enabled_ui(ready,|ui|{clicked=icon_button(ui,"download",None,false,34.0,"Download subtitle").clicked();});
        });
    };
    if mode==ResultView::Compact{draw(ui);ui.separator();}else{surface(ui,draw);}
    clicked
}

fn provider_label(sub:&crate::model::Subtitle)->&'static str{if sub.offline_id.is_some(){"Offline"}else if sub.os_id.is_some(){"OpenSubtitles"}else{"SubDL"}}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn normalize(){assert_eq!(normalized_languages("ar,DE,ar,xx"),"DE,AR");assert_eq!(normalized_languages(""),"DE");}
    #[test]fn responsive_breakpoints(){assert_eq!(columns(649.0),1);assert_eq!(columns(650.0),2);assert_eq!(columns(1200.0),3);assert_eq!(columns(1800.0),4);assert_eq!(filter_columns(640.0),4);assert_eq!(filter_columns(400.0),2);assert_eq!(filter_columns(200.0),1);}
}
