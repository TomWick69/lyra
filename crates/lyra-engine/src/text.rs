//! Fonts, shaping, and the atlas of distance fields that glyphs and icons are drawn from.
//!
//! A distance field stays sharp at any size and angle, can be thickened, and can
//! be blurred, all in the shader, which is what lets every letter move on its own.

use glam::{vec2, Vec2};
use lyra_core::icons::{self, Icon};
use rustybuzz::ttf_parser::{self, GlyphId, OutlineBuilder};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

/// Atlas pixels per em, and how far outside a shape its field reaches.
pub const EM: f32 = 96.0;
pub const SPREAD: f32 = 24.0;
pub const ATLAS: u32 = 2048;

pub type FontId = u16;

macro_rules! font {
    ($f:literal) => {
        include_bytes!(concat!("../../../assets/fonts/", $f))
    };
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
    /// Letters connect (Arabic) or stack (Indic), so they should move together more.
    pub joined: bool,
    pub rtl: bool,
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

pub struct Text {
    faces: Vec<Arc<Face>>,
    names: HashMap<String, Option<FontId>>,
    system: Option<fontdb::Database>,
    fallback: HashMap<char, Option<FontId>>,
    shaped: HashMap<(FontId, String), Arc<Shaped>>,
    dotted: HashMap<(FontId, String), Arc<Vec<Vec2>>>,
    atlas: HashMap<Shape, Option<Entry>>,
    /// Shelf packing: next free x, shelf top, shelf height.
    pen: (u32, u32, u32),
    pub uploads: Vec<Upload>,
    /// Goes up when the atlas is emptied and old entries stop being valid.
    pub generation: u32,
    warming: Vec<Receiver<(Shape, Option<Bitmap>)>>,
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
            names: HashMap::new(),
            system: None,
            fallback: HashMap::new(),
            shaped: HashMap::new(),
            dotted: HashMap::new(),
            atlas: HashMap::new(),
            pen: (1, 1, 0),
            uploads: Vec::new(),
            generation: 0,
            warming: Vec::new(),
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

    fn system(&mut self) -> &fontdb::Database {
        self.system.get_or_insert_with(|| {
            let mut db = fontdb::Database::new();
            db.load_system_fonts();
            db
        })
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
        // Kept for the life of the app; only fonts actually used are loaded.
        let (data, index) = self.system().with_face_data(id, |d, i| (d.to_vec(), i))?;
        self.add(Box::leak(data.into_boxed_slice()), index)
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
            for name in FALLBACK {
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
        let key = (font, text.to_string());
        if let Some(s) = self.shaped.get(&key) {
            return s.clone();
        }
        if self.shaped.len() > 6000 {
            self.shaped.clear();
        }
        let s = Arc::new(self.shape_new(font, text));
        self.shaped.insert(key, s.clone());
        s
    }

    fn shape_new(&mut self, font: FontId, text: &str) -> Shaped {
        // Runs of characters that share a face.
        let mut runs: Vec<(FontId, String)> = Vec::new();
        for c in text.chars() {
            let mark = matches!(c as u32, 0x300..=0x36f | 0x200c | 0x200d | 0xfe00..=0xfe0f | 0x900..=0x903 | 0x93a..=0x94f | 0x951..=0x957);
            let face = match runs.last() {
                Some((f, _)) if mark && self.has(*f, c) => Some(*f),
                _ => self.face_for(font, c),
            };
            let Some(face) = face else { continue };
            match runs.last_mut() {
                Some((f, s)) if *f == face => s.push(c),
                _ => runs.push((face, c.to_string())),
            }
        }
        let script = |r: std::ops::RangeInclusive<u32>| text.chars().any(|c| r.contains(&(c as u32)));
        let arabic = script(0x600..=0x77f) || script(0xfb50..=0xfeff);
        let rtl = arabic || script(0x590..=0x5ff);
        let joined = arabic || script(0x900..=0xdff);
        let mut letters: Vec<Letter> = Vec::new();
        let mut x = 0.0;
        // Ligatures would make two letters move as one.
        let off = |tag: &[u8; 4]| rustybuzz::Feature::new(ttf_parser::Tag::from_bytes(tag), 0, ..);
        let features = if joined { vec![] } else { vec![off(b"liga"), off(b"clig"), off(b"dlig"), off(b"calt")] };
        for (id, s) in runs {
            let f = self.faces[id as usize].clone();
            let mut buf = rustybuzz::UnicodeBuffer::new();
            buf.push_str(&s);
            buf.guess_segment_properties();
            let out = rustybuzz::shape(&f.face, &features, buf);
            let mut cluster = None;
            for (info, pos) in out.glyph_infos().iter().zip(out.glyph_positions()) {
                let at = vec2(x + pos.x_offset as f32 * f.scale, -pos.y_offset as f32 * f.scale);
                let adv = pos.x_advance as f32 * f.scale;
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
        let f = &self.faces[font as usize];
        let cap = f.face.capital_height().map_or(0.7, |c| c as f32 * f.scale);
        Shaped { letters, width: x, cap, joined, rtl }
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
        if x + b.w + 1 > ATLAS {
            (x, y, shelf) = (1, y + shelf + 1, 0);
        }
        if y + b.h + 1 > ATLAS {
            // Full: start again. Whatever is on screen is put back as it is drawn.
            self.atlas.clear();
            self.uploads.clear();
            self.generation += 1;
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

    /// Draws a song's letters and icons in the background, before they are needed.
    pub fn warm(&mut self, song: &lyra_core::Song, fonts: &[FontId]) {
        let mut want = HashSet::new();
        for w in &song.words {
            for &f in fonts {
                for l in &self.shape(f, &w.text).letters {
                    want.extend(l.glyphs.iter().map(|g| g.0));
                }
            }
            want.extend(w.icon.map(Shape::Icon));
        }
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
        let key = (font, format!("{spacing:.3}{text}"));
        if let Some(d) = self.dotted.get(&key) {
            return d.clone();
        }
        if self.dotted.len() > 2000 {
            self.dotted.clear();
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
        self.dotted.insert(key, out.clone());
        out
    }

    /// An icon as opacity values, `px` square, for drawing outside the engine.
    pub fn icon_image(name: &'static str, px: usize) -> Vec<u8> {
        let o = icon_outline(Icon { name, struck: false });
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

/// Straight pieces, in ems, y down. `cut` and `bar` are the strike through an icon.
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
        let mut it = self.segs.iter().flatten().chain(self.strike.iter().flatten());
        let first = *it.next()?;
        Some(it.fold((first, first), |(lo, hi), p| (lo.min(*p), hi.max(*p))))
    }

    fn fill(&self, spacing: f32) -> Vec<Vec2> {
        let Some((lo, hi)) = self.bounds() else { return vec![] };
        let mut out = Vec::new();
        let mut y = lo.y + spacing * 0.5;
        let mut row = 0;
        while y < hi.y {
            let mut x = lo.x + spacing * if row % 2 == 0 { 0.25 } else { 0.75 };
            while x < hi.x {
                if self.inside(vec2(x, y)) {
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

fn field(o: &Outline) -> Option<Bitmap> {
    let (lo, hi) = o.bounds()?;
    let pad = SPREAD / EM;
    let min = ((lo - pad) * EM).floor() / EM;
    let size = ((hi + pad - min) * EM).ceil();
    let (w, h) = (size.x as u32, size.y as u32);
    if w == 0 || h == 0 || w > 600 || h > 600 {
        return None;
    }
    // Overlapping contours leave edges buried inside the shape; those are not outline.
    let eps = 0.002;
    let edges: Vec<[Vec2; 2]> = o
        .segs
        .iter()
        .filter(|s| {
            let n = (s[1] - s[0]).perp().normalize_or_zero() * eps;
            let m = (s[0] + s[1]) * 0.5;
            o.inside(m + n) != o.inside(m - n)
        })
        .copied()
        .collect();
    let mut data = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        for x in 0..w {
            let p = min + vec2(x as f32 + 0.5, y as f32 + 0.5) / EM;
            let d2 = edges.iter().map(|s| seg_dist2(p, s)).fold(f32::MAX, f32::min);
            let mut d = d2.sqrt().min(4.0) * if o.inside(p) { 1.0 } else { -1.0 };
            if let Some(s) = &o.strike {
                let line = seg_dist2(p, s).sqrt();
                // A gap beside the bar, then the bar itself.
                d = d.min(line - 0.085).max(0.036 - line);
            }
            // Stored in atlas texels: positive inside.
            data.push(half::f16::from_f32((d * EM).clamp(-SPREAD, SPREAD)).to_bits());
        }
    }
    Some(Bitmap { w, h, min, data })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_line_up_and_ligatures_are_off() {
        let mut t = Text::new();
        let s = t.shape(0, "office");
        assert_eq!(s.letters.len(), 6);
        assert!(s.letters.windows(2).all(|w| w[1].x > w[0].x));
        assert!(s.width > 2.0 && s.width < 4.0);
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
        assert_eq!(t.generation, 1);
    }
}
