use crate::palette::Rgb;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LightMotion {
    /// The band travels around the screen.
    Flow,
    /// It travels, and swells with the music.
    MusicSync,
    /// The whole edge is lit and breathes slowly.
    Still,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LightColors {
    Cover,
    One,
    Two,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Light {
    pub on: bool,
    pub motion: LightMotion,
    pub colors: LightColors,
    pub color_a: Rgb,
    pub color_b: Rgb,
    pub thickness: f32,
    pub glow: f32,
    pub brightness: f32,
    pub speed: f32,
    /// Stop above the taskbar instead of running over it.
    pub avoid_taskbar: bool,
    /// Lit even when nothing is playing.
    pub always: bool,
}

impl Default for Light {
    fn default() -> Self {
        Light {
            on: true,
            motion: LightMotion::MusicSync,
            colors: LightColors::Cover,
            color_a: Rgb::hex(0xe0508a),
            color_b: Rgb::hex(0xe8253a),
            thickness: 0.5,
            glow: 0.5,
            brightness: 1.0,
            speed: 0.5,
            avoid_taskbar: false,
            always: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Backdrop {
    Black,
    /// The cover's colours, moving slowly.
    Cover,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stage {
    pub clock: bool,
    pub backdrop: Backdrop,
    /// Lock Windows when the stage is dismissed.
    pub lock_on_exit: bool,
}

impl Default for Stage {
    fn default() -> Self {
        Stage { clock: true, backdrop: Backdrop::Black, lock_on_exit: false }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub on: bool,
    /// Lyrics over the desktop; the light has its own switch.
    pub lyrics: bool,
    pub style: String,
    pub font: String,
    pub size: f32,
    /// Where the lyrics sit, as a share of the screen.
    pub position: (f32, f32),
    pub match_cover: bool,
    pub lyric: Rgb,
    pub highlight: Rgb,
    pub secondary: Rgb,
    pub icons: bool,
    pub motion_blur: bool,
    /// Soft dark halo, so words stay readable over bright windows.
    pub shadow: f32,
    pub glow: f32,
    pub opacity: f32,
    /// Displays switched off, by name.
    pub hidden_displays: Vec<String>,
    pub light_hidden_displays: Vec<String>,
    pub keep_awake: bool,
    pub start_with_windows: bool,
    pub hide_when_paused: bool,
    pub hide_in_fullscreen: bool,
    pub follow_browsers: bool,
    /// Frames per second; 0 follows the display.
    pub fps: u32,
    /// Seconds, for every song. Positive shows words later.
    pub offset: f64,
    /// Seconds, per song.
    pub song_offsets: BTreeMap<String, f64>,
    /// Also ask NetEase, which often has word times.
    pub word_sources: bool,
    pub light: Light,
    pub stage: Stage,
    pub hotkeys: BTreeMap<String, String>,
    /// Has been told that closing the window leaves Lyra running.
    pub told_tray: bool,
}

pub const DEFAULT_HOTKEYS: [(&str, &str, &str); 7] = [
    ("toggle", "Turn Lyra on or off", "Ctrl+Alt+KeyL"),
    ("light", "Edge light on or off", "Ctrl+Alt+KeyG"),
    ("stage", "Open or close the stage", "Ctrl+Alt+KeyK"),
    ("next_style", "Next style", "Ctrl+Alt+Period"),
    ("prev_style", "Previous style", "Ctrl+Alt+Comma"),
    ("later", "Lyrics later", "Ctrl+Alt+BracketRight"),
    ("earlier", "Lyrics earlier", "Ctrl+Alt+BracketLeft"),
];

impl Default for Settings {
    fn default() -> Self {
        let red = Rgb::hex(0xff8a84);
        Settings {
            on: true,
            lyrics: true,
            style: "butter".into(),
            font: "sans".into(),
            size: 1.0,
            position: (0.5, 0.5),
            match_cover: true,
            lyric: red,
            highlight: red,
            secondary: Rgb::hex(0xc24b49),
            icons: true,
            motion_blur: true,
            shadow: 0.35,
            glow: 0.0,
            opacity: 1.0,
            hidden_displays: Vec::new(),
            light_hidden_displays: Vec::new(),
            keep_awake: false,
            start_with_windows: false,
            hide_when_paused: true,
            hide_in_fullscreen: true,
            follow_browsers: false,
            fps: 0,
            offset: 0.0,
            song_offsets: BTreeMap::new(),
            word_sources: true,
            light: Light::default(),
            stage: Stage::default(),
            hotkeys: DEFAULT_HOTKEYS.iter().map(|(id, _, k)| (id.to_string(), k.to_string())).collect(),
            told_tray: false,
        }
    }
}

impl Settings {
    /// Reads saved settings. A damaged file is set aside, never overwritten.
    pub fn load(path: &Path) -> Settings {
        let Ok(text) = std::fs::read_to_string(path) else { return Settings::default() };
        match serde_json::from_str::<Settings>(&text) {
            Ok(s) => s.sane(),
            Err(_) => {
                let _ = std::fs::rename(path, path.with_extension("damaged.json"));
                Settings::default()
            }
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // Write beside it, then swap, so a crash cannot leave half a file.
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(&tmp, path)
    }

    fn sane(mut self) -> Settings {
        let num = |v: f32, lo: f32, hi: f32, d: f32| if v.is_finite() { v.clamp(lo, hi) } else { d };
        self.size = num(self.size, 0.4, 2.2, 1.0);
        self.opacity = num(self.opacity, 0.1, 1.0, 1.0);
        self.shadow = num(self.shadow, 0.0, 1.0, 0.35);
        self.glow = num(self.glow, 0.0, 1.0, 0.0);
        self.position = (num(self.position.0, 0.05, 0.95, 0.5), num(self.position.1, 0.05, 0.95, 0.5));
        let l = &mut self.light;
        l.thickness = num(l.thickness, 0.0, 1.0, 0.5);
        l.glow = num(l.glow, 0.0, 1.0, 0.5);
        l.brightness = num(l.brightness, 0.05, 1.0, 1.0);
        l.speed = num(l.speed, 0.0, 1.0, 0.5);
        if !self.offset.is_finite() {
            self.offset = 0.0;
        }
        self.song_offsets.retain(|_, v| v.is_finite() && v.abs() > 0.001);
        for (id, _, key) in DEFAULT_HOTKEYS {
            self.hotkeys.entry(id.into()).or_insert_with(|| key.into());
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_old_and_damaged_files() {
        let dir = std::env::temp_dir().join(format!("lyra-settings-{}", std::process::id()));
        let path = dir.join("settings.json");
        let s = Settings { size: 1.3, style: "rose".into(), ..Default::default() };
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path), s);
        // From an older version, with less in it, and a silly value.
        std::fs::write(&path, r#"{"style":"wall","size":900,"light":{"on":false}}"#).unwrap();
        let old = Settings::load(&path);
        assert_eq!((old.style.as_str(), old.size, old.light.on), ("wall", 2.2, false));
        assert_eq!(old.hotkeys.len(), DEFAULT_HOTKEYS.len());
        std::fs::write(&path, "{ nope").unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
        assert!(dir.join("settings.damaged.json").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
