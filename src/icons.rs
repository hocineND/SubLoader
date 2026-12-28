//! Embedded Microsoft Fluent System Icons. Row order is recorded in assets/fluent/README.md.
use eframe::egui::{self, Color32, Rect, Response, Ui, pos2, vec2};

const SHEET: &[u8] = include_bytes!("../assets/fluent/icons.png");
pub(crate) const LICENSE: &str = include_str!("../assets/fluent/LICENSE.txt");

// The enum is the index into the atlas. Unknown icons are compile errors.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Icon {
    Search,
    Library,
    Toolbox,
    Translate,
    PuzzlePiece,
    Settings,
    Navigation,
    ArrowDownload,
    Clock,
    Merge,
    TextFont,
    Edit,
    DocumentText,
    Broom,
    ShieldCheckmark,
    ArrowSync,
    Options,
    Color,
    Globe,
    Database,
    DeveloperBoard,
    Info,
    ChevronLeft,
    ChevronRight,
    ChevronDown,
    ChevronUp,
    ArrowSwap,
    List,
    Grid,
    Warning,
    DismissCircle,
    CheckmarkCircle,
    MoviesAndTv,
    Tv,
    FolderOpen,
    Dismiss,
    Save,
    DocumentSearch,
    Filter,
    Image,
    SearchFilled,
    LibraryFilled,
    ToolboxFilled,
    TranslateFilled,
    PuzzlePieceFilled,
    SettingsFilled,
}

fn atlas(ctx: &egui::Context) -> egui::TextureHandle {
    let id = egui::Id::new("subloader.fluent.20");
    if let Some(texture) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return texture;
    }
    let rgba = image::load_from_memory(SHEET).expect("embedded Fluent artwork").to_rgba8();
    let pixels = egui::ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize], rgba.as_raw(),
    );
    let texture = ctx.load_texture("Fluent icons", pixels, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
    texture
}

impl Icon {
    fn uv(self) -> Rect {
        let i=self as usize;
        let x=((i%8)*64+2) as f32;
        let y=((i/8)*64+2) as f32;
        Rect::from_min_max(pos2(x/512.,y/384.),pos2((x+60.)/512.,(y+60.)/384.))
    }

    fn selected(self) -> Self {
        match self {
            Self::Search=>Self::SearchFilled,
            Self::Library=>Self::LibraryFilled,
            Self::Toolbox=>Self::ToolboxFilled,
            Self::Translate=>Self::TranslateFilled,
            Self::PuzzlePiece=>Self::PuzzlePieceFilled,
            Self::Settings=>Self::SettingsFilled,
            _=>self,
        }
    }

    fn image(self, ui:&Ui, color:Color32) -> egui::Image<'static> {
        egui::Image::from_texture((atlas(ui.ctx()).id(),vec2(20.,20.))).uv(self.uv()).tint(color)
    }

    pub(crate) fn paint(self, ui:&Ui, center:egui::Pos2, color:Color32) {
        let rect=Rect::from_center_size(center,vec2(20.,20.));
        ui.painter().image(atlas(ui.ctx()).id(),rect,self.uv(),color);
    }

    pub(crate) fn mark(self,ui:&mut Ui,color:Color32) {
        let (r,_)=ui.allocate_exact_size(vec2(20.,20.),egui::Sense::hover());
        self.paint(ui,r.center(),color);
    }
}

pub(crate) fn focus(ui:&Ui, response:&Response) {
    if response.has_focus() {
        let stroke=egui::Stroke::new(2.,crate::theme::accent(ui.visuals().dark_mode));
        ui.painter().rect_stroke(response.rect.shrink(1.),6,stroke,egui::StrokeKind::Inside);
    }
}

pub(crate) fn named(ui:&Ui, response:&Response, name:&str) {
    ui.ctx().accesskit_node_builder(response.id,|node|node.set_label(name));
}

pub(crate) fn navigation_button(
    ui:&mut Ui, icon:Icon, label:Option<&str>, selected:bool, width:f32, name:&str,
) -> Response {
    let height=ui.spacing().interact_size.y.max(36.);
    let (rect,response)=ui.allocate_exact_size(vec2(width.max(32.),height),egui::Sense::click());
    let v=ui.visuals();
    let accent=crate::theme::accent(v.dark_mode);
    let fill=if response.is_pointer_button_down_on(){v.widgets.active.weak_bg_fill}
        else if response.hovered(){v.widgets.hovered.weak_bg_fill}
        else if selected{v.selection.bg_fill}
        else{Color32::TRANSPARENT};
    let painter=ui.painter();
    painter.rect_filled(rect,7,fill);
    if selected {
        let marker=Rect::from_center_size(rect.left_center()+vec2(3.5,0.),vec2(3.,18.));
        painter.rect_filled(marker,2,accent);
    }
    let color=if selected {accent} else {v.text_color()};
    let center=if label.is_some(){rect.left_center()+vec2(22.,0.)}else{rect.center()};
    let glyph=if selected {icon.selected()} else {icon};
    glyph.paint(ui,center,color);
    if let Some(text)=label {
        painter.text(rect.left_center()+vec2(42.,0.),egui::Align2::LEFT_CENTER,
            text,egui::FontId::proportional(14.),v.text_color());
    }
    focus(ui,&response);
    response.widget_info(||egui::WidgetInfo::labeled(egui::WidgetType::Button,response.enabled(),name));
    if selected {
        ui.ctx().accesskit_node_builder(response.id,|node|node.set_aria_current(egui::accesskit::AriaCurrent::Page));
    }
    response.on_hover_text(name)
}

pub(crate) fn button(ui:&Ui,icon:Icon,label:&str) -> egui::Button<'static> {
    egui::Button::image_and_text(icon.image(ui,ui.visuals().text_color()),label.to_owned())
        .gap(7.).min_size(vec2(0.,ui.spacing().interact_size.y))
}

pub(crate) fn action(ui:&mut Ui,icon:Icon,label:Option<&str>,name:&str,width:f32,enabled:bool)->Response {
    let img=icon.image(ui,ui.visuals().text_color());
    let button=egui::Button::opt_image_and_text(Some(img),label.map(egui::WidgetText::from))
        .min_size(vec2(width,ui.spacing().interact_size.y));
    let response=ui.add_enabled(enabled,button);
    response.widget_info(||egui::WidgetInfo::labeled(egui::WidgetType::Button,response.enabled(),name));
    focus(ui,&response);
    response.on_hover_text(name)
}

pub(crate) fn choice(ui:&mut Ui,icon:Icon,label:&str,selected:bool)->Response {
    let response=ui.add(button(ui,icon,label).selected(selected).frame(true).frame_when_inactive(selected));
    if selected {
        let bar=Rect::from_center_size(response.rect.center_bottom()-vec2(0.,3.),vec2(20.,3.));
        ui.painter().rect_filled(bar,2,crate::theme::accent(ui.visuals().dark_mode));
    }
    focus(ui,&response);
    response
}

pub(crate) fn primary(ui:&mut Ui,icon:Icon,label:&str,enabled:bool,width:f32)->Response {
    let dark=ui.visuals().dark_mode;
    let ink=if dark {Color32::BLACK} else {Color32::WHITE};
    let button=egui::Button::image_and_text(icon.image(ui,ink),egui::RichText::new(label).color(ink))
        .frame(true).gap(7.).fill(crate::theme::accent(dark))
        .min_size(vec2(width,ui.spacing().interact_size.y));
    let response=ui.add_enabled(enabled,button);
    if response.has_focus() || response.hovered() || response.is_pointer_button_down_on() {
        let w=if response.is_pointer_button_down_on(){3.}else if response.has_focus(){2.}else{1.};
        ui.painter().rect_stroke(response.rect.shrink(2.),5,egui::Stroke::new(w,ink),egui::StrokeKind::Inside);
    }
    response
}

pub(crate) fn disclosure(ui:&mut Ui,open:bool,label:&str)->Response {
    let arrow=if open{Icon::ChevronDown}else{Icon::ChevronRight};
    let response=ui.add(button(ui,arrow,label).frame_when_inactive(false).truncate());
    ui.ctx().accesskit_node_builder(response.id,|node|{
        node.set_label(label);
        node.set_expanded(open);
    });
    focus(ui,&response);
    response.on_hover_text(if open {"Collapse group"}else{"Expand group"})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn embedded_icons_have_coverage_and_padding() {
        let rgba=image::load_from_memory(SHEET).unwrap().to_rgba8();
        assert_eq!(rgba.dimensions(),(512,384));
        for n in 0..=Icon::SettingsFilled as u32 {
            let (x,y)=(n%8*64,n/8*64);
            let mut covered=false;
            for dy in 0..64 {
                for dx in 0..64 {
                    if rgba.get_pixel(x+dx,y+dy)[3]!=0 {
                        assert!((2..62).contains(&dx) && (2..62).contains(&dy));
                        covered=true;
                    }
                }
            }
            assert!(covered,"empty icon {n}");
        }
    }
}
