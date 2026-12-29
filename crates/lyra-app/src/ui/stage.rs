//! The full-screen scene, and the screen saver.

use super::*;
use lyra_core::settings::{Backdrop, ClockFace, Stage};
use lyra_engine::stage;

pub fn page(ui: &mut Eui, cx: &mut Cx) {
    let mut look = cx.look();
    look = look.on_stage(&cx.model.settings.stage);
    let light = cx.model.settings.light.on;
    let v = Preview { look, words: true, edit: true, light, behind: Backing::Stage };
    let about = "Like a lock screen for your music: the time, the light and the lyrics, over everything.";
    look::pinned(ui, cx, "Stage", about, v, |ui, cx| {
        let skin = cx.skin;
        ui.horizontal(|ui| {
            if button(ui, cx, "corners-out", "Open the stage", Kind::Main).clicked() {
                cx.acts.push(Act::Stage);
            }
            if let Some(k) = cx.model.settings.hotkeys.get("stage").filter(|k| !k.is_empty()) {
                ui.label(egui::RichText::new(format!("or press {} anywhere", spell(k))).color(DIM));
            }
        });
        let mut s = cx.model.settings.clone();
        let g = &mut s.stage;
        ui.add_space(14.0);
        ui.label(egui::RichText::new("Clock").font(bold(15.0)).color(TEXT));
        ui.add_space(2.0);
        clocks(ui, cx, g);
        ui.add_space(4.0);
        let note = "Styles that need the whole screen use the small one, in the corner.";
        ui.label(egui::RichText::new(note).font(plain(12.5)).color(DIM));
        ui.add_space(8.0);
        group(ui, "", |ui| {
            row(ui, "Made of", "Glass bends what is behind it, and one figure flows into the next.", 160.0, |ui| {
                choice(ui, &skin, &mut g.glass, &[(true, "Glass"), (false, "Paint")])
            });
            if g.glass {
                slide_row(ui, "Thickness", "", &mut g.thickness, 0.0..=1.0, percent);
            }
        });
        group(ui, "Background", |ui| {
            row(ui, "Behind the lyrics", "", 330.0, |ui| {
                let all = [(Backdrop::Art, "Album art"), (Backdrop::Cover, "Colours"), (Backdrop::Picture, "Picture"), (Backdrop::Black, "Black")];
                choice(ui, &skin, &mut g.backdrop, &all)
            });
            if g.backdrop == Backdrop::Picture {
                let file = std::path::Path::new(&g.picture).file_name().map(|n| n.to_string_lossy().into_owned());
                let hint = file.unwrap_or_else(|| "Choose one, or drop it on this window.".into());
                row(ui, "Your picture", &hint, 150.0, |ui| {
                    if button(ui, cx, "image", "Choose", Kind::Plain).clicked() {
                        cx.acts.push(Act::Picture);
                    }
                });
            }
            if g.backdrop != Backdrop::Black {
                if g.backdrop != Backdrop::Cover {
                    slide_row(ui, "Blur", "", &mut g.blur, 0.0..=1.0, percent);
                }
                slide_row(ui, "Opacity", "", &mut g.opacity, 0.05..=1.0, percent);
                let hint = "Shades it, most of all behind the words, so that they stay easy to read.";
                slide_row(ui, "Darkness", hint, &mut g.darkness, 0.0..=1.0, percent);
            }
        });
        group(ui, "Around the lyrics", |ui| {
            let hint = "The cover, the title and how far along the song is, in the lower corner.";
            switch_row(ui, cx, "Show what is playing", hint, &mut g.now_playing);
            switch_row(
                ui,
                cx,
                "Lock Windows when it closes",
                "Leaving the stage goes to the Windows sign-in screen. The stage itself does not guard your computer.",
                &mut g.lock_on_exit,
            );
        });
        group(ui, "Screen saver", |ui| {
            let mut on = *cx.mem.saver_on.get_or_insert_with(system::is_screensaver);
            let hint = "Windows opens the stage by itself when you step away. It goes by the wait time in Windows' screen saver settings.";
            if switch_row(ui, cx, "Use the stage as the screen saver", hint, &mut on) {
                match system::set_screensaver(on, &cx.model.dir) {
                    Ok(()) => cx.mem.saver_on = Some(on),
                    Err(e) => cx.model.say(e),
                }
            }
            row(ui, "Wait time, and asking for a password", "", 190.0, |ui| {
                if button(ui, cx, "arrow-square-out", "Windows settings", Kind::Plain).clicked() {
                    system::open_saver_settings();
                }
            });
        });
        ui.add_space(8.0);
        let note = "Windows does not let any app draw on its real lock screen, so the stage and the screen saver take its place.";
        ui.label(egui::RichText::new(note).font(plain(12.5)).color(DIM));
        if s != cx.model.settings {
            cx.model.settings = s;
            cx.saved(true);
        }
    });
}

/// Every clock, running, to pick one from.
fn clocks(ui: &mut Eui, cx: &mut Cx, g: &mut Stage) {
    const ALL: [(Option<ClockFace>, &str); 7] = [
        (Some(ClockFace::Classic), "Classic"),
        (Some(ClockFace::Stacked), "Stacked"),
        (Some(ClockFace::Flip), "Flip"),
        (Some(ClockFace::Dial), "Dial"),
        (Some(ClockFace::Words), "In words"),
        (Some(ClockFace::Small), "Small"),
        (None, "None"),
    ];
    let (gap, high) = (10.0, 104.0);
    let w = (ui.available_width() - gap * 3.0) / 4.0;
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), high * 2.0 + gap), Sense::hover());
    let theme = cx.look().theme;
    let (time, wall) = (system::now(), cx.wall);
    for (i, (face, name)) in ALL.into_iter().enumerate() {
        let at = pos2(r.left() + (i % 4) as f32 * (w + gap), r.top() + (i / 4) as f32 * (high + gap));
        let c = Rect::from_min_size(at, vec2(w, high));
        let resp = ui.interact(c, ui.scope_id().with(name), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let on = face == g.clock.then_some(g.face);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, name));
        let lit = ui.ctx().animate_bool(resp.id, on);
        let over = if resp.hovered() || resp.has_focus() { 0.05 } else { 0.0 };
        let back = PANEL.lerp_to_gamma(cx.skin.wash, lit).lerp_to_gamma(Color32::WHITE, over);
        ui.painter().rect_filled(c, 12.0, back);
        if let Some(face) = face {
            let edge = if g.glass { 5.0 } else { 0.0 };
            let picture = Rect::from_min_max(c.min + vec2(edge, edge), pos2(c.right() - edge, c.bottom() - 20.0 - edge));
            cx.scene(ui, picture, |text, size| stage::sample(text, size, face, &time, &theme, g, wall));
            round_corners(ui, picture, if g.glass { 8.0 } else { 0.0 }, back);
        } else {
            cx.icons.paint(ui, "minus", pos2(c.center().x, c.center().y - 8.0), 18.0, DIM);
        }
        ui.painter().text(pos2(c.center().x, c.bottom() - 15.0), egui::Align2::CENTER_CENTER, name, plain(12.0), DIM);
        ui.painter().rect_stroke(c, 12.0, egui::Stroke::new(1.5, cx.skin.accent.gamma_multiply(lit)), egui::StrokeKind::Inside);
        if resp.clicked() {
            g.clock = face.is_some();
            g.face = face.unwrap_or(g.face);
        }
    }
}
