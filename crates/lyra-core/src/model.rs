use serde::{Deserialize, Serialize};

/// The song a player says it is playing.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Seconds. Zero when the player does not say.
    pub duration: f64,
}

impl Track {
    pub fn is_empty(&self) -> bool {
        self.title.trim().is_empty()
    }

    /// Stable across restarts, so it can name cache files and saved offsets.
    pub fn key(&self) -> String {
        let id = format!(
            "{}\u{1f}{}",
            crate::matcher::normalize(&self.title),
            crate::matcher::normalize(&self.artist)
        );
        // FNV-1a, 64 bit.
        let hash = id.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
            (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3)
        });
        format!("{hash:016x}")
    }
}

/// How precisely the source timed the lyrics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Sync {
    /// Words only, no times.
    Plain,
    /// Each line has a start; word times are estimated.
    Line,
    /// Each word has its own time.
    Word,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Word {
    pub text: String,
    pub start: f64,
    pub end: f64,
    /// False when the next word follows without a space, as in Chinese and Japanese.
    pub space_after: bool,
}

/// What the parts of a song are called.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Section {
    /// Some part or other: there was only a blank line.
    Any,
    Intro,
    Verse,
    /// What leads up to a chorus.
    Lead,
    Chorus,
    Bridge,
    Outro,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub start: f64,
    pub end: f64,
    pub words: Vec<Word>,
    /// Second voice in a duet; Messages puts it on the other side.
    #[serde(default)]
    pub other_voice: bool,
    /// Who sings it, counted from 0 in the order they come in.
    #[serde(default, skip_serializing_if = "is_first")]
    pub singer: u8,
    /// The part of the song that begins here, where the source says so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opens: Option<Section>,
    /// How many of those who wrote the song down have a part begin here, from 0 to 1. Nothing
    /// if they were not asked.
    #[serde(default, skip_serializing_if = "is_nobody")]
    pub agreed: f32,
}

fn is_first(singer: &u8) -> bool {
    *singer == 0
}

fn is_nobody(share: &f32) -> bool {
    *share == 0.0
}

impl Line {
    pub fn text(&self) -> String {
        let mut out = String::new();
        for (i, w) in self.words.iter().enumerate() {
            out.push_str(&w.text);
            if w.space_after && i + 1 < self.words.len() {
                out.push(' ');
            }
        }
        out
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lyrics {
    pub lines: Vec<Line>,
    pub sync: Sync,
    /// Where they came from, shown in the app.
    pub source: String,
}

impl Lyrics {
    pub fn text(&self) -> String {
        self.lines.iter().map(Line::text).collect::<Vec<_>>().join("\n")
    }

    /// Whether more than one is singing, as far as the source says.
    pub fn voices(&self) -> bool {
        self.lines.iter().any(|l| l.singer != self.lines[0].singer)
    }

    /// Everything later by so many seconds, or sooner.
    pub fn shift(&mut self, by: f64) {
        let spans = self.lines.iter_mut().flat_map(|l| {
            let words = l.words.iter_mut().map(|w| (&mut w.start, &mut w.end));
            words.chain(std::iter::once((&mut l.start, &mut l.end)))
        });
        for (start, end) in spans {
            *start = (*start + by).max(0.0);
            *end = (*end + by).max(*start + 0.01);
        }
    }
}
