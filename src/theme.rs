use eframe::egui;
pub(crate) fn accent(dark:bool)->egui::Color32{if dark{egui::Color32::from_rgb(130,180,255)}else{egui::Color32::from_rgb(30,90,190)}}
pub(crate) fn apply_theme(ctx:&egui::Context,dark:bool,compact:bool){
    use fluent_egui::winui::{self,FluentTheme,ThemeConfig};
    winui::apply_theme(ctx,ThemeConfig::new(if dark{FluentTheme::Dark}else{FluentTheme::Light}).with_animations(false));
    let theme=if dark {egui::Theme::Dark} else {egui::Theme::Light};
    let mut style=(*ctx.style_of(theme)).clone();
    // Fluent provides widget styling; enforce opaque, consistent application surfaces.
    style.visuals.dark_mode=dark;
    style.visuals.panel_fill=if dark {egui::Color32::from_rgb(32,32,32)} else {egui::Color32::WHITE};
    style.visuals.extreme_bg_color=if dark {egui::Color32::from_rgb(25,25,25)} else {egui::Color32::from_rgb(250,250,250)};
    style.visuals.window_fill=style.visuals.panel_fill;
    style.visuals.override_text_color=Some(if dark {egui::Color32::from_rgb(240,240,240)} else {egui::Color32::from_rgb(27,27,27)});
    ctx.set_theme(theme);
    style.spacing.interact_size.y=if compact{26.0}else{34.0};
    style.spacing.item_spacing=egui::vec2(8.0,if compact{4.0}else{8.0});
    ctx.set_style_of(theme,style);
}
pub(crate) fn surface(ui:&mut egui::Ui,add:impl FnOnce(&mut egui::Ui)){
    let fill=ui.visuals().panel_fill;
    let stroke=ui.visuals().widgets.noninteractive.bg_stroke;
    egui::Frame::default().fill(fill).stroke(stroke).corner_radius(10).inner_margin(egui::Margin::same(14)).show(ui,|ui|{
        ui.set_min_width(ui.available_width());add(ui);
    });
}
pub(crate) fn database_picker(ui:&mut egui::Ui,label:&str,path:&mut Option<std::path::PathBuf>){
    ui.label(egui::RichText::new(label).strong());
    ui.horizontal_wrapped(|ui|{
        if ui.button("Browse…").clicked(){
            if let Some(p)=rfd::FileDialog::new().add_filter("SQLite database",&["db","sqlite","sqlite3"]).pick_file(){*path=Some(p);}
        }
        if ui.button("Clear").clicked(){*path=None;}
        ui.label(path.as_ref().map(|p|p.display().to_string()).unwrap_or("Not selected".into()));
    });
}
pub(crate) fn language_name(code:&str)->&str{match code{"DE"=>"German","EN"=>"English","AR"=>"Arabic","FR"=>"French","ES"=>"Spanish","IT"=>"Italian","PT"=>"Portuguese","PL"=>"Polish",_=>code}}
