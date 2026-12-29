//! The glow around the screen.

use super::*;
use lyra_core::settings::{LightColors, LightMotion, Taskbar};

pub fn page(ui: &mut Eui, cx: &mut Cx) {
    let v = Preview { look: cx.look(), words: false, edit: false, light: true, behind: Backing::Desktop(0.07) };
    let about = "A band of light that runs around your screen while music plays. Clicks go through it.";
    look::pinned(ui, cx, "Edge light", about, v, |ui, cx| {
        let skin = cx.skin;
        let mut s = cx.model.settings.clone();
        let l = &mut s.light;
        group(ui, "", |ui| {
            switch_row(ui, cx, "Edge light", "", &mut l.on);
            row(ui, "Movement", match l.motion {
                LightMotion::Flow => "Travels around the edge.",
                LightMotion::MusicSync => "Travels, and swells with the beat of what you hear.",
                LightMotion::Still => "The whole edge is lit, and breathes slowly.",
            }, 290.0, |ui| {
                choice(ui, &skin, &mut l.motion, &[(LightMotion::Flow, "Flow"), (LightMotion::MusicSync, "Music sync"), (LightMotion::Still, "Idle")])
            });
            row(ui, "Colour", match l.colors {
                LightColors::Cover => "The colour of the album art, for every song.",
                LightColors::Lyrics => "Whatever colour the words have.",
                LightColors::One | LightColors::Two => "",
            }, 290.0, |ui| {
                let all = [(LightColors::Cover, "Cover"), (LightColors::Lyrics, "Lyrics"), (LightColors::One, "One"), (LightColors::Two, "Gradient")];
                choice(ui, &skin, &mut l.colors, &all)
            });
            if matches!(l.colors, LightColors::One | LightColors::Two) {
                row(ui, if l.colors == LightColors::One { "Light colour" } else { "From" }, "", 60.0, |ui| swatch(ui, &mut l.color_a));
            }
            if l.colors == LightColors::Two {
                row(ui, "To", "", 60.0, |ui| swatch(ui, &mut l.color_b));
            }
        });
        group(ui, "Shape", |ui| {
            slide_row(ui, "Thickness", "", &mut l.thickness, 0.0..=1.0, percent);
            slide_row(ui, "Glow", "", &mut l.glow, 0.0..=1.0, percent);
            slide_row(ui, "Brightness", "", &mut l.brightness, 0.05..=1.0, percent);
            slide_row(ui, "Speed", "", &mut l.speed, 0.0..=1.0, percent);
        });
        group(ui, "When and where", |ui| {
            switch_row(ui, cx, "Keep it on without music", "", &mut l.always);
            row(ui, "At the taskbar", match l.taskbar {
                Taskbar::Behind => "The light runs beneath it, like something shining behind it.",
                Taskbar::Over => "The light runs over it.",
                Taskbar::Beside => "The light keeps to the rest of the screen.",
            }, 290.0, |ui| {
                choice(ui, &skin, &mut l.taskbar, &[(Taskbar::Behind, "Behind it"), (Taskbar::Over, "Over it"), (Taskbar::Beside, "Clear of it")])
            });
            displays(ui, cx, &mut s.light_hidden_displays);
        });
        if s != cx.model.settings {
            cx.model.settings = s;
            cx.saved(true);
        }
    });
}

/// A switch for each display.
pub fn displays(ui: &mut Eui, cx: &mut Cx, hidden: &mut Vec<String>) {
    let list: Vec<(String, String)> = cx.model.displays.iter().map(|d| (d.id.clone(), d.label.clone())).collect();
    for (id, label) in list {
        let mut on = !hidden.contains(&id);
        if switch_row(ui, cx, &label, "", &mut on) {
            hidden.retain(|h| *h != id);
            if !on {
                hidden.push(id);
            }
        }
    }
}
