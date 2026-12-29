//! Players, displays, shortcuts and the rest.

use super::*;
use crate::model::LyricState;
use crate::player::Kind as Player;
use lyra_core::settings::DEFAULT_HOTKEYS;

pub fn page(ui: &mut Eui, cx: &mut Cx) {
    sheet(ui, "Settings", "", |ui| {
        let skin = cx.skin;
        let mut s = cx.model.settings.clone();
        group(ui, "Players", |ui| {
            player(ui, cx, Player::Spotify, "spotify-logo");
            player(ui, cx, Player::AppleMusic, "apple-logo");
            if switch_row(ui, cx, "Follow browsers too", "Spotify, Apple Music and YouTube Music in a web page.", &mut s.follow_browsers) {
                cx.send(Command::FollowBrowsers(s.follow_browsers));
            }
        });
        group(ui, "Lyrics", |ui| {
            let mut off = s.offset as f32;
            let say = |v: f32| match v {
                v if v.abs() < 0.005 => "0 s".into(),
                v => format!("{v:+.2} s"),
            };
            if slide_row(ui, "Timing for every song", "Bluetooth speakers often need lyrics a little later.", &mut off, -2.0..=2.0, say) {
                s.offset = (off as f64 * 20.0).round() / 20.0;
            }
            let hint = "It has them for more songs than LRCLIB, which is always asked, and knows genre, mood, tempo and chorus. Each gets only \
                the title, artist and length. GitHub, for songs that were timed by hand, gets only NetEase's number for the song, and Apple, \
                for a genre that NetEase does not know, only title and artist.";
            if switch_row(ui, cx, "Ask NetEase for word times", hint, &mut s.word_sources) {
                cx.model.settings.word_sources = s.word_sources;
                cx.model.store.forget_found(&cx.model.track);
                cx.model.look_up();
            }
            row(ui, "Your own lyrics", "Files named \u{201c}Artist - Title.lrc\u{201d} or .ttml here come first.", 150.0, |ui| {
                if button(ui, cx, "folder-open", "Open folder", Kind::Plain).clicked() {
                    let _ = std::fs::create_dir_all(&cx.model.store.own);
                    system::open(&cx.model.store.own.to_string_lossy());
                }
            });
            let can = cx.model.has_song() && !cx.model.demo;
            row(ui, "Look this song up again", "Forgets what was saved or chosen for it.", 150.0, |ui| {
                ui.add_enabled_ui(can, |ui| {
                    if button(ui, cx, "arrow-counter-clockwise", "Look again", Kind::Plain).clicked() {
                        cx.model.look_again();
                    }
                });
            });
        });
        group(ui, "Lyrics on these displays", |ui| light::displays(ui, cx, &mut s.hidden_displays));
        group(ui, "Behaviour", |ui| {
            if switch_row(ui, cx, "Start with Windows", "Opens quietly by the clock.", &mut s.start_with_windows)
                && !system::start_with_windows(s.start_with_windows)
            {
                s.start_with_windows = false;
                cx.model.say("Windows did not allow that.");
            }
            switch_row(ui, cx, "Hide while music is paused", "", &mut s.hide_when_paused);
            switch_row(ui, cx, "Hide over full-screen apps", "Games, films and slide shows keep the screen to themselves.", &mut s.hide_in_fullscreen);
            switch_row(ui, cx, "Keep the screen awake", "While music plays.", &mut s.keep_awake);
            row(ui, "Frame rate", "On battery it stays at 60 or below.", 330.0, |ui| {
                choice(ui, &skin, &mut s.fps, &[(0, "Match display"), (120, "120"), (60, "60"), (30, "30")])
            });
        });
        group(ui, "Shortcuts", |ui| {
            for (id, name, _) in DEFAULT_HOTKEYS {
                shortcut(ui, cx, id, name, &mut s.hotkeys);
            }
        });
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if button(ui, cx, "arrow-counter-clockwise", "Reset shortcuts", Kind::Quiet).clicked() {
                s.hotkeys = DEFAULT_HOTKEYS.iter().map(|(id, _, k)| (id.to_string(), k.to_string())).collect();
                cx.mem.keys_changed = true;
            }
            if button(ui, cx, "power", "Quit Lyra", Kind::Quiet).clicked() {
                cx.acts.push(Act::Quit);
            }
        });
        ui.add_space(10.0);
        let about = format!("Lyra {}, drawing with {}.", system::VERSION, cx.model.gpu_name);
        ui.label(egui::RichText::new(about).font(plain(12.0)).color(DIM));
        if s != cx.model.settings {
            // Offsets and the like may have changed meanwhile.
            s.song_offsets = cx.model.settings.song_offsets.clone();
            cx.model.settings = s;
            cx.saved(true);
        }
    });
}

/// How far along a player is: open, playing, lyrics found.
fn player(ui: &mut Eui, cx: &mut Cx, kind: Player, icon: &'static str) {
    let open = cx.model.open.contains(&kind);
    let song = cx.model.playing.as_ref().filter(|p| p.kind == kind && !cx.model.demo).map(|p| (p.track.title.clone(), p.playing));
    let (c, words) = match &song {
        _ if !open && song.is_none() => (DIM, "Not open".to_string()),
        None => (WAIT, "Open. Press play and it will be followed.".to_string()),
        Some((t, false)) => (WAIT, format!("Paused on {t}.")),
        Some((t, true)) => {
            let lyrics = match &cx.model.state {
                LyricState::Ready(from, _) if from == "Your file" => "Lyrics from your file.".into(),
                LyricState::Ready(from, _) => format!("Lyrics from {from}."),
                LyricState::Looking => "Looking for lyrics.".into(),
                LyricState::Instrumental => "It is an instrumental.".into(),
                LyricState::Offline(_) => "The lyric sites did not answer.".into(),
                _ => "No lyrics found.".into(),
            };
            (if matches!(cx.model.state, LyricState::Ready(..)) { GOOD } else { WAIT }, format!("Playing {t}. {lyrics}"))
        }
    };
    let r = ui.available_rect_before_wrap();
    let steps = [open || song.is_some(), song.as_ref().is_some_and(|s| s.1), song.is_some() && matches!(cx.model.state, LyricState::Ready(..))];
    row(ui, kind.name(), &words, 170.0, |ui| {
        if !steps[0] {
            if button(ui, cx, icon, "Open", Kind::Plain).clicked() && !now::open_player(kind) {
                cx.model.say(format!("{} does not seem to be installed.", kind.name()));
            }
            return;
        }
        // Three small steps, right to left.
        for (done, name) in steps.iter().zip(["Open", "Playing", "Lyrics"]).rev() {
            let (r, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
            let ink = if *done { c } else { LINE.lerp_to_gamma(Color32::WHITE, 0.1) };
            ui.painter().circle_filled(r.center(), 10.0, ink.gamma_multiply(if *done { 0.2 } else { 1.0 }));
            if *done {
                cx.icons.paint(ui, "check", r.center(), 12.0, ink);
            }
            resp.on_hover_text(format!("{name}: {}", if *done { "yes" } else { "not yet" }));
        }
    });
    let _ = r;
}

fn shortcut(ui: &mut Eui, cx: &mut Cx, id: &'static str, name: &str, keys: &mut std::collections::BTreeMap<String, String>) {
    let mine = cx.mem.recording == Some(id);
    let taken = cx.model.key_errors.iter().any(|k| k == id);
    let hint = if taken && !mine { "Another program already uses this one. Pick another." } else { "" };
    let now = keys.get(id).cloned().unwrap_or_default();
    row(ui, name, hint, 230.0, |ui| {
        let words = if mine { "Press the new keys".into() } else if now.is_empty() { "None".into() } else { spell(&now) };
        let resp = button(ui, cx, "", &words, if mine { Kind::Lit } else { Kind::Plain });
        if resp.clicked() {
            cx.mem.recording = if mine { None } else { Some(id) };
        }
        if !mine {
            resp.on_hover_text("Click, then press new keys. Backspace clears it, Esc keeps it.");
        }
    });
    if !mine {
        return;
    }
    let pressed = ui.input(|i| {
        i.events.iter().find_map(|e| match e {
            egui::Event::Key { key, physical_key, pressed: true, modifiers, .. } => Some((physical_key.unwrap_or(*key), *modifiers)),
            _ => None,
        })
    });
    let Some((key, m)) = pressed else { return };
    let bare = !m.ctrl && !m.alt;
    match key {
        egui::Key::Escape if bare => {}
        egui::Key::Backspace | egui::Key::Delete if bare => {
            keys.insert(id.into(), String::new());
        }
        _ => {
            let Some(code) = code(key) else { return };
            let f = code.starts_with('F') && code.len() > 1;
            // A plain letter would be stolen from every other program.
            if bare && !f {
                cx.model.say("Hold Ctrl or Alt as well.");
                return;
            }
            let mut s = String::new();
            for (on, name) in [(m.ctrl, "Ctrl+"), (m.alt, "Alt+"), (m.shift, "Shift+")] {
                if on {
                    s.push_str(name);
                }
            }
            s.push_str(&code);
            // One set of keys does one thing.
            for v in keys.values_mut().filter(|v| **v == s) {
                v.clear();
            }
            keys.insert(id.into(), s);
        }
    }
    cx.mem.recording = None;
    cx.mem.keys_changed = true;
}

/// The name a shortcut uses for a key.
fn code(k: egui::Key) -> Option<String> {
    use egui::Key as K;
    let n = k.name();
    Some(match k {
        K::OpenBracket => "BracketLeft".into(),
        K::CloseBracket => "BracketRight".into(),
        K::Comma => "Comma".into(),
        K::Period => "Period".into(),
        K::Slash => "Slash".into(),
        K::Backslash => "Backslash".into(),
        K::Semicolon => "Semicolon".into(),
        K::Quote => "Quote".into(),
        K::Minus => "Minus".into(),
        K::Equals => "Equal".into(),
        K::Backtick => "Backquote".into(),
        K::Space => "Space".into(),
        K::ArrowUp => "ArrowUp".into(),
        K::ArrowDown => "ArrowDown".into(),
        K::ArrowLeft => "ArrowLeft".into(),
        K::ArrowRight => "ArrowRight".into(),
        K::Home | K::End | K::PageUp | K::PageDown | K::Insert => format!("{k:?}"),
        _ if n.len() == 1 && n.as_bytes()[0].is_ascii_uppercase() => format!("Key{n}"),
        _ if n.len() == 1 && n.as_bytes()[0].is_ascii_digit() => format!("Digit{n}"),
        _ if n.starts_with('F') && n[1..].parse::<u8>().is_ok_and(|v| v <= 24) => n.to_string(),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_have_names() {
        assert_eq!(code(egui::Key::L).as_deref(), Some("KeyL"));
        assert_eq!(code(egui::Key::Num7).as_deref(), Some("Digit7"));
        assert_eq!(code(egui::Key::F9).as_deref(), Some("F9"));
        assert_eq!(code(egui::Key::OpenBracket).as_deref(), Some("BracketLeft"));
        assert_eq!(code(egui::Key::PageUp).as_deref(), Some("PageUp"));
        assert_eq!(code(egui::Key::Tab), None);
    }
}
