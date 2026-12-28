use crate::icons::{self, Icon};
use crate::{
    app::App,
    icons::navigation_button,
    theme::{setting_row, surface, toggle},
};
use eframe::egui;

pub(super) const OFFLINE: usize = 4;
pub(super) const ABOUT: usize = 6;

fn about_header(ui: &mut egui::Ui) {
    let id = egui::Id::new("subloader.about.icon");
    let icon = ui
        .ctx()
        .data(|d| d.get_temp::<egui::TextureHandle>(id))
        .unwrap_or_else(|| {
            let data = crate::app_icon();
            let pixels = egui::ColorImage::from_rgba_unmultiplied(
                [data.width as usize, data.height as usize],
                &data.rgba,
            );
            let handle = ui
                .ctx()
                .load_texture("SubLoader", pixels, egui::TextureOptions::LINEAR);
            ui.ctx().data_mut(|d| d.insert_temp(id, handle.clone()));
            handle
        });
    ui.horizontal(|ui| {
        ui.image((icon.id(), egui::vec2(48., 48.)));
        ui.vertical(|ui| {
            ui.strong("SubLoader");
            ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
        });
    });
}

pub(super) fn show(app: &mut App, ui: &mut egui::Ui, busy: bool) {
    crate::theme::page_heading(ui, "Settings");
    let narrow = ui.available_width() < 530.0;
    let width = if narrow { 58.0 } else { 174.0 };
    egui::Panel::left("settings_categories")
        .resizable(false)
        .default_size(width)
        .size_range(width..=width)
        .show_separator_line(false)
        .frame(crate::theme::secondary_navigation_frame())
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("category_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for (i, label, icon) in [
                        (0, "General", Icon::Options),
                        (1, "Appearance", Icon::Color),
                        (2, "Providers", Icon::Globe),
                        (3, "Downloads", Icon::ArrowDownload),
                        (OFFLINE, "Offline search", Icon::Database),
                        (5, "Advanced", Icon::DeveloperBoard),
                        (ABOUT, "About", Icon::Info),
                    ] {
                        if navigation_button(
                            ui,
                            icon,
                            if narrow { None } else { Some(label) },
                            app.settings_page == i,
                            ui.available_width(),
                            label,
                        )
                        .clicked()
                        {
                            app.settings_page = i;
                        }
                    }
                });
        });
    egui::CentralPanel::default().frame(egui::Frame::default().inner_margin(egui::Margin::same(10))).show(ui,|ui|{
        egui::ScrollArea::vertical().id_salt(("settings_content",app.settings_page)).show(ui,|ui|{
            ui.add_enabled_ui(!busy || app.settings_page == ABOUT,|ui|{
                ui.heading(["General","Appearance","Providers","Downloads","Offline search","Advanced","About"][app.settings_page.min(6)]);
                ui.add_space(8.0);
                match app.settings_page{
                    0=>{
                        setting_row(ui,"Group subtitle results","Organize releases by season and episode.",|ui|{
                            toggle(ui,&mut app.prefs.group_results,"Group subtitle results");
                        });
                    }
                    1=>{
                        setting_row(ui,"Theme","Follow Windows or choose light or dark.",|ui|{
                            let theme=egui::ComboBox::from_id_salt("theme_choice").selected_text(&app.prefs.theme).width(150.0).show_ui(ui,|ui|{
                                for t in ["System","Light","Dark"]{if ui.selectable_value(&mut app.prefs.theme,t.into(),t).changed(){app.styled=false;}}
                            });
                            icons::named(ui,&theme.response,"Theme");
                        });
                        setting_row(ui,"Mica Alt","Use the native Windows 11 backdrop (22H2 or newer).",|ui|{toggle(ui,&mut app.prefs.mica_alt,"Mica Alt");});
                        if app.prefs.mica_alt&&!app.mica_active{ui.label("Backdrop unavailable or not active; solid background retained.");}
                        setting_row(ui,"Control size","Touch gives controls more room. Compact fits more on screen.",|ui|{
                            let current=if app.prefs.touch {"Touch"}else if app.prefs.compact {"Compact"}else{"Standard"};
                            let density=egui::ComboBox::from_id_salt("density").selected_text(current).width(146.).show_ui(ui,|ui|{
                                for name in ["Standard","Touch","Compact"] {
                                    if ui.selectable_label(current==name,name).clicked() {
                                        app.prefs.touch=name=="Touch";
                                        app.prefs.compact=name=="Compact";
                                        app.styled=false;
                                    }
                                }
                            });
                            icons::named(ui,&density.response,"Control size");
                        });
                    }
                    2=>{
                        surface(ui,|ui|{
                            ui.strong("Local subtitle folder");
                            ui.weak("Find SRTs with language suffixes such as Film.de.srt or Show.S01E02.ar.srt.");
                            if let Some(p)=&app.prefs.local_folder{ui.label(p.display().to_string());}
                            ui.horizontal_wrapped(|ui|{
                                if ui.button("Choose folder").clicked(){if let Some(p)=rfd::FileDialog::new().pick_folder(){app.prefs.local_folder=Some(p);}}
                                if app.prefs.local_folder.is_some() && ui.button("Remove folder").clicked(){app.prefs.local_folder=None;}
                            });
                        });
                        setting_row(ui,"Online search","Allow requests to configured providers.",|ui|{toggle(ui,&mut app.prefs.online,"Online search");});
                        setting_row(ui, "Show posters", "Send submitted titles to Cinemeta to choose a movie or series. Turn off for direct subtitle searches.", |ui| {
                            toggle(ui, &mut app.prefs.poster_search, "Show posters");
                        });
                        setting_row(ui, "Artwork cache", &format!("{:.1} MB stored locally. Cached posters work offline.",crate::posters::artwork_bytes() as f64/1048576.), |ui| {
                            if ui.button("Clear / refresh").clicked() {
                                match crate::posters::clear_artwork() {
                                    Ok(()) => { app.saved.reset_artwork(); app.posters=Default::default(); }
                                    Err(e) => { app.download_feedback=crate::feedback::Feedback::Error(e); }
                                }
                            }
                        });
                        surface(ui,|ui|{let key_label=ui.strong("SubDL API key");ui.add(egui::TextEdit::singleline(&mut app.key).password(true).hint_text("API key").desired_width(f32::INFINITY)).labelled_by(key_label.id);ui.hyperlink_to("Get a SubDL key","https://subdl.com/panel/api");});
                        surface(ui,|ui|{let key_label=ui.strong("SubSource API key · Experimental");ui.add(egui::TextEdit::singleline(&mut app.ss_key).password(true).hint_text("API key").desired_width(f32::INFINITY)).labelled_by(key_label.id);ui.hyperlink_to("SubSource API access","https://subsource.net/api-docs");});
                        surface(ui,|ui|{let key_label=ui.strong("OpenSubtitles API key");ui.add(egui::TextEdit::singleline(&mut app.os_key).password(true).hint_text("API key").desired_width(f32::INFINITY)).labelled_by(key_label.id);ui.hyperlink_to("Get an OpenSubtitles key","https://www.opensubtitles.com/");});
                        surface(ui,|ui|{if icons::primary(ui,Icon::Save,"Save credentials",true,0.).clicked(){app.persist_keys();}ui.label("Stored in Windows Credential Manager.");app.credential_feedback.show(ui);});
                    }
                    3=>{
                        setting_row(ui,"Download history","Forget saved paths and recent tracks. Files stay on disk.",|ui|{
                            if ui.add_enabled(!busy,egui::Button::new("Clear history")).clicked(){
                                app.recent.clear();
                                app.saved.invalidate();
                                app.download_feedback=match app.downloads.clear_history(){
                                    Ok(())=>crate::feedback::Feedback::Success("Download history cleared.".into()),
                                    Err(e)=>crate::feedback::Feedback::Error(e),
                                };
                            }
                        });
                        setting_row(ui,"Extract archives","Automatically extract subtitles from ZIP downloads.",|ui|{toggle(ui,&mut app.prefs.extract_archives,"Extract archives");});
                        surface(ui,|ui|{ui.strong("Default destination");ui.label(app.prefs.destination.as_ref().map(|p|p.display().to_string()).unwrap_or("Ask every time".into()));ui.horizontal_wrapped(|ui|{if ui.add(icons::button(ui,Icon::FolderOpen,"Choose folder")).clicked(){if let Some(p)=rfd::FileDialog::new().pick_folder(){app.prefs.destination=Some(p);}}if ui.button("Ask every time").clicked(){app.prefs.destination=None;}});});
                    }
                    OFFLINE=>app.library.show(ui,&mut app.index,&mut app.blob,busy),
                    5=>{surface(ui,|ui|{ui.strong("Privacy");ui.label("No telemetry or permanent background service.");});surface(ui,|ui|{ui.strong("Network and storage");ui.label("Network timeout: 30 seconds. Archive safety limits enabled.");});}
                    _ => {
                        about_header(ui);
                        surface(ui, |ui| app.updater.show(ui, &mut app.prefs.update_channel,
                            &mut app.prefs.check_updates_on_startup, &mut app.prefs.automatic_updates));
                        surface(ui, |ui| {
                            ui.label("Native Rust · Fluent-egui · SQLite · GPL-3.0");
                            ui.hyperlink_to("Source code","https://github.com/hocineND/SubLoader");
                            ui.hyperlink_to("Report an issue","https://github.com/hocineND/SubLoader/issues");
                            ui.hyperlink_to("Fluent-egui","https://github.com/laststudio/fluent-egui");
                            ui.collapsing("Offline dictionary",|ui|{
                                ui.label("German Wiktionary contributors · December 2026. Filtered and grouped by sense for SubLoader.");
                                ui.hyperlink_to("Kaikki / Wiktextract data","https://kaikki.org/dewiktionary/rawdata.html");
                                ui.hyperlink_to("Dictionary license · CC BY-SA 4.0","https://creativecommons.org/licenses/by-sa/4.0/");
                            });
                            ui.collapsing("Microsoft Fluent System Icons license",|ui|{ui.label(icons::LICENSE);});
                        });
                    }
                }
            });
        });
    });
}
