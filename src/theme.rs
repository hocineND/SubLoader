use eframe::egui;
use egui::Color32;
pub(crate) const CARD_RADIUS:u8=8;

pub(crate) fn accent(dark:bool)->Color32 {
    if dark { Color32::from_rgb(145,203,255) } else { Color32::from_rgb(0,81,158) }
}

pub(crate) fn secondary(dark:bool)->Color32 {
    if dark {Color32::from_rgb(190,198,208)} else {Color32::from_rgb(76,88,103)}
}

pub(crate) fn height(ui:&egui::Ui)->f32 {ui.spacing().interact_size.y}

pub(crate) fn apply_theme(ctx:&egui::Context,dark:bool,compact:bool,touch:bool) {
    use fluent_egui::winui::{self,FluentTheme,ThemeConfig};
    winui::apply_theme(ctx,ThemeConfig::new(if dark{FluentTheme::Dark}else{FluentTheme::Light}).with_animations(false));
    crate::subtitle_display::install_font(ctx);
    let theme=if dark {egui::Theme::Dark} else {egui::Theme::Light};
    let mut style=(*ctx.style_of(theme)).clone();
    let (h,padding,gap)=if touch {(44.,12.,8.)} else if compact {(30.,8.,4.)} else {(36.,10.,6.)};
    let fg=if dark {Color32::from_rgb(240,243,247)} else {Color32::from_rgb(27,34,44)};
    let base=if dark {Color32::from_rgb(30,33,38)} else {Color32::from_rgb(246,248,251)};
    let panel=if dark {Color32::from_rgb(37,40,46)} else {Color32::WHITE};
    let selected=if dark {Color32::from_rgb(36,65,90)} else {Color32::from_rgb(218,235,255)};
    let hover=if dark {Color32::from_rgb(53,61,72)} else {Color32::from_rgb(231,239,249)};
    let pressed=if dark {Color32::from_rgb(46,75,100)} else {Color32::from_rgb(203,225,249)};
    let border=if dark {Color32::from_rgb(128,139,152)} else {Color32::from_rgb(124,135,149)};
    let a=accent(dark);
    let v=&mut style.visuals;
    v.dark_mode=dark;
    v.panel_fill=panel;
    v.extreme_bg_color=base;
    v.window_fill=panel;
    v.override_text_color=Some(fg);
    v.weak_text_color=Some(secondary(dark));
    v.hyperlink_color=a;
    v.selection.bg_fill=selected;
    v.selection.stroke=egui::Stroke::new(1.5,a);
    v.error_fg_color=if dark{Color32::from_rgb(255,157,157)}else{Color32::from_rgb(163,25,42)};
    v.warn_fg_color=if dark{Color32::from_rgb(255,209,128)}else{Color32::from_rgb(129,72,0)};
    v.disabled_alpha=0.58;
    let widgets=&mut v.widgets;
    widgets.noninteractive.bg_stroke=egui::Stroke::new(1.,Color32::from_gray(if dark{70}else{216}));
    widgets.noninteractive.fg_stroke=egui::Stroke::new(1.,fg);
    for (state,fill,edge) in [
        (&mut widgets.inactive,panel,border),
        (&mut widgets.hovered,hover,a),
        (&mut widgets.active,pressed,a),
        (&mut widgets.open,selected,a),
    ] {
        state.corner_radius=egui::CornerRadius::same(6);
        state.weak_bg_fill=fill;
        state.bg_fill=fill;
        state.bg_stroke=egui::Stroke::new(1.,edge);
        state.fg_stroke=egui::Stroke::new(1.5,fg);
        state.expansion=0.;
    }
    for (kind,size) in [(egui::TextStyle::Body,14.),(egui::TextStyle::Button,14.),
                       (egui::TextStyle::Small,12.),(egui::TextStyle::Heading,20.)] {
        style.text_styles.insert(kind,egui::FontId::proportional(size));
    }
    style.spacing.interact_size.y=h;
    style.spacing.button_padding=egui::vec2(padding,5.);
    style.spacing.item_spacing=egui::vec2(8.,gap);
    style.interaction.selectable_labels=false;
    ctx.set_theme(theme);
    ctx.set_style_of(theme,style);
}
// Secondary navigation belongs to the workspace, not a separate opaque surface.
pub(crate) fn secondary_navigation_frame()->egui::Frame{
    egui::Frame::default().fill(egui::Color32::TRANSPARENT).stroke(egui::Stroke::NONE).inner_margin(egui::Margin::symmetric(0,5))
}
pub(crate) fn surface(ui:&mut egui::Ui,add:impl FnOnce(&mut egui::Ui)){
    let fill=ui.visuals().panel_fill;
    let stroke=ui.visuals().widgets.noninteractive.bg_stroke;
    egui::Frame::default().fill(fill).stroke(stroke).corner_radius(CARD_RADIUS).inner_margin(egui::Margin::symmetric(12,10)).show(ui,|ui|{
        let width=ui.available_width();ui.set_width(width);add(ui);
    });
}
pub(crate) fn database_picker(ui:&mut egui::Ui,label:&str,path:&mut Option<std::path::PathBuf>){
    ui.label(egui::RichText::new(label).strong());
    ui.horizontal_wrapped(|ui|{
        let browse=ui.add(crate::icons::button(ui,crate::icons::Icon::FolderOpen,"Browse…"));
        crate::icons::named(ui,&browse,&format!("Browse for {label}"));
        if browse.clicked(){
            if let Some(p)=rfd::FileDialog::new().add_filter("SQLite database",&["db","sqlite","sqlite3"]).pick_file(){*path=Some(p);}
        }
        if path.is_some() && crate::icons::action(ui,crate::icons::Icon::Dismiss,None,&format!("Clear {label}"),height(ui).max(38.),true).clicked(){*path=None;}
        ui.label(path.as_ref().map(|p|p.display().to_string()).unwrap_or("Not selected".into()));
    });
}
pub(crate) fn toggle(ui:&mut egui::Ui,on:&mut bool,name:&str)->egui::Response{
    let (target,mut response)=ui.allocate_exact_size(egui::vec2(48.0,height(ui)),egui::Sense::click());
    let rect=egui::Rect::from_center_size(target.center(),egui::vec2(44.0,24.0));
    if response.clicked(){*on=!*on;response.mark_changed();}
    let v=ui.visuals();let fill=if *on{accent(v.dark_mode)}else if response.hovered(){v.widgets.hovered.bg_fill}else{v.widgets.inactive.bg_fill};
    ui.painter().rect_filled(rect,12,fill);
    ui.painter().rect_stroke(rect,12,v.widgets.inactive.bg_stroke,egui::StrokeKind::Inside);
    let x=if *on{rect.right()-12.0}else{rect.left()+12.0};
    ui.painter().circle_filled(egui::pos2(x,rect.center().y),8.0,if *on&&!v.dark_mode{egui::Color32::WHITE}else if *on{egui::Color32::from_gray(20)}else{v.text_color()});
    crate::icons::focus(ui,&response);
    response.widget_info(||egui::WidgetInfo::selected(egui::WidgetType::Checkbox,ui.is_enabled(),*on,name));
    response.on_hover_text(format!("{name} · {}",if *on{"On"}else{"Off"}))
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
                ui.allocate_ui_with_layout(egui::vec2(controls,height(ui)),egui::Layout::right_to_left(egui::Align::Center),control);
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
    let response=ui.add(egui::TextEdit::singleline(value).hint_text(hint).desired_width(ui.available_width().max(0.0)));
    crate::icons::named(ui,&response,hint);
    response
}
pub(crate) fn page_scroll(ui:&mut egui::Ui,id:&str,add:impl FnOnce(&mut egui::Ui)){
    egui::ScrollArea::vertical().id_salt(id).auto_shrink([false,false]).show(ui,add);
}
pub(crate) fn task_status(ui:&mut egui::Ui,message:&str){
    if !message.is_empty(){ui.add(egui::Label::new(egui::RichText::new(message).weak()).wrap());}
}

#[cfg(test)]
mod tests {
    use super::*;
    fn luminance(c:Color32)->f32{
        let channel=|v:u8| {
            let f=f32::from(v)/255.;
            if f<=0.04045 {f/12.92} else {((f+0.055)/1.055).powf(2.4)}
        };
        0.2126*channel(c.r())+0.7152*channel(c.g())+0.0722*channel(c.b())
    }
    fn contrast(a:Color32,b:Color32)->f32{
        let (x,y)=(luminance(a),luminance(b));
        (x.max(y)+0.05)/(x.min(y)+0.05)
    }
    #[test]
    fn language_badge_contrast(){
        for dark in [false,true] {
            for code in crate::language::SUPPORTED.iter().map(|(id,_)|*id).chain(["?"]) {
                let (bg,fg)=crate::language_ui::colors(code,dark);
                assert!(contrast(fg,bg)>=4.5, "{code} dark={dark}");
            }
        }
    }
    #[test]
    fn solid_theme_contrast_and_control_sizes(){
        for dark in [false,true] {
            for (compact,touch,height) in [(false,false,36.),(true,false,30.),(false,true,44.)] {
                let ctx=egui::Context::default();
                apply_theme(&ctx,dark,compact,touch);
                let style=ctx.style_of(if dark {egui::Theme::Dark}else{egui::Theme::Light});
                assert_eq!(style.spacing.interact_size.y,height);
                let v=&style.visuals;
                for bg in [v.panel_fill,v.extreme_bg_color] {
                    for fg in [v.text_color(),secondary(dark),accent(dark),v.warn_fg_color,v.error_fg_color] {
                        assert!(contrast(fg,bg)>=4.5);
                    }
                }
                assert!(contrast(accent(dark),v.selection.bg_fill)>=3.);
            }
        }
    }
}
