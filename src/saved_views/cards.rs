use super::*;
use egui::{Align2, FontId, Pos2, StrokeKind, TextureHandle};
use std::collections::BTreeSet;

fn columns(width: f32, gap: f32) -> usize {
    if width < 265. {
        1
    } else {
        (((width + gap) / (184. + gap)).round() as usize).max(2)
    }
}

// Fit artwork without stretching it. Crop equally at both ends.
fn cover(ui: &Ui, area: Rect, texture: &TextureHandle) {
    let source = texture.size_vec2();
    let ratio = (area.width() / source.x).max(area.height() / source.y);
    let uv = Rect::from_center_size(pos2(0.5, 0.5), area.size() / (source * ratio));
    egui::Image::from_texture(texture)
        .uv(uv)
        .corner_radius(theme::CARD_RADIUS)
        .paint_at(ui, area);
}

fn tint(title: &Title) -> Color32 {
    let index = title
        .title
        .bytes()
        .fold(0_u8, |n, b| n.wrapping_mul(31).wrapping_add(b));
    let (r, g, b) = [
        (29, 82, 102),
        (48, 69, 111),
        (23, 85, 79),
        (100, 64, 52),
        (72, 59, 94),
    ][index as usize % 5];
    Color32::from_rgb(r, g, b)
}

fn fade(ui: &Ui, r: Rect, left: Color32, right: Color32) {
    let mut mesh = egui::Mesh::default();
    // Rounded corners keep the overlay inside the same silhouette as the image.
    let radius = theme::CARD_RADIUS as f32;
    for (n, center) in [
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
    ]
    .iter()
    .enumerate()
    {
        let color = if matches!(n, 0 | 3) { left } else { right };
        let delta = r.center() - *center;
        let inset = vec2(delta.x.signum(), delta.y.signum()) * radius;
        for i in 0..=4 {
            let angle = std::f32::consts::FRAC_PI_2 * (n as f32 + 2. + i as f32 * 0.25);
            mesh.colored_vertex(*center + inset + egui::Vec2::angled(angle) * radius, color);
        }
    }
    for i in 1..mesh.vertices.len() as u32 - 1 {
        mesh.add_triangle(0, i, i + 1);
    }
    ui.painter().add(mesh);
}

pub(super) fn banner(ui: &Ui, rect: Rect, title: &Title, art: &mut Artwork) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    if title.media != Media::All {
        if let Some(texture) = art.backdrop(ui, title) {
            cover(ui, rect, &texture);
            fade(
                ui,
                rect,
                Color32::from_black_alpha(250),
                Color32::from_black_alpha(42),
            );
            return;
        }
    }
    fade(ui, rect, Color32::from_rgb(12, 24, 39), tint(title));
}

pub(super) fn poster(ui: &Ui, rect: Rect, title: &Title, art: &mut Artwork) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    if title.media != Media::All {
        if let Some(texture) = art.poster(ui, title) {
            cover(ui, rect, &texture);
            return;
        }
    }
    fade(ui, rect, tint(title), Color32::from_rgb(19, 32, 51));
    let icon = match title.media {
        Media::Movie => Icon::MoviesAndTv,
        Media::Series => Icon::Tv,
        Media::All => Icon::DocumentText,
    };
    if rect.width() < 105. {
        icon.paint(ui, rect.center(), Color32::WHITE);
    } else {
        let mut job = egui::text::LayoutJob::simple(
            title.title.clone(),
            FontId::proportional((rect.width() * 0.13).clamp(16., 25.)),
            Color32::WHITE,
            rect.width() - 20.,
        );
        job.wrap.max_rows = 4;
        job.wrap.break_anywhere = true;
        job.halign = Align::Center;
        let galley = ui.painter().layout_job(job);
        let y = rect.center().y + 14. - galley.size().y / 2.;
        icon.paint(ui, pos2(rect.center().x, y - 22.), Color32::from_gray(220));
        ui.painter()
            .galley(pos2(rect.center().x, y), galley, Color32::WHITE);
    }
}

pub(super) fn line(ui: &Ui, at: Pos2, width: f32, text: &str, size: f32, color: Color32) {
    if width < 1. {
        return;
    }
    let galley = egui::WidgetText::from(RichText::new(text).size(size).color(color)).into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        width,
        egui::TextStyle::Body,
    );
    ui.painter()
        .galley(at - vec2(0., galley.size().y / 2.), galley, color);
}

pub(super) fn resume_banner(
    ui: &mut Ui,
    title: &Title,
    track: &Track,
    cue: usize,
    art: &mut Artwork,
) -> bool {
    let width = ui.available_width();
    let narrow = width < 550.;
    let (_, rect) = ui.allocate_space(vec2(width, if narrow { 98. } else { 124. }));
    banner(ui, rect, title, art);
    let pad = if narrow { 12. } else { 22. };
    let button = Rect::from_center_size(
        rect.right_center() - vec2(pad + 55., 0.),
        vec2(110., theme::height(ui).max(40.)),
    );
    let mut overlay = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(button)
            .layout(Layout::right_to_left(Align::Center)),
    );
    let response = icons::primary(&mut overlay, Icon::Edit, "Resume", true, 104.);
    let mut details = vec![episode_code(track.season, track.episode)];
    details.push(
        if narrow {
            language::code(&track.language).unwrap_or("?")
        } else {
            language::name(&track.language)
        }
        .to_owned(),
    );
    if !narrow {
        details.push(track.release.clone());
    }
    details.push(format!("Cue {}", cue.saturating_add(1)));
    details.retain(|d| !d.is_empty());
    let info = details.join("  ·  ");
    let label = format!("Resume editing {} · {info}", title.title);
    icons::named(ui, &response, &label);
    let at = rect.left_center() + vec2(pad, 0.);
    let room = response.rect.left() - at.x - 8.;
    if !narrow {
        line(
            ui,
            at - vec2(0., 29.),
            room,
            "Continue editing",
            15.,
            Color32::from_gray(232),
        );
    }
    line(
        ui,
        at - vec2(0., if narrow { 11. } else { 0. }),
        room,
        &title.title,
        if narrow { 20. } else { 26. },
        Color32::WHITE,
    );
    line(
        ui,
        at + vec2(0., if narrow { 15. } else { 30. }),
        room,
        &info,
        if narrow { 12. } else { 14. },
        Color32::WHITE,
    );
    response.on_hover_text(label).clicked()
}

pub(super) fn chips(ui: &Ui, at: Pos2, space: f32, codes: &[&str]) {
    const STEP: f32 = 34.;
    let capacity = ((space + 4.) / STEP).floor().max(0.) as usize;
    let visible = if codes.len() > capacity {
        capacity.saturating_sub(1)
    } else {
        codes.len()
    };
    for (n, code) in codes.iter().take(visible).enumerate() {
        let center = at + vec2(15. + STEP * n as f32, 0.);
        let (bg, fg) = crate::language_ui::colors(code, ui.visuals().dark_mode);
        let rect = Rect::from_center_size(center, vec2(30., 21.));
        ui.painter().rect_filled(rect, 5, bg);
        ui.painter()
            .rect_stroke(rect, 5, (1., fg.gamma_multiply(0.72)), StrokeKind::Inside);
        ui.painter().text(
            center,
            Align2::CENTER_CENTER,
            code,
            FontId::proportional(12.),
            fg,
        );
    }
    if visible < codes.len() && space >= 18. {
        ui.painter().text(
            at + vec2(STEP * visible as f32, 0.),
            Align2::LEFT_CENTER,
            format!("+{}", codes.len() - visible),
            FontId::proportional(12.),
            ui.visuals().text_color(),
        );
    }
}

fn caption(title: &Title) -> String {
    if title.media == Media::Series && title.files.iter().all(|t| t.episode.is_some()) {
        let episodes: BTreeSet<_> = title.files.iter().map(|t| (t.season, t.episode)).collect();
        return number(episodes.len(), "episode");
    }
    number(title.files.len(), "file")
}

fn card(ui: &Ui, rect: Rect, title: &Title, art: &mut Artwork, list: bool) -> bool {
    let r = ui.interact(
        rect,
        ui.make_persistent_id(("saved_title", title.key())),
        Sense::click(),
    );
    if r.gained_focus() {
        r.scroll_to_me(None);
    }
    let codes = languages(&title.files);
    let count = caption(title);
    let mut subtitle = title.year.map(|year| year.to_string()).unwrap_or_default();
    if list || subtitle.is_empty() {
        if !subtitle.is_empty() {
            subtitle.push_str("  ·  ");
        }
        subtitle.push_str(category(title.media));
    }
    let name = format!(
        "{} · {} · {} · {}",
        title.title,
        subtitle,
        count,
        codes.join(", ")
    );
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, r.enabled(), &name));
    if ui.is_rect_visible(rect) {
        let active = r.hovered() || r.has_focus();
        let v = ui.visuals();
        let accent = theme::accent(v.dark_mode);
        let cover_rect = if list {
            if active {
                ui.painter()
                    .rect_filled(rect, 7, v.widgets.hovered.weak_bg_fill);
            }
            Rect::from_min_size(rect.min + vec2(5., 4.), vec2(52., 78.))
        } else {
            Rect::from_min_size(rect.min, vec2(rect.width(), 1.47 * rect.width()))
        };
        poster(ui, cover_rect, title, art);
        if active {
            ui.painter()
                .rect_stroke(cover_rect, 8, (2., accent), StrokeKind::Inside);
        }
        let at = if list {
            rect.left_top() + vec2(70., 18.)
        } else {
            cover_rect.left_bottom() + vec2(1., 15.)
        };
        let available = rect.right() - at.x;
        line(
            ui,
            at,
            available,
            &title.title,
            16.,
            if active { accent } else { v.text_color() },
        );
        line(
            ui,
            at + vec2(0., 22.),
            available,
            &subtitle,
            13.,
            theme::secondary(v.dark_mode),
        );
        let base = at + vec2(0., 46.);
        let label = ui.painter().text(
            base,
            Align2::LEFT_CENTER,
            count,
            FontId::proportional(13.),
            v.text_color(),
        );
        chips(
            ui,
            pos2(label.right() + 8., base.y),
            rect.right() - label.right() - 8.,
            &codes,
        );
    }
    r.on_hover_text(name)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

pub(super) fn browse<'a>(
    ui: &mut Ui,
    titles: &[&'a Title],
    art: &mut Artwork,
    list: bool,
) -> Option<&'a Title> {
    let width = ui.available_width().max(1.);
    let gap = if width < 460. { 10. } else { 14. };
    let cols = if list { 1 } else { columns(width, gap) };
    let w = (width + gap) / cols as f32 - gap;
    let h = if list { 86. } else { 1.47 * w + 75. };
    let step = h + if list { 4. } else { gap };
    let rows = titles.len().div_ceil(cols);
    let (_, area) = ui.allocate_space(vec2(width, rows as f32 * step));
    // Keep an extra focusable row either side of the viewport for Tab/Shift+Tab.
    // The card itself requests art only for visible covers.
    let clip = ui.clip_rect();
    let first = ((clip.top() - area.top()) / step).floor() as usize;
    let last = ((clip.bottom() - area.top()) / step).ceil() as usize;
    let mut open = None;
    for row in first.saturating_sub(1)..rows.min(last + 1) {
        let index = row * cols;
        for (col, title) in titles[index..titles.len().min(index + cols)]
            .iter()
            .enumerate()
        {
            let origin = area.min + vec2(col as f32 * (w + gap), row as f32 * step);
            let rect = Rect::from_min_size(origin, vec2(w, h));
            if card(ui, rect, title, art, list) {
                open = Some(*title);
            }
        }
    }
    open
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn two_columns_fit_the_narrow_desktop_layout() {
        assert_eq!(columns(290., 10.), 2);
        assert_eq!(columns(355., 10.), 2);
        assert_eq!(columns(980., 14.), 5);
    }
}
