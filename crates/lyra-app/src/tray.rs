//! The icon by the clock, and shortcuts that work in any program.

use lyra_core::chain::Change;
use lyra_core::Settings;

/// Something the listener asked for, from the tray, a shortcut or the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Toggle,
    Lyrics,
    Light,
    Stage,
    NextStyle,
    PreviousStyle,
    Later,
    Earlier,
    Style(usize),
    /// Other styles within a song, or not.
    Within,
    /// What the style does when a song is over.
    After(Change),
    Demo,
    /// Asks for a picture to put behind the stage.
    Picture,
    Show,
    Quit,
}

#[cfg_attr(not(windows), allow(dead_code))]
const AFTER: [(&str, Change, &str); 4] = [
    ("after-never", Change::Never, "The same style"),
    ("after-order", Change::InOrder, "The next in my list"),
    ("after-random", Change::Random, "Surprise me"),
    ("after-fit", Change::Fit, "Fit the song"),
];

pub fn shortcut(id: &str) -> Option<Act> {
    Some(match id {
        "toggle" => Act::Toggle,
        "light" => Act::Light,
        "stage" => Act::Stage,
        "next_style" => Act::NextStyle,
        "prev_style" => Act::PreviousStyle,
        "later" => Act::Later,
        "earlier" => Act::Earlier,
        _ => return None,
    })
}

/// "Ctrl+Alt+KeyL" as a person would write it.
pub fn spell(keys: &str) -> String {
    let one = |k: &str| match k {
        "BracketLeft" => "[".into(),
        "BracketRight" => "]".into(),
        "Comma" => ",".into(),
        "Period" => ".".into(),
        "Slash" => "/".into(),
        "Backslash" => "\\".into(),
        "Semicolon" => ";".into(),
        "Quote" => "'".into(),
        "Minus" => "-".into(),
        "Equal" => "=".into(),
        "Backquote" => "`".into(),
        "Super" => "Win".into(),
        k => k.trim_start_matches("Key").trim_start_matches("Digit").trim_start_matches("Arrow").to_string(),
    };
    keys.split('+').map(one).collect::<Vec<String>>().join(" + ")
}

#[cfg(windows)]
pub use win::{Keys, Tray};
#[cfg(not(windows))]
pub use other::{Keys, Tray};

#[cfg(windows)]
mod win {
    use super::*;
    use global_hotkey::hotkey::HotKey;
    use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
    use lyra_core::settings::DEFAULT_HOTKEYS;
    use std::collections::HashMap;
    use std::str::FromStr;
    use std::sync::{Arc, Mutex};
    use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

    pub struct Tray {
        icon: TrayIcon,
        on: CheckMenuItem,
        lyrics: CheckMenuItem,
        light: CheckMenuItem,
        styles: Vec<CheckMenuItem>,
        within: CheckMenuItem,
        after: Vec<CheckMenuItem>,
    }

    impl Tray {
        pub fn new(send: impl Fn(Act) + Send + Sync + Clone + 'static) -> Option<Tray> {
            let on = CheckMenuItem::with_id("on", "Lyra is on", true, true, None);
            let lyrics = CheckMenuItem::with_id("lyrics", "Lyrics", true, true, None);
            let light = CheckMenuItem::with_id("light", "Edge light", true, true, None);
            let styles: Vec<CheckMenuItem> = lyra_engine::STYLES
                .iter()
                .enumerate()
                .map(|(i, s)| CheckMenuItem::with_id(format!("style-{i}"), s.name, true, false, None))
                .collect();
            let list = Submenu::new("Style", true);
            let mut group = "";
            for (item, info) in styles.iter().zip(lyra_engine::STYLES) {
                if !group.is_empty() && group != info.group {
                    list.append(&PredefinedMenuItem::separator()).ok()?;
                }
                group = info.group;
                list.append(item).ok()?;
            }
            let within = CheckMenuItem::with_id("within", "Change with the song", true, true, None);
            let after: Vec<CheckMenuItem> = AFTER.iter().map(|(id, _, name)| CheckMenuItem::with_id(*id, *name, true, false, None)).collect();
            let then = Submenu::new("After each song", true);
            for item in &after {
                then.append(item).ok()?;
            }
            let menu = Menu::with_items(&[
                &on,
                &PredefinedMenuItem::separator(),
                &lyrics,
                &light,
                &list,
                &within,
                &then,
                &MenuItem::with_id("stage", "Open the stage", true, None),
                &PredefinedMenuItem::separator(),
                &MenuItem::with_id("show", "Open Lyra", true, None),
                &MenuItem::with_id("quit", "Quit", true, None),
            ])
            .ok()?;
            let click = send.clone();
            MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| {
                let id = e.id().0.as_str();
                let act = match id {
                    "on" => Act::Toggle,
                    "lyrics" => Act::Lyrics,
                    "light" => Act::Light,
                    "within" => Act::Within,
                    "stage" => Act::Stage,
                    "show" => Act::Show,
                    "quit" => Act::Quit,
                    _ => match (AFTER.iter().find(|a| a.0 == id), id.strip_prefix("style-").and_then(|n| n.parse().ok())) {
                        (Some(a), _) => Act::After(a.1),
                        (_, Some(i)) => Act::Style(i),
                        _ => return,
                    },
                };
                click(act);
            })));
            TrayIconEvent::set_event_handler(Some(move |e| {
                if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                    send(Act::Show);
                }
            }));
            let icon = TrayIconBuilder::new()
                .with_menu(Box::new(menu))
                .with_menu_on_left_click(false)
                .with_tooltip("Lyra")
                .with_icon(picture(true)?)
                .build()
                .ok()?;
            Some(Tray { icon, on, lyrics, light, styles, within, after })
        }

        /// Makes the ticks match the settings.
        pub fn sync(&self, s: &Settings, tip: &str) {
            self.on.set_checked(s.on);
            self.lyrics.set_checked(s.lyrics);
            self.light.set_checked(s.light.on);
            let now = lyra_engine::styles::index(&s.style);
            for (i, item) in self.styles.iter().enumerate() {
                item.set_checked(i == now);
            }
            self.within.set_checked(s.within.on);
            for (item, (_, change, _)) in self.after.iter().zip(AFTER) {
                item.set_checked(change == s.chain.change);
            }
            let _ = self.icon.set_icon(picture(s.on));
            let _ = self.icon.set_tooltip(Some(tip));
        }
    }

    /// Grey when Lyra is off.
    fn picture(on: bool) -> Option<Icon> {
        let mut px = crate::logo(include_bytes!("../../../assets/logo/tray.png"))?;
        if !on {
            for p in px.0.chunks_exact_mut(4) {
                let v = (p[0] as u32 * 54 + p[1] as u32 * 183 + p[2] as u32 * 19) / 256;
                p[..3].fill(v as u8);
            }
        }
        Icon::from_rgba(px.0, px.1, px.1).ok()
    }

    pub struct Keys {
        manager: Option<GlobalHotKeyManager>,
        held: Vec<HotKey>,
        acts: Arc<Mutex<HashMap<u32, Act>>>,
    }

    impl Keys {
        pub fn new(send: impl Fn(Act) + Send + Sync + 'static) -> Keys {
            let acts: Arc<Mutex<HashMap<u32, Act>>> = Arc::default();
            let map = acts.clone();
            GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
                if e.state() == HotKeyState::Pressed {
                    if let Some(a) = map.lock().unwrap().get(&e.id()) {
                        send(*a);
                    }
                }
            }));
            Keys { manager: GlobalHotKeyManager::new().ok(), held: Vec::new(), acts }
        }

        /// Claims the shortcuts. Returns the ones another program already has.
        pub fn set(&mut self, settings: Option<&Settings>) -> Vec<String> {
            let Some(m) = &self.manager else { return Vec::new() };
            for k in self.held.drain(..) {
                let _ = m.unregister(k);
            }
            let mut acts = self.acts.lock().unwrap();
            acts.clear();
            let mut failed = Vec::new();
            for (id, _, _) in DEFAULT_HOTKEYS {
                let Some(keys) = settings.and_then(|s| s.hotkeys.get(id)).filter(|k| !k.is_empty()) else { continue };
                match (HotKey::from_str(keys), shortcut(id)) {
                    (Ok(k), Some(act)) if m.register(k).is_ok() => {
                        acts.insert(k.id(), act);
                        self.held.push(k);
                    }
                    _ => failed.push(id.to_string()),
                }
            }
            failed
        }
    }
}

#[cfg(not(windows))]
mod other {
    use super::*;
    pub struct Tray;
    impl Tray {
        pub fn new(_: impl Fn(Act) + Send + Sync + Clone + 'static) -> Option<Tray> {
            None
        }
        pub fn sync(&self, _: &Settings, _: &str) {}
    }
    pub struct Keys;
    impl Keys {
        pub fn new(_: impl Fn(Act) + Send + Sync + 'static) -> Keys {
            Keys
        }
        pub fn set(&mut self, _: Option<&Settings>) -> Vec<String> {
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shortcut_does_something_and_reads_well() {
        for (id, _, keys) in lyra_core::settings::DEFAULT_HOTKEYS {
            assert!(shortcut(id).is_some(), "{id}");
            assert!(!spell(keys).contains("Key") && !spell(keys).contains("Bracket"), "{keys}");
        }
        assert_eq!(spell("Ctrl+Alt+KeyL"), "Ctrl + Alt + L");
        assert_eq!(spell("Ctrl+Shift+ArrowUp"), "Ctrl + Shift + Up");
    }

    #[test]
    #[cfg(windows)]
    fn default_shortcuts_parse() {
        for (_, _, keys) in lyra_core::settings::DEFAULT_HOTKEYS {
            keys.parse::<global_hotkey::hotkey::HotKey>().unwrap();
        }
    }
}
