//! The song as a walk across a city: every word is a corner further on.
//!
//! The city is a grid pulled out of shape, with a river through it, avenues that cut
//! across, tall districts and low ones. Everything follows from its place on the grid, so
//! the city has no end and is always the same.

use super::phone::{shadow, wrap, write, Feed, WHITE};
use super::scenes::part;
use super::*;
use crate::canvas::RectLook;
use glam::{ivec2, vec4, Affine2, IVec2, Quat, Vec4, Vec4Swizzles};
use std::f32::consts::{FRAC_PI_2, PI};

/// A sign goes up this long before its word is sung.
const EARLY: f64 = 0.05;

/// How many corners of the walk are known before and after the one it is at.
const KNOWN: usize = 14;

/// The corners it goes by. It sets out from corner 0, and word `i` is at corner `i + 1`.
struct Route {
    first: usize,
    at: Vec<IVec2>,
    /// Every street it takes, one block at a time, with the corner that lies at its end.
    streets: Vec<(IVec2, IVec2, usize)>,
}

/// A street has two ends; this names it by the same one whichever way it is walked.
fn street(from: IVec2, way: IVec2) -> (IVec2, IVec2) {
    if (way.x, way.y) < (0, 0) { (from + way, -way) } else { (from, way) }
}

impl Route {
    /// It goes right, or up or down and then right again, so it never crosses itself.
    fn new(song: &Song, around: usize) -> Route {
        let first = around.saturating_sub(KNOWN);
        let mut at = Vec::with_capacity(2 * KNOWN + 1);
        let mut p = IVec2::ZERO;
        // The last step, and how many like it there have been.
        let (mut last, mut run) = (ivec2(1, 0), 1);
        for k in 0..=around + KNOWN {
            if k >= first {
                at.push(p);
            }
            let r = hash(k, 91);
            let side = if hash(k, 92) < 0.5 { -1 } else { 1 };
            let step = match (last.x, last.y) {
                (0, y) if run < 2 && r < 0.2 => ivec2(0, y),
                (0, y) if r < 0.42 => ivec2(1, y),
                (0, _) => ivec2(1, 0),
                (_, 0) if run < 2 && r < 0.3 => ivec2(1, 0),
                (_, 0) if r < 0.46 => ivec2(1, side),
                (_, 0) => ivec2(0, side),
                (_, y) if r < 0.4 => ivec2(0, y),
                _ => ivec2(1, 0),
            };
            run = if step == last { run + 1 } else { 1 };
            last = step;
            // With time to spare it walks two blocks.
            let gap = if k > 0 { song.words.get(k).map_or(0.0, |w| w.start - song.words[k - 1].start) } else { 9.0 };
            let far = if step == ivec2(1, 0) && gap > 1.1 { 2 } else { 1 };
            p += step * far;
        }
        let streets = (1..at.len())
            .flat_map(|i| {
                let way = (at[i] - at[i - 1]).signum();
                let blocks = (at[i] - at[i - 1]).abs().max_element();
                let from = at[i - 1];
                (0..blocks).map(move |n| {
                    let (from, way) = street(from + way * n, way);
                    (from, way, first + i)
                })
            })
            .collect();
        Route { first, at, streets }
    }

    fn at(&self, corner: usize) -> IVec2 {
        self.at[corner.clamp(self.first, self.first + self.at.len() - 1) - self.first]
    }

    /// The way to `corner` from the one before.
    fn step(&self, corner: usize) -> IVec2 {
        self.at(corner) - self.at(corner.saturating_sub(1))
    }

    /// Which way it is walked: a direction on the grid.
    fn heading(&self, corner: usize) -> Vec2 {
        self.step(corner).as_vec2().normalize_or(Vec2::X)
    }

    fn corners(&self) -> Range<usize> {
        self.first + 1..self.first + self.at.len()
    }

    /// The corner it reaches by the street from `g` towards `d`, if it takes that street.
    fn uses(&self, g: IVec2, d: IVec2) -> Option<usize> {
        let (g, d) = street(g, d);
        self.streets.iter().find(|s| s.0 == g && s.1 == d).map(|s| s.2)
    }
}

/// From the grid to the ground, in blocks. Streets are unevenly spaced, and none is straight.
fn ground(p: Vec2) -> Vec2 {
    let jog = |g: f32, axis: usize| (hash((g as i32 + 4096) as usize, 90 + axis) - 0.5) * 0.5;
    let one = |x: f32, axis| {
        let i = x.floor();
        x + lerp(jog(i, axis), jog(i + 1.0, axis), x - i)
    };
    let q = vec2(one(p.x, 3), one(p.y, 4));
    q + vec2(
        0.36 * (q.y * 0.62 + 1.6 * (q.x * 0.21).sin()).sin(),
        0.3 * (q.x * 0.66 + 1.1).sin() + 0.1 * (q.x * 1.7 + q.y * 0.5).sin(),
    )
}

/// Where a river is at row `y`. There is one every dozen blocks or so.
fn river(n: i32, y: f32) -> f32 {
    let r = n as f32;
    13.0 * r + 6.0 + 1.5 * (0.55 * y + 2.0 * r).sin() + 0.5 * (1.2 * y + r).sin()
}
fn river_by(x: f32) -> i32 {
    ((x - 6.0) / 13.0).round() as i32
}
/// Blocks to the middle of the nearest river.
fn to_river(p: Vec2) -> f32 {
    (p.x - river(river_by(p.x), p.y)).abs()
}

/// Where an avenue is at row `y`. They cut across the grid.
fn avenue(n: i32, y: f32) -> f32 {
    11.0 * n as f32 - 2.5 + 0.58 * y
}
fn avenue_by(p: Vec2) -> i32 {
    ((p.x + 2.5 - 0.58 * p.y) / 11.0).round() as i32
}
fn to_avenue(p: Vec2) -> f32 {
    (p.x - avenue(avenue_by(p), p.y)).abs()
}

/// A name for one thing of a kind at one place on the grid.
fn id(kind: usize, g: IVec2) -> usize {
    kind << 40 | ((g.x + 4096) as usize) << 20 | (g.y + 4096) as usize
}

#[derive(Clone, Copy, PartialEq)]
enum Block {
    Park,
    /// Open ground beside water or an avenue, with a few trees.
    Edge,
    Houses,
}

/// The buildings of a block, the ones furthest away first: left, top, right and bottom as
/// shares of it, and a height from 0 to 1.
fn houses(g: IVec2, mut each: impl FnMut(usize, [f32; 4], f32)) {
    let n = id(0, g);
    let r = |k: usize| hash(n, 100 + k);
    let tall = {
        let (x, y) = (g.x as f32, g.y as f32);
        0.5 + 0.5 * (x * 0.45 + 0.7).sin() * (y * 0.52 + 0.3).cos()
    };
    let across = r(0) < 0.5;
    let cut = lerp(0.36, 0.64, r(1));
    for side in 0..2 {
        let side = if across { 1 - side } else { side };
        let (a, b) = [(0.0, cut), (cut, 1.0)][side];
        let at = if r(2 + side) < 0.62 { lerp(0.34, 0.66, r(4 + side)) } else { 1.0 };
        for part in 0..2 {
            let part = if across { part } else { 1 - part };
            let (from, to) = [(0.0, at), (at, 1.0)][part];
            let k = side * 2 + part;
            // Some lots are empty.
            if to - from > 0.1 && r(6 + k) > 0.1 {
                let lot = if across { [a, from, b, to] } else { [from, a, to, b] };
                each(k, lot, (0.12 + 0.88 * r(10 + k).powi(3)) * lerp(0.25, 1.0, tall));
            }
        }
    }
}

pub fn map(f: &Frame, c: &mut Canvas) {
    // Signs and cards need no halo of their own.
    c.shadow = 0.0;
    let song = f.song;
    let words = &song.words;
    if words.is_empty() {
        return;
    }
    // The last corner reached, and the one it is on the way to.
    let here = words.partition_point(|w| w.start <= f.t);
    let next = (here + 1).min(words.len());
    let route = Route::new(song, here);
    let due = |k: usize| words[k - 1].start;
    let leaves = |k: usize| {
        let soonest = if k > 1 { due(k - 1) + 0.06 } else { f64::MIN };
        soonest.max(due(k) - 2.4).min(due(k) - 0.03)
    };
    let walked = |k: usize| {
        let time = (due(k) - leaves(k)) as f32;
        let u = sat(f.since(leaves(k)) / time);
        // No stopping at every corner when the words come quickly.
        lerp(u, in_out_sine(u), smooth((time - 0.15) / 0.4))
    };
    // The camera is slower, and may still be on its way to the corners before.
    let done = |k: usize| if k == 0 { 1.0 } else { smooth(f.since(leaves(k)) / ((due(k) - leaves(k)) as f32 + 0.5)) };
    let idle = {
        let since = if here > 0 { smooth(f.since(words[here - 1].end + 0.8) / 1.5) } else { 1.0 };
        let until = if here < words.len() { smooth(((due(here + 1) - f.t) as f32 - 0.4) / 1.4) } else { 1.0 };
        since * until
    };
    let view: Vec4 = chase(
        next,
        |k| {
            let d = route.heading(k);
            let at = ground(route.at(k).as_vec2()) + d * 0.32;
            let line = words[k.max(1) - 1].line;
            // The map turns a little with every corner, so that ahead is mostly up and to the right.
            let yaw = -0.27 - 0.2 * d.y.atan2(d.x) / FRAC_PI_2 + (hash(line, 95) - 0.5) * 0.16;
            vec4(at.x, at.y, yaw, lerp(0.92, 1.14, hash(line, 96)))
        },
        done,
    );
    let block = f.em * 2.3 * view.w * (1.0 - 0.16 * idle);
    let turned = Vec2::from_angle(view.z + 0.03 * f.wave(0.13, 0.0) + 0.07 * idle * f.wave(0.21, 1.0));
    let mid = f.center + vec2(0.0, f.em * 0.8);
    let reach = vec2(8.0, 4.9) * f.em;
    let see = |p: Vec2| mid + turned.rotate(ground(p) - view.xy()) * block;
    let near = |p: Vec2| 1.0 - smooth(((p - mid) / reach).length() * 2.0 - 1.0);
    let way = |a: Vec2, b: Vec2| {
        let (p, q) = (see(a), see(b));
        [p, see((a + b) * 0.5) * 2.0 - (p + q) * 0.5, q]
    };

    let soil = f.theme.secondary.mix(Rgb(0.055, 0.065, 0.085), 0.9);
    // Towards the rim everything takes on the colour of the soil before it fades, so that
    // streets that overlap do not show where.
    let tint = |col: Rgb, near: f32| soil.mix(col, smooth(near * 1.6)).a(smooth(near * 9.0));
    let green = soil.mix(Rgb::hex(0x2f7a4e), 0.3);
    let water = soil.mix(Rgb::hex(0x2a6aa8), 0.45);

    const W: i32 = 11;
    const H: i32 = 9;
    let middle = chase(next, |k| route.at(k).as_vec2(), done).round().as_ivec2();
    let corner = middle - ivec2(W / 2, H / 2);
    let grid: Vec<(Vec2, f32)> = (0..W * H)
        .map(|i| {
            let p = see((corner + ivec2(i % W, i / W)).as_vec2());
            (p, near(p))
        })
        .collect();
    let node = |g: IVec2| grid[((g.y - corner.y) * W + g.x - corner.x) as usize];
    let kind = |g: IVec2| {
        let p = g.as_vec2() + 0.5;
        // Where the walk cuts across a block there has to be a way through.
        let crossed = route.corners().any(|k| {
            let s = route.step(k);
            s.x != 0 && s.y != 0 && route.at(k - 1).min(route.at(k)) == g
        });
        if crossed {
            Block::Park
        } else if to_river(p) < 0.95 || to_avenue(p) < 0.62 {
            Block::Edge
        } else if hash(id(0, g), 97) < 0.09 {
            Block::Park
        } else {
            Block::Houses
        }
    };
    let cells: Vec<(IVec2, [(Vec2, f32); 4], f32, Block)> = (0..H - 1)
        .flat_map(|y| (0..W - 1).rev().map(move |x| ivec2(x, y)))
        .filter_map(|o| {
            let g = corner + o;
            let at = [node(g), node(g + ivec2(1, 0)), node(g + ivec2(1, 1)), node(g + ivec2(0, 1))];
            let near = at.iter().map(|n| n.1).fold(0.0, f32::max);
            (near > 0.01).then(|| (g, at, near, kind(g)))
        })
        .collect();
    // A place in a block, by its shares across and down, and how near it is.
    let spot = |at: &[(Vec2, f32); 4], x: f32, y: f32| {
        let p = at[0].0.lerp(at[1].0, x).lerp(at[3].0.lerp(at[2].0, x), y);
        (p, lerp(lerp(at[0].1, at[1].1, x), lerp(at[3].1, at[2].1, x), y))
    };

    let mut feet = Vec::new();
    c.in_space(mid, Quat::from_rotation_x(-0.82 + 0.03 * f.wave(0.17, 1.0)), 0.0, |c| {
        c.scope(id(1, IVec2::ZERO));
        c.rect(mid, reach * 0.8, RectLook::fill(soil.a(0.97)).radius(reach.y * 0.8).feather(f.em * 1.5));
        for (g, at, near, kind) in &cells {
            if *kind == Block::Park {
                let (m, _) = spot(at, 0.5, 0.5);
                let u = (at[1].0 - at[0].0 + at[2].0 - at[3].0) * 0.25;
                let v = (at[3].0 - at[0].0 + at[2].0 - at[1].0) * 0.25;
                c.scope(id(2, *g));
                let m = Affine2::from_mat2_translation(glam::Mat2::from_cols(u.normalize(), v.normalize()), m);
                let half = vec2(u.length(), v.length()) - Vec2::splat(block * 0.05);
                c.with(m, |c| c.rect(Vec2::ZERO, half, RectLook::fill(tint(green, *near)).radius(block * 0.12)));
            }
        }
        let rows = corner.y..corner.y + H - 1;
        for n in river_by(corner.x as f32)..=river_by((corner.x + W) as f32) {
            for y in rows.clone() {
                let y = y as f32;
                let run = way(vec2(river(n, y), y), vec2(river(n, y + 1.0), y + 1.0));
                let (a, b) = (near(run[0]), near(run[2]));
                if a.max(b) > 0.0 {
                    c.scope(id(3, ivec2(n, y as i32)));
                    let width = |y: f32| block * (0.6 + 0.14 * (y * 0.9 + n as f32).sin());
                    c.curve(run, [width(y), width(y + 1.0)], [tint(water, a), tint(water, b)], 0.0);
                    // Light on the water, going downstream.
                    for k in 0..2 {
                        let u = (hash(id(3, ivec2(n, y as i32)), k) + (f.wall * 0.11).fract() as f32).fract();
                        let off = (hash(id(4, ivec2(n, y as i32)), k) - 0.5) * 0.34;
                        let at = |y: f32| see(vec2(river(n, y) + off, y));
                        let (p, q) = (at(y + u), at(y + u + 0.12));
                        let shine = smooth(u * 5.0) * smooth((1.0 - u) * 5.0);
                        c.line(p, q, block * 0.012, WHITE.a(0.22 * near(p) * shine));
                    }
                }
            }
        }
        // Streets. Some are missing, and only the big ones have bridges.
        let road = |g: IVec2, k: usize| if k == 0 { g.y.rem_euclid(3) == 0 } else { g.x.rem_euclid(4) == 1 };
        for y in 0..H {
            for x in 0..W {
                let g = corner + ivec2(x, y);
                for (k, d) in [ivec2(1, 0), ivec2(0, 1)].into_iter().enumerate() {
                    if x + d.x >= W || y + d.y >= H {
                        continue;
                    }
                    let ((a, na), (b, nb)) = (node(g), node(g + d));
                    if na.max(nb) <= 0.0 {
                        continue;
                    }
                    let main = road(g, k);
                    let half = g.as_vec2() + d.as_vec2() * 0.5;
                    if !main && (hash(id(5 + k, g), 98) < 0.2 || to_river(half) < 0.55) && route.uses(g, d).is_none() {
                        continue;
                    }
                    c.scope(id(5 + k, g));
                    let (width, white) = if main { (0.13, 0.17) } else { (0.068, 0.105) };
                    let col = soil.mix(WHITE, white);
                    c.curve([a, (a + b) * 0.5, b], [block * width; 2], [tint(col, na), tint(col, nb)], 0.0);
                }
            }
        }
        let (lo, hi) = (avenue_by(corner.as_vec2()), avenue_by((corner + ivec2(W, 0)).as_vec2()) + 1);
        for pass in 0..2 {
            for n in lo..=hi {
                for y in rows.clone() {
                    let run = way(vec2(avenue(n, y as f32), y as f32), vec2(avenue(n, y as f32 + 1.0), y as f32 + 1.0));
                    let ends = [near(run[0]), near(run[2])];
                    if ends[0].max(ends[1]) > 0.0 {
                        c.scope(id(7 + pass, ivec2(n, y)));
                        let (width, col) = [(0.27, soil), (0.17, soil.mix(WHITE, 0.22))][pass];
                        c.curve(run, [block * width; 2], ends.map(|n| tint(col, n)), 0.0);
                    }
                }
            }
        }
        // Cars, two ways along the big streets.
        for line in 0..W + H {
            let (k, g) = if line < H { (0, corner + ivec2(0, line)) } else { (1, corner + ivec2(line - H, 0)) };
            if !road(g, k) {
                continue;
            }
            let (start, fixed) = if k == 0 { (corner.x, g.y) } else { (corner.y, g.x) };
            let long = if k == 0 { W } else { H } - 1;
            for (dir, s) in [-1.0f32, 1.0].into_iter().enumerate() {
                let own = |n: usize| hash((fixed + 4096) as usize * 4 + k * 2 + dir, n);
                const EVERY: f64 = 2.7;
                let gone = f.wall * lerp(0.28, 0.5, own(1)) as f64 * s as f64 + own(2) as f64 * EVERY;
                let first = ((start as f64 - gone) / EVERY).ceil() as i64;
                for n in first.. {
                    let u = (n as f64 * EVERY + gone) as f32;
                    if u > (start + long) as f32 {
                        break;
                    }
                    let lane = fixed as f32 - s * 0.028 * if k == 0 { -1.0 } else { 1.0 };
                    let at = |u: f32| see(if k == 0 { vec2(u, lane) } else { vec2(lane, u) });
                    let (p, q) = (at(u), at((u + 0.085 * s).clamp(start as f32, (start + long) as f32)));
                    let n0 = near(p);
                    if n0 > 0.0 {
                        c.scope(id(9 + dir + 2 * k, ivec2((n % 4096) as i32, fixed)));
                        c.halo(q, block * 0.13, Rgb(1.0, 0.93, 0.78).a(0.32 * n0));
                        c.curve([p, (p + q) * 0.5, q], [block * 0.03; 2], [soil.mix(f.theme.highlight, 0.7).a(n0), Rgb(1.0, 0.95, 0.85).a(n0)], 0.0);
                    }
                }
            }
        }
        for (g, at, _, kind) in &cells {
            let g = *g;
            if *kind == Block::Houses {
                // Buildings duck when the walk comes along behind them.
                let duck = [(g, ivec2(1, 0)), (g + ivec2(1, 0), ivec2(0, 1))].into_iter().filter_map(|(g, d)| route.uses(g, d));
                let duck = duck
                    .chain(route.corners().find(|&k| [g, g + ivec2(1, 0)].contains(&route.at(k))))
                    .map(|k| if k <= words.len() { smooth(f.since(due(k) - 2.4) / 1.1) } else { 0.0 })
                    .fold(0.0, f32::max);
                let n = id(0, g);
                houses(g, |k, lot, tall| {
                    let inset = |x: f32| lerp(0.13, 0.87, x);
                    let [x0, y0, x1, y1] = [inset(lot[0]) + 0.02, inset(lot[1]) + 0.02, inset(lot[2]) - 0.02, inset(lot[3]) - 0.02];
                    let foot = [spot(at, x0, y0), spot(at, x1, y0), spot(at, x1, y1), spot(at, x0, y1)];
                    let near = foot.iter().map(|p| p.1).sum::<f32>() * 0.25;
                    c.scope(id(13 + k, g));
                    let bright = 0.1 + 0.07 * hash(n, 120 + k) + 0.12 * tall;
                    let roof = soil.mix(WHITE.mix(f.theme.secondary, 0.35), bright);
                    let wall = |shade: f32| tint(roof.mix(Rgb(0.0, 0.0, 0.0), shade), near);
                    // They rise as they come into view.
                    let height = block * 0.8 * tall * (1.0 - 0.8 * duck) * smooth(near * 2.6);
                    c.tower(foot.map(|p| p.0), height, tint(roof, near), [wall(0.5), wall(0.25), wall(0.45), wall(0.3)]);
                });
            } else {
                let park = *kind == Block::Park;
                c.scope(id(17, g));
                for k in 0..if park { 9 } else { 4 } {
                    let r = |n: usize| hash(id(17, g), k * 4 + n);
                    let p = vec2(lerp(0.14, 0.86, r(0)), lerp(0.14, 0.86, r(1)));
                    let on = g.as_vec2() + p;
                    let (at, near) = spot(at, p.x, p.y);
                    // Not on the paths, and not in the water.
                    let clear = !park || ((p.x - p.y).abs() > 0.16 && (p.x + p.y - 1.0).abs() > 0.16);
                    if !clear || to_river(on) < 0.5 || to_avenue(on) < 0.24 || near <= 0.0 {
                        c.skip(2);
                        continue;
                    }
                    let size = block * lerp(0.045, 0.085, r(2));
                    c.dot(at + vec2(size * 0.3, size * 0.2), size * 1.1, Rgb(0.0, 0.0, 0.0).a(0.3 * near));
                    c.depth = -size * 1.3;
                    let leaf = soil.mix(Rgb::hex(0x4fae74), lerp(0.4, 0.62, r(3)));
                    c.dot(at + vec2(size * 0.06, 0.0) * f.wave(1.1, r(0) * 9.0), size, tint(leaf, near));
                    c.depth = 0.0;
                }
            }
        }

        // The way, with an outline to lift it off the streets: first what is still to come of
        // this line, then what has been walked.
        for k in here + 1..=(here + 9).min(words.len()) {
            let line = words[k - 1].line;
            let turn = (k - 1 - song.lines[line].words.start) as f32;
            let show = smooth((f.since(song.lines[line].start - 0.9) - turn * 0.05) / 0.3);
            let show = show * if k == next { 1.0 - walked(k) } else { 1.0 };
            let (a, step) = (route.at(k - 1), route.step(k));
            let n = step.abs().max_element();
            for j in 0..2 {
                c.scope(id(19 + j as usize, ivec2(k as i32, 0)));
                if show > 0.0 && j < n {
                    let run = way((a + step / n * j).as_vec2(), (a + step / n * (j + 1)).as_vec2());
                    c.curve(run, [block * 0.055; 2], [run[0], run[2]].map(|p| f.theme.highlight.a(0.34 * show * near(p))), 0.0);
                }
            }
        }
        for pass in 0..2 {
            for k in here.saturating_sub(11).max(1)..=next {
                let so_far = if k <= here { 1.0 } else { walked(k) };
                let (a, step) = (route.at(k - 1), route.step(k));
                let n = step.abs().max_element();
                for j in 0..n {
                    let share = sat(so_far * n as f32 - j as f32);
                    if share <= 0.0 {
                        continue;
                    }
                    let run = part(way((a + step / n * j).as_vec2(), (a + step / n * (j + 1)).as_vec2()), share);
                    c.scope(id(21 + pass * 2 + j as usize, ivec2(k as i32, 0)));
                    // Older parts are thinner and duller.
                    let old = smooth(((here - k.min(here)) as f32 + if here < next { walked(next) } else { 0.0 } - 1.0) / 9.0);
                    let (width, col) = [(0.2, soil.mix(Rgb(0.0, 0.0, 0.0), 0.4)), (0.13, f.theme.highlight.mix(soil, 0.6 * old))][pass];
                    let fade = 1.0 - smooth((old - 0.8) * 5.0);
                    let ends = [run[0], run[2]].map(|p| {
                        let mut t = tint(col, near(p));
                        t[3] *= fade;
                        t
                    });
                    c.curve(run, [block * width * lerp(1.0, 0.7, old) * smooth(share * 6.0); 2], ends, 0.0);
                }
            }
        }
        for k in here.saturating_sub(8).max(1)..=next {
            let p = see(route.at(k).as_vec2());
            let x = f.since(due(k) - EARLY);
            if x <= 0.0 {
                break;
            }
            c.scope(id(25, ivec2(k as i32, 0)));
            c.dot(p, block * 0.05 * out_back(x / 0.3, 2.0), WHITE.a(smooth(near(p) * 3.0)));
            let ring = smooth(x / 0.7);
            c.rect(p, Vec2::splat(block * (0.06 + 0.4 * ring)), RectLook::fill(f.theme.highlight.a(0.7 * (1.0 - ring) * smooth(x / 0.05))).radius(block).border(block * 0.03));
            feet.push(Foot { word: k - 1, at: c.project(p), near: near(p), climb: -turned.rotate(route.heading(k)).y });
        }

        // You are here.
        let (a, step) = (route.at(next - 1).as_vec2(), route.step(next).as_vec2());
        let on = if here < next { a + step * walked(next) } else { route.at(here).as_vec2() };
        let me = see(on);
        let ahead: Vec2 = chase(next, |k| route.heading(k), |k| if k == 0 { 1.0 } else { smooth(f.since(leaves(k)) / 0.2) });
        // It looks about while it waits.
        let looks = turned.rotate(ahead.normalize_or(Vec2::X)).rotate(Vec2::from_angle(0.7 * idle * f.wave(0.9, 0.0)));
        let paces = step.length() * if here < next { walked(next) } else { 1.0 };
        let bounce = 1.0 + 0.07 * (paces * PI * 5.0).sin().abs() * (1.0 - idle);
        c.scope(id(26, IVec2::ZERO));
        let pulse = (f.wall * 0.7).fract() as f32;
        c.halo(me, block * (0.2 + 0.6 * pulse), f.theme.highlight.a(0.7 * (1.0 - pulse) * smooth(pulse * 8.0)));
        c.curve([me, me + looks * block * 0.3, me + looks * block * 0.62], [block * 0.05, block * 0.5], [f.theme.light_b.a(0.75), f.theme.light_b.a(0.0)], 0.0);
        c.dot(me + vec2(0.0, block * 0.03), block * 0.18, Rgb(0.0, 0.0, 0.0).a(0.4));
        c.dot(me, block * 0.145 * bounce, WHITE.a(1.0));
        c.dot(me, block * 0.1 * bounce, f.theme.light_b.a(1.0));
    });
    let sheet = Sheet::new(f, c);
    signs(f, c, &feet, here as f32 + if here < next { walked(next) } else { 0.0 }, sheet.as_ref());
    let Some(sheet) = sheet else { return };
    directions(f, c, &sheet, |k| {
        // How sharply the way turns at a corner: -1 left, 1 right.
        let (a, b) = (route.heading(k), route.heading(k + 1));
        if k == 0 || k >= words.len() { 0.0 } else { a.perp_dot(b).atan2(a.dot(b)) / FRAC_PI_2 }
    }, |k| if k == 0 { 1.0 } else { smooth(f.since(leaves(k)) / 0.22) }, next);
}

/// Where a sign stands.
struct Foot {
    word: usize,
    at: [f32; 4],
    near: f32,
    /// How much the way there went up the screen, from -1 to 1.
    climb: f32,
}

/// Signs stand up from the corners, facing you, with the newest in front. `count` is how many
/// corners have gone by, with a part of the next.
fn signs(f: &Frame, c: &mut Canvas, feet: &[Foot], count: f32, sheet: Option<&Sheet>) {
    struct Sign {
        word: usize,
        foot: Vec2,
        em: f32,
        /// Middle and half size of the plate.
        mid: Vec2,
        half: Vec2,
        rise: f32,
        old: f32,
        alpha: f32,
    }
    let mut all: Vec<Sign> = Vec::with_capacity(feet.len());
    for &Foot { word: i, at: p, near, climb } in feet.iter().rev() {
        let w = &f.song.words[i];
        let own = |k: usize| hash(i, 990 + k);
        let old = (count - i as f32 - 1.0).max(0.0);
        let em = f.em * 0.66 / p[2].max(0.4) * (1.0 - 0.14 * smooth(old / 2.0));
        let wide = c.text.shape(f.font, &w.text).width + if w.icon.is_some() && f.icons { 1.1 } else { 0.0 };
        let half = vec2(wide * 0.5 + 0.5, 0.74) * em;
        let rise = spring(f.since(w.start - EARLY), lerp(190.0, 270.0, own(0)), lerp(12.0, 17.0, own(1)));
        // One further up the screen stands taller, one further down shorter, so that it does
        // not hide the sign before.
        let post = em * (lerp(0.7, 1.9, smooth(climb * 0.9 + 0.5)) + 0.5 * own(2));
        let foot = vec2(p[0], p[1]);
        let mut mid = foot + vec2((own(3) - 0.5) * half.x * 0.5, -(post + half.y) * rise);
        // Beneath the directions there is only so much room: a shorter post will do.
        let (under, roof) = sheet.map_or((0.0, f32::MIN), |s| {
            let apart = (s.mid.x - mid.x).abs() - s.half.x - half.x;
            (smooth(0.5 - apart / em) * smooth(s.there), s.mid.y + s.half.y + half.y + em * 0.24)
        });
        let lowest = foot.y - half.y - em * 0.2;
        mid.y += (roof.min(lowest) - mid.y).max(0.0) * under;
        let born = f.since(w.start - EARLY);
        let mut alpha = smooth(near * 2.5) * (1.0 - smooth((old - 4.2) / 2.2)) * smooth(born / 0.08);
        // If they would still meet, the older one makes room: it stretches to look over the top,
        // or ducks when it stands in front.
        for s in &all {
            let there = sat(s.rise * 1.2) * smooth(s.alpha * 2.0);
            let beside = smooth((s.half.x + half.x + em * 0.1 - (s.mid.x - mid.x).abs()) / (em * 0.6));
            let clear = s.half.y + half.y + em * 0.18;
            let d = mid.y - s.mid.y;
            let up = (clear + d).min(2.0 * (clear - d)).max(0.0);
            let room = (foot.y - half.y - em * 0.2 - mid.y).max(0.0);
            let down = (clear - d).min(2.0 * (clear + d)).clamp(0.0, room);
            mid.y += lerp(-up, down, smooth((foot.y - s.foot.y) / (em * 0.8) + 0.5)) * beside * there;
            let over = clear - em * 0.18 - (mid.y - s.mid.y).abs();
            alpha *= 1.0 - smooth(over / (em * 0.8)) * beside * there;
        }
        // Where there is no room at all it goes, rather than stand behind them.
        alpha *= 1.0 - smooth((roof - em * 0.2 - mid.y) / (em * 0.7)) * under;
        all.push(Sign { word: i, foot, em, mid, half, rise, old, alpha });
    }
    for s in all.iter().rev().filter(|s| s.alpha > 0.004) {
        let w = &f.song.words[s.word];
        let own = |k: usize| hash(s.word, 990 + k);
        let x = f.since(w.start - EARLY);
        // It swings when it lands, and goes over sideways when its time is up.
        let gone = smooth((s.old - 3.4) / 2.8);
        let swing = (own(4) - 0.5) * 0.05 + (own(5) - 0.5) * 0.7 * (-x * 5.0).exp() * (x * 13.0).cos() + (own(6) - 0.5) * 1.3 * gone;
        let em = s.em;
        let fresh = 1.0 - smooth(s.old / 0.9);
        let plate = Rgb(0.15, 0.16, 0.19).mix(f.theme.highlight, fresh);
        // Never the same grey as the plate on the way.
        let ink = WHITE.mix(f.theme.ink, smooth((fresh - 0.4) / 0.25));
        let m = Affine2::from_translation(s.foot) * Affine2::from_angle(swing) * Affine2::from_translation(-s.foot);
        let (old, half, mid) = (c.alpha, s.half * s.rise.min(1.15), s.mid);
        c.alpha *= s.alpha;
        c.with(m, |c| {
            c.scope(id(27, ivec2(s.word as i32, 0)));
            c.line(s.foot, vec2(s.foot.x, (mid.y + half.y).min(s.foot.y)), em * 0.075, WHITE.a(0.75));
            shadow(c, mid, half, em * 0.5, 0.45);
            c.rect(vec2(s.foot.x, mid.y + half.y - em * 0.04), Vec2::splat(em * 0.17 * s.rise), RectLook::fill(plate.a(0.98)).turn(PI * 0.25).radius(em * 0.04));
            c.rect(mid, half, RectLook::fill(plate.mix(WHITE, 0.09).a(0.98)).to(plate.a(0.98)).radius(half.y * 0.5));
            let left = mid.x - s.half.x + em * 0.5;
            let mut at = vec2(left, mid.y);
            if let Some(icon) = w.icon.filter(|_| f.icons) {
                let k = spring(x - 0.05, 260.0, 14.0);
                c.icon(icon, at + vec2(em * 0.45, 0.0), em * 0.95, &Pose { scale: k, turn: (1.0 - k) * (own(7) - 0.5) * 2.0, ..Pose::still(Ink::new(ink).alpha(0.8)) });
                at.x += em * 1.1;
            } else {
                c.skip(1);
            }
            let shaped = c.text.shape(f.font, &w.text);
            let step = stagger(w, shaped.letters.len()) as f32 * 0.7;
            let mood = Mood::of(s.word);
            c.word(&shaped, at + vec2(0.0, shaped.cap * 0.5 * em), em, |k, _| {
                let mut p = mood.enter(s.word, k, x - 0.02 - k as f32 * step);
                p.shift *= 0.6;
                p.ink = p.ink.paint(ink).blur(p.ink.blur * em * 0.05);
                Some(p)
            });
        });
        c.alpha = old;
    }
}

/// The sheet the directions stand on.
struct Sheet<'a> {
    feed: Feed<'a>,
    now: usize,
    /// How far it has come in.
    there: f32,
    /// Of what it said before, and of what it says now.
    sizes: [Vec2; 2],
    mid: Vec2,
    half: Vec2,
    em: f32,
    small: f32,
    height: f32,
}

impl<'a> Sheet<'a> {
    fn new(f: &Frame<'a>, c: &mut Canvas) -> Option<Self> {
        let song = f.song;
        let em = f.em * 0.46;
        let (small, height) = (em * 0.72, em * 1.32);
        let feed = Feed::new(song);
        let now = feed.last(f.t)?;
        let there = spring(f.since(feed.start(0)), 150.0, 17.0);
        if there <= 0.0 {
            return None;
        }
        let size = |c: &mut Canvas, k: usize| match feed.line(k) {
            Some(l) => {
                let w = wrap(f, c, l, em, f.em * 6.6);
                vec2(w.width * 0.5, w.rows.len() as f32 * height * 0.5)
            }
            None => {
                let wide = (c.measure(f.font, &song.title) * em).max(c.measure(f.font, &song.artist) * small);
                vec2(wide.min(f.em * 7.0) * 0.5, height * if song.artist.is_empty() { 0.5 } else { 0.95 })
            }
        };
        let sizes = [now.saturating_sub(1), now].map(|k| size(c, k));
        // It makes room before the new line is there, and shrinks once the old one is gone.
        let since = f.since(feed.start(now));
        let to = |a: f32, b: f32| lerp(a, b, if b > a { spring(since, 300.0, 32.0) } else { spring(since - 0.1, 230.0, 26.0) });
        let inner = vec2(to(sizes[0].x, sizes[1].x), to(sizes[0].y, sizes[1].y));
        // Hung from its top edge, so that it only ever grows downwards.
        let half = inner + vec2(em * 1.75, em * 0.58);
        let top = f.center.y - f.em * 3.75 - (1.0 - there) * em * 2.0;
        Some(Sheet { feed, now, there, sizes, mid: vec2(f.center.x, top + half.y), half, em, small, height })
    }
}

/// Directions: the whole line, and which way to turn next. Until the first line, the name of
/// where it is going.
fn directions(f: &Frame, c: &mut Canvas, sheet: &Sheet, turn: impl Fn(usize) -> f32, turned: impl Fn(usize) -> f32, corner: usize) {
    let song = f.song;
    let &Sheet { ref feed, now, there, sizes, mid, half, em, small, height } = sheet;
    let alpha = smooth(there * 1.5);
    c.scope(id(28, IVec2::ZERO));
    shadow(c, mid, half, em * 0.9, 0.4 * alpha);
    let paper = Rgb(0.12, 0.13, 0.155);
    c.rect(mid, half, RectLook::fill(paper.mix(WHITE, 0.05).a(0.96 * alpha)).to(paper.a(0.96 * alpha)).radius(em * 0.85));
    c.rect(mid, half, RectLook::fill(WHITE.a(0.07 * alpha)).radius(em * 0.85).border(em * 0.04));
    // The arrow bends as the next turn becomes known.
    let mark = vec2(mid.x - half.x + em * 1.3, mid.y);
    let bend: f32 = chase(corner, &turn, &turned);
    let going = if feed.titled { smooth(f.since(feed.start(1)) / 0.3) } else { 1.0 };
    let s = em * 0.62;
    let foot = mark + vec2(-0.3 * bend, 0.95) * s;
    let knee = mark + vec2(-0.3 * bend, -0.35 + 0.1 * bend.abs()) * s;
    let way = Vec2::from_angle(bend * 0.92 * FRAC_PI_2 - FRAC_PI_2);
    let tip = knee + way * s * lerp(0.62, 1.05, bend.abs());
    let light = f.theme.highlight.a(alpha * going);
    c.scope(id(29, IVec2::ZERO));
    c.curve([foot, knee, tip], [s * 0.3; 2], [light; 2], 0.0);
    for side in [-1.0f32, 1.0] {
        c.line(tip, tip - way.rotate(Vec2::from_angle(side * 0.78)) * s * 0.62, s * 0.3, light);
    }
    let pin = Pose { scale: 1.0 - going, ..Pose::still(Ink::new(f.theme.highlight).alpha(alpha * (1.0 - going))) };
    c.icon(Icon { name: "map-pin", struck: false }, mark, em * 1.35, &pin);
    let left = mid.x - half.x + em * 2.7;
    c.cut(mid.y - half.y + em * 0.1, mid.y + half.y - em * 0.1, |c| {
        for k in now.saturating_sub(1)..=now {
            // The old line leaves upwards as the new one comes in from below.
            let come = if k == 0 { 1.0 } else { spring(f.since(feed.start(k) + 0.08), 210.0, 24.0) };
            let go = if k < now { smooth(f.since(feed.start(now)) / 0.2) } else { 0.0 };
            let a = alpha * smooth(come * 1.4) * (1.0 - go);
            if a <= 0.0 {
                continue;
            }
            let shift = ((1.0 - come) * 0.9 - go * 0.7) * height;
            let size = sizes[(k == now) as usize];
            let y = mid.y - size.y + shift;
            match feed.line(k) {
                Some(l) => {
                    let w = wrap(f, c, l, em, f.em * 6.6);
                    write(f, c, &w, vec2(left, y), em, height, Rgb(0.55, 0.56, 0.6), WHITE, a);
                }
                None => {
                    c.scope(id(30, IVec2::ZERO));
                    let fits = |c: &mut Canvas, s: &str, em: f32| em.min(f.em * 7.0 / c.measure(f.font, s).max(0.1));
                    let e = fits(c, &song.title, em);
                    c.label(f.font, &song.title, vec2(left, y + height * 0.78), e, 0.0, Ink::new(WHITE).alpha(a));
                    let e = fits(c, &song.artist, small);
                    c.label(f.font, &song.artist, vec2(left, y + height * 1.68), e, 0.0, Ink::new(WHITE).alpha(0.55 * a));
                }
            }
        }
    });
}
