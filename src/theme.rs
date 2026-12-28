use eframe::egui;
pub(crate) const CONTROL_HEIGHT:f32=34.0;
pub(crate) const CARD_RADIUS:u8=8;
pub(crate) fn accent(dark:bool)->egui::Color32{if dark{egui::Color32::from_rgb(130,180,255)}else{egui::Color32::from_rgb(30,90,190)}}
pub(crate) fn apply_theme(ctx:&egui::Context,dark:bool,compact:bool){
    use fluent_egui::winui::{self,FluentTheme,ThemeConfig};
    winui::apply_theme(ctx,ThemeConfig::new(if dark{FluentTheme::Dark}else{FluentTheme::Light}).with_animations(false));
    crate::subtitle_display::install_font(ctx);
    let theme=if dark {egui::Theme::Dark} else {egui::Theme::Light};
    let mut style=(*ctx.style_of(theme)).clone();
    // Fluent provides widget styling; enforce opaque, consistent application surfaces.
    style.visuals.dark_mode=dark;
    style.visuals.panel_fill=if dark {egui::Color32::from_rgb(32,32,32)} else {egui::Color32::WHITE};
    style.visuals.extreme_bg_color=if dark {egui::Color32::from_rgb(25,25,25)} else {egui::Color32::from_rgb(250,250,250)};
    style.visuals.window_fill=style.visuals.panel_fill;
    style.visuals.override_text_color=Some(if dark {egui::Color32::from_rgb(240,240,240)} else {egui::Color32::from_rgb(27,27,27)});
    ctx.set_theme(theme);
    style.spacing.interact_size.y=if compact{28.0}else{CONTROL_HEIGHT};
    style.spacing.button_padding=egui::vec2(10.0,5.0);
    style.visuals.widgets.noninteractive.bg_stroke=egui::Stroke::new(1.0,if dark{egui::Color32::from_gray(57)}else{egui::Color32::from_gray(222)});
    style.spacing.item_spacing=egui::vec2(8.0,if compact{4.0}else{6.0});
    style.interaction.selectable_labels=false;
    ctx.set_style_of(theme,style);
}
// Secondary navigation belongs to the workspace, not a separate opaque surface.
pub(crate) fn secondary_navigation_frame()->egui::Frame{
    egui::Frame::default().fill(egui::Color32::TRANSPARENT).stroke(egui::Stroke::NONE).inner_margin(egui::Margin::symmetric(0,5))
}
pub(crate) fn surface(ui:&mut egui::Ui,add:impl FnOnce(&mut egui::Ui)){
    let fill=if ui.visuals().dark_mode{egui::Color32::from_rgb(39,39,39)}else{egui::Color32::from_rgb(245,245,245)};
    let stroke=ui.visuals().widgets.noninteractive.bg_stroke;
    egui::Frame::default().fill(fill).stroke(stroke).corner_radius(CARD_RADIUS).inner_margin(egui::Margin::symmetric(10,8)).show(ui,|ui|{
        let width=ui.available_width();ui.set_width(width);add(ui);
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

pub(crate) fn toggle(ui:&mut egui::Ui,on:&mut bool)->egui::Response{
    let (target,mut response)=ui.allocate_exact_size(egui::vec2(44.0,CONTROL_HEIGHT),egui::Sense::click());
    let rect=egui::Rect::from_center_size(target.center(),egui::vec2(44.0,24.0));
    if response.clicked(){*on=!*on;response.mark_changed();}
    let v=ui.visuals();let fill=if *on{accent(v.dark_mode)}else{v.widgets.inactive.bg_fill};
    ui.painter().rect_filled(rect,12,fill);
    ui.painter().rect_stroke(rect,12,v.widgets.inactive.bg_stroke,egui::StrokeKind::Inside);
    let x=if *on{rect.right()-12.0}else{rect.left()+12.0};
    ui.painter().circle_filled(egui::pos2(x,rect.center().y),8.0,if *on&&!v.dark_mode{egui::Color32::WHITE}else if *on{egui::Color32::from_gray(20)}else{v.text_color()});
    if response.has_focus(){ui.painter().rect_stroke(target,6,egui::Stroke::new(1.5,accent(v.dark_mode)),egui::StrokeKind::Inside);}
    response.widget_info(||egui::WidgetInfo::selected(egui::WidgetType::Checkbox,ui.is_enabled(),*on,"Toggle setting"));
    response.on_hover_text(if *on{"On"}else{"Off"})
}
pub(crate) fn setting_row(ui:&mut egui::Ui,title:&str,description:&str,control:impl FnOnce(&mut egui::Ui)){
    surface(ui,|ui|{
        let width=ui.available_width();
        if width<380.0{
            ui.strong(title);if !description.is_empty(){ui.label(egui::RichText::new(description).weak());}control(ui);
        }else{
            let gap=ui.spacing().item_spacing.x;
            let controls=166.0;
            ui.horizontal_top(|ui|{
                ui.allocate_ui_with_layout(egui::vec2((width-controls-gap).max(0.0),0.0),egui::Layout::top_down(egui::Align::Min),|ui|{
                    ui.set_width((width-controls-gap).max(0.0));
                    ui.strong(title);if !description.is_empty(){ui.add(egui::Label::new(egui::RichText::new(description).weak()).wrap());}
                });
                ui.allocate_ui_with_layout(egui::vec2(controls,34.0),egui::Layout::right_to_left(egui::Align::Center),control);
            });
        }
    });
}

pub(crate) fn page_heading(ui:&mut egui::Ui,title:&str){
    ui.heading(egui::RichText::new(title).size(24.0).strong());
}
pub(crate) fn task_progress(ui:&mut egui::Ui,label:&str,cancel:&crate::extension_worker::Cancel){
    use std::sync::atomic::Ordering;
    surface(ui,|ui|{
        ui.horizontal_wrapped(|ui|{
            ui.spinner();
            let stopping=cancel.load(Ordering::Acquire);
            ui.label(if stopping{"Cancelling…"}else{label});
            if ui.add_enabled(!stopping,egui::Button::new("Cancel")).clicked(){cancel.store(true,Ordering::Release);}
        });
    });
}
pub(crate) fn text_field(ui:&mut egui::Ui,value:&mut String,hint:&str)->egui::Response{
    ui.add(egui::TextEdit::singleline(value).hint_text(hint).desired_width(ui.available_width().max(0.0)))
}
pub(crate) fn page_scroll(ui:&mut egui::Ui,id:&str,add:impl FnOnce(&mut egui::Ui)){
    egui::ScrollArea::vertical().id_salt(id).auto_shrink([false,false]).show(ui,add);
}
pub(crate) fn task_status(ui:&mut egui::Ui,message:&str){
    if !message.is_empty(){ui.add(egui::Label::new(egui::RichText::new(message).weak()).wrap());}
}
