use crate::{app::App,theme::{surface,database_picker},icons::icon_button};
use eframe::egui;

pub(super) fn show(app:&mut App,ui:&mut egui::Ui,busy:bool){
    ui.heading("Settings");
    ui.add_space(8.0);
    let narrow=ui.available_width()<440.0;
    let width=if narrow{42.0}else{156.0};
    egui::Panel::left("settings_categories").resizable(false).default_size(width).size_range(width..=width)
        .frame(egui::Frame::default().fill(ui.visuals().panel_fill).inner_margin(egui::Margin::same(5)))
        .show(ui,|ui|{
            for (i,label,icon) in [(0,"General","sliders"),(1,"Appearance","palette"),(2,"Providers","globe"),(3,"Downloads","download"),(4,"Offline library","database"),(5,"Advanced","cpu"),(6,"About","info")]{
                if icon_button(ui,icon,if narrow{None}else{Some(label)},app.settings_page==i,ui.available_width(),label).clicked(){app.settings_page=i;}
            }
        });
    egui::CentralPanel::default().frame(egui::Frame::default().inner_margin(egui::Margin::same(10))).show(ui,|ui|{
        egui::ScrollArea::vertical().show(ui,|ui|{
            ui.add_enabled_ui(!busy,|ui|{
                surface(ui,|ui|{
                            match app.settings_page{
                                0=>{ui.heading("General");ui.checkbox(&mut app.prefs.online,"Enable online providers");ui.label("Online searches are opt-in. Local database access works offline.");ui.hyperlink_to("Check for updates","https://github.com/hocineND/SubHunter-RS/releases");}
                                1=>{ui.heading("Appearance");ui.horizontal(|ui|{for t in ["System","Light","Dark"]{if ui.selectable_value(&mut app.prefs.theme,t.into(),t).changed(){app.styled=false;}}});if ui.checkbox(&mut app.prefs.compact,"Compact controls").changed(){app.styled=false;}}
                                2=>{ui.heading("Providers");ui.checkbox(&mut app.prefs.online,"Enable online search");ui.label("SubDL API key");ui.add(egui::TextEdit::singleline(&mut app.key).password(true).hint_text("API key").desired_width(f32::INFINITY));ui.hyperlink_to("Get a SubDL key","https://subdl.com/panel/api");ui.label("OpenSubtitles API key");ui.add(egui::TextEdit::singleline(&mut app.os_key).password(true).hint_text("API key").desired_width(f32::INFINITY));ui.hyperlink_to("Get an OpenSubtitles key","https://www.opensubtitles.com/");if ui.button("Save credentials").clicked(){app.persist_keys();}ui.label("Windows Credential Manager; no plaintext keys in settings.json.");}
                                3=>{ui.heading("Downloads");ui.label("Archive handling");ui.radio_value(&mut app.prefs.extract_archives,true,"Extract subtitle files automatically");ui.radio_value(&mut app.prefs.extract_archives,false,"Keep original ZIP archive");ui.label("Already uncompressed subtitles are saved directly in either mode.");ui.separator();ui.label("Default destination (optional)");if ui.button("Choose folder").clicked(){if let Some(p)=rfd::FileDialog::new().pick_folder(){app.prefs.destination=Some(p);}}if ui.button("Ask every time").clicked(){app.prefs.destination=None;}ui.label(app.prefs.destination.as_ref().map(|p|p.display().to_string()).unwrap_or("Ask every time".into()));}
                                4=>{ui.heading("Offline library");database_picker(ui,"Search index",&mut app.index);database_picker(ui,"Archive database",&mut app.blob);ui.label("Read-only access. Select subtitles.db and opensubs.db.");}
                                5=>{ui.heading("Advanced");ui.label("Local data only. No telemetry or background service.");ui.label("Network timeout: 30 seconds. Archive safety limits enabled.");}
                                _=>{ui.heading("SubHunter RS");ui.label(format!("Version {}",env!("CARGO_PKG_VERSION")));ui.label("Native Rust • Fluent-egui • SQLite • GPL-3.0");ui.hyperlink_to("Source code","https://github.com/hocineND/SubHunter-RS");ui.hyperlink_to("Report an issue","https://github.com/hocineND/SubHunter-RS/issues");ui.hyperlink_to("Fluent-egui","https://github.com/laststudio/fluent-egui");}
                            }
                });
            });
        });
    });
}
