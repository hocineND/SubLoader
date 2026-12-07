use crate::{app::App,workers::{self,SearchJob,DownloadJob},storage::download_folder,icons::icon_button,theme::{accent,surface,language_name}};
use eframe::egui;
pub(crate) fn show(app:&mut App,ui:&mut egui::Ui,busy:bool,providers:usize){
            ui.heading(egui::RichText::new("Find subtitles").size(30.0).strong());
            ui.label(egui::RichText::new("Movies and TV shows, all in one place.").weak());
            ui.add_space(18.0);
            surface(ui,|ui|{
                ui.label(egui::RichText::new("Movie or series").strong());
                let response=ui.add_sized([ui.available_width(),40.0],egui::TextEdit::singleline(&mut app.title).hint_text("Search by title…"));
                let enter=response.lost_focus() && ui.input(|i|i.key_pressed(egui::Key::Enter));
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui|{
                    egui::ComboBox::from_id_salt("language").selected_text(language_name(&app.lang)).width(130.0).show_ui(ui,|ui|{
                        for (code,name) in [("DE","German"),("EN","English"),("AR","Arabic"),("FR","French"),("ES","Spanish"),("IT","Italian"),("PT","Portuguese"),("PL","Polish")]{
                            ui.selectable_value(&mut app.lang,code.into(),name);
                        }
                    });
                    ui.label("Season");
                    ui.add(egui::TextEdit::singleline(&mut app.season).desired_width(42.0).hint_text("All"));
                    ui.label("Episode");
                    ui.add(egui::TextEdit::singleline(&mut app.episode).desired_width(42.0).hint_text("All"));
                });
                ui.add_space(10.0);
                let valid=providers>0 && !app.title.trim().is_empty() && [&app.season,&app.episode].iter().all(|v|v.is_empty()||v.parse::<u32>().is_ok());
                let search_button=egui::Button::new(egui::RichText::new("Search subtitles").strong().color(egui::Color32::WHITE)).fill(egui::Color32::from_rgb(35,104,220)).min_size(egui::vec2(ui.available_width(),38.0));
                if ui.add_enabled(valid&&!busy,search_button).clicked() || (enter&&valid&&!busy){
                    let (k,o,t,l,s,e)=(if app.prefs.online {app.key.clone()}else{String::new()},if app.prefs.online{app.os_key.clone()}else{String::new()},app.title.clone(),app.lang.clone(),app.season.clone(),app.episode.clone());
                    let index=app.index.clone();
                    app.result_title=t.trim().to_owned();app.result_season=s.clone();app.result_episode=e.clone();
                    app.results.clear();app.result_filter.clear();app.searched=true;app.status="Searching…".into();
                    let wake=ui.ctx().clone();
                    app.pending=Some(workers::search(SearchJob{subdl:k,os:o,index,title:t,language:l,season:s,episode:e},move||wake.request_repaint()));
                }
                ui.add_space(7.0);
                ui.horizontal_wrapped(|ui|{
                    ui.label(egui::RichText::new(format!("{providers} configured provider(s)")).weak().size(12.0));
                    if ui.link("Configure providers").clicked(){app.settings_page=2;app.settings=true;}
                    if providers>0 {
                        if app.prefs.online&&!app.key.trim().is_empty(){ui.label(egui::RichText::new("SubDL").color(accent(app.dark)));}
                        if app.prefs.online&&!app.os_key.trim().is_empty(){ui.label(egui::RichText::new("OpenSubtitles").color(accent(app.dark)));}
                        if app.index.is_some(){ui.label(egui::RichText::new("Offline").color(accent(app.dark)));}
                    }
                });
            });
            ui.add_space(18.0);
            ui.horizontal_wrapped(|ui|{
                ui.heading("Results");
                ui.label(egui::RichText::new(format!("{}",app.results.len())).weak());
                if icon_button(ui,"list",None,app.compact_results,32.0,"Compact results").clicked(){app.compact_results=true;}
                if icon_button(ui,"cards",None,!app.compact_results,32.0,"Card results").clicked(){app.compact_results=false;}
                if !app.results.is_empty(){ui.add(egui::TextEdit::singleline(&mut app.result_filter).hint_text("Filter results…").desired_width(180.0));}
            });
            ui.add_space(6.0);
            if app.results.is_empty(){
                surface(ui,|ui|{
                    ui.vertical_centered(|ui|{
                        ui.add_space(22.0);
                        ui.heading(if busy {"Searching providers…"} else if app.searched {"No results to display"} else {"Your subtitles will appear here"});
                        ui.label(egui::RichText::new(if app.searched {"Check the status below or try another search."} else {"Enter a title and select a language to begin."}).weak());
                        ui.add_space(22.0);
                    });
                });
                return;
            }
            let filter=app.result_filter.to_lowercase();
            let mut selected=None;
            egui::ScrollArea::vertical().auto_shrink([false,false]).show(ui,|ui|{
                for sub in &app.results {
                    let provider=if sub.offline_id.is_some(){"Offline"}else if sub.os_id.is_some(){"OpenSubtitles"}else{"SubDL"};
                    let label=if sub.release_name.is_empty(){&sub.name}else{&sub.release_name};
                    if !filter.is_empty() && !format!("{label} {} {provider}",sub.name).to_lowercase().contains(&filter){continue;}
                    let result_frame=egui::Frame::default().fill(ui.visuals().panel_fill).stroke(ui.visuals().widgets.noninteractive.bg_stroke).corner_radius(8).inner_margin(egui::Margin::same(if app.compact_results{6}else{14}));
                    result_frame.show(ui,|ui|{
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui|{
                            let width=(ui.available_width()-52.0).max(80.0);
                            ui.allocate_ui_with_layout(egui::vec2(width,0.0),egui::Layout::top_down(egui::Align::Min),|ui|{
                                ui.label(egui::RichText::new(provider).color(accent(app.dark)).size(12.0).strong());
                                ui.label(egui::RichText::new(label).size(15.0));
                                if !app.compact_results&&!sub.name.is_empty()&&sub.name!=*label {ui.label(egui::RichText::new(&sub.name).weak().size(12.0));}
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                                let ready=!busy&&if sub.offline_id.is_some(){app.blob.is_some()}else{app.prefs.online};
                                ui.add_enabled_ui(ready,|ui|{if icon_button(ui,"download",None,false,38.0,"Download subtitle").clicked(){selected=Some(sub.clone());}});
                            });
                        });
                    });
                    ui.add_space(6.0);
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
