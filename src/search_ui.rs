use crate::icons::{self,Icon};
use crate::model::Media;
use crate::{app::App,workers::{self,SearchJob,DownloadJob},storage::download_folder,theme::{surface,language_name}};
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
fn language_picker(ui:&mut egui::Ui,value:&mut String,width:f32){
    let picker=egui::ComboBox::from_id_salt("language").selected_text(language_summary(value)).width(width).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show_ui(ui,|ui|{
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
    icons::named(ui,&picker.response,&format!("Languages · {}",language_summary(value)));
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
    if app.posters.browsing() {app.posters=Default::default();}
    let provider=app.search_provider;
    if app.posters.chosen.is_some(){app.search_expanded=false;}
    app.result_media = app.media;
    if matches!(app.download_feedback, crate::feedback::Feedback::Success(_)) {
        app.download_feedback = crate::feedback::Feedback::Idle;
    }
    let job=SearchJob{
        imdb:app.posters.chosen.as_ref().map(|t|t.imdb.clone()),
        media:app.media,
        subdl:if app.prefs.online&&provider.includes(Provider::SubDL){app.key.clone()}else{String::new()},
        os:if app.prefs.online&&provider.includes(Provider::OpenSubtitles){app.os_key.clone()}else{String::new()},
        index:if provider.includes(Provider::Offline){app.index.clone()}else{None},
        title:app.title.clone(),language:app.lang.clone(),season:app.season.clone(),episode:app.episode.clone(),
    };
    app.result_title=job.title.trim().to_owned();
    if let Some(t)=&app.posters.chosen {
        if !t.year.is_empty() && !app.result_title.ends_with(&format!("({})",t.year)) {
            app.result_title=format!("{} ({})",app.result_title,t.year);
        }
    }
    app.result_language=job.language.clone();
    app.result_season=job.season.clone();app.result_episode=job.episode.clone();app.result_provider=provider;
    app.results.clear();app.results_view.reset(&[]);app.search_generation=app.search_generation.wrapping_add(1);app.result_filter.clear();app.result_language_filter.clear();app.searched=true;app.search_running=true;app.search_feedback=crate::feedback::Feedback::Running("Searching subtitle sources…".into());
    let wake=ui.ctx().clone();app.search_pending=Some(workers::search(job,move||wake.request_repaint()));
}
pub(crate) fn show(app:&mut App,ui:&mut egui::Ui,providers:usize){
    let busy=app.search_pending.is_some();
    let downloading=app.download_pending.is_some();
    let subdl=app.prefs.online&&!app.key.trim().is_empty();
    let os=app.prefs.online&&!app.os_key.trim().is_empty();
    let offline=app.index.is_some();
    let available_height=ui.available_height();
    let max_height=if app.results.is_empty() || app.posters.browsing() {
        available_height
    } else {
        (available_height-125.0).max(130.0)
    };
    egui::ScrollArea::vertical().id_salt(("search_controls",app.posters.chosen.is_some()))
        .max_height(max_height).auto_shrink([false,true]).show(ui,|ui| {
    let detail=app.posters.chosen.is_some();
    if !detail {crate::theme::page_heading(ui,"Search");}
    let focus_search=ui.input_mut(|i|i.consume_key(egui::Modifiers::COMMAND,egui::Key::F));
    let mut requested=false;
    if focus_search && detail {app.search_expanded=true;}
    let available=app.search_provider.available(subdl,os,offline);
    let valid=valid_number(&app.season,100)&&valid_number(&app.episode,1000);
    surface(ui,|ui|{
        if !detail || app.search_expanded {
        ui.add_enabled_ui(!busy,|ui|{
            ui.horizontal_wrapped(|ui| {
                for (kind,icon) in [(Media::All,Icon::Grid),(Media::Movie,Icon::MoviesAndTv),(Media::Series,Icon::Tv)] {
                    if icons::choice(ui,icon,kind.label(),app.media==kind).clicked() && app.media!=kind {
                        app.media=kind;
                        app.season.clear();
                        app.episode.clear();
                        app.search_expanded = false;
                    }
                }
            });
            let hint = match app.media {
                Media::Movie => "Movie title",
                Media::Series => "TV series title",
                Media::All => "Search movies and TV series",
            };
            let can_search=available&&valid;
            let response=if ui.available_width()>=220.0{
                ui.horizontal(|ui|{
                    let width=(ui.available_width()-112.0-ui.spacing().item_spacing.x).max(40.0);
                    let response=ui.add_sized([width,crate::theme::height(ui)],egui::TextEdit::singleline(&mut app.title).hint_text(hint).vertical_align(egui::Align::Center));
                    if icons::primary(ui,Icon::Search,"Search",can_search&&!app.title.trim().is_empty(),112.).clicked(){requested=true;}
                    response
                }).inner
            }else{
                let response=crate::theme::text_field(ui,&mut app.title,hint);
                if icons::primary(ui,Icon::Search,"Search",can_search&&!app.title.trim().is_empty(),0.).clicked(){requested=true;}
                response
            };
            let response = response.on_hover_text(hint);
            icons::named(ui,&response,hint);
            if focus_search{response.request_focus();response.scroll_to_me(None);}
            if response.lost_focus()&&ui.input(|i|i.key_pressed(egui::Key::Enter)){requested=true;}
            ui.horizontal_wrapped(|ui|{
                ui.label("Languages");
                language_picker(ui,&mut app.lang,ui.available_width().min(180.0).max(80.0));
                let options=ui.add(icons::button(ui,if app.search_expanded{Icon::ChevronUp}else{Icon::Filter},
                    if app.search_expanded{"Hide options"}else{"Search options"}));
                ui.ctx().accesskit_node_builder(options.id,|node|node.set_expanded(app.search_expanded));
                if options.clicked(){app.search_expanded=!app.search_expanded;}

            });
            if app.search_expanded{
                if app.prefs.online && app.search_provider!=Provider::Offline {
                    ui.checkbox(&mut app.prefs.poster_search,"Show Cinemeta posters before subtitles");
                }
                let width=ui.available_width();
                let count=if app.media==Media::Series && width>=500.0{3}else{1};
                let first=if app.media==Media::Series {0} else {2};
                let cell=if first==2 {width.min(240.0)} else {((width-ui.spacing().item_spacing.x*(count-1) as f32)/count as f32).max(40.0)};
                for start in (first..3).step_by(count){
                    ui.horizontal_top(|ui|{
                        for i in start..(start+count).min(3){
                            ui.allocate_ui_with_layout(egui::vec2(cell,0.0),egui::Layout::top_down(egui::Align::Min),|ui|{
                                ui.set_width(cell);
                                match i{
                                    0=>number_filter(ui,"season","Season",&mut app.season,100,(cell-16.0).max(30.0)),
                                    1=>number_filter(ui,"episode","Episode",&mut app.episode,1000,(cell-16.0).max(30.0)),
                                    _=>{let source=ui.label("Source");egui::ComboBox::from_id_salt("search_provider").selected_text(app.search_provider.label()).width((cell-24.0).max(30.0)).show_ui(ui,|ui|{
                                        for p in Provider::ALL{ui.add_enabled_ui(p.available(subdl,os,offline),|ui|{ui.selectable_value(&mut app.search_provider,p,p.label());});}
                                    }).response.labelled_by(source.id);}
                                }
                            });
                        }
                    });
                }
            }
            if !app.season.is_empty() || !app.episode.is_empty() || app.search_provider!=Provider::All { ui.horizontal_wrapped(|ui|{
                if !app.season.is_empty()&&ui.button(format!("Season {} ×",app.season)).clicked(){app.season.clear();}
                if !app.episode.is_empty()&&ui.button(format!("Episode {} ×",app.episode)).clicked(){app.episode.clear();}
                if app.search_provider!=Provider::All&&ui.button(format!("{} ×",app.search_provider.label())).clicked(){app.search_provider=Provider::All;}
            }); }
        });
        } else {
            ui.add_enabled_ui(!busy,|ui|{
                ui.horizontal_wrapped(|ui|{
                    if app.results.is_empty(){
                        ui.label(language_summary(&app.result_language));
                    }else{
                        for code in language_codes(&app.result_language){
                            let count=app.results.iter().filter(|s|s.language==code).count();
                            ui.weak(format!("{} · {count}",language_name(code)));
                        }
                    }
                    if ui.add(icons::button(ui,Icon::Filter,"Edit search")).clicked(){
                        app.search_expanded=true;
                    }
                });
            });
        }
        if !valid&&!app.search_expanded{ui.colored_label(ui.visuals().error_fg_color,"Check the season or episode in Search options.");}
        if providers==0||!available{
            ui.horizontal_wrapped(|ui|{
                ui.label("No selected source is available.");
                if ui.link("Configure online sources").clicked(){app.settings_page=2;app.settings=true;}
                if ui.link("Set up offline library").clicked(){app.settings=false;app.page=1;}
            });
         } else if offline && app.media == Media::Movie {
            ui.weak("Offline movies are inferred from the absence of episode information.");
        }
        let catalog_enabled = app.prefs.poster_search && app.prefs.online
            && app.search_provider.available(subdl,os,false);
        app.posters.reset_if_changed(&app.title,app.media,catalog_enabled);
        if catalog_enabled {
            if app.posters.chosen.is_none() {
                ui.weak("Search sends the title to Cinemeta. Change this in Search options.");
            }
            if requested && !busy && valid && app.posters.chosen.is_none()
                && (2..=160).contains(&app.title.trim().chars().count()) {
                app.results.clear();
                app.results_view.reset(&[]);
                app.searched=false;
                app.search_feedback=crate::feedback::Feedback::Idle;
                app.posters.lookup(ui,&app.title,app.media);
                requested=false;
            }
            let browsing=app.posters.browsing();
            ui.add_enabled_ui(!busy,|ui|{
                if let Some(title)=app.posters.show(ui) {
                    if title.media!=app.media {
                        app.season.clear();
                        app.episode.clear();
                    }
                    app.title=title.name.clone();
                    app.media=title.media;
                    app.search_expanded=false;
                    app.posters.select(title);
                    app.results.clear();
                    app.results_view.reset(&[]);
                    app.search_feedback=crate::feedback::Feedback::Idle;
                    app.searched=false;
                    requested=true;
                }
            });
            // A missing catalog match or an explicit text search falls through once.
            if browsing && !app.posters.browsing() && app.posters.chosen.is_none() {
                requested=true;
            }
            if let Some((query,kind))=app.posters.take_back() {
                app.title=query;
                app.media=kind;
                app.season.clear();
                app.episode.clear();
                app.search_expanded=false;
                app.results.clear();
                app.results_view.reset(&[]);
                app.search_feedback=crate::feedback::Feedback::Idle;
                app.searched=false;
                requested=false;
            }
        }
        if requested&&!busy&&app.search_provider.available(subdl,os,offline)&&!app.title.trim().is_empty()&&valid_number(&app.season,100)&&valid_number(&app.episode,1000){start_search(app,ui);}
    });
    if app.posters.browsing() {return;}
    if app.searched{
        ui.horizontal_wrapped(|ui|{
            if app.posters.chosen.is_none(){ui.strong(&app.result_title);}
            if !app.results.is_empty() && app.result_media!=Media::Movie {
                ui.checkbox(&mut app.prefs.group_results,"Group results");
            }
            if !app.results.is_empty(){
                let lang=egui::ComboBox::from_id_salt("result_language").selected_text(if app.result_language_filter.is_empty(){"All languages"}else{language_name(&app.result_language_filter)}).show_ui(ui,|ui|{
                    ui.selectable_value(&mut app.result_language_filter,String::new(),"All languages");
                    for code in language_codes(&app.result_language){ui.selectable_value(&mut app.result_language_filter,code.into(),language_name(code));}
                });
                icons::named(ui,&lang.response,"Filter by language");
            }
            if !app.results.is_empty(){
                let filter=ui.add(egui::TextEdit::singleline(&mut app.result_filter).hint_text("Filter results…").desired_width(140.0));
                icons::named(ui,&filter,"Filter subtitle results");
            }
        });
    }
    if app.recent.has_pair(app.search_generation) && app.searched {
        ui.horizontal_wrapped(|ui|{
            let label="Open in Dual subtitles";
            let ready=!downloading && app.dual.can_load_downloads();
            if ui.add_enabled(ready,icons::button(ui,Icon::Merge,label))
                .on_disabled_hover_text("Finish the current operation or save your edits first.")
                .clicked() && app.dual.load_downloads(&app.recent) {
                app.page=6;
            }
        });
    }
    if !matches!(app.search_feedback,crate::feedback::Feedback::Success(_)) {
        app.search_feedback.show(ui);
    }
    if matches!(app.download_feedback,crate::feedback::Feedback::Success(_)) {
        ui.horizontal_wrapped(|ui| {
            if ui.add(icons::button(ui,Icon::Dismiss,"Dismiss")).clicked() {
                app.download_feedback=crate::feedback::Feedback::Idle;
            }
            app.download_feedback.show(ui);
        });
    } else {
        app.download_feedback.show(ui);
    }
    if !app.searched && app.posters.chosen.is_some() && available {
        ui.weak("Edit search to check the selected filters.");
        return;
    }
    if app.results.is_empty(){
        if app.search_running || matches!(app.search_feedback,crate::feedback::Feedback::Error(_)) { return; }
        surface(ui,|ui|{ui.vertical_centered(|ui|{
            ui.add_space(12.);
            let (title,help)=if !available {
                ("Connect a subtitle source","Choose a provider or an offline library above to enable Search.")
            } else if app.searched {
                ("No subtitles found","Try another title, language or provider.")
            } else {
                ("Find your subtitles","Enter a title and select one or more languages.")
            };
            ui.heading(title);
            ui.weak(help);
            ui.add_space(12.);
        });});
        return;
    }
    });
    if app.results.is_empty() || app.posters.browsing() || app.page!=0 {return;}
    let online=app.prefs.online;let archive=app.blob.is_some();let os_ready=!app.os_key.trim().is_empty();
    let selected=app.results_view.show(ui,&app.results,&app.result_filter,&app.result_language_filter,app.prefs.group_results && app.result_media!=Media::Movie,app.prefs.compact,&app.result_season,&app.result_episode,|sub|!downloading&&if sub.offline_id.is_some(){archive}else if sub.os_id.is_some(){online&&os_ready}else{online}).map(|i|app.results[i].clone());
            if let Some(sub)=selected{
                let mut classified=crate::result_tree::classify(&sub);
                if let (Some((s,e)),Some((original,crate::result_tree::Group::Episode(number)))) =
                    (crate::result_tree::conflict(&sub),classified.clone()) {
                    let choice = rfd::MessageDialog::new()
                        .set_title("Check the episode")
                        .set_description(format!("The listing says S{original:02}E{number:02}, but the file says S{s:02}E{e:02}. Use the filename for the download folder? Choose No to keep the listing."))
                        .set_buttons(rfd::MessageButtons::YesNoCancel)
                        .show();
                    match choice {
                        rfd::MessageDialogResult::Yes => classified=Some((s,crate::result_tree::Group::Episode(e))),
                        rfd::MessageDialogResult::No => (),
                        _ => return,
                    }
                }
                if let Some(path)=app.prefs.destination.clone().or_else(||rfd::FileDialog::new().pick_folder()){
                    app.download_feedback=crate::feedback::Feedback::Running(format!("Downloading {}",if sub.release_name.is_empty(){&sub.name}else{&sub.release_name}));
                    let key=app.os_key.clone();let blob=app.blob.clone();let extract_archives=app.prefs.extract_archives;
                    let season=classified.as_ref().map(|(s,_)|s.to_string()).unwrap_or_else(||app.result_season.clone());
                    let episode=match classified{Some((_,crate::result_tree::Group::Episode(e)))=>e.to_string(),Some(_)=>String::new(),None=>app.result_episode.clone()};
                    let folder=if sub.media==Media::Movie || app.result_media==Media::Movie {
                        download_folder(&path,&app.result_title,"","")
                    } else {
                        download_folder(&path,&app.result_title,&season,&episode)
                    };
                    let wake=ui.ctx().clone();
                    app.download_pending=Some(workers::save(DownloadJob{generation:app.search_generation,subtitle:sub,folder,os_key:key,blob,extract_archives},move||wake.request_repaint()));
                }
            }
}

#[cfg(test)]mod tests{
    use super::*;
    #[test]fn numeric_options(){assert!(valid_number("",100));assert!(valid_number("0",100));assert!(valid_number("100",100));assert!(!valid_number("101",100));assert!(!valid_number("-1",100));assert!(!valid_number("abc",100));}
    #[test]fn normalize(){assert_eq!(normalized_languages("ar,DE,ar,xx"),"DE,AR");assert_eq!(normalized_languages(""),"DE");}
}
