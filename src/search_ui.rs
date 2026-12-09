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
fn language_summary(value:&str)->String{let codes=language_codes(value);if codes.len()<=2{codes.iter().map(|c|language_name(c)).collect::<Vec<_>>().join(", ")}else{format!("{} languages",codes.len())}}
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq,serde::Serialize,serde::Deserialize)]
pub enum ResultView{Compact,Cards,Grid,#[default] Tree}
fn columns(width:f32)->usize{if width>=1800.0{4}else if width>=1200.0{3}else if width>=650.0{2}else{1}}
fn language_picker(ui:&mut egui::Ui,value:&mut String,width:f32){
    egui::ComboBox::from_id_salt("language").selected_text(language_summary(value)).width(width).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show_ui(ui,|ui|{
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
fn valid_number(value:&str,max:u32)->bool{
    value.is_empty()||(value.bytes().all(|b|b.is_ascii_digit())&&value.parse::<u32>().is_ok_and(|n|n<=max))
}
fn number_filter(ui:&mut egui::Ui,id:&str,label:&str,value:&mut String,max:u32,width:f32){
    let label_response=ui.label(label);
    let response=ui.add(egui::TextEdit::singleline(value).id_salt(id).hint_text("Any").desired_width(width).char_limit(4));
    response.labelled_by(label_response.id);
    if !valid_number(value,max){ui.colored_label(ui.visuals().error_fg_color,format!("Use 0–{max} or leave blank."));}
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
    crate::theme::page_heading(ui,"Search");
    let focus_search=ui.input_mut(|i|i.consume_key(egui::Modifiers::COMMAND,egui::Key::F));
    let mut requested=false;
    let available=app.search_provider.available(subdl,os,offline);
    let valid=valid_number(&app.season,100)&&valid_number(&app.episode,1000);
    surface(ui,|ui|{
        ui.add_enabled_ui(!busy,|ui|{
            let title_label=ui.label("Movie or TV series");
            let can_search=available&&valid;
            let response=if ui.available_width()>=220.0{
                ui.horizontal(|ui|{
                    let width=(ui.available_width()-92.0-ui.spacing().item_spacing.x).max(40.0);
                    let response=ui.add_sized([width,crate::theme::CONTROL_HEIGHT],egui::TextEdit::singleline(&mut app.title).hint_text("Enter a title…").vertical_align(egui::Align::Center));
                    if ui.add_enabled(can_search&&!app.title.trim().is_empty(),egui::Button::new("Search").min_size(egui::vec2(92.0,crate::theme::CONTROL_HEIGHT))).clicked(){requested=true;}
                    response
                }).inner
            }else{
                let response=crate::theme::text_field(ui,&mut app.title,"Enter a title…");
                if ui.add_enabled(can_search&&!app.title.trim().is_empty(),egui::Button::new("Search")).clicked(){requested=true;}
                response
            };
            let response = response.labelled_by(title_label.id);
            if focus_search{response.request_focus();}
            if response.lost_focus()&&ui.input(|i|i.key_pressed(egui::Key::Enter)){requested=true;}
            ui.horizontal_wrapped(|ui|{
                ui.label("Languages");
                language_picker(ui,&mut app.lang,ui.available_width().min(180.0).max(80.0));
                if ui.button(if app.search_expanded{"Hide search options"}else{"Search options…"}).clicked(){app.search_expanded=!app.search_expanded;}
            });
            if app.search_expanded{
                let width=ui.available_width();
                let count=if width>=500.0{3}else{1};
                let cell=((width-ui.spacing().item_spacing.x*(count-1) as f32)/count as f32).max(40.0);
                for start in (0..3).step_by(count){
                    ui.horizontal_top(|ui|{
                        for i in start..(start+count).min(3){
                            ui.allocate_ui_with_layout(egui::vec2(cell,0.0),egui::Layout::top_down(egui::Align::Min),|ui|{
                                ui.set_width(cell);
                                match i{
                                    0=>number_filter(ui,"season","Season",&mut app.season,100,(cell-16.0).max(30.0)),
                                    1=>number_filter(ui,"episode","Episode",&mut app.episode,1000,(cell-16.0).max(30.0)),
                                    _=>{ui.label("Source");egui::ComboBox::from_id_salt("search_provider").selected_text(app.search_provider.label()).width((cell-24.0).max(30.0)).show_ui(ui,|ui|{
                                        for p in Provider::ALL{ui.add_enabled_ui(p.available(subdl,os,offline),|ui|{ui.selectable_value(&mut app.search_provider,p,p.label());});}
                                    });}
                                }
                            });
                        }
                    });
                }
            }
            ui.horizontal_wrapped(|ui|{
                if !app.season.is_empty()&&ui.button(format!("Season {} ×",app.season)).clicked(){app.season.clear();}
                if !app.episode.is_empty()&&ui.button(format!("Episode {} ×",app.episode)).clicked(){app.episode.clear();}
                if app.search_provider!=Provider::All&&ui.button(format!("{} ×",app.search_provider.label())).clicked(){app.search_provider=Provider::All;}
            });
        });
        if !valid&&!app.search_expanded{ui.colored_label(ui.visuals().error_fg_color,"Check the season or episode in Search options.");}
        if providers==0||!available{
            ui.horizontal_wrapped(|ui|{
                ui.label("No selected source is available.");
                if ui.link("Configure online sources").clicked(){app.settings_page=2;app.settings=true;}
                if ui.link("Set up offline library").clicked(){app.settings=false;app.page=1;}
            });
        }else{ui.label(egui::RichText::new(format!("{providers} configured sources")).weak());}
        if requested&&!busy&&app.search_provider.available(subdl,os,offline)&&!app.title.trim().is_empty()&&valid_number(&app.season,100)&&valid_number(&app.episode,1000){start_search(app,ui);}
    });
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
    app.search_feedback.show(ui);
    app.download_feedback.show(ui);
    if app.results.is_empty(){
        surface(ui,|ui|{ui.vertical_centered(|ui|{
            ui.add_space(12.0);
            ui.heading(if app.search_running{"Searching…"}else if matches!(&app.search_feedback,crate::feedback::Feedback::Error(_)){"Search could not complete"}else if app.searched{"No subtitles found"}else{"Find your subtitles"});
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
    #[test]fn numeric_options(){assert!(valid_number("",100));assert!(valid_number("0",100));assert!(valid_number("100",100));assert!(!valid_number("101",100));assert!(!valid_number("-1",100));assert!(!valid_number("abc",100));}
    #[test]fn normalize(){assert_eq!(normalized_languages("ar,DE,ar,xx"),"DE,AR");assert_eq!(normalized_languages(""),"DE");}
    #[test]fn responsive_breakpoints(){assert_eq!(columns(649.0),1);assert_eq!(columns(650.0),2);assert_eq!(columns(1200.0),3);assert_eq!(columns(1800.0),4);}
}
