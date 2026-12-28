//! Compact language markers. One control gets one focus stop, even for multiple codes.
use crate::{
    icons::{self, Icon},
    language, theme,
};
use eframe::egui::{
    self, vec2, Align2, Color32, FontId, Pos2, Rect, Response, Sense, Ui, WidgetInfo, WidgetType,
};

pub(crate) fn colors(code: &str, dark: bool) -> (Color32, Color32) {
    // All text is readable without relying on the tint to distinguish languages.
    let (light_bg, light_fg, dark_bg, dark_fg) = match code {
        "DE" => (0xdcebff, 0x144c8a, 0x203f60, 0xa6d4ff),
        "AR" => (0xd1f4ec, 0x075c4b, 0x163f3b, 0x8fe6d0),
        "EN" => (0xece6ff, 0x533795, 0x3c315e, 0xd5c4ff),
        "FR" => (0xe0ecff, 0x2941a1, 0x283866, 0xb9caff),
        "ES" => (0xffe6d6, 0x873b16, 0x553322, 0xffc19b),
        "IT" => (0xe2f3d9, 0x305b15, 0x273f24, 0xb7e6a3),
        "PT" => (0xffefc6, 0x714600, 0x4d3e1f, 0xffdc8c),
        "PL" => (0xffe2ea, 0x872047, 0x542a3f, 0xffb6cf),
        _ => (0xe8ecf1, 0x384554, 0x343e4c, 0xd4dce6),
    };
    let rgb = |n: u32| Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8);
    if dark {
        (rgb(dark_bg), rgb(dark_fg))
    } else {
        (rgb(light_bg), rgb(light_fg))
    }
}

fn paint(ui: &Ui, center: Pos2, side: f32, value: &str) {
    let code = language::code(value).unwrap_or("?");
    let (bg, fg) = colors(code, ui.visuals().dark_mode);
    let rect = Rect::from_center_size(center, vec2(side, side));
    ui.painter().rect_filled(rect, 5, bg);
    ui.painter().rect_stroke(
        rect,
        5,
        egui::Stroke::new(1., fg.gamma_multiply(0.26)),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        center,
        Align2::CENTER_CENTER,
        code,
        FontId::proportional((side * 0.47).clamp(12., 14.)),
        fg,
    );
}

pub(crate) fn badge(ui: &mut Ui, value: &str, side: f32) {
    let (rect, response) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
    paint(ui, rect.center(), side, value);
    let name = language::name(value);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, response.enabled(), name));
    response.on_hover_text(name);
}

fn control(ui: &mut Ui, width: f32, selected: bool) -> (Rect, Response) {
    let (rect, response) = ui.allocate_exact_size(vec2(width, theme::height(ui)), Sense::click());
    let style = ui.style().interact_selectable(&response, selected);
    let painter = ui.painter();
    painter.rect_filled(rect, 7, style.weak_bg_fill);
    painter.rect_stroke(rect, 7, style.bg_stroke, egui::StrokeKind::Inside);
    if selected {
        let marker = Rect::from_center_size(rect.center_bottom() - vec2(0., 2.), vec2(18., 3.));
        painter.rect_filled(marker, 2, theme::accent(ui.visuals().dark_mode));
    }
    icons::focus(ui, &response);
    (rect, response)
}

fn tile_size(ui: &Ui) -> f32 {
    (theme::height(ui) - 8.).clamp(22., 30.)
}

pub(crate) fn picker_width(ui: &Ui, codes: &[&str]) -> f32 {
    let visible = codes.len().min(2);
    let extra = if codes.len() > visible { 26. } else { 0. };
    10. + visible as f32 * (tile_size(ui) + 4.) + extra + 22.
}

pub(crate) fn picker(ui: &mut Ui, codes: &[&str], label: &str) -> Response {
    let side = tile_size(ui);
    let visible = codes.len().min(2);
    let extra = if codes.len() > visible { 26. } else { 0. };
    let width = picker_width(ui, codes);
    let (rect, response) = control(ui, width, false);
    Icon::Globe.paint(ui, rect.left_center() + vec2(15., 0.), ui.visuals().text_color());
    let mut x = rect.left() + 28.;
    for code in codes.iter().take(visible) {
        paint(ui, egui::pos2(x + side / 2., rect.center().y), side, code);
        x += side + 4.;
    }
    if codes.len() > visible {
        ui.painter().text(
            egui::pos2(x + extra / 2., rect.center().y),
            Align2::CENTER_CENTER,
            format!("+{}", codes.len() - visible),
            FontId::proportional(13.),
            ui.visuals().text_color(),
        );
    }
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, response.enabled(), label));
    response.on_hover_text(label)
}

pub(crate) fn option(ui: &mut Ui, code: &str, name: &str, checked: bool, enabled: bool) -> bool {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(vec2(176., theme::height(ui)), sense);
    let v = ui.visuals();
    let painter = ui.painter();
    if response.hovered() && enabled {
        painter.rect_filled(rect, 5, v.widgets.hovered.weak_bg_fill);
    }
    let center = rect.left_center();
    paint(ui, center + vec2(20., 0.), tile_size(ui), code);
    painter.text(
        center + vec2(44., 0.),
        Align2::LEFT_CENTER,
        name,
        FontId::proportional(14.),
        v.text_color(),
    );
    let tick = rect.right_center() - vec2(16., 0.);
    let box_rect = Rect::from_center_size(tick, vec2(16., 16.));
    if checked {
        let accent = if enabled {
            theme::accent(v.dark_mode)
        } else {
            theme::secondary(v.dark_mode)
        };
        painter.rect_filled(box_rect, 4, accent);
        painter.add(egui::Shape::line(
            vec![tick + vec2(-4., 0.), tick + vec2(-1., 3.), tick + vec2(5., -4.)],
            egui::Stroke::new(1.8, v.panel_fill),
        ));
    } else {
        painter.rect_stroke(
            box_rect,
            4,
            egui::Stroke::new(1.0, theme::secondary(v.dark_mode)),
            egui::StrokeKind::Inside,
        );
    }
    icons::focus(ui, &response);
    response.widget_info(|| {
        WidgetInfo::selected(WidgetType::Checkbox, enabled && response.enabled(), checked, name)
    });
    if !enabled {
        response.on_hover_text("Keep at least one language selected");
        return false;
    }
    response.clicked()
}

pub(crate) fn filter(ui: &mut Ui, code: &str, count: usize, active: bool, interactive: bool) -> bool {
    let side = tile_size(ui);
    let name = language::name(code);
    let galley = ui.painter().layout_no_wrap(
        count.to_string(),
        FontId::proportional(14.),
        ui.visuals().text_color(),
    );
    let width = side + galley.size().x + 22.;
    let (rect, response) = if interactive {
        control(ui, width, active)
    } else {
        ui.allocate_exact_size(vec2(width, theme::height(ui)), Sense::hover())
    };
    paint(ui, rect.left_center() + vec2(6. + side / 2., 0.), side, code);
    ui.painter().galley(
        rect.left_center() + vec2(side + 12., -galley.size().y / 2.),
        galley,
        ui.visuals().text_color(),
    );
    let mut label = format!(
        "{name} · {count} {}",
        if count == 1 { "subtitle" } else { "subtitles" }
    );
    if interactive {
        label.push_str(if active {
            " · Show all languages"
        } else {
            " · Show only this language"
        });
        response.widget_info(|| {
            WidgetInfo::selected(WidgetType::SelectableLabel, response.enabled(), active, &label)
        });
    } else {
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, response.enabled(), &label));
    }
    response.on_hover_text(label).clicked() && interactive
}

pub(crate) fn route(ui: &mut Ui, codes: &[&str], selected: bool) -> bool {
    let side = tile_size(ui);
    let width = 12. + codes.len() as f32 * side + codes.len().saturating_sub(1) as f32 * 24.;
    let (rect, response) = control(ui, width, selected);
    let mut center = rect.left_center() + vec2(6. + side / 2., 0.);
    for (i, code) in codes.iter().enumerate() {
        if i > 0 {
            ui.painter().text(
                center - vec2(side / 2. + 12., 0.),
                Align2::CENTER_CENTER,
                "→",
                FontId::proportional(16.),
                ui.visuals().text_color(),
            );
        }
        paint(ui, center, side, code);
        center.x += side + 24.;
    }
    let label = codes
        .iter()
        .map(|c| language::name(c))
        .collect::<Vec<_>>()
        .join(" to ");
    response.widget_info(|| {
        WidgetInfo::selected(WidgetType::RadioButton, response.enabled(), selected, &label)
    });
    response.on_hover_text(label).clicked() && !selected
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::accesskit::{Action, Role, Toggled};

    #[test]
    fn touch_controls_expose_names_and_selection_without_extra_focus_stops() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        theme::apply_theme(&ctx, true, false, true);
        let label = "Change subtitle languages · German + Arabic + Polish";
        let output = ctx.run_ui(Default::default(), |ui| {
            badge(ui, "AR", 28.);
            let trigger = picker(ui, &["DE", "AR", "PL"], label);
            assert!(trigger.rect.width() < 140. && trigger.rect.height() >= 44.);
            option(ui, "AR", "Arabic", true, false);
            option(ui, "PL", "Polish", false, true);
            filter(ui, "DE", 2, true, true);
            route(ui, &["DE", "EN", "AR"], true);
        });
        let tree = output.platform_output.accesskit_update.unwrap();
        let nodes = tree.nodes.iter().map(|(_, node)| node);
        let named = |text: &str| nodes.clone().find(|n| n.label() == Some(text)).unwrap();
        assert!(nodes
            .clone()
            .any(|n| n.role() == Role::Label && n.value() == Some("Arabic")));
        assert_eq!(named(label).role(), Role::Button);
        let last = named("Arabic");
        assert_eq!(last.role(), Role::CheckBox);
        assert!(last.is_disabled() && !last.supports_action(Action::Click));
        assert_eq!(last.toggled(), Some(Toggled::True));
        assert_eq!(named("Polish").toggled(), Some(Toggled::False));
        assert_eq!(
            named("German · 2 subtitles · Show all languages").toggled(),
            Some(Toggled::True)
        );
        let route = named("German to English to Arabic");
        assert_eq!(route.role(), Role::RadioButton);
        assert_eq!(route.toggled(), Some(Toggled::True));
        assert_eq!(nodes.filter(|n| n.supports_action(Action::Focus)).count(), 4);
    }
}
