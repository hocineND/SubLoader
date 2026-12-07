#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod offline;
mod preferences;
mod settings_ui;
mod icons;
mod model;
mod storage;
mod providers;
mod app;
mod theme;
mod coming_soon;
mod workers;
mod search_ui;
mod subtitle_text;
mod subtitle_formats;
mod subtitle_clean;
mod subtitle_validate;
mod subtitle_sync;
mod updates;
mod extension_protocol;
mod extension_registry;
mod extension_worker;
mod extension_packages;
mod translation_ui;
mod extensions_ui;
mod subtitle_ops;
mod subtitle_encoding;
mod tools_ui;
mod editor_ui;
mod backdrop;
use app::App;
use eframe::egui;
fn main()->eframe::Result<()>{
    let prefs=preferences::load();
    let size=[prefs.window_size[0].clamp(420.0,3000.0),prefs.window_size[1].clamp(460.0,2000.0)];
    let options=eframe::NativeOptions{viewport:egui::ViewportBuilder::default().with_transparent(cfg!(windows)).with_inner_size(size).with_min_inner_size([420.0,460.0]),..Default::default()};
    eframe::run_native("SubLoader",options,Box::new(|_|Ok(Box::new(App::default()))))
}
