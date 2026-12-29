//! The glow around the edge of the screen.

use crate::canvas::{Canvas, Quad, LIGHT};
use glam::{vec2, Vec2};
use lyra_core::settings::{Light, LightColors, LightMotion};
use lyra_core::{Rgb, Theme};

/// Share of the edge the travelling band covers.
const SPAN: f32 = 0.74;

/// Moves with the music, so it needs a memory.
#[derive(Clone, Copy, Debug, Default)]
pub struct Runner {
    pub phase: f32,
    pub level: f32,
    pub time: f32,
}

impl Runner {
    /// `level` is how loud the beat is now, and `hit` how hard a cut to another style hits,
    /// both from 0 to 1. The light rushes round with it.
    pub fn step(&mut self, dt: f32, light: &Light, level: f32, hit: f32) {
        let dt = dt.clamp(0.0, 0.1);
        let hit = if light.motion == LightMotion::Still { 0.0 } else { hit };
        let level = swell(light, level, hit);
        // Up at once, down gently.
        let k = if level > self.level { 28.0 } else { 5.0 };
        self.level += (level - self.level) * (1.0 - (-k * dt).exp());
        // Half speed is once around every 2.2 seconds.
        let turns = (light.speed * 2.0).powi(2).clamp(0.05, 4.0) / 2.2;
        self.phase = (self.phase + dt * turns * (1.0 + 0.5 * self.level + 2.5 * hit)).fract();
        self.time = (self.time + dt * (0.6 + light.speed)) % 3600.0;
    }
}

/// How far the light swells with a beat and with a cut, which are both from 0 to 1.
pub fn swell(light: &Light, level: f32, hit: f32) -> f32 {
    match light.motion {
        LightMotion::Still => 0.0,
        LightMotion::Flow => hit * 0.8,
        LightMotion::MusicSync => level.max(hit * 0.8),
    }
}

/// Runs around the part of the screen from `corner` to `end`. `cover` has the colours of the
/// album art, and `words` those the lyrics are in.
pub fn draw(c: &mut Canvas, light: &Light, [cover, words]: [&Theme; 2], run: &Runner, [corner, end]: [Vec2; 2], alpha: f32) {
    if alpha <= 0.0 {
        return;
    }
    let (a, b): (Rgb, Rgb) = match light.colors {
        LightColors::Cover => (cover.light_a, cover.light_b),
        LightColors::Lyrics => (words.light_a, words.light_b),
        LightColors::One => (light.color_a, light.color_a),
        LightColors::Two => (light.color_a, light.color_b),
    };
    let size = end - corner;
    let unit = size.min_element() / 100.0;
    let thick = unit * crate::ease::lerp(0.25, 3.2, light.thickness);
    let glow = unit * light.glow * 7.0;
    let reach = (thick * 3.2 + glow * 2.8).min(size.min_element() * 0.5);
    let q = |lo: Vec2, hi: Vec2| Quad {
        p: [[0.0; 4]; 4],
        uv: [lo.x, lo.y, hi.x, hi.y],
        color: a.a(light.brightness * alpha),
        color2: b.a(1.0),
        a: [thick, glow, run.phase, SPAN],
        b: [run.level, (light.motion == LightMotion::Still) as u8 as f32, run.time, 0.0],
        motion: size.to_array(),
        blur: 0.0,
        kind: LIGHT,
    };
    c.scope(usize::MAX - 9);
    for (lo, hi) in [
        (vec2(0.0, 0.0), vec2(size.x, reach)),
        (vec2(0.0, size.y - reach), size),
        (vec2(0.0, reach), vec2(reach, size.y - reach)),
        (vec2(size.x - reach, reach), vec2(size.x, size.y - reach)),
    ] {
        c.raw(q(lo, hi), corner + lo, corner + hi);
    }
}
