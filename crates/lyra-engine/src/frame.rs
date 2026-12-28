//! One frame: which style draws, at what moment, with what look.

use crate::canvas::{Canvas, Ink, Quad, RectLook};
use crate::ease::*;
use crate::styles::{self, STYLES};
use crate::text::{FontId, Text};
use glam::{vec2, Vec2};
use lyra_core::{Settings, Song, Theme};

/// How long the pretend shutter is open. A film camera's: about a 24th of a
/// second, half open.
const SHUTTER: f64 = 1.0 / 48.0;

/// How things look; changes only when the listener changes it, or the cover does.
#[derive(Clone, Debug)]
pub struct Look {
    pub style: usize,
    pub theme: Theme,
    pub font: String,
    pub size: f32,
    pub position: (f32, f32),
    pub icons: bool,
    pub motion_blur: bool,
    pub shadow: f32,
    pub glow: f32,
}

impl Look {
    pub fn new(s: &Settings, cover: Theme) -> Look {
        Look {
            style: styles::index(&s.style),
            theme: if s.match_cover { cover } else { Theme::from_colors(s.lyric, s.highlight, s.secondary) },
            font: s.font.clone(),
            size: s.size,
            position: s.position,
            icons: s.icons,
            motion_blur: s.motion_blur,
            shadow: s.shadow,
            glow: s.glow,
        }
    }
}

/// What is different from one frame to the next.
#[derive(Clone, Debug, Default)]
pub struct Moment {
    /// Seconds into the song.
    pub t: f64,
    /// Seconds since Lyra started; keeps going when the music is paused.
    pub wall: f64,
    /// Pixels.
    pub size: (f32, f32),
    pub beat: f32,
    pub pointer: Option<(f32, f32)>,
    /// "1:32", for the styles that show the time.
    pub clock: String,
}

pub struct Frame<'a> {
    pub t: f64,
    pub wall: f64,
    pub size: Vec2,
    pub center: Vec2,
    /// Type size in pixels.
    pub em: f32,
    pub song: &'a Song,
    pub theme: Theme,
    pub font: FontId,
    pub icons: bool,
    pub beat: f32,
    pub pointer: Option<Vec2>,
    pub clock: &'a str,
}

impl Frame<'_> {
    /// Seconds since `at`, as a small number.
    pub fn since(&self, at: f64) -> f32 {
        (self.t - at) as f32
    }
    /// `p` as a share of the screen's shorter side, in pixels.
    pub fn unit(&self, p: f32) -> f32 {
        self.size.min_element() * p
    }
}

pub struct Director;

impl Director {
    /// The quads for one frame of lyrics.
    pub fn draw(text: &mut Text, song: &Song, look: &Look, m: &Moment, alpha: f32) -> Vec<Quad> {
        if song.words.is_empty() || alpha < 0.004 || m.size.0 < 8.0 || m.size.1 < 8.0 {
            return Vec::new();
        }
        let info = &STYLES[look.style];
        let font = text.font(&look.font);
        let size = vec2(m.size.0, m.size.1);
        let mut shoot = |back: f64| {
            let mut c = Canvas::new(text, size);
            c.alpha = alpha;
            c.shadow = look.shadow;
            c.glow = look.glow;
            let frame = Frame {
                t: m.t - back,
                wall: m.wall - back,
                size,
                center: size * vec2(look.position.0, look.position.1),
                em: (size.x * 0.066).min(size.y * 0.115) * look.size,
                song,
                theme: look.theme,
                font,
                icons: look.icons,
                beat: m.beat,
                pointer: m.pointer.map(|p| vec2(p.0, p.1)),
                clock: &m.clock,
            };
            (info.draw)(&frame, &mut c);
            if !info.scene {
                between(&frame, &mut c);
            }
            c.finish()
        };
        let now = shoot(0.0);
        if !look.motion_blur {
            return now.quads;
        }
        let before = shoot(SHUTTER);
        now.blurred(&before)
    }
}

/// The quiet parts: the title before the first line, and three dots in long breaks.
fn between(f: &Frame, c: &mut Canvas) {
    let Some(first) = f.song.lines.first() else { return };
    if first.start > 4.5 && f.t < first.start {
        let end = (first.start - 1.0).min(4.6);
        c.scope(900_001);
        card(f, c, 0.4, end);
        dots(f, c, end + 0.6, first.start - 0.5);
        return;
    }
    if let Some(i) = f.song.line_at(f.t) {
        if let Some(next) = f.song.lines.get(i + 1) {
            let from = f.song.lines[i].end + 2.6;
            if next.start - from > 3.5 {
                c.scope(900_002);
                dots(f, c, from, next.start - 0.5);
            }
        }
    }
}

fn card(f: &Frame, c: &mut Canvas, from: f64, to: f64) {
    if f.t < from || f.t > to + 0.4 || f.song.title.is_empty() {
        return;
    }
    let out = smooth(f.since(to - 0.1) / 0.35);
    for (text, em, y, delay) in
        [(f.song.title.as_str(), f.em, 0.0, 0.0), (f.song.artist.as_str(), f.em * 0.42, f.em * 0.75, 0.25)]
    {
        let width = c.measure(f.font, text);
        let em = em.min(f.size.x * 0.8 / width.max(0.1));
        let mut x = f.center.x - width * em * 0.5;
        let mut n = 0;
        for w in text.split(' ') {
            let s = c.text.shape(f.font, w);
            c.word(&s, vec2(x, f.center.y + y), em, |i, _| {
                let mut p = styles::pop(f.since(from + delay + (n + i) as f64 * 0.028));
                let color = if delay > 0.0 { f.theme.secondary } else { f.theme.lyric };
                p.ink = Ink { color, right: color, ..p.ink }.alpha(1.0 - out);
                p.shift.y -= 0.12 * out;
                Some(p)
            });
            n += s.letters.len();
            x += (s.width + 0.26) * em;
        }
    }
}

fn dots(f: &Frame, c: &mut Canvas, from: f64, to: f64) {
    if f.t < from || f.t > to {
        return;
    }
    let edge = smooth(f.since(from) / 0.5) * (1.0 - smooth(1.0 - (to - f.t) as f32 / 0.4));
    let through = ((f.t - from) / (to - from)) as f32;
    let r = f.em * 0.085;
    for i in 0..3 {
        let lit = smooth(through * 3.0 - i as f32);
        let breathe = 1.0 + 0.1 * (f.wall as f32 * 2.2 - i as f32 * 0.6).sin();
        let col = f.theme.secondary.mix(f.theme.lyric, lit).a((0.45 + 0.55 * lit) * edge);
        let at = f.center + vec2((i as f32 - 1.0) * f.em * 0.42, 0.0);
        c.rect(at, Vec2::splat(r * breathe * (0.6 + 0.4 * edge)), RectLook::fill(col).radius(r * 2.0));
    }
}

/// Fills the screen with the cover's colours, drifting. `level` is how bright.
pub fn backdrop(c: &mut Canvas, level: f32) {
    let size = c.size;
    c.scope(900_100);
    c.raw(
        Quad {
            p: [[0.0; 4]; 4],
            uv: [0.0, 0.0, 1.0, 1.0],
            color: [level, level, level, 1.0],
            color2: [0.0; 4],
            a: [0.0; 4],
            b: [0.0; 4],
            motion: [0.0; 2],
            blur: 0.0,
            kind: crate::canvas::BACKDROP,
        },
        Vec2::ZERO,
        size,
    );
}
