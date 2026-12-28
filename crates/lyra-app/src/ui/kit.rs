//! Colours and controls.

use super::{bold, plain, Cx};
use egui::{pos2, vec2, Align, Color32, Layout, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui};
use lyra_core::{Rgb, Theme};

pub const BG: Color32 = Color32::from_rgb(0x0c, 0x0a, 0x0b);
pub const SIDE: Color32 = Color32::from_rgb(0x12, 0x0f, 0x10);
pub const PANEL: Color32 = Color32::from_rgb(0x17, 0x14, 0x15);
pub const RAISED: Color32 = Color32::from_rgb(0x24, 0x1f, 0x21);
pub const LINE: Color32 = Color32::from_rgb(0x2c, 0x26, 0x28);
pub const TEXT: Color32 = Color32::from_rgb(0xf6, 0xee, 0xeb);
pub const DIM: Color32 = Color32::from_rgb(0xab, 0x9e, 0x9b);
pub const GOOD: Color32 = Color32::from_rgb(0x5f, 0xd6, 0x8f);
pub const WAIT: Color32 = Color32::from_rgb(0xf2, 0xb8, 0x4b);

pub fn color(c: Rgb) -> Color32 {
    let [r, g, b] = c.to_bytes();
    Color32::from_rgb(r, g, b)
}

/// The parts of the window that take their colour from the cover.
#[derive(Clone, Copy)]
pub struct Skin {
    pub accent: Color32,
    /// Reads well on the accent.
    pub ink: Color32,
    /// A dark tint of the accent, for large areas.
    pub wash: Color32,
}

impl Skin {
    pub fn new(t: &Theme) -> Skin {
        let mut c = t.lyric;
        // The accent has to stand out from a dark window whatever the cover is.
        while c.luma() < 0.42 {
            c = c.mix(Rgb::WHITE, 0.12);
        }
        let dark = Rgb(0.09, 0.08, 0.082);
        Skin { accent: color(c), ink: color(dark.mix(c, 0.06)), wash: color(dark.mix(c, 0.17)) }
    }

    pub fn apply(&self, ctx: &egui::Context) {
        ctx.global_style_mut(|s| {
            let v = &mut s.visuals;
            v.selection.bg_fill = self.accent;
            v.selection.stroke = Stroke::new(1.0, self.ink);
            v.widgets.inactive.fg_stroke.color = TEXT;
            v.text_cursor.stroke.color = self.accent;
            v.hyperlink_color = self.accent;
        });
    }
}

pub fn style(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.global_style_mut(|s| {
        s.interaction.selectable_labels = false;
        s.spacing.item_spacing = vec2(10.0, 8.0);
        s.spacing.button_padding = vec2(14.0, 8.0);
        s.spacing.interact_size.y = 30.0;
        s.spacing.slider_width = 200.0;
        s.spacing.slider_rail_height = 4.0;
        s.spacing.menu_margin = egui::Margin::same(8);
        for (k, id) in [
            (egui::TextStyle::Body, plain(14.0)),
            (egui::TextStyle::Button, plain(13.5)),
            (egui::TextStyle::Small, plain(12.0)),
            (egui::TextStyle::Heading, bold(24.0)),
        ] {
            s.text_styles.insert(k, id);
        }
        let v = &mut s.visuals;
        v.panel_fill = BG;
        v.window_fill = PANEL;
        v.window_stroke = Stroke::new(1.0, LINE);
        v.window_corner_radius = 16.into();
        v.menu_corner_radius = 12.into();
        v.extreme_bg_color = Color32::from_rgb(0x0a, 0x08, 0x09);
        v.override_text_color = None;
        v.slider_trailing_fill = true;
        v.handle_shape = egui::style::HandleShape::Circle;
        v.popup_shadow = egui::Shadow { offset: [0, 8], blur: 28, spread: 0, color: Color32::from_black_alpha(150) };
        for (w, fill, line) in [
            (&mut v.widgets.noninteractive, PANEL, LINE),
            (&mut v.widgets.inactive, RAISED, RAISED),
            (&mut v.widgets.hovered, Color32::from_rgb(0x30, 0x2a, 0x2c), LINE),
            (&mut v.widgets.active, Color32::from_rgb(0x38, 0x31, 0x33), LINE),
            (&mut v.widgets.open, Color32::from_rgb(0x30, 0x2a, 0x2c), LINE),
        ] {
            w.bg_fill = fill;
            w.weak_bg_fill = fill;
            w.bg_stroke = Stroke::new(1.0, line);
            w.fg_stroke = Stroke::new(1.0, TEXT);
            w.corner_radius = 9.into();
            w.expansion = 0.0;
        }
    });
}

/// Hides the square corners of a picture under the page's colour.
pub fn round_corners(ui: &Ui, r: Rect, radius: f32, back: Color32) {
    if radius <= 0.0 {
        return;
    }
    const STEPS: usize = 10;
    // A hair larger, so no line of the picture shows at the edge.
    let r = r.expand(0.5);
    for (corner, sx, sy) in
        [(r.left_top(), 1.0, 1.0), (r.right_top(), -1.0, 1.0), (r.left_bottom(), 1.0, -1.0), (r.right_bottom(), -1.0, -1.0)]
    {
        let mid = corner + vec2(sx * radius, sy * radius);
        let mut m = egui::Mesh::default();
        m.colored_vertex(corner, back);
        for soft in 0..=1 {
            for i in 0..=STEPS {
                let a = i as f32 / STEPS as f32 * std::f32::consts::FRAC_PI_2;
                let reach = radius + if soft == 0 { 0.4 } else { -0.6 };
                let p = mid - vec2(a.cos() * sx, a.sin() * sy) * reach;
                m.colored_vertex(p, if soft == 0 { back } else { Color32::TRANSPARENT });
            }
        }
        let n = STEPS as u32 + 1;
        for i in 0..STEPS as u32 {
            m.add_triangle(0, 1 + i, 2 + i);
            m.add_triangle(1 + i, 2 + i, 1 + n + i);
            m.add_triangle(2 + i, 1 + n + i, 2 + n + i);
        }
        ui.painter().add(m);
    }
}

pub fn paint_switch(ui: &Ui, r: Rect, lit: f32, skin: &Skin) {
    let track = Color32::from_rgb(0x3a, 0x33, 0x35).lerp_to_gamma(skin.accent, lit);
    ui.painter().rect_filled(r, r.height() / 2.0, track);
    let k = r.height() / 2.0;
    let x = egui::lerp(r.left() + k..=r.right() - k, lit);
    ui.painter().circle_filled(pos2(x, r.center().y), k - 3.0, Color32::WHITE.lerp_to_gamma(skin.ink, lit));
}

pub fn switch(ui: &mut Ui, skin: &Skin, on: &mut bool, name: &str) -> bool {
    let (r, mut resp) = ui.allocate_exact_size(vec2(40.0, 23.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *on, name));
    let lit = ui.ctx().animate_bool(resp.id, *on);
    paint_switch(ui, r, lit, skin);
    focus_ring(ui, &resp, r.expand(3.0), r.height());
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).changed()
}

fn focus_ring(ui: &Ui, resp: &Response, r: Rect, radius: f32) {
    if resp.has_focus() {
        ui.painter().rect_stroke(r, radius, Stroke::new(1.5, TEXT.gamma_multiply(0.7)), StrokeKind::Outside);
    }
}

/// A page that scrolls, with its name at the top.
pub fn sheet(ui: &mut Ui, title: &str, about: &str, add: impl FnOnce(&mut Ui)) {
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        egui::Frame::new().inner_margin(egui::Margin { left: 32, right: 32, top: 30, bottom: 36 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new(title).font(bold(24.0)).color(TEXT));
            if !about.is_empty() {
                ui.label(egui::RichText::new(about).font(plain(14.0)).color(DIM));
            }
            ui.add_space(14.0);
            add(ui);
        });
    });
}

/// A named group of rows.
pub fn group(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    if !title.is_empty() {
        ui.add_space(14.0);
        ui.label(egui::RichText::new(title).font(bold(15.0)).color(TEXT));
        ui.add_space(2.0);
    }
    egui::Frame::new().fill(PANEL).corner_radius(14).inner_margin(egui::Margin::symmetric(18, 4)).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.set_width(ui.available_width());
        add(ui);
    });
}

/// One setting: what it is on the left, its control on the right.
pub fn row<R>(ui: &mut Ui, title: &str, hint: &str, control: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    tall_row(ui, title, hint, vec2(control, 0.0), add)
}

/// A row for a control of a given size.
pub fn tall_row<R>(ui: &mut Ui, title: &str, hint: &str, size: egui::Vec2, add: impl FnOnce(&mut Ui) -> R) -> R {
    let control = size.x;
    let w = ui.available_width();
    let text_w = (w - control - 16.0).max(80.0);
    let name = ui.painter().layout(title.into(), plain(14.0), TEXT, text_w);
    let more = (!hint.is_empty()).then(|| ui.painter().layout(hint.into(), plain(12.5), DIM, text_w));
    let text_h = name.size().y + more.as_ref().map_or(0.0, |m| m.size().y + 3.0);
    let (r, _) = ui.allocate_exact_size(vec2(w, (text_h.max(size.y) + 24.0).max(52.0)), Sense::hover());
    // A line above every row but the first.
    if r.top() > ui.min_rect().top() + 1.0 {
        ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0, LINE));
    }
    let y = r.center().y - text_h / 2.0;
    let gap = name.size().y + 3.0;
    ui.painter().galley(pos2(r.left(), y), name, TEXT);
    if let Some(m) = more {
        ui.painter().galley(pos2(r.left(), y + gap), m, DIM);
    }
    let place = Rect::from_min_max(pos2(r.right() - control, r.top()), r.max);
    let mut child = ui.new_child(
        egui::UiBuilder::new().max_rect(place).layout(Layout::right_to_left(Align::Center)).id_salt(("row", title)),
    );
    add(&mut child)
}

pub fn switch_row(ui: &mut Ui, cx: &mut Cx, title: &str, hint: &str, on: &mut bool) -> bool {
    let skin = cx.skin;
    row(ui, title, hint, 60.0, |ui| switch(ui, &skin, on, title))
}

/// A slider with its value written beside it.
pub fn slide_row(
    ui: &mut Ui,
    title: &str,
    hint: &str,
    v: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    say: impl Fn(f32) -> String,
) -> bool {
    row(ui, title, hint, 270.0, |ui| {
        let words = say(*v);
        let (r, _) = ui.allocate_exact_size(vec2(52.0, 20.0), Sense::hover());
        ui.painter().text(r.right_center(), egui::Align2::RIGHT_CENTER, words, plain(13.0), DIM);
        ui.visuals_mut().widgets.inactive.bg_fill = Color32::from_rgb(0x3a, 0x33, 0x35);
        let (lo, hi) = (*range.start(), *range.end());
        let slider = egui::Slider::new(v, range).show_value(false).trailing_fill(true);
        let resp = ui.add(slider).on_hover_cursor(egui::CursorIcon::PointingHand);
        // A light knob over egui's own, which would be as dark as the rail.
        let r = resp.rect;
        let inset = r.height() / 2.5;
        let x = egui::lerp(r.left() + inset..=r.right() - inset, ((*v - lo) / (hi - lo)).clamp(0.0, 1.0));
        let near = ui.ctx().animate_bool(resp.id.with("near"), resp.hovered() || resp.dragged() || resp.has_focus());
        ui.painter().circle_filled(pos2(x, r.center().y), inset + 2.5, PANEL);
        ui.painter().circle_filled(pos2(x, r.center().y), 7.5 + near, TEXT);
        resp.changed()
    })
}

pub fn percent(v: f32) -> String {
    format!("{:.0}%", v * 100.0)
}

/// A few choices side by side.
pub fn choice<T: PartialEq + Copy>(ui: &mut Ui, skin: &Skin, v: &mut T, all: &[(T, &str)]) -> bool {
    let font = plain(13.0);
    let sizes: Vec<f32> =
        all.iter().map(|(_, n)| ui.painter().layout_no_wrap(n.to_string(), font.clone(), TEXT).size().x + 26.0).collect();
    let (r, resp) = ui.allocate_exact_size(vec2(sizes.iter().sum::<f32>() + 6.0, 34.0), Sense::hover());
    ui.painter().rect_filled(r, 10.0, Color32::from_rgb(0x0f, 0x0c, 0x0d));
    let mut x = r.left() + 3.0;
    let mut changed = false;
    // The mark slides to the new choice.
    let mut at = Rect::NOTHING;
    let mut cells = Vec::new();
    for ((value, name), w) in all.iter().zip(&sizes) {
        let cell = Rect::from_min_size(pos2(x, r.top() + 3.0), vec2(*w, r.height() - 6.0));
        if value == v {
            at = cell;
        }
        cells.push((cell, *value, *name));
        x += w;
    }
    if at.is_positive() {
        let left = ui.ctx().animate_value_with_time(resp.id.with("x"), at.left() - r.left(), 0.14) + r.left();
        let wide = ui.ctx().animate_value_with_time(resp.id.with("w"), at.width(), 0.14);
        ui.painter().rect_filled(Rect::from_min_size(pos2(left, at.top()), vec2(wide, at.height())), 8.0, skin.accent);
    }
    for (cell, value, name) in cells {
        let c = ui.interact(cell, resp.id.with(name), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        c.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, value == *v, name));
        let ink = if value == *v { skin.ink } else if c.hovered() { TEXT } else { DIM };
        ui.painter().text(cell.center(), egui::Align2::CENTER_CENTER, name, font.clone(), ink);
        focus_ring(ui, &c, cell, 8.0);
        if c.clicked() && value != *v {
            *v = value;
            changed = true;
        }
    }
    changed
}

/// Opens a colour picker.
pub fn swatch(ui: &mut Ui, v: &mut Rgb) -> bool {
    let mut b = v.to_bytes();
    ui.spacing_mut().interact_size = vec2(46.0, 28.0);
    let changed = ui.color_edit_button_srgb(&mut b).on_hover_cursor(egui::CursorIcon::PointingHand).changed();
    if changed {
        *v = Rgb::from_bytes(b);
    }
    changed
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// The one thing to press here.
    Main,
    Plain,
    /// Something that is on.
    Lit,
    /// Only words, until the pointer is on it.
    Quiet,
}

/// A rounded button; `icon` may be empty.
pub fn button(ui: &mut Ui, cx: &mut Cx, icon: &'static str, name: &str, kind: Kind) -> Response {
    let font = plain(13.5);
    let words = ui.painter().layout_no_wrap(name.to_string(), font, TEXT);
    let has = !icon.is_empty();
    let pad = if kind == Kind::Quiet { 10.0 } else { 15.0 };
    let w = words.size().x + pad * 2.0 + if has { 24.0 } else { 0.0 };
    let (r, resp) = ui.allocate_exact_size(vec2(w, 36.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), name));
    let over = ui.ctx().animate_bool(resp.id.with("over"), resp.hovered());
    let down = if resp.is_pointer_button_down_on() { 0.08 } else { 0.0 };
    let (fill, ink) = match kind {
        Kind::Main => (cx.skin.accent.lerp_to_gamma(Color32::WHITE, over * 0.18), cx.skin.ink),
        Kind::Plain => (RAISED.lerp_to_gamma(Color32::WHITE, over * 0.06), TEXT),
        Kind::Lit => (cx.skin.wash.lerp_to_gamma(Color32::WHITE, over * 0.06), cx.skin.accent),
        Kind::Quiet => (Color32::WHITE.gamma_multiply(over * 0.07), DIM.lerp_to_gamma(TEXT, over)),
    };
    let off = if ui.is_enabled() { 1.0 } else { 0.45 };
    ui.painter().rect_filled(r, r.height() / 2.0, fill.lerp_to_gamma(Color32::BLACK, down).gamma_multiply(off));
    let mut x = r.left() + pad;
    if has {
        cx.icons.paint(ui, icon, pos2(x + 8.0, r.center().y), 16.0, ink.gamma_multiply(off));
        x += 24.0;
    }
    let y = r.center().y - words.size().y / 2.0;
    ui.painter().galley_with_override_text_color(pos2(x, y), words, ink.gamma_multiply(off));
    focus_ring(ui, &resp, r.expand(2.0), r.height());
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A round button with only an icon.
#[allow(clippy::too_many_arguments)]
pub fn round(ui: &mut Ui, cx: &mut Cx, at: Pos2, r: f32, icon: &'static str, size: f32, name: &str, kind: Kind) -> Response {
    let rect = Rect::from_center_size(at, vec2(r, r) * 2.0);
    let resp = ui.interact(rect, ui.scope_id().with(("round", name)), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    let over = ui.ctx().animate_bool(resp.id.with("over"), resp.hovered());
    let press = ui.ctx().animate_bool_with_time(resp.id.with("press"), resp.is_pointer_button_down_on(), 0.07);
    let (fill, ink) = match kind {
        Kind::Main => (TEXT.lerp_to_gamma(Color32::WHITE, over), BG),
        Kind::Lit => (Color32::WHITE.gamma_multiply(0.05 + over * 0.08), cx.skin.accent),
        Kind::Plain => (Color32::WHITE.gamma_multiply(0.09 + over * 0.08), TEXT),
        Kind::Quiet => (Color32::WHITE.gamma_multiply(over * 0.1), TEXT.gamma_multiply(0.72 + over * 0.28)),
    };
    ui.painter().circle_filled(at, r * (1.0 - 0.06 * press + 0.02 * over), fill);
    cx.icons.paint(ui, icon, at, size, ink);
    focus_ring(ui, &resp, rect.expand(2.0), r + 2.0);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(name)
}

/// Cuts text to fit, with an ellipsis.
pub fn one_line(ui: &Ui, s: &str, font: egui::FontId, ink: Color32, width: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple(s.into(), font, ink, width);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    ui.painter().layout_job(job)
}

pub fn dot(ui: &Ui, at: Pos2, c: Color32) {
    ui.painter().circle_filled(at, 7.0, c.gamma_multiply(0.18));
    ui.painter().circle_filled(at, 3.6, c);
}
