//! The full-screen scene, and the screen saver.

use super::*;
use lyra_core::settings::Backdrop;

pub fn page(ui: &mut Eui, cx: &mut Cx) {
    let mut look = cx.look();
    look.position = (0.5, 0.56);
    let backdrop = if cx.model.settings.stage.backdrop == Backdrop::Cover { 0.5 } else { 0.0 };
    let light = cx.model.settings.light.on;
    let v = Preview { look, words: true, light, clock: true, backdrop, radius: 14.0 };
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
        group(ui, "", |ui| {
            switch_row(ui, cx, "Show the time and date", "", &mut s.stage.clock);
            row(ui, "Background", "", 260.0, |ui| {
                choice(ui, &skin, &mut s.stage.backdrop, &[(Backdrop::Black, "Black"), (Backdrop::Cover, "Cover colours")])
            });
            switch_row(
                ui,
                cx,
                "Lock Windows when it closes",
                "Leaving the stage goes to the Windows sign-in screen. The stage itself does not guard your computer.",
                &mut s.stage.lock_on_exit,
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
