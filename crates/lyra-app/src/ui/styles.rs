//! Every style, playing.

use super::*;
use lyra_engine::STYLES;

pub fn page(ui: &mut Eui, cx: &mut Cx) {
    sheet(ui, "Styles", "Pick how the words move. Each one is playing the demo song.", |ui| {
        let gap = 16.0;
        let w = ui.available_width();
        let cols = ((w + gap) / (236.0 + gap)).floor().max(2.0);
        let cell = (w - gap * (cols - 1.0)) / cols;
        let current = lyra_engine::styles::index(&cx.model.settings.style);
        let mut i = 0;
        while i < STYLES.len() {
            let group = STYLES[i].group;
            let n = STYLES[i..].iter().take_while(|s| s.group == group).count();
            let name = if group == "Lyra" { "Only in Lyra" } else { group };
            ui.add_space(6.0);
            ui.label(egui::RichText::new(name).font(bold(15.0)).color(TEXT));
            let pic = cell * 0.6;
            let tall = pic + 66.0;
            let rows = (n as f32 / cols).ceil();
            let (r, _) = ui.allocate_exact_size(vec2(w, rows * tall + (rows - 1.0) * 6.0), Sense::hover());
            for k in 0..n {
                let (col, row) = ((k as f32 % cols), (k as f32 / cols).floor());
                let at = pos2(r.left() + col * (cell + gap), r.top() + row * (tall + 6.0));
                card(ui, cx, i + k, Rect::from_min_size(at, vec2(cell, tall)), pic, i + k == current);
            }
            i += n;
        }
    });
}

fn card(ui: &mut Eui, cx: &mut Cx, i: usize, r: Rect, pic: f32, chosen: bool) {
    if !ui.is_rect_visible(r) {
        return;
    }
    let s = &STYLES[i];
    let resp = ui.interact(r, ui.scope_id().with(s.id), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, chosen, s.name));
    let screen = Rect::from_min_size(r.min, vec2(r.width(), pic));
    let mut look = cx.look();
    look.style = i;
    look.motion_blur = false;
    look.position = (0.5, 0.5);
    look.size = 1.12;
    look.shadow = 0.0;
    cx.preview(ui, screen, Preview { look, words: true, light: false, clock: false, backdrop: 0.2, radius: 14.0 });
    let over = ui.ctx().animate_bool(resp.id.with("over"), resp.hovered() || resp.has_focus());
    let on = ui.ctx().animate_bool(resp.id.with("on"), chosen);
    let edge = Color32::WHITE.gamma_multiply(0.08 + over * 0.2).lerp_to_gamma(cx.skin.accent, on);
    ui.painter().rect_stroke(screen, 14.0, egui::Stroke::new(1.0 + 1.5 * on, edge), egui::StrokeKind::Outside);
    let ink = TEXT.lerp_to_gamma(cx.skin.accent, on);
    ui.painter().text(pos2(r.left() + 2.0, screen.bottom() + 17.0), egui::Align2::LEFT_CENTER, s.name, plain(14.0), ink);
    let mut job = egui::text::LayoutJob::simple(s.about.into(), plain(12.0), DIM, r.width() - 4.0);
    job.wrap.max_rows = 2;
    let g = ui.painter().layout_job(job);
    ui.painter().galley(pos2(r.left() + 2.0, screen.bottom() + 28.0), g, DIM);
    if resp.clicked() {
        cx.model.settings.style = s.id.into();
        cx.saved(true);
    }
}
