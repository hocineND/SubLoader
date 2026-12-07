use crate::{app::App,theme::{surface,database_picker,setting_row,toggle},icons::icon_button};
use eframe::egui;
pub(super) fn show(app:&mut App,ui:&mut egui::Ui,busy:bool){
    crate::theme::page_heading(ui,"Settings");
    let narrow=ui.available_width()<440.0;
    let width=if narrow{42.0}else{156.0};
    egui::Panel::left("settings_categories").resizable(false).default_size(width).size_range(width..=width)
        .frame(egui::Frame::default().fill(if app.mica_active{egui::Color32::TRANSPARENT}else{ui.visuals().panel_fill}).inner_margin(egui::Margin::same(5)))
        .show(ui,|ui|{
            for (i,label,icon) in [(0,"General","sliders"),(1,"Appearance","palette"),(2,"Providers","globe"),(3,"Downloads","download"),(4,"Offline library","database"),(5,"Advanced","cpu"),(6,"About","info")]{
                if icon_button(ui,icon,if narrow{None}else{Some(label)},app.settings_page==i,ui.available_width(),label).clicked(){app.settings_page=i;}
            }
        });
    egui::CentralPanel::default().frame(egui::Frame::default().inner_margin(egui::Margin::same(10))).show(ui,|ui|{
        egui::ScrollArea::vertical().show(ui,|ui|{
            ui.add_enabled_ui(!busy,|ui|{
                ui.heading(["General","Appearance","Providers","Downloads","Offline library","Advanced","About"][app.settings_page.min(6)]);
                ui.add_space(8.0);
                match app.settings_page{
                    0=>{setting_row(ui,"Online providers","Enable network searches. Local database access works offline.",|ui|{toggle(ui,&mut app.prefs.online);});}
                    1=>{
                        setting_row(ui,"Theme","Follow Windows or choose light or dark.",|ui|{
                            egui::ComboBox::from_id_salt("theme_choice").selected_text(&app.prefs.theme).width(150.0).show_ui(ui,|ui|{
                                for t in ["System","Light","Dark"]{if ui.selectable_value(&mut app.prefs.theme,t.into(),t).changed(){app.styled=false;}}
                            });
                        });
                        setting_row(ui,"Mica Alt","Use the native Windows 11 backdrop (22H2 or newer).",|ui|{toggle(ui,&mut app.prefs.mica_alt);});
                        if app.prefs.mica_alt&&!app.mica_active{ui.label("Backdrop unavailable or not active; solid background retained.");}
                        setting_row(ui,"Compact controls","Reduce spacing throughout the application.",|ui|{if toggle(ui,&mut app.prefs.compact).changed(){app.styled=false;}});
                    }
                    2=>{
                        setting_row(ui,"Online search","Allow requests to configured providers.",|ui|{toggle(ui,&mut app.prefs.online);});
                        surface(ui,|ui|{ui.strong("SubDL");ui.label("API key");ui.add(egui::TextEdit::singleline(&mut app.key).password(true).hint_text("API key").desired_width(f32::INFINITY));ui.hyperlink_to("Get a SubDL key","https://subdl.com/panel/api");});
                        surface(ui,|ui|{ui.strong("OpenSubtitles");ui.label("API key");ui.add(egui::TextEdit::singleline(&mut app.os_key).password(true).hint_text("API key").desired_width(f32::INFINITY));ui.hyperlink_to("Get an OpenSubtitles key","https://www.opensubtitles.com/");});
                        surface(ui,|ui|{if ui.button("Save credentials").clicked(){app.persist_keys();}ui.label("Stored in Windows Credential Manager.");if app.status.contains("Credential"){ui.label(&app.status);}});
                    }
                    3=>{
                        setting_row(ui,"Extract archives","Automatically extract subtitles from ZIP downloads.",|ui|{toggle(ui,&mut app.prefs.extract_archives);});
                        surface(ui,|ui|{ui.strong("Default destination");ui.label(app.prefs.destination.as_ref().map(|p|p.display().to_string()).unwrap_or("Ask every time".into()));ui.horizontal_wrapped(|ui|{if ui.button("Choose folder").clicked(){if let Some(p)=rfd::FileDialog::new().pick_folder(){app.prefs.destination=Some(p);}}if ui.button("Ask every time").clicked(){app.prefs.destination=None;}});});
                    }
                    4=>{surface(ui,|ui|database_picker(ui,"Search index",&mut app.index));surface(ui,|ui|database_picker(ui,"Archive database",&mut app.blob));ui.label("Read-only access. Select subtitles.db and opensubs.db.");}
                    5=>{surface(ui,|ui|{ui.strong("Privacy");ui.label("No telemetry or permanent background service.");});surface(ui,|ui|{ui.strong("Network and storage");ui.label("Network timeout: 30 seconds. Archive safety limits enabled.");});}
                    _=>{surface(ui,|ui|{ui.strong("SubLoader");ui.label(format!("Version {}",env!("CARGO_PKG_VERSION")));ui.label("Native Rust · Fluent-egui · SQLite · GPL-3.0");ui.hyperlink_to("Source code","https://github.com/hocineND/SubHunter-RS");ui.hyperlink_to("Downloads and release notes","https://github.com/hocineND/SubHunter-RS/releases");ui.hyperlink_to("Report an issue","https://github.com/hocineND/SubHunter-RS/issues");ui.hyperlink_to("Fluent-egui","https://github.com/laststudio/fluent-egui");});surface(ui,|ui|crate::updates::show(app,ui));}
                }
            });
        });
    });
}
