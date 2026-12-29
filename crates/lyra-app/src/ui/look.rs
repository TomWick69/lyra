//! Colours, type and place.

use super::*;
use lyra_engine::text::FACES;

/// A live picture that stays put, with the page scrolling under it.
pub fn pinned(ui: &mut Eui, cx: &mut Cx, title: &str, about: &str, v: Preview, add: impl FnOnce(&mut Eui, &mut Cx)) {
    let r = ui.max_rect();
    let h = (r.height() * 0.36).clamp(190.0, 330.0);
    let w = (h * 16.0 / 9.0).min(r.width() - 64.0);
    let text = Rect::from_min_max(pos2(r.left() + 32.0, r.top() + 30.0), pos2(r.right() - w - 56.0, r.top() + 24.0 + h));
    let screen = Rect::from_min_size(pos2(r.right() - w - 32.0, r.top() + 24.0), vec2(w, h));
    cx.preview(ui, screen, 14.0, v);
    ui.painter().rect_stroke(screen, 14.0, egui::Stroke::new(1.0, Color32::WHITE.gamma_multiply(0.1)), egui::StrokeKind::Outside);
    let g = ui.painter().layout(title.into(), bold(24.0), TEXT, text.width());
    ui.painter().galley(text.min, g, TEXT);
    let g = ui.painter().layout(about.into(), plain(14.0), DIM, text.width());
    ui.painter().galley(pos2(text.left(), text.top() + 38.0), g, DIM);
    let below = Rect::from_min_max(pos2(r.left(), screen.bottom() + 14.0), r.max);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(below));
    child.set_clip_rect(below.intersect(ui.clip_rect()));
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(&mut child, |ui| {
        egui::Frame::new().inner_margin(egui::Margin { left: 32, right: 32, top: 0, bottom: 36 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui, cx);
        });
    });
}

pub fn page(ui: &mut Eui, cx: &mut Cx) {
    let v = Preview { look: cx.look(), words: true, edit: true, light: false, behind: Backing::Desktop(0.24) };
    pinned(ui, cx, "Look", "How the words look over your desktop. Changes show here at once.", v, |ui, cx| {
        let skin = cx.skin;
        let mut s = cx.model.settings.clone();
        group(ui, "Colour", |ui| {
            switch_row(ui, cx, "Match the cover", "The words take the colour of the album art, for every song.", &mut s.match_cover);
            if !s.match_cover {
                row(ui, "Words", "", 60.0, |ui| swatch(ui, &mut s.lyric));
                row(ui, "Highlight", "The box that sweeps over a word.", 60.0, |ui| swatch(ui, &mut s.highlight));
                row(ui, "Second colour", "Icons, and words not sung yet.", 60.0, |ui| swatch(ui, &mut s.secondary));
            }
        });
        ui.add_space(14.0);
        ui.label(egui::RichText::new("Typeface").font(bold(15.0)).color(TEXT));
        ui.add_space(2.0);
        faces(ui, cx, &mut s.font);
        group(ui, "", |ui| {
            row(ui, "Any font on this computer", "", 250.0, |ui| installed(ui, cx, &mut s.font));
        });
        group(ui, "Size and place", |ui| {
            slide_row(ui, "Size", "", &mut s.size, 0.4..=2.2, percent);
            let hint = "Drag the mark to where the words should sit. Full-screen styles keep their own place.";
            tall_row(ui, "Position", hint, vec2(176.0, 90.0), |ui| {
                pad(ui, &skin, &mut s.position)
            });
        });
        group(ui, "Details", |ui| {
            switch_row(ui, cx, "Icons", "Small pictures beside the words that have one.", &mut s.icons);
            switch_row(ui, cx, "Motion blur", "Fast letters smear a little, as on film.", &mut s.motion_blur);
            slide_row(ui, "Camera", "How much it moves with the music: closer, further away, and along with the voice.", &mut s.camera, 0.0..=1.0, percent);
            slide_row(ui, "Camera shake", "An unsteady hand, in the styles where the camera moves.", &mut s.shake, 0.0..=1.0, percent);
            slide_row(ui, "Letter shake", "A hint of life in words that stay up long, where it suits the style.", &mut s.fidget, 0.0..=1.0, percent);
            slide_row(ui, "Shadow", "Keeps words readable over bright windows.", &mut s.shadow, 0.0..=1.0, percent);
            slide_row(ui, "Glow", "", &mut s.glow, 0.0..=1.0, percent);
            slide_row(ui, "Opacity", "", &mut s.opacity, 0.1..=1.0, percent);
        });
        if s != cx.model.settings {
            cx.model.settings = s;
            cx.saved(true);
        }
    });
}

fn faces(ui: &mut Eui, cx: &mut Cx, font: &mut String) {
    let gap = 10.0;
    let w = (ui.available_width() - gap * 3.0) / 4.0;
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 74.0 * 2.0 + gap), Sense::hover());
    for (i, (id, name, _)) in FACES.iter().enumerate() {
        let at = pos2(r.left() + (i % 4) as f32 * (w + gap), r.top() + (i / 4) as f32 * (74.0 + gap));
        let c = Rect::from_min_size(at, vec2(w, 74.0));
        let resp = ui.interact(c, ui.scope_id().with(id), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let on = font == id;
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, name));
        let lit = ui.ctx().animate_bool(resp.id, on);
        let over = if resp.hovered() || resp.has_focus() { 0.05 } else { 0.0 };
        ui.painter().rect_filled(c, 12.0, PANEL.lerp_to_gamma(cx.skin.wash, lit).lerp_to_gamma(Color32::WHITE, over));
        ui.painter().rect_stroke(c, 12.0, egui::Stroke::new(1.5, cx.skin.accent.gamma_multiply(lit)), egui::StrokeKind::Inside);
        let face = egui::FontId::new(24.0, FontFamily::Name((*id).into()));
        ui.painter().text(pos2(c.center().x, c.top() + 29.0), egui::Align2::CENTER_CENTER, "Aglow", face, TEXT);
        ui.painter().text(pos2(c.center().x, c.bottom() - 16.0), egui::Align2::CENTER_CENTER, name, plain(12.0), DIM);
        if resp.clicked() {
            *font = id.to_string();
        }
    }
}

fn installed(ui: &mut Eui, cx: &mut Cx, font: &mut String) {
    let built_in = FACES.iter().any(|f| f.0 == font);
    let shown = if built_in { "Choose a font".to_string() } else { font.clone() };
    egui::ComboBox::from_id_salt("fonts")
        .selected_text(shown)
        .width(230.0)
        .height(300.0)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show_ui(ui, |ui| {
            let all = cx.mem.fonts.get_or_insert_with(|| cx.text.installed()).clone();
            ui.add(egui::TextEdit::singleline(&mut cx.mem.font_filter).hint_text("Filter").desired_width(210.0).margin(8));
            let want = cx.mem.font_filter.to_lowercase();
            for name in all.iter().filter(|n| n.to_lowercase().contains(&want)) {
                if ui.selectable_label(font == name, name).clicked() {
                    *font = name.clone();
                    ui.close();
                }
            }
        });
}

/// A small screen with a mark that can be dragged.
fn pad(ui: &mut Eui, skin: &Skin, v: &mut (f32, f32)) {
    let (r, resp) = ui.allocate_exact_size(vec2(160.0, 90.0), Sense::click_and_drag());
    ui.painter().rect(r, 10.0, Color32::from_rgb(0x0a, 0x08, 0x09), egui::Stroke::new(1.0, LINE), egui::StrokeKind::Inside);
    let inner = r.shrink(8.0);
    if let Some(p) = resp.interact_pointer_pos() {
        let snap = |v: f32| if (v - 0.5).abs() < 0.035 { 0.5 } else { v.clamp(0.05, 0.95) };
        *v = (snap((p.x - r.left()) / r.width()), snap((p.y - r.top()) / r.height()));
    }
    let faint = egui::Stroke::new(1.0, LINE);
    ui.painter().vline(r.center().x, inner.y_range(), faint);
    ui.painter().hline(inner.x_range(), r.center().y, faint);
    let at = pos2(egui::lerp(r.x_range(), v.0), egui::lerp(r.y_range(), v.1));
    ui.painter().rect_filled(Rect::from_center_size(at, vec2(34.0, 9.0)), 4.5, skin.accent);
    resp.on_hover_cursor(egui::CursorIcon::Grab);
}
