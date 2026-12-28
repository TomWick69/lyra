//! The full-screen scene: black or the cover's colours, the time, and the lyrics.

use glam::vec2;
use lyra_core::settings::Backdrop;
use lyra_core::{Rgb, Settings, Theme};
use lyra_engine::canvas::{Canvas, Ink, RectLook};
use lyra_engine::ease::smooth;
use lyra_engine::{frame, Quad, Text};

pub struct Scene<'a> {
    pub size: (f32, f32),
    pub alpha: f32,
    pub settings: &'a Settings,
    pub theme: Theme,
    pub clock: &'a (String, String),
    pub hint: &'a str,
    /// Seconds since it opened.
    pub age: f32,
    pub has_cover: bool,
}

/// What goes behind the lyrics.
pub fn behind(text: &mut Text, s: &Scene) -> Vec<Quad> {
    let size = vec2(s.size.0, s.size.1);
    let mut c = Canvas::new(text, size);
    c.rect(size * 0.5, size, RectLook::fill(Rgb(0.0, 0.0, 0.0).a(s.alpha)));
    if s.settings.stage.backdrop == Backdrop::Cover && s.has_cover {
        c.alpha = s.alpha;
        frame::backdrop(&mut c, 0.5 * s.alpha);
        // The backdrop is opaque; blend it in with the black by its brightness.
        if let Some(q) = c.quads.last_mut() {
            q.color[3] = s.alpha;
        }
    }
    let style = lyra_engine::STYLES[lyra_engine::styles::index(&s.settings.style)].id;
    // Notifications brings its own clock.
    if s.settings.stage.clock && style != "notifications" {
        let u = size.min_element() / 100.0;
        let sans = c.text.font("sans");
        let warm = Rgb(0.93, 0.88, 0.82).mix(s.theme.lyric, 0.12);
        let a = s.alpha * smooth(s.age / 0.8);
        let x = size.x * 0.5;
        c.label(sans, &s.clock.1, vec2(x, u * 9.0), u * 2.6, 0.5, Ink::new(warm).alpha(a * 0.75));
        c.label(sans, &s.clock.0, vec2(x, u * 19.0), u * 11.5, 0.5, Ink::new(warm).alpha(a * 0.62));
    }
    c.finish().quads
}

/// The line at the bottom that says how to leave; it shows itself out.
pub fn hint(text: &mut Text, s: &Scene) -> Vec<Quad> {
    let size = vec2(s.size.0, s.size.1);
    let a = s.alpha * smooth(s.age / 0.8) * (1.0 - smooth((s.age - 6.0) / 1.5));
    if a <= 0.0 || s.hint.is_empty() {
        return Vec::new();
    }
    let mut c = Canvas::new(text, size);
    let u = size.min_element() / 100.0;
    let sans = c.text.font("sans");
    c.label(sans, s.hint, vec2(size.x * 0.5, size.y - u * 5.0), u * 1.7, 0.5, Ink::new(Rgb::WHITE).alpha(a * 0.6));
    c.finish().quads
}

/// A short note over the desktop, after a hotkey.
pub fn toast(text: &mut Text, size: (f32, f32), words: &str, age: f32, theme: &Theme) -> Vec<Quad> {
    let a = smooth(age / 0.12) * (1.0 - smooth((age - 1.3) / 0.35));
    if a <= 0.0 {
        return Vec::new();
    }
    let size = vec2(size.0, size.1);
    let mut c = Canvas::new(text, size);
    let em = size.min_element() * 0.021;
    let sans = c.text.font("sans");
    let w = c.measure(sans, words) * em;
    let mid = vec2(size.x * 0.5, size.y * 0.9 + (1.0 - smooth(age / 0.18)) * em);
    let half = vec2(w * 0.5 + em * 1.1, em * 1.15);
    c.rect(mid + vec2(0.0, em * 0.3), half, RectLook::fill(Rgb(0.0, 0.0, 0.0).a(0.35 * a)).radius(half.y).feather(em));
    c.rect(mid, half, RectLook::fill(Rgb(0.08, 0.08, 0.09).a(0.94 * a)).radius(half.y));
    c.label(sans, words, vec2(mid.x, mid.y + em * 0.36), em, 0.5, Ink::new(theme.lyric.mix(Rgb::WHITE, 0.4)).alpha(a));
    c.finish().quads
}
