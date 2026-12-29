//! Fonts, shaping, and the atlas of distance fields that glyphs and icons are drawn from.
//!
//! A distance field stays sharp at any size and angle, can be thickened, and can
//! be blurred, all in the shader, which is what lets every letter move on its own.

use glam::{vec2, Vec2};
use lyra_core::icons::{self, Icon};
use lyra_core::quick::QuickMap;
use rustybuzz::ttf_parser::{self, GlyphId, OutlineBuilder};
use std::collections::HashSet;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::thread::JoinHandle;

/// Atlas pixels per em, and how far outside a shape its field reaches.
pub const EM: f32 = 96.0;
pub const SPREAD: f32 = 24.0;
/// Side of the atlas, which doubles once if a song needs more letters than fit.
pub const ATLAS: u32 = 2048;
/// Between the words of a line, in ems.
const SPACE: f32 = 0.26;

pub type FontId = u16;

macro_rules! font {
    ($f:literal) => {
        include_bytes!(concat!("../../../assets/fonts/", $f))
    };
}

fn system_fonts() -> fontdb::Database {
    let mut db = fontdb::Database::new();
    db.load_system_fonts();
    db
}

/// The built-in typefaces: id, name in the app, data.
pub const FACES: [(&str, &str, &[u8]); 8] = [
    ("sans", "Clean", font!("InterDisplay-SemiBold.otf")),
    ("grotesk", "Grotesk", font!("SpaceGrotesk-Bold.ttf")),
    ("rounded", "Rounded", font!("Nunito-ExtraBold.ttf")),
    ("serif", "Serif", font!("InstrumentSerif-Regular.ttf")),
    ("display", "Display", font!("PlayfairDisplay-Bold.ttf")),
    ("condensed", "Condensed", font!("BebasNeue-Regular.ttf")),
    ("hand", "Handwritten", font!("Caveat-Bold.ttf")),
    ("mono", "Mono", font!("JetBrainsMono-SemiBold.ttf")),
];
const EXTRA: [(&str, &[u8]); 2] =
    [("sans-light", font!("InterDisplay-Light.otf")), ("sans-medium", font!("Inter-Medium.otf"))];

/// Tried in order when the chosen face lacks a character.
const FALLBACK: [&str; 16] = [
    "Segoe UI Semibold", "Segoe UI", "Nirmala UI", "Yu Gothic UI", "Microsoft YaHei UI", "Malgun Gothic",
    "Leelawadee UI", "Microsoft JhengHei UI", "Segoe UI Symbol", "Ebrima", "Gadugi", "Arial",
    "Noto Sans", "Noto Sans Devanagari", "Noto Sans CJK JP", "DejaVu Sans",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shape {
    Glyph(FontId, u16),
    Icon(Icon),
}

struct Face {
    face: rustybuzz::Face<'static>,
    scale: f32,
}

#[derive(Clone, Debug)]
pub struct Letter {
    pub glyphs: Vec<(Shape, Vec2)>,
    /// Left edge and width, in ems.
    pub x: f32,
    pub w: f32,
}

/// A shaped run of text. Measures are in ems.
#[derive(Clone, Debug)]
pub struct Shaped {
    pub letters: Vec<Letter>,
    pub width: f32,
    pub cap: f32,
    /// The furthest its letters reach above and below the baseline, accents and all. At least
    /// from the baseline to the height of a capital.
    pub top: f32,
    pub low: f32,
    /// Letters connect (Arabic) or stack (Indic), so they should move together more.
    pub joined: bool,
    pub rtl: bool,
}

impl Shaped {
    /// The place of the letter that is read `k`th, counted from the left, and the other way
    /// round.
    pub fn read(&self, k: usize) -> usize {
        if self.rtl { self.letters.len() - 1 - k } else { k }
    }
}

/// Puts the words of a row where they are read. Each has its left end, its width, and whether
/// it is read from right to left; they come one after another from the left, in the order they
/// are sung. `rtl` if the row as a whole runs from right to left.
pub fn settle(words: &mut [(f32, f32, bool)], rtl: bool) {
    let turn = |words: &mut [(f32, f32, bool)]| {
        let ends = words.iter().fold((f32::MAX, f32::MIN), |e, w| (e.0.min(w.0), e.1.max(w.0 + w.1)));
        words.iter_mut().for_each(|w| w.0 = ends.0 + ends.1 - w.0 - w.1);
    };
    if rtl {
        turn(words);
    }
    // Words of the other kind keep an order of their own.
    words.chunk_by_mut(|a, b| a.2 == b.2).filter(|run| run[0].2 != rtl).for_each(turn);
}

#[derive(Clone, Copy, Debug)]
pub struct Entry {
    /// Texel rectangle in the atlas.
    pub uv: [f32; 4],
    /// Where that rectangle sits around the origin, in ems, y down.
    pub min: Vec2,
    pub max: Vec2,
}

struct Bitmap {
    w: u32,
    h: u32,
    min: Vec2,
    data: Vec<u16>,
}

pub struct Upload {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub data: Vec<u16>,
}

/// Looked up by text without having to own it.
type ByText<T> = QuickMap<Box<str>, Arc<T>>;

pub struct Text {
    faces: Vec<Arc<Face>>,
    names: QuickMap<String, Option<FontId>>,
    system: Option<fontdb::Database>,
    /// The same while another thread is looking through them.
    reading: Option<JoinHandle<fontdb::Database>>,
    fallback: QuickMap<char, Option<FontId>>,
    /// Characters that Chinese and Japanese share look different in each.
    chinese: bool,
    /// Words and whole lines, by font.
    shaped: Vec<ByText<Shaped>>,
    lines: Vec<ByText<Shaped>>,
    /// By font and spacing.
    dotted: QuickMap<(FontId, u32), ByText<Vec<Vec2>>>,
    atlas: QuickMap<Shape, Option<Entry>>,
    pub side: u32,
    /// Shelf packing: next free x, shelf top, shelf height.
    pen: (u32, u32, u32),
    pub uploads: Vec<Upload>,
    /// Goes up when the atlas is emptied and old entries stop being valid.
    pub generation: u32,
    warming: Vec<Receiver<(Shape, Option<Bitmap>)>>,
    /// How many quads the last picture took, to make room for the next.
    pub(crate) room: usize,
}

impl Default for Text {
    fn default() -> Self {
        Self::new()
    }
}

impl Text {
    pub fn new() -> Self {
        let mut t = Text {
            faces: Vec::new(),
            names: QuickMap::default(),
            system: None,
            reading: None,
            fallback: QuickMap::default(),
            chinese: false,
            shaped: Vec::new(),
            lines: Vec::new(),
            dotted: QuickMap::default(),
            atlas: QuickMap::default(),
            side: ATLAS,
            pen: (1, 1, 0),
            uploads: Vec::new(),
            generation: 0,
            warming: Vec::new(),
            room: 64,
        };
        for (name, data) in FACES.iter().map(|f| (f.0, f.2)).chain(EXTRA) {
            let id = t.add(data, 0);
            t.names.insert(name.into(), id);
        }
        t
    }

    fn add(&mut self, data: &'static [u8], index: u32) -> Option<FontId> {
        let face = rustybuzz::Face::from_slice(data, index)?;
        let scale = 1.0 / face.units_per_em() as f32;
        self.faces.push(Arc::new(Face { face, scale }));
        Some((self.faces.len() - 1) as FontId)
    }

    /// Looks through the installed fonts in the background, so that nothing waits for it later.
    pub fn read_fonts(&mut self) {
        if self.system.is_none() && self.reading.is_none() {
            self.reading = Some(std::thread::spawn(system_fonts));
        }
    }

    fn system(&mut self) -> &mut fontdb::Database {
        if self.system.is_none() {
            let read = self.reading.take().and_then(|r| r.join().ok());
            self.system = Some(read.unwrap_or_else(system_fonts));
        }
        self.system.as_mut().unwrap()
    }

    /// Names of the fonts installed on this computer.
    pub fn installed(&mut self) -> Vec<String> {
        let mut names: Vec<String> =
            self.system().faces().filter_map(|f| f.families.first().map(|n| n.0.clone())).collect();
        names.sort_by_key(|n| n.to_lowercase());
        names.dedup();
        names.retain(|n| !n.starts_with('.') && !n.starts_with('@'));
        names
    }

    /// A built-in face by id, or an installed font by family name.
    pub fn font(&mut self, name: &str) -> FontId {
        if let Some(id) = self.names.get(name) {
            return id.unwrap_or(0);
        }
        let id = self.load_family(name, 700);
        self.names.insert(name.to_string(), id);
        id.unwrap_or(0)
    }

    fn load_family(&mut self, name: &str, weight: u16) -> Option<FontId> {
        let id = self.system().query(&fontdb::Query {
            families: &[fontdb::Family::Name(name)],
            weight: fontdb::Weight(weight),
            ..Default::default()
        })?;
        self.load_id(id)
    }

    fn load_id(&mut self, id: fontdb::ID) -> Option<FontId> {
        // Kept for the life of the app, but as part of the file: some are twenty megabytes.
        // SAFETY: no one rewrites an installed font in place, and Windows does not let a file
        // be cut short or deleted while it is mapped.
        let (data, index) = unsafe { self.system().make_shared_face_data(id) }?;
        self.add((**Box::leak(Box::new(data))).as_ref(), index)
    }

    fn has(&self, font: FontId, c: char) -> bool {
        self.faces[font as usize].face.glyph_index(c).is_some()
    }

    fn face_for(&mut self, font: FontId, c: char) -> Option<FontId> {
        if self.has(font, c) {
            return Some(font);
        }
        if let Some(f) = self.fallback.get(&c) {
            return *f;
        }
        let mut found = (0..FACES.len() as FontId).find(|&f| self.has(f, c));
        if found.is_none() {
            let first: &[&str] = if self.chinese { &["Microsoft YaHei UI", "Microsoft JhengHei UI"] } else { &[] };
            for &name in first.iter().chain(&FALLBACK) {
                if !self.names.contains_key(name) {
                    let id = self.load_family(name, 600);
                    self.names.insert(name.into(), id);
                }
                if let Some(Some(f)) = self.names.get(name) {
                    if self.has(*f, c) {
                        found = Some(*f);
                        break;
                    }
                }
            }
        }
        if found.is_none() {
            let id = {
                let db = self.system();
                let ids: Vec<_> = db.faces().map(|f| f.id).collect();
                ids.into_iter().find(|&id| {
                    db.with_face_data(id, |d, i| {
                        ttf_parser::Face::parse(d, i).is_ok_and(|f| f.glyph_index(c).is_some())
                    })
                    .unwrap_or(false)
                })
            };
            found = id.and_then(|id| self.load_id(id));
        }
        self.fallback.insert(c, found);
        found
    }

    pub fn shape(&mut self, font: FontId, text: &str) -> Arc<Shaped> {
        if let Some(s) = self.shaped.get(font as usize).and_then(|m| m.get(text)) {
            return s.clone();
        }
        let s = Arc::new(self.shape_new(font, text));
        keep(&mut self.shaped, font, text, s.clone());
        s
    }

    /// Several words as one run.
    pub fn line(&mut self, font: FontId, text: &str) -> Arc<Shaped> {
        if let Some(s) = self.lines.get(font as usize).and_then(|m| m.get(text)) {
            return s.clone();
        }
        let words: Vec<_> = text.split(' ').map(|w| self.shape(font, w)).collect();
        let rtl = words.iter().filter(|w| w.rtl).count() * 2 > words.len();
        let mut out = Shaped { letters: Vec::new(), width: 0.0, joined: false, rtl, ..*words[0] };
        let mut places = Vec::with_capacity(words.len());
        for w in &words {
            out.width += if places.is_empty() { 0.0 } else { SPACE };
            places.push((out.width, w.width, w.rtl));
            out.width += w.width;
            out.joined |= w.joined;
            out.top = out.top.max(w.top);
            out.low = out.low.max(w.low);
        }
        settle(&mut places, rtl);
        for (w, place) in words.iter().zip(places) {
            out.letters.extend(w.letters.iter().map(|l| Letter { x: l.x + place.0, ..l.clone() }));
        }
        out.letters.sort_by(|a, b| a.x.total_cmp(&b.x));
        let s = Arc::new(out);
        keep(&mut self.lines, font, text, s.clone());
        s
    }

    fn shape_new(&mut self, font: FontId, text: &str) -> Shaped {
        // A word is not set in two typefaces for the sake of a letter or an accent.
        let lacking = text.chars().find(|&c| c.is_alphabetic() && !self.has(font, c));
        let other = lacking.and_then(|c| self.face_for(font, c)).filter(|&f| text.chars().all(|c| self.has(f, c)));
        let base = other.unwrap_or(font);
        // Runs of characters that share a face.
        let mut runs: Vec<(FontId, String)> = Vec::new();
        for c in text.chars() {
            let mark = matches!(c as u32, 0x300..=0x36f | 0x200c | 0x200d | 0xfe00..=0xfe0f);
            let face = match runs.last() {
                Some((f, _)) if self.has(*f, c) && (mark || !self.has(base, c)) => Some(*f),
                _ => self.face_for(base, c),
            };
            let Some(face) = face else { continue };
            match runs.last_mut() {
                Some((f, s)) if *f == face => s.push(c),
                _ => runs.push((face, c.to_string())),
            }
        }
        let script = |r: std::ops::RangeInclusive<u32>| text.chars().any(|c| r.contains(&(c as u32)));
        let rtl = text.contains(lyra_core::timing::is_rtl);
        let joined = script(0x600..=0x77f) || script(0xfb50..=0xfefe) || script(0x900..=0xdff);
        let mut letters: Vec<Letter> = Vec::new();
        let mut x = 0.0;
        let cap = {
            let f = &self.faces[font as usize];
            f.face.capital_height().map_or(0.7, |c| c as f32 * f.scale)
        };
        let (mut top, mut low) = (cap, 0.0f32);
        // Ligatures would make two letters move as one.
        let off = |tag: &[u8; 4]| rustybuzz::Feature::new(ttf_parser::Tag::from_bytes(tag), 0, ..);
        let features = if joined { vec![] } else { vec![off(b"liga"), off(b"clig"), off(b"dlig"), off(b"calt")] };
        if rtl {
            runs.reverse();
        }
        for (id, s) in runs {
            let f = self.faces[id as usize].clone();
            let mut buf = rustybuzz::UnicodeBuffer::new();
            buf.push_str(&s);
            buf.guess_segment_properties();
            // Brackets and marks from another typeface face the way the word is read.
            if rtl && !s.contains(|c: char| c.is_ascii_alphanumeric()) {
                buf.set_direction(rustybuzz::Direction::RightToLeft);
            }
            let out = rustybuzz::shape(&f.face, &features, buf);
            let mut cluster = None;
            for (info, pos) in out.glyph_infos().iter().zip(out.glyph_positions()) {
                let at = vec2(x + pos.x_offset as f32 * f.scale, -pos.y_offset as f32 * f.scale);
                let adv = pos.x_advance as f32 * f.scale;
                if s[info.cluster as usize..].starts_with(char::is_alphanumeric) {
                    if let Some(b) = f.face.glyph_bounding_box(GlyphId(info.glyph_id as u16)) {
                        top = top.max(b.y_max as f32 * f.scale - at.y);
                        low = low.max(at.y - b.y_min as f32 * f.scale);
                    }
                }
                let glyph = (Shape::Glyph(id, info.glyph_id as u16), at);
                if cluster == Some(info.cluster) {
                    let l = letters.last_mut().unwrap();
                    l.glyphs.push(glyph);
                    l.w += adv;
                } else {
                    cluster = Some(info.cluster);
                    letters.push(Letter { glyphs: vec![glyph], x, w: adv });
                }
                x += adv;
            }
        }
        for l in &mut letters {
            for g in &mut l.glyphs {
                g.1.x -= l.x;
            }
        }
        Shaped { letters, width: x, cap, top, low, joined, rtl }
    }

    /// Where a shape is in the atlas, drawing it there first if needed.
    pub fn entry(&mut self, shape: Shape) -> Option<Entry> {
        if let Some(e) = self.atlas.get(&shape) {
            return *e;
        }
        self.receive();
        if let Some(e) = self.atlas.get(&shape) {
            return *e;
        }
        let bitmap = field(&self.outline(shape));
        self.insert(shape, bitmap)
    }

    fn outline(&self, shape: Shape) -> Outline {
        match shape {
            Shape::Glyph(f, g) => glyph_outline(&self.faces[f as usize], g),
            Shape::Icon(i) => icon_outline(i),
        }
    }

    fn insert(&mut self, shape: Shape, bitmap: Option<Bitmap>) -> Option<Entry> {
        let Some(b) = bitmap else {
            self.atlas.insert(shape, None);
            return None;
        };
        let (mut x, mut y, mut shelf) = self.pen;
        if x + b.w + 1 > self.side {
            (x, y, shelf) = (1, y + shelf + 1, 0);
        }
        if y + b.h + 1 > self.side {
            // Full: start again. Whatever is on screen is put back as it is drawn.
            self.atlas.clear();
            self.uploads.clear();
            self.generation += 1;
            self.side = ATLAS * 2;
            (x, y, shelf) = (1, 1, 0);
        }
        let entry = Entry {
            uv: [x as f32, y as f32, (x + b.w) as f32, (y + b.h) as f32],
            min: b.min,
            max: b.min + vec2(b.w as f32, b.h as f32) / EM,
        };
        self.pen = (x + b.w + 1, y, shelf.max(b.h));
        self.uploads.push(Upload { x, y, w: b.w, h: b.h, data: b.data });
        self.atlas.insert(shape, Some(entry));
        Some(entry)
    }

    fn receive(&mut self) {
        let mut ready = Vec::new();
        self.warming.retain(|rx| loop {
            match rx.try_recv() {
                Ok(r) => ready.push(r),
                Err(std::sync::mpsc::TryRecvError::Empty) => return true,
                Err(_) => return false,
            }
        });
        for (shape, bitmap) in ready {
            if !self.atlas.contains_key(&shape) {
                self.insert(shape, bitmap);
            }
        }
    }

    /// Picks the typefaces that suit the language of a song.
    pub fn read_language(&mut self, song: &lyra_core::Song) {
        let words = song.words.iter().map(|w| w.text.as_str());
        let (mut shared, mut kana) = (false, false);
        for c in words.chain([song.title.as_str(), song.artist.as_str()]).flat_map(str::chars) {
            shared |= matches!(c as u32, 0x3400..=0x9fff | 0x20000..=0x3ffff);
            kana |= matches!(c as u32, 0x3040..=0x30ff);
        }
        if shared && self.chinese == kana {
            self.chinese = !kana;
            self.fallback.clear();
            self.shaped.clear();
            self.lines.clear();
            self.dotted.clear();
        }
    }

    /// Draws a song's letters and icons in the background, before they are needed.
    pub fn warm(&mut self, song: &lyra_core::Song, fonts: &[FontId]) {
        self.read_language(song);
        // Better to clear out old songs now than in the middle of this one.
        if self.pen.1 > self.side * 3 / 5 {
            self.atlas.clear();
            self.uploads.clear();
            self.generation += 1;
            self.pen = (1, 1, 0);
        }
        let mut want: HashSet<Shape> = song.words.iter().filter_map(|w| w.icon.map(Shape::Icon)).collect();
        let names = song.title.split(' ').chain(song.artist.split(' '));
        for w in song.words.iter().map(|w| w.text.as_str()).chain(names) {
            for &f in fonts {
                self.shapes_in(f, w, &mut want);
            }
        }
        self.draw_ahead(want);
    }

    /// The same for a part of it that has a typeface of its own.
    pub fn warm_part(&mut self, part: &lyra_core::Song, font: FontId) {
        let mut want = HashSet::new();
        for w in &part.words {
            self.shapes_in(font, &w.text, &mut want);
        }
        self.draw_ahead(want);
    }

    /// The same for text that has nothing to do with the song.
    pub fn warm_text(&mut self, font: FontId, text: &str) {
        let mut want = HashSet::new();
        for w in text.split(' ') {
            self.shapes_in(font, w, &mut want);
        }
        self.draw_ahead(want);
    }

    fn shapes_in(&mut self, font: FontId, word: &str, out: &mut HashSet<Shape>) {
        for l in &self.shape(font, word).letters {
            out.extend(l.glyphs.iter().map(|g| g.0));
        }
    }

    fn draw_ahead(&mut self, want: HashSet<Shape>) {
        let jobs: Vec<Shape> = want.into_iter().filter(|s| !self.atlas.contains_key(s)).collect();
        let threads = std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, 4);
        for part in jobs.chunks(jobs.len().div_ceil(threads).max(1)) {
            let (tx, rx) = channel();
            let part = part.to_vec();
            let faces = self.faces.clone();
            std::thread::spawn(move || {
                for shape in part {
                    let outline = match shape {
                        Shape::Glyph(f, g) => glyph_outline(&faces[f as usize], g),
                        Shape::Icon(i) => icon_outline(i),
                    };
                    if tx.send((shape, field(&outline))).is_err() {
                        return;
                    }
                }
            });
            self.warming.push(rx);
        }
    }

    pub fn warm_poll(&mut self) {
        if !self.warming.is_empty() {
            self.receive();
        }
    }

    /// Points spread evenly inside a run of text, in ems from its origin: for the dot styles.
    pub fn dots(&mut self, font: FontId, text: &str, spacing: f32) -> Arc<Vec<Vec2>> {
        let key = (font, spacing.to_bits());
        if let Some(d) = self.dotted.get(&key).and_then(|m| m.get(text)) {
            return d.clone();
        }
        let shaped = self.shape(font, text);
        let mut out = Vec::new();
        for l in &shaped.letters {
            for (shape, at) in &l.glyphs {
                for p in self.outline(*shape).fill(spacing) {
                    out.push(p + *at + vec2(l.x, 0.0));
                }
            }
        }
        let out = Arc::new(out);
        // A new size of type means new dots for every word.
        if self.dotted.len() > 24 {
            self.dotted.clear();
        }
        let known = self.dotted.entry(key).or_default();
        if known.len() > 1000 {
            known.clear();
        }
        known.insert(text.into(), out.clone());
        out
    }

    /// An icon as opacity values, `px` square, for drawing outside the engine.
    pub fn icon_image(name: &'static str, px: usize) -> Vec<u8> {
        let mut o = icon_outline(Icon { name, struck: false });
        // A few reach out of their square.
        let reach = o.bounds().map_or(0.0, |(lo, hi)| lo.abs().max(hi.abs()).max_element());
        if reach > 0.5 {
            o.segs.iter_mut().flatten().for_each(|p| *p *= 0.5 / reach);
        }
        let at = |v: usize| (v as f32 + 0.5) / px as f32 - 0.5;
        let mut out = Vec::with_capacity(px * px);
        for y in 0..px {
            for x in 0..px {
                let p = vec2(at(x), at(y));
                let d = o.segs.iter().map(|s| seg_dist2(p, s)).fold(4.0, f32::min).sqrt();
                let d = if o.inside(p) { d } else { -d };
                out.push(((d * px as f32 + 0.5).clamp(0.0, 1.0) * 255.0) as u8);
            }
        }
        out
    }

    pub fn icon_dots(&self, name: &'static str, spacing: f32) -> Vec<Vec2> {
        icon_outline(Icon { name, struck: false }).fill(spacing)
    }
}

fn keep(known: &mut Vec<ByText<Shaped>>, font: FontId, text: &str, s: Arc<Shaped>) {
    let n = font as usize;
    if known.len() <= n {
        known.resize_with(n + 1, ByText::default);
    }
    if known[n].len() > 4000 {
        known[n].clear();
    }
    known[n].insert(text.into(), s);
}

/// Half the width of the bar through an icon that says "not this".
const STRIKE: f32 = 0.036;

/// Straight pieces, in ems, y down. `strike` is the middle of the bar through an icon.
#[derive(Default)]
struct Outline {
    segs: Vec<[Vec2; 2]>,
    strike: Option<[Vec2; 2]>,
}

struct Pen {
    out: Outline,
    scale: Vec2,
    shift: Vec2,
    at: Vec2,
    start: Vec2,
}

impl Pen {
    fn new(scale: Vec2, shift: Vec2) -> Self {
        Pen { out: Outline::default(), scale, shift, at: Vec2::ZERO, start: Vec2::ZERO }
    }
    fn map(&self, x: f32, y: f32) -> Vec2 {
        vec2(x, y) * self.scale + self.shift
    }
    fn to(&mut self, p: Vec2) {
        if p != self.at {
            self.out.segs.push([self.at, p]);
        }
        self.at = p;
    }
}

impl OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.at = self.map(x, y);
        self.start = self.at;
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.map(x, y);
        self.to(p);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (a, b, c) = (self.at, self.map(x1, y1), self.map(x, y));
        for i in 1..=8 {
            let t = i as f32 / 8.0;
            self.to(a.lerp(b, t).lerp(b.lerp(c, t), t));
        }
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, c, d) = (self.at, self.map(x1, y1), self.map(x2, y2), self.map(x, y));
        for i in 1..=10 {
            let t = i as f32 / 10.0;
            let (ab, bc, cd) = (a.lerp(b, t), b.lerp(c, t), c.lerp(d, t));
            self.to(ab.lerp(bc, t).lerp(bc.lerp(cd, t), t));
        }
    }
    fn close(&mut self) {
        let s = self.start;
        self.to(s);
    }
}

fn glyph_outline(f: &Face, g: u16) -> Outline {
    let mut pen = Pen::new(vec2(f.scale, -f.scale), Vec2::ZERO);
    let _ = f.face.outline_glyph(GlyphId(g), &mut pen);
    pen.out
}

/// Icons are one em square, centred on the origin.
fn icon_outline(i: Icon) -> Outline {
    use svgtypes::SimplePathSegment as S;
    let mut pen = Pen::new(Vec2::splat(1.0 / 216.0), Vec2::splat(-128.0 / 216.0));
    let path = icons::path(i.name).unwrap_or("");
    for s in svgtypes::SimplifyingPathParser::from(path).flatten() {
        match s {
            S::MoveTo { x, y } => {
                pen.close();
                pen.move_to(x as f32, y as f32)
            }
            S::LineTo { x, y } => pen.line_to(x as f32, y as f32),
            S::CurveTo { x1, y1, x2, y2, x, y } => {
                pen.curve_to(x1 as f32, y1 as f32, x2 as f32, y2 as f32, x as f32, y as f32)
            }
            S::Quadratic { x1, y1, x, y } => pen.quad_to(x1 as f32, y1 as f32, x as f32, y as f32),
            S::ClosePath => pen.close(),
        }
    }
    pen.close();
    if i.struck {
        pen.out.strike = Some([vec2(0.42, -0.42), vec2(-0.42, 0.42)]);
    }
    pen.out
}

fn seg_dist2(p: Vec2, s: &[Vec2; 2]) -> f32 {
    let (pa, ba) = (p - s[0], s[1] - s[0]);
    let h = (pa.dot(ba) / ba.length_squared()).clamp(0.0, 1.0);
    (pa - ba * h).length_squared()
}

impl Outline {
    fn inside(&self, p: Vec2) -> bool {
        let mut winding = 0;
        for [a, b] in &self.segs {
            if (a.y <= p.y) != (b.y <= p.y) {
                let x = a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x);
                if x > p.x {
                    winding += if b.y > a.y { 1 } else { -1 };
                }
            }
        }
        winding != 0
    }

    fn bounds(&self) -> Option<(Vec2, Vec2)> {
        let mut it = self.segs.iter().flatten().map(|p| (*p, 0.0)).chain(self.strike.iter().flatten().map(|p| (*p, STRIKE)));
        let first = it.next()?.0;
        Some(it.fold((first, first), |(lo, hi), (p, half)| (lo.min(p - half), hi.max(p + half))))
    }

    /// Where the outline crosses a horizontal line, from the left, and which way it goes.
    fn crossings(&self, y: f32, out: &mut Vec<(f32, i32)>) {
        out.clear();
        for [a, b] in &self.segs {
            if (a.y <= y) != (b.y <= y) {
                let x = a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x);
                out.push((x, if b.y > a.y { 1 } else { -1 }));
            }
        }
        out.sort_by(|p, q| p.0.total_cmp(&q.0));
    }

    /// The edges that can be seen. Where contours overlap, parts of them are buried inside the
    /// shape, and those are not its outline.
    fn rim(&self) -> Vec<[Vec2; 2]> {
        let mut out = Vec::with_capacity(self.segs.len());
        let mut cuts = Vec::new();
        for [a, b] in &self.segs {
            let along = b - a;
            // An edge can only change sides where another one crosses it, or ends on it.
            cuts.clear();
            cuts.extend([0.0, 1.0]);
            for [c, d] in &self.segs {
                let (other, off) = (d - c, c - a);
                let turn = along.perp_dot(other);
                let (here, there) = (off.perp_dot(other) / turn, off.perp_dot(along) / turn);
                if here > 0.001 && here < 0.999 && (-0.01..=1.01).contains(&there) {
                    cuts.push(here);
                }
            }
            cuts.sort_by(f32::total_cmp);
            let beside = along.perp().normalize_or_zero() * 0.002;
            for part in cuts.windows(2) {
                let mid = a + along * (part[0] + part[1]) * 0.5;
                if self.inside(mid + beside) != self.inside(mid - beside) {
                    out.push([a + along * part[0], a + along * part[1]]);
                }
            }
        }
        out
    }

    fn fill(&self, spacing: f32) -> Vec<Vec2> {
        let Some((lo, hi)) = self.bounds() else { return vec![] };
        let mut out = Vec::new();
        let mut cross = Vec::new();
        let mut y = lo.y + spacing * 0.5;
        let mut row = 0;
        while y < hi.y {
            self.crossings(y, &mut cross);
            let mut side = Side::new(&cross);
            let mut x = lo.x + spacing * if row % 2 == 0 { 0.25 } else { 0.75 };
            while x < hi.x {
                if side.inside(x) {
                    out.push(vec2(x, y));
                }
                x += spacing;
            }
            y += spacing * 0.866;
            row += 1;
        }
        out
    }
}

/// Walks along a line from left to right, knowing whether it is inside the shape.
struct Side<'a> {
    left: &'a [(f32, i32)],
    winding: i32,
}

impl<'a> Side<'a> {
    fn new(cross: &'a [(f32, i32)]) -> Self {
        Side { left: cross, winding: cross.iter().map(|c| c.1).sum() }
    }
    fn inside(&mut self, x: f32) -> bool {
        while let [(at, way), rest @ ..] = self.left {
            if *at > x {
                break;
            }
            self.winding -= way;
            self.left = rest;
        }
        self.winding != 0
    }
}

fn field(o: &Outline) -> Option<Bitmap> {
    let (lo, hi) = o.bounds()?;
    let pad = SPREAD / EM;
    let min = ((lo - pad) * EM).floor() / EM;
    let size = ((hi + pad - min) * EM).ceil();
    let (w, h) = (size.x as usize, size.y as usize);
    if w == 0 || h == 0 || w > 600 || h > 600 {
        return None;
    }
    let edges = o.rim();
    let place = |v: usize| (v as f32 + 0.5) / EM;
    // Which side of the outline each texel is on, a row at a time.
    let mut inside = vec![false; w * h];
    let mut cross = Vec::new();
    for (y, row) in inside.chunks_exact_mut(w).enumerate() {
        o.crossings(min.y + place(y), &mut cross);
        let mut side = Side::new(&cross);
        for (x, v) in row.iter_mut().enumerate() {
            *v = side.inside(min.x + place(x));
        }
    }
    // Then the distances, a tile at a time: only a few edges can be nearest to a tile.
    const TILE: usize = 8;
    let radius = std::f32::consts::SQRT_2 * (TILE - 1) as f32 * 0.5 / EM;
    let mut data = vec![0u16; w * h];
    let mut far: Vec<f32> = Vec::with_capacity(edges.len());
    let mut near: Vec<[Vec2; 2]> = Vec::new();
    for ty in (0..h).step_by(TILE) {
        for tx in (0..w).step_by(TILE) {
            let mid = min + vec2(tx as f32, ty as f32) / EM + Vec2::splat(TILE as f32 * 0.5 / EM);
            far.clear();
            far.extend(edges.iter().map(|s| seg_dist2(mid, s).sqrt()));
            let limit = far.iter().copied().fold(f32::MAX, f32::min) + radius * 2.0 + 1e-4;
            near.clear();
            near.extend(edges.iter().zip(&far).filter(|(_, d)| **d <= limit).map(|(s, _)| *s));
            for y in ty..(ty + TILE).min(h) {
                for x in tx..(tx + TILE).min(w) {
                    let p = min + vec2(place(x), place(y));
                    let d2 = near.iter().map(|s| seg_dist2(p, s)).fold(f32::MAX, f32::min);
                    let mut d = d2.sqrt().min(4.0) * if inside[y * w + x] { 1.0 } else { -1.0 };
                    if let Some(s) = &o.strike {
                        let line = seg_dist2(p, s).sqrt();
                        // A gap beside the bar, then the bar itself.
                        d = d.min(line - 0.085).max(STRIKE - line);
                    }
                    // Stored in atlas texels: positive inside.
                    data[y * w + x] = half::f16::from_f32((d * EM).clamp(-SPREAD, SPREAD)).to_bits();
                }
            }
        }
    }
    Some(Bitmap { w: w as u32, h: h as u32, min, data })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_fit_their_square() {
        // This one reaches out to the left and the top.
        let px = 64;
        let i = Text::icon_image("music-notes", px);
        let row = |y: usize| i[y * px..][..px].iter().filter(|a| **a > 200).count();
        let column = |x: usize| (0..px).filter(|y| i[y * px + x] > 200).count();
        assert!(row(0) < 8 && column(0) < 14, "{} {}", row(0), column(0));
        assert!((0..px).any(|y| row(y) > 20));
    }

    #[test]
    fn letters_line_up_and_ligatures_are_off() {
        let mut t = Text::new();
        let s = t.shape(0, "office");
        assert_eq!(s.letters.len(), 6);
        assert!(s.letters.windows(2).all(|w| w[1].x > w[0].x));
        assert!(s.width > 2.0 && s.width < 4.0);
    }

    #[test]
    fn a_word_knows_how_far_it_reaches() {
        let mut t = Text::new();
        let (flat, tall, deep) = (t.shape(0, "Heron,"), t.shape(0, "École"), t.shape(0, "gypsy"));
        // A comma does not count.
        assert!((flat.top - flat.cap).abs() < 0.06 && flat.low < 0.03, "{} {}", flat.top, flat.low);
        assert!(tall.top > tall.cap + 0.1 && deep.low > 0.15, "{} {}", tall.top, deep.low);
        let line = t.line(0, "Heron, École gypsy");
        assert_eq!((line.top, line.low), (tall.top, deep.low));
    }

    #[test]
    fn a_word_is_set_in_one_typeface() {
        let mut t = Text::new();
        let faces = |s: &Shaped| s.letters.iter().flat_map(|l| &l.glyphs).map(|g| g.0).map(|s| if let Shape::Glyph(f, _) = s { f } else { 0 }).collect::<HashSet<_>>();
        // The serif has no such o.
        let serif = t.font("serif");
        assert_eq!(faces(&t.shape(serif, "oi")), HashSet::from([serif]));
        let s = t.shape(serif, "\u{1a1}i,");
        assert!(s.letters.len() == 3 && faces(&s).len() == 1 && !faces(&s).contains(&serif));
        // Where there is a typeface for them.
        for word in ["\u{a17}\u{a3e}\u{a09}\u{a02}\u{a26}\u{a47}", "\u{bb5}\u{bbe}", "\u{0e01}\u{0e31}\u{0e1a}"] {
            assert!(faces(&t.shape(0, word)).len() <= 1, "{word}");
        }
    }

    #[test]
    fn what_is_read_first_stands_on_the_right() {
        let mut t = Text::new();
        for word in ["\u{643}\u{62a}\u{628}!", "\u{5e9}\u{5dc}\u{5d5}\u{5dd}"] {
            let s = t.shape(0, word);
            // Not every computer has a typeface for it.
            if s.letters.len() > 2 {
                let x = |k: usize| s.letters[s.read(k)].x;
                assert!(s.rtl && (1..s.letters.len()).all(|k| x(k) < x(k - 1)), "{word}");
            }
        }
        let s = t.shape(0, "boat");
        assert_eq!((s.read(0), s.read(3)), (0, 3));
    }

    #[test]
    fn rows_that_mix_directions_read_well() {
        let row = |kinds: &str, rtl: bool| {
            let mut words: Vec<_> = kinds.chars().enumerate().map(|(i, c)| (i as f32 * 2.0, 1.0, c == 'a')).collect();
            settle(&mut words, rtl);
            words.iter().map(|w| w.0 as i32 / 2).collect::<Vec<_>>()
        };
        assert_eq!(row("eee", false), [0, 1, 2]);
        assert_eq!(row("aaa", false), [2, 1, 0]);
        assert_eq!(row("aaa", true), [2, 1, 0]);
        // Words read from right to left in a row that is not, and the other way round.
        assert_eq!(row("eaae", false), [0, 2, 1, 3]);
        assert_eq!(row("aeea", true), [3, 1, 2, 0]);
        // Wide words keep their gaps.
        let mut words = [(0.0, 1.0, true), (1.5, 4.0, true), (6.0, 2.0, false)];
        settle(&mut words, false);
        assert_eq!(words.map(|w| w.0), [4.5, 0.0, 6.0]);
    }

    #[test]
    fn field_sign_and_size() {
        let mut t = Text::new();
        let i = Shape::Icon(Icon { name: "heart", struck: false });
        let e = t.entry(i).unwrap();
        let up = t.uploads.last().unwrap();
        let mid = half::f16::from_bits(up.data[(up.h / 2 * up.w + up.w / 2) as usize]).to_f32();
        assert!(mid > 10.0, "middle of a heart is inside: {mid}");
        assert!(half::f16::from_bits(up.data[0]).to_f32() < -10.0);
        assert!((e.max - e.min).x > 0.9 && (e.max - e.min).x < 1.7);
    }

    #[test]
    fn distances_are_exact() {
        let t = Text::new();
        for shape in [Shape::Glyph(0, 40), Shape::Glyph(3, 60), Shape::Icon(Icon { name: "heart", struck: true })] {
            let o = t.outline(shape);
            let b = field(&o).unwrap();
            for i in (0..b.data.len()).step_by(7) {
                let p = b.min + vec2((i as u32 % b.w) as f32 + 0.5, (i as u32 / b.w) as f32 + 0.5) / EM;
                let got = half::f16::from_bits(b.data[i]).to_f32();
                // The nearest of all edges can only be nearer if it is buried in the shape.
                let all = o.segs.iter().map(|s| seg_dist2(p, s)).fold(f32::MAX, f32::min).sqrt() * EM;
                if o.strike.is_none() {
                    assert_eq!(got > 0.0, o.inside(p) && all > 0.0, "{shape:?} at {p}");
                    assert!((got.abs() - all.min(SPREAD)).abs() < 0.03, "{shape:?} at {p}: {got} is not {all}");
                }
                assert!(got.abs() <= SPREAD);
            }
        }
    }

    #[test]
    fn strokes_that_overlap_leave_no_edge_inside() {
        let mut t = Text::new();
        for font in 0..(FACES.len() + EXTRA.len()) as FontId {
            for letter in ('a'..='z').chain('A'..='Z').chain('0'..='9') {
                let shape = t.shape(font, &letter.to_string()).letters[0].glyphs[0].0;
                let o = t.outline(shape);
                let rim = o.rim();
                // Whether an edge has the letter on one side only, very close to it and further
                // away. What is less than a hair wide does not matter.
                let seen = |[a, b]: [Vec2; 2], part: f32| {
                    let (at, beside) = (a.lerp(b, part), (b - a).perp().normalize_or_zero());
                    [1e-4, 0.002, 0.004].map(|far| o.inside(at + beside * far) != o.inside(at - beside * far))
                };
                let long = |e: &&[Vec2; 2]| e[0].distance(e[1]) > 0.004;
                for part in [0.08, 0.3, 0.5, 0.7, 0.92] {
                    for e in rim.iter().filter(long) {
                        assert!(seen(*e, part).contains(&true), "{letter} in font {font} has an edge inside: {e:?}");
                    }
                    for e in o.segs.iter().filter(long).filter(|e| !seen(**e, part).contains(&false)) {
                        let kept = rim.iter().any(|r| seg_dist2(e[0].lerp(e[1], part), r) < 1e-8);
                        assert!(kept, "{letter} in font {font} lost a part of {e:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_line_is_its_words_side_by_side() {
        let mut t = Text::new();
        let (a, b) = (t.shape(0, "paper"), t.shape(0, "boats"));
        let l = t.line(0, "paper boats");
        assert_eq!(l.letters.len(), 10);
        assert!((l.width - a.width - b.width - SPACE).abs() < 1e-4);
        assert!((l.letters[5].x - a.width - SPACE).abs() < 1e-4);
        assert!(Arc::ptr_eq(&l, &t.line(0, "paper boats")));
        // Right to left, the first word is the rightmost.
        assert!(t.line(0, "").letters.is_empty());
    }

    #[test]
    fn dots_fall_inside_the_word() {
        let mut t = Text::new();
        let d = t.dots(0, "boat", 0.04);
        assert!(d.len() > 150, "{}", d.len());
        assert!(d.iter().all(|p| p.x > -0.1 && p.x < 2.6 && p.y > -1.0 && p.y < 0.3));
    }

    #[test]
    fn atlas_survives_filling_up() {
        let mut t = Text::new();
        let s = t.shape(0, "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ");
        let one = s.letters[0].glyphs[0].0;
        t.pen = (1, ATLAS - 10, 5);
        assert!(t.entry(one).is_some());
        assert_eq!((t.generation, t.side), (1, ATLAS * 2));
    }
}
