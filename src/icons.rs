use eframe::egui;
pub(super) fn icon_button(ui:&mut egui::Ui,icon:&str,label:Option<&str>,selected:bool,width:f32,tooltip:&str)->egui::Response{
    button_impl(ui,icon,label,selected,width,tooltip,false)
}
pub(super) fn navigation_button(ui:&mut egui::Ui,icon:&str,label:Option<&str>,selected:bool,width:f32,tooltip:&str)->egui::Response{
    button_impl(ui,icon,label,selected,width,tooltip,true)
}
fn button_impl(ui:&mut egui::Ui,icon:&str,label:Option<&str>,selected:bool,width:f32,tooltip:&str,navigation:bool)->egui::Response{
    let (rect,response)=ui.allocate_exact_size(egui::vec2(width.max(30.0),crate::theme::CONTROL_HEIGHT),egui::Sense::click());
    let visuals=ui.visuals();
    let fill=if selected{visuals.selection.bg_fill}else if response.hovered(){visuals.widgets.hovered.bg_fill}else if !navigation&&label.is_none()&&icon!="menu"{visuals.widgets.inactive.bg_fill}else{egui::Color32::TRANSPARENT};
    let painter=ui.painter();
    painter.rect_filled(rect,6,fill);
    if !navigation&&label.is_none()&&icon!="menu"{painter.rect_stroke(rect,6,visuals.widgets.inactive.bg_stroke,egui::StrokeKind::Inside);}
    let color=if !ui.is_enabled(){visuals.widgets.noninteractive.fg_stroke.color}else if selected{visuals.selection.stroke.color}else{visuals.text_color()};
    let center=egui::pos2(if label.is_some(){rect.left()+17.0}else{rect.center().x},rect.center().y);
    let stroke=egui::Stroke::new(1.6,color);
    let p=|x:f32,y:f32|center+egui::vec2(x,y);
    let line=|x:f32,y:f32,a:f32,b:f32|{painter.line_segment([p(x,y),p(a,b)],stroke);};
    match icon{
        "menu"=>{for y in [-5.0,0.0,5.0]{line(-7.0,y,7.0,y);}},
        "chevron-up"=>{line(-6.0,3.0,0.0,-3.0);line(0.0,-3.0,6.0,3.0);},
        "search"=>{painter.circle_stroke(p(-2.0,-2.0),5.0,stroke);line(2.0,2.0,7.0,7.0);},
        "library"=>{for x in [-6.0,-1.0,4.0]{line(x,-7.0,x,7.0);}line(-8.0,7.0,8.0,7.0);},
        "tools"=>{line(-6.0,6.0,4.0,-4.0);line(-3.0,7.0,6.0,-2.0);line(4.0,-4.0,1.0,-7.0);line(6.0,-2.0,8.0,-5.0);},
        "settings"=>{painter.circle_stroke(center,5.5,stroke);painter.circle_stroke(center,2.0,stroke);for i in 0..8{let a=i as f32*std::f32::consts::FRAC_PI_4;line(a.cos()*5.5,a.sin()*5.5,a.cos()*8.0,a.sin()*8.0);}},
        "download"=>{line(0.0,-7.0,0.0,3.0);line(-4.0,-1.0,0.0,3.0);line(4.0,-1.0,0.0,3.0);line(-7.0,4.0,-7.0,7.0);line(-7.0,7.0,7.0,7.0);line(7.0,7.0,7.0,4.0);},
        "tree"=>{line(-6.0,-7.0,-6.0,6.0);for y in [-5.0,1.0,6.0]{line(-6.0,y,1.0,y);painter.rect_stroke(egui::Rect::from_center_size(p(4.0,y),egui::vec2(6.0,4.0)),1,stroke,egui::StrokeKind::Inside);}},
        "list"=>{for y in [-5.0,0.0,5.0]{painter.circle_filled(p(-6.0,y),1.0,color);line(-2.0,y,7.0,y);}},
        "card"=>{for y in [-7.0,1.0]{painter.rect_stroke(egui::Rect::from_min_size(p(-7.0,y),egui::vec2(14.0,6.0)),1,stroke,egui::StrokeKind::Inside);}},
        "cards"=>{for y in [-6.0,1.0]{for x in [-6.0,1.0]{let r=egui::Rect::from_min_size(p(x,y),egui::vec2(5.0,5.0));painter.rect_stroke(r,1,stroke,egui::StrokeKind::Inside);}}},
        "sliders"=>{for (y,x) in [(-5.0,-3.0),(0.0,3.0),(5.0,-1.0)]{line(-7.0,y,7.0,y);painter.circle_filled(p(x,y),2.2,color);}},
        "palette"=>{painter.circle_stroke(center,7.0,stroke);for (x,y) in [(-3.0,-3.0),(2.0,-4.0),(4.0,0.0),(-4.0,2.0)]{painter.circle_filled(p(x,y),1.2,color);}},
        "globe"=>{painter.circle_stroke(center,7.0,stroke);line(-7.0,0.0,7.0,0.0);line(0.0,-7.0,0.0,7.0);},
        "database"=>{for y in [-5.0,0.0,5.0]{line(-6.0,y,6.0,y);}line(-6.0,-5.0,-6.0,5.0);line(6.0,-5.0,6.0,5.0);},
        "cpu"=>{painter.rect_stroke(egui::Rect::from_center_size(center,egui::vec2(10.0,10.0)),1,stroke,egui::StrokeKind::Inside);for x in [-3.0,3.0]{line(x,-5.0,x,-8.0);line(x,5.0,x,8.0);line(-5.0,x,-8.0,x);line(5.0,x,8.0,x);}},
        "info"=>{painter.circle_stroke(center,7.0,stroke);painter.circle_filled(p(0.0,-3.0),1.1,color);line(0.0,-0.5,0.0,4.0);},
        _=>{}
    }
    if let Some(label)=label{painter.text(egui::pos2(rect.left()+34.0,rect.center().y),egui::Align2::LEFT_CENTER,label,egui::FontId::proportional(14.0),color);}
    if response.has_focus(){painter.rect_stroke(rect.shrink(1.0),6,egui::Stroke::new(1.5,crate::theme::accent(visuals.dark_mode)),egui::StrokeKind::Inside);}
    response.widget_info(||egui::WidgetInfo::labeled(egui::WidgetType::Button,ui.is_enabled(),tooltip));
    response.on_hover_text(tooltip)
}

pub(crate) fn primary<'a>(ui:&egui::Ui, label:&'a str) -> egui::Button<'a> {
    let dark = ui.visuals().dark_mode;
    let ink = if dark { egui::Color32::BLACK } else { egui::Color32::WHITE };
    egui::Button::new(egui::RichText::new(label).color(ink))
        .fill(crate::theme::accent(dark))
}

// Draw the disclosure marker independently of installed font coverage.
pub(crate) fn disclosure(ui:&mut egui::Ui, open:bool, label:&str) -> egui::Response {
    let response = ui.add(egui::Button::new(egui::RichText::new(format!("      {label}")).strong()).frame(false));
    let p = response.rect.left_center() + egui::vec2(10.0,0.0);
    let point = |x,y| p + egui::vec2(x,y);
    let points = if open {
        [point(-4.0,-2.0),point(0.0,2.0),point(4.0,-2.0)]
    } else {
        [point(-2.0,-4.0),point(2.0,0.0),point(-2.0,4.0)]
    };
    let stroke = egui::Stroke::new(1.7, ui.visuals().text_color());
    ui.painter().line_segment([points[0],points[1]],stroke);
    ui.painter().line_segment([points[1],points[2]],stroke);
    response.on_hover_text(if open {"Collapse group"} else {"Expand group"})
}
