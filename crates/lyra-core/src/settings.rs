use crate::chain::Chain;
use crate::palette::Rgb;
use serde::{Deserialize, Serialize};
use serde_json::Value;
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
    /// The album art's, whatever the words have.
    Cover,
    /// Those of the words.
    Lyrics,
    One,
    Two,
}

/// Where the light is at the edge the taskbar is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Taskbar {
    /// It passes behind the taskbar.
    Behind,
    /// It runs over it.
    Over,
    /// It turns the corner before it.
    Beside,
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
    pub taskbar: Taskbar,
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
            taskbar: Taskbar::Behind,
            always: false,
        }
    }
}

/// Where the other styles within a song come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pick {
    /// What suits the song, and that part of it.
    Fit,
    /// Only the listener's own list, which is also the one for [`Chain`].
    Listed,
    /// Any.
    Any,
}

/// Other styles within a song, with a cut from one to the next.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Within {
    pub on: bool,
    /// With every new verse, chorus or bridge.
    pub verses: bool,
    /// Whenever another voice takes over.
    pub singers: bool,
    /// For a moment when the words call for one: a spider for its web.
    pub words: bool,
    pub pick: Pick,
    /// How far the camera goes from one to the next: 0 is little more than a fade.
    pub moves: f32,
}

impl Default for Within {
    fn default() -> Self {
        Within { on: true, verses: true, singers: true, words: true, pick: Pick::Fit, moves: 0.7 }
    }
}

/// What is behind the lyrics on the stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Backdrop {
    Black,
    /// The album art itself.
    Art,
    /// Only the cover's colours, moving slowly.
    Cover,
    /// A picture of the listener's own.
    Picture,
}

/// How the stage tells the time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClockFace {
    Classic,
    Stacked,
    Flip,
    Dial,
    Words,
    /// In the corner.
    Small,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stage {
    pub clock: bool,
    pub face: ClockFace,
    /// The clock is made of clear glass that bends what is behind it.
    pub glass: bool,
    /// How thick that glass is, 0 to 1. At 0.6 it is that of a Mac.
    pub glass_thickness: f32,
    /// The cover, title and progress in the corner.
    pub now_playing: bool,
    pub backdrop: Backdrop,
    /// The file for [`Backdrop::Picture`].
    pub picture: String,
    pub blur: f32,
    /// How much of the picture shows over black.
    pub opacity: f32,
    /// Shade over the picture, deepest behind the words.
    pub darkness: f32,
    /// Lock Windows when the stage is dismissed.
    pub lock_on_exit: bool,
}

impl Default for Stage {
    fn default() -> Self {
        Stage {
            clock: true,
            face: ClockFace::Classic,
            glass: true,
            glass_thickness: 0.6,
            now_playing: true,
            backdrop: Backdrop::Art,
            picture: String::new(),
            blur: 0.6,
            opacity: 0.85,
            darkness: 0.5,
            lock_on_exit: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub on: bool,
    /// Lyrics over the desktop; the light has its own switch.
    pub lyrics: bool,
    pub style: String,
    /// Whether another style comes with the next song.
    pub chain: Chain,
    /// Whether others come within a song.
    pub within: Within,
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
    /// How much the camera moves around the words, 0 to 1.
    pub camera: f32,
    /// How unsteady it is in the styles that have one, 0 to 1.
    pub shake: f32,
    /// How restless letters become when they stay up long, 0 to 1.
    pub fidget: f32,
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
            chain: Chain::default(),
            within: Within::default(),
            font: "sans".into(),
            size: 1.0,
            position: (0.5, 0.5),
            match_cover: true,
            lyric: red,
            highlight: red,
            secondary: Rgb::hex(0xc24b49),
            icons: true,
            motion_blur: true,
            camera: 0.5,
            shake: 0.5,
            fidget: 0.5,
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
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Settings::default(),
            Err(_) => Vec::new(),
        };
        match serde_json::from_slice::<Value>(&bytes) {
            Ok(saved @ Value::Object(_)) => Settings::mend(saved).sane(),
            _ => {
                let _ = std::fs::rename(path, path.with_extension("damaged.json"));
                Settings::default()
            }
        }
    }

    /// Takes every saved value that still makes sense. One that does not, from another
    /// version or a slip of the hand, costs only itself.
    fn mend(mut saved: Value) -> Settings {
        // Until 0.1 this was a yes or no.
        if saved["light"]["avoid_taskbar"] == true && saved["light"]["taskbar"].is_null() {
            saved["light"]["taskbar"] = "Beside".into();
        }
        // And black was simply how the stage came, before it had anything better to show.
        if let Some(stage) = saved["stage"].as_object_mut() {
            if !stage.contains_key("face") && stage.get("backdrop").is_some_and(|b| b == "Black") {
                stage.remove("backdrop");
            }
        }
        if let Ok(s) = Settings::deserialize(&saved) {
            return s;
        }
        let fits = |v: &Value| Settings::deserialize(v).is_ok();
        let mut good = Value::Object(Default::default());
        for (key, value) in saved.as_object().into_iter().flatten() {
            good[key] = value.clone();
            if fits(&good) {
                continue;
            }
            good[key] = Value::Object(Default::default());
            if !fits(&good) {
                good.as_object_mut().unwrap().remove(key);
                continue;
            }
            for (inner, value) in value.as_object().into_iter().flatten() {
                good[key][inner] = value.clone();
                if !fits(&good) {
                    good[key].as_object_mut().unwrap().remove(inner);
                }
            }
        }
        Settings::deserialize(&good).unwrap_or_default()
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
        self.camera = num(self.camera, 0.0, 1.0, 0.5);
        self.shake = num(self.shake, 0.0, 1.0, 0.5);
        self.within.moves = num(self.within.moves, 0.0, 1.0, 0.7);
        self.fidget = num(self.fidget, 0.0, 1.0, 0.5);
        self.shadow = num(self.shadow, 0.0, 1.0, 0.35);
        self.glow = num(self.glow, 0.0, 1.0, 0.0);
        self.position = (num(self.position.0, 0.05, 0.95, 0.5), num(self.position.1, 0.05, 0.95, 0.5));
        let l = &mut self.light;
        l.thickness = num(l.thickness, 0.0, 1.0, 0.5);
        l.glow = num(l.glow, 0.0, 1.0, 0.5);
        l.brightness = num(l.brightness, 0.05, 1.0, 1.0);
        l.speed = num(l.speed, 0.0, 1.0, 0.5);
        let g = &mut self.stage;
        g.glass_thickness = num(g.glass_thickness, 0.0, 1.0, 0.6);
        g.blur = num(g.blur, 0.0, 1.0, 0.6);
        g.opacity = num(g.opacity, 0.0, 1.0, 0.85);
        g.darkness = num(g.darkness, 0.0, 1.0, 0.5);
        if !self.offset.is_finite() {
            self.offset = 0.0;
        }
        let mut seen = std::collections::BTreeSet::new();
        self.chain.styles.retain(|s| seen.insert(s.clone()));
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
    use crate::chain::Change;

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

    #[test]
    fn one_bad_value_costs_only_itself() {
        let read = |s: &str| Settings::mend(serde_json::from_str(s).unwrap()).sane();
        let s = read(
            r#"{"style":"wall","size":"huge","fps":-3,"new thing":[1],
                "light":{"motion":"Swirl","speed":0.9,"avoid_taskbar":true},
                "stage":{"backdrop":"Hologram","clock":false},"hotkeys":7,
                "chain":{"change":"Backwards","styles":["web","rose","web"]},"fidget":3,
                "within":{"pick":"Sometimes","singers":false,"moves":-2},"camera":0.9}"#,
        );
        assert_eq!((s.style.as_str(), s.size, s.fps), ("wall", 1.0, 0));
        assert_eq!((s.light.motion, s.light.speed, s.light.taskbar), (LightMotion::MusicSync, 0.9, Taskbar::Beside));
        assert_eq!((s.stage.backdrop, s.stage.clock), (Stage::default().backdrop, false));
        assert_eq!(s.hotkeys, Settings::default().hotkeys);
        assert_eq!((s.chain.change, s.chain.styles, s.fidget), (Change::Never, vec!["web".into(), "rose".into()], 1.0));
        assert_eq!((s.within, s.camera), (Within { singers: false, moves: 0.0, ..Default::default() }, 0.9));
    }

    #[test]
    fn a_stage_from_0_1_gets_the_new_background() {
        let stage = |s: &str| Settings::mend(serde_json::from_str(s).unwrap()).stage;
        let old = stage(r#"{"stage":{"clock":false,"backdrop":"Black","lock_on_exit":true}}"#);
        assert_eq!(old, Stage { clock: false, lock_on_exit: true, ..Stage::default() });
        assert_eq!(old.backdrop, Backdrop::Art);
        assert_eq!(stage(r#"{"stage":{"backdrop":"Cover"}}"#).backdrop, Backdrop::Cover);
        // Chosen since: it stays.
        assert_eq!(stage(r#"{"stage":{"backdrop":"Black","face":"Classic"}}"#).backdrop, Backdrop::Black);
    }
}
