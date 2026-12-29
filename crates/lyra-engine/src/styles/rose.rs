//! A rose in space, drawn in small dots. It opens as the song begins, turns, and loses a petal
//! now and then; more petals fly off to become the words.

use super::magnetic::{busy, part, wind, Flight};
use super::sheet::{from_above, lay, odd, Dot, Laid, Net, Ramp, Sight};
use super::*;
use glam::{vec3, Mat3, Quat, Vec3};
use std::f32::consts::{PI, TAU};
use std::sync::{LazyLock, OnceLock};

const PETALS: usize = 34;
/// How far down we look on the bloom.
const DOWN: f32 = 0.85;
/// The bloom is this much higher than the place its petals grow from.
const HIGH: f32 = 0.35;

/// A petal, or the whole bloom of them.
struct Petal {
    net: Net,
    /// Which of the dots are its own.
    dots: Range<usize>,
    /// Where it is fixed, and which way it goes from there.
    foot: Vec3,
    out: Vec3,
    /// From 0, in the middle, to 1.
    outer: f32,
}

struct Bloom {
    petals: Vec<Petal>,
    dots: Vec<Dot>,
}

/// Petals wound in a golden spiral. In the middle they stand and close, and further out they
/// lean back, with their rims rolled over.
static BLOOM: LazyLock<Bloom> = LazyLock::new(|| {
    let mut dots = Vec::with_capacity(20_000);
    let petals = (0..PETALS).map(|i| petal(i, &mut dots)).collect();
    Bloom { petals, dots }
});

fn petal(i: usize, dots: &mut Vec<Dot>) -> Petal {
    let k = i as f32 / (PETALS - 1) as f32;
    let way = i as f32 * 2.399_963 + (odd(i, 1) - 0.5) * 0.35;
    let long = lerp(0.5, 1.22, k.powf(0.8)) * (1.0 + 0.12 * (odd(i, 2) - 0.5));
    // How far it leans out at its foot, in its middle and at its rim.
    let lean = [lerp(0.55, 1.35, k), lerp(-0.16, 0.6, k.powf(1.3)), lerp(-0.25, 1.8, k.powf(1.6))];
    let phase = odd(i, 3) * 6.28;
    let (start, rise) = (lerp(0.035, 0.14, k), lerp(0.1, -0.1, k));
    let net = Net::new(26, 40, |s, n| {
        // Its corners are round, and roll back further than its middle.
        let end = 1.0 - lerp(0.06, 0.24, k) * s.abs().powf(2.4);
        let step = end / n as f32;
        let (mut r, mut z) = (start, rise);
        (0..=n)
            .map(|j| {
                let v = j as f32 / n as f32;
                let wide = lerp(0.42, 0.82, k) * (PI * (0.1 + 0.72 * v)).sin().powf(0.75);
                let from = r.max(0.02);
                let round = way + s * wide / from.max(lerp(0.13, 0.5, k)) * lerp(1.25, 1.0, k);
                // One side is tucked under the next petal, and the rim is wavy.
                let wave = k * v * v * v;
                let from = from + s * lerp(0.045, 0.03, k) * smooth(v * 1.5) + 0.02 * wave * (s * 4.0 + phase * 2.0).sin();
                let p = vec3(from * round.cos(), from * round.sin(), z + 0.035 * wave * (s * 5.0 + phase).sin());
                let t = (j as f32 + 0.5) * step;
                let roll = smooth((t - 0.62) / 0.38).powf(1.3) * (0.75 + 0.55 * k * s * s);
                let turn = lean[0] + (lean[1] - lean[0]) * smooth(t / 0.45) + (lean[2] - lean[1]) * roll;
                r += turn.sin() * long * step;
                z += turn.cos() * long * step;
                p
            })
            .collect()
    });
    let first = dots.len();
    let rows = ((long / 0.062) as usize).max(4);
    for row in 0..=rows {
        let v = 1.0 - row as f32 / rows as f32 * 0.93;
        let step = if row == 0 { 0.0275 } else { 0.0335 };
        for (n, (s, v)) in net.row(step, |t| (t * 2.0 - 1.0, v)).into_iter().enumerate() {
            dots.push(Dot {
                at: net.at(s, v),
                face: net.face(s, v.min(0.985)),
                open: lerp(0.3, 1.0, smooth((v - 0.2) / 0.65)),
                rim: if row == 0 { lerp(0.1, 0.2, k) } else { 0.0 },
                first: row % 2 == 0 && n % 2 == 0,
            });
        }
    }
    let out = vec3(way.cos(), way.sin(), 0.0);
    Petal { net, dots: first..dots.len(), foot: out * start + Vec3::Z * rise, out, outer: k }
}

impl Petal {
    /// How it stands when the bloom is as far open as `open`: 1 is all of the way.
    fn stand(&self, open: f32) -> (Mat3, Vec3) {
        let tip = (open - 1.0) * lerp(0.1, 0.62, self.outer.powf(0.9));
        let turn = Mat3::from_axis_angle(Vec3::Z.cross(self.out), tip);
        (turn, self.foot - turn * self.foot)
    }
}

/// What can be seen of the bloom from one side.
struct Seen {
    /// How much of each dot is not behind a petal, up to 255.
    dots: Box<[u8]>,
    /// How far it reaches in each direction on the screen, from its middle.
    reach: [f32; WAYS],
}

/// In how many directions that is known, from how many sides, and at how many stages of opening.
const WAYS: usize = 72;
const SIDES: usize = 40;
const STAGES: usize = 4;
const CLOSED: f32 = 0.3;

fn seen(stage: usize, side: usize) -> &'static Seen {
    static ALL: [[OnceLock<Seen>; SIDES]; STAGES] = [const { [const { OnceLock::new() }; SIDES] }; STAGES];
    ALL[stage][side].get_or_init(|| {
        let mut near = Near::new();
        let bloom = &*BLOOM;
        let open = lerp(CLOSED, 1.0, stage as f32 / (STAGES - 1) as f32);
        let from = from_above(side as f32 / SIDES as f32 * TAU, DOWN);
        let stands: Vec<_> = bloom.petals.iter().map(|p| p.stand(open)).map(|(turn, by)| (from * turn, from * by)).collect();
        for (p, (turn, by)) in bloom.petals.iter().zip(&stands) {
            near.cover(&p.net, |q| Near::place(*turn * q + *by));
        }
        let mut dots = vec![0u8; bloom.dots.len()].into_boxed_slice();
        let mut rim = [0.0f32; WAYS];
        for (p, (turn, by)) in bloom.petals.iter().zip(&stands) {
            for i in p.dots.clone() {
                let d = &bloom.dots[i];
                let q = Near::place(*turn * d.at + *by);
                dots[i] = (near.seen(q) * 255.0) as u8;
                if d.rim > 0.0 {
                    let from = vec2(q.x, q.y) - Near::SIZE as f32 * 0.5;
                    let way = ((from.y.atan2(from.x) / TAU + 1.0) * WAYS as f32) as usize % WAYS;
                    rim[way] = rim[way].max(from.length() / Near::SCALE);
                }
            }
        }
        // Nothing thinner than two of these directions sticks out.
        let reach = std::array::from_fn(|k| rim[(k + 1) % WAYS].max(rim[(k + WAYS - 1) % WAYS]).max(rim[k]));
        Seen { dots, reach }
    })
}

/// How near the nearest petal is, all over a small picture of the bloom.
struct Near(Vec<f32>);

impl Near {
    const SIZE: usize = 186;
    const SCALE: f32 = 64.0;

    fn new() -> Near {
        Near(vec![f32::MIN; Near::SIZE * Near::SIZE])
    }

    /// Where something is in the picture, and how near it is.
    fn place(p: Vec3) -> Vec3 {
        let middle = Near::SIZE as f32 * 0.5;
        vec3(p.x * Near::SCALE + middle, middle - (p.y - HIGH) * Near::SCALE, p.z)
    }

    /// Draws a sheet, every second point of its net.
    fn cover(&mut self, net: &Net, place: impl Fn(Vec3) -> Vec3) {
        let points: Vec<Vec3> = (0..=net.across / 2).flat_map(|i| (0..=net.along / 2).map(move |j| (i * 2, j * 2))).map(|(i, j)| place(net.node(i, j))).collect();
        let row = net.along / 2 + 1;
        for i in 0..net.across / 2 {
            for j in 0..net.along / 2 {
                let k = i * row + j;
                self.fill([points[k], points[k + 1], points[k + row]]);
                self.fill([points[k + row + 1], points[k + 1], points[k + row]]);
            }
        }
    }

    fn fill(&mut self, [a, b, c]: [Vec3; 3]) {
        let (lo, hi) = (a.min(b).min(c), a.max(b).max(c));
        let last = Near::SIZE - 1;
        let (x0, x1) = (lo.x.max(0.0) as usize, (hi.x.max(0.0) as usize + 1).min(last));
        let (y0, y1) = (lo.y.max(0.0) as usize, (hi.y.max(0.0) as usize + 1).min(last));
        let (ab, ac) = (b - a, c - a);
        let area = ab.x * ac.y - ab.y * ac.x;
        if area.abs() < 1e-4 {
            return;
        }
        // How much of the way to `b`, and to `c`, a pixel is, and how that changes across.
        let (du, dv) = (ac.y / area, -ab.y / area);
        // A little wider than it is, or there would be holes along the seams.
        let slack = 0.02 + 0.35 / area.abs().sqrt().max(1.0);
        for y in y0..=y1 {
            let p = vec2(x0 as f32 - a.x, y as f32 - a.y);
            let (mut u, mut v) = ((p.x * ac.y - p.y * ac.x) / area, (ab.x * p.y - ab.y * p.x) / area);
            for there in &mut self.0[y * Near::SIZE + x0..=y * Near::SIZE + x1] {
                if u >= -slack && v >= -slack && u + v <= 1.0 + slack {
                    *there = there.max(a.z + ab.z * u + ac.z * v);
                }
                u += du;
                v += dv;
            }
        }
    }

    /// How much of something there is not behind a petal.
    fn seen(&self, p: Vec3) -> f32 {
        let last = (Near::SIZE - 2) as f32;
        let (x, y) = (p.x.clamp(0.0, last), p.y.clamp(0.0, last));
        let (i, j) = (x as usize, y as usize);
        let (u, v) = (x - i as f32, y - j as f32);
        let k = j * Near::SIZE + i;
        let one = |k: usize| 1.0 - smooth((self.0[k] - p.z - 0.025) / 0.05);
        lerp(lerp(one(k), one(k + 1), u), lerp(one(k + Near::SIZE), one(k + Near::SIZE + 1), u), v)
    }
}

/// The dots that are seen between four of these views, and how much of each in every one of them.
struct Between {
    dots: Vec<(u16, [u8; 4])>,
    /// Where the dots of each petal end.
    ends: [u16; PETALS],
}

fn between(stage: usize, side: usize) -> &'static Between {
    static ALL: [[OnceLock<Between>; SIDES]; STAGES - 1] = [const { [const { OnceLock::new() }; SIDES] }; STAGES - 1];
    ALL[stage][side].get_or_init(|| {
        let next = (side + 1) % SIDES;
        let [a, b, c, d] = [(stage, side), (stage, next), (stage + 1, side), (stage + 1, next)].map(|(stage, side)| &*seen(stage, side).dots);
        let mut dots = Vec::with_capacity(7000);
        let ends = std::array::from_fn(|k| {
            for i in BLOOM.petals[k].dots.clone() {
                let all = [a[i], b[i], c[i], d[i]];
                if all.iter().any(|s| *s > 10) {
                    dots.push((i as u16, all));
                }
            }
            dots.len() as u16
        });
        dots.shrink_to_fit();
        Between { dots, ends }
    })
}

/// The bloom as it is seen now.
struct Now {
    seen: &'static Between,
    parts: [f32; 4],
    reach: [f32; WAYS],
}

impl Now {
    fn at(turn: f32, open: f32) -> Now {
        let side = (turn / TAU).rem_euclid(1.0) * SIDES as f32;
        let stage = sat((open - CLOSED) / (1.0 - CLOSED)) * (STAGES - 1) as f32;
        let (i, j) = (side as usize % SIDES, (stage as usize).min(STAGES - 2));
        let (u, v) = (side.fract(), stage - j as f32);
        let parts = [(1.0 - u) * (1.0 - v), u * (1.0 - v), (1.0 - u) * v, u * v];
        let next = (i + 1) % SIDES;
        let views = [seen(j, i), seen(j, next), seen(j + 1, i), seen(j + 1, next)];
        let reach = std::array::from_fn(|k| (0..4).map(|n| views[n].reach[k] * parts[n]).sum());
        Now { seen: between(j, i), parts, reach }
    }

    /// The dots of a petal, and how much is seen of each.
    fn petal(&self, k: usize) -> impl Iterator<Item = (&'static Dot, f32)> + '_ {
        let from = if k == 0 { 0 } else { self.seen.ends[k - 1] as usize };
        let [a, b, c, d] = self.parts.map(|p| p / 255.0);
        let dots = &*BLOOM.dots;
        self.seen.dots[from..self.seen.ends[k] as usize].iter().map(move |(i, s)| {
            (&dots[*i as usize], s[0] as f32 * a + s[1] as f32 * b + s[2] as f32 * c + s[3] as f32 * d)
        })
    }

    /// How much of something at `p`, as seen from the middle of the bloom, sticks out from behind it.
    fn outside(&self, p: Vec2) -> f32 {
        let far = p.length_squared();
        if far > 2.0 {
            return 1.0;
        }
        let way = (p.y.atan2(p.x) / TAU).rem_euclid(1.0) * WAYS as f32;
        let i = way as usize % WAYS;
        smooth((far.sqrt() - lerp(self.reach[i], self.reach[(i + 1) % WAYS], way.fract())) / 0.05)
    }
}

/// Works out what the bloom looks like from every side, which would take too long while it is
/// drawn. First as it is for most of a song.
pub fn warm() {
    let _ = &*LEAF;
    for stage in (0..STAGES - 1).rev() {
        (0..SIDES).for_each(|side| {
            between(stage, side);
        });
    }
}

/// One leaf of the three that stand together, one unit long and folded along its middle. Its
/// dots run along the veins.
static LEAF: LazyLock<Vec<Dot>> = LazyLock::new(|| {
    let half = |v: f32| 0.29 * (PI * sat(v).powf(0.82)).sin().max(0.0).powf(0.85) * (1.0 - 0.1 * v);
    let net = Net::new(24, 40, |s, n| {
        (0..=n)
            .map(|j| {
                let v = j as f32 / n as f32;
                let y = s * half(v);
                let fold = -0.5 * s.abs().powf(1.15) * half(v);
                vec3(v, y, fold + 0.1 * (PI * v * 0.9).sin() - 0.17 * v.powf(2.4) + 0.02 * (v * 21.0 + s.signum()).sin() * s * s * half(v) * 4.0)
            })
            .collect()
    });
    let mut out = Vec::new();
    let mut add = |line: Vec<(f32, f32)>, open: f32, rim: f32, row: usize| {
        for (n, (s, v)) in line.into_iter().enumerate() {
            // A little to one side of the fold, which faces neither way.
            let s2 = if s.abs() < 0.08 { 0.08 * if s < 0.0 { -1.0 } else { 1.0 } } else { s.clamp(-0.96, 0.96) };
            out.push(Dot { at: net.at(s, v), face: net.face(s2, v.clamp(0.02, 0.98)), open, rim, first: row % 2 == 0 && n % 2 == 0 });
        }
    };
    const ROWS: usize = 21;
    for row in 1..ROWS {
        let from = row as f32 / ROWS as f32 * 0.97;
        for side in [-1.0, 1.0] {
            // From the middle out, leaning towards the tip.
            let line = net.row(0.049, |t| (side * lerp(0.1, 0.94, t), (from + (0.17 * t.powf(0.85)) * (1.0 - from) + 0.03 * t).min(1.0)));
            let vein = row % 4 == 2;
            add(line, if vein { 1.35 } else { 1.0 }, if vein { 0.1 } else { 0.0 }, row);
        }
    }
    for side in [-1.0, 1.0] {
        // The edge is toothed.
        add(net.row(0.036, |t| (side * (0.94 + 0.06 * (t * 17.0).fract()), t)), 1.45, 0.12, 0);
    }
    add(net.row(0.038, |t| (0.0, t)), 1.6, 0.12, 0);
    out
});

/// A rose, swaying on its stem.
pub fn rose(f: &Frame, c: &mut Canvas) {
    let all = f.unit(1.0);
    let u = all * 0.215;
    let few = all < 420.0;
    let grain = u * if few { 0.017 } else { 0.0098 };
    let words = f.center + vec2(0.0, all * 0.155);
    let em = f.em * 1.08;
    let dim = busy(f);
    // What is behind the words is faint, but only while there are some.
    let clear = |p: Vec2| 1.0 - lerp(0.2, 0.86, dim) * (1.0 - smooth(((p.y - words.y).abs() - em * 0.75) / (em * 0.75)));

    // It comes up in the first seconds of the song, and opens a little more until its end.
    let t = f.t.max(0.0) as f32;
    let grown = out_cubic(t / 2.6);
    let through = (f.t / f.song.finale().max(1.0)).clamp(0.0, 1.0) as f32;
    let open = lerp(CLOSED, 0.8, in_out_sine((t - 0.5) / 3.6)) + 0.2 * through + 0.02 * f.wave(0.8, 0.0);
    let blown = f.wave(0.9, 0.0) * 0.6 + f.wave(0.47, 1.0) * 0.4;
    let foot = f.center + vec2(-0.012 * all, 0.53 * all);
    let head = f.center + vec2(0.005 * all, lerp(0.05, -0.215, grown) * all);
    // From the foot, at 0, to the head, at 1.
    let stem = |h: f32| {
        let p = foot.lerp(head, h);
        p + vec2(blown * 0.017 * h * h + 0.03 * (h * 2.9 + 0.3).sin() * (1.0 - h), 0.0) * all
    };
    let bloom = stem(1.0);
    let size = u * lerp(0.35, 1.0, grown);

    let turn = ((f.wall * 0.11) % std::f64::consts::TAU) as f32;
    let now = Now::at(turn, open);
    let lamp = vec3(-0.5 + 0.45 * f.wave(0.37, 0.0), 0.75, 0.6 + 0.2 * f.wave(0.29, 1.3));
    // Something dark behind it, for where the desktop is as bright as it is.
    let shade = f.theme.secondary.mix(Rgb(0.0, 0.0, 0.0), 0.86);
    c.scope(809_000);
    c.rect(bloom, vec2(0.72, 0.5) * size, RectLook::fill(shade.a(0.75 * c.shadow)).radius(size).feather(size * 0.62));

    let outside = |p: Vec2| now.outside((p - bloom) / size);
    let green = f.theme.secondary.mix(Rgb::hex(0x3f8f5a), 0.62);
    let greens = Ramp::new(green.mix(Rgb(0.0, 0.0, 0.0), 0.5), green, green.mix(Rgb::WHITE, 0.68));
    stalk(f, c, &stem, u, grain, &greens, |p| clear(p) * outside(p));
    let leaf = Laid { at: Vec2::ZERO, scale: u, dot: grain, ramp: &greens, gloss: 0.3, dark: 0.12, few };
    // The green tips that held the bud.
    for k in 0..5 {
        let way = -PI * 0.5 + (k as f32 - 2.0) * 0.6 + 0.05 * f.wave(1.1, k as f32);
        let from = Sight { turn: Mat3::from_rotation_z(way) * Mat3::from_rotation_x(0.3 * (k as f32 - 2.0)) * Mat3::from_diagonal(vec3(0.62, 0.3, 0.5)), lamp };
        let at = bloom + vec2(0.0, size * 0.4);
        let l = Laid { at, scale: size, ..leaf };
        c.flock(805_000 + k, at + Vec2::from_angle(-way) * size * 0.3, |c| lay(c, LEAF.iter().step_by(2).map(|d| (d, 1.0)), &from, &l, |p| clear(p) * outside(p)));
    }
    for (k, (h, side, way, long)) in [(0.34f32, 1.0f32, 0.42f32, 0.95f32), (0.2, -1.0, 0.3, 1.0), (0.66, -1.0, -0.12, 0.56)].into_iter().enumerate() {
        // Each unfolds as the stem gets there.
        let here = out_back((t - 0.4 - h * 1.3) / 1.1, 1.2);
        if here <= 0.0 {
            continue;
        }
        let way = way + 0.09 * f.wave(1.3, k as f32 * 2.1) + 0.05 * f.wave(2.1, k as f32) + 0.12 * blown * side;
        let along = vec2(side * way.cos(), -way.sin());
        let (base, long) = (stem(h), long * here * u);
        let stalk = |x: f32| base + along * long * 0.62 * x - vec2(0.0, 0.05 * long * (x * PI).sin());
        c.flock(806_000 + k * 10, stalk(0.5), |c| {
            for i in 0..24 {
                let p = stalk(i as f32 / 24.0);
                c.speck(p, grain * 1.05, greens.at(0.5, 0.8 * clear(p) * outside(p)));
            }
        });
        for (n, (at, spread, part)) in [(1.0f32, 0.0f32, 1.0f32), (0.58, 0.95, 0.74), (0.55, -0.95, 0.74)].into_iter().enumerate() {
            let flutter = 0.07 * f.wave(2.3, (k * 3 + n) as f32 * 1.7);
            let tilt = (if n == 0 { 0.28 } else { 0.55 * spread.signum() }) + flutter * 2.0;
            let mut m = Mat3::from_rotation_z(way + spread + flutter) * Mat3::from_rotation_x(tilt);
            if side < 0.0 {
                m = Mat3::from_diagonal(vec3(-1.0, 1.0, 1.0)) * m;
            }
            let from = Sight { turn: m, lamp };
            let l = Laid { at: stalk(at), scale: long * 0.92 * part, ..leaf };
            c.flock(806_001 + k * 10 + n, l.at + along * l.scale * 0.5, |c| lay(c, LEAF.iter().map(|d| (d, 1.0)), &from, &l, |p| clear(p) * outside(p)));
        }
    }

    let light = f.theme.lyric.mix(Rgb::WHITE, 0.72);
    let reds = Ramp::new(f.theme.secondary.mix(f.theme.highlight, 0.2).mix(Rgb(0.0, 0.0, 0.0), 0.3), f.theme.highlight.mix(f.theme.lyric, 0.4), light);
    // It nods, and every beat opens it a little, from the middle outwards.
    let nod = Mat3::from_rotation_z(-0.06 * blown) * Mat3::from_rotation_x(0.05 * f.wave(0.61, 0.4));
    let from = nod * from_above(turn, DOWN);
    let bright = 0.14 + 0.1 * f.beat;
    for (i, p) in BLOOM.petals.iter().enumerate() {
        let stir = 0.02 * f.wave(1.7, i as f32 * 1.9) * p.outer + 0.07 * f.beat * p.outer;
        let (stand, by) = p.stand(open + stir);
        let turn = from * stand;
        let at = bloom + screen(from * by) * size + vec2(0.0, HIGH * size);
        let middle = at + screen(turn * p.net.at(0.0, 0.7)) * size;
        let l = Laid { at, scale: size, dot: grain * lerp(0.35, 1.0, grown), ramp: &reds, gloss: lerp(0.1, 0.3, p.outer), dark: bright, few };
        c.flock(810_000 + i, middle, |c| lay(c, now.petal(i), &Sight { turn, lamp }, &l, |p| clear(p) * apart(f, p)));
    }
    falling(f, c, bloom, u, &Laid { at: bloom, scale: u * 0.8, dot: grain * 1.25, ramp: &reds, gloss: 0.3, dark: 0.2, few: true }, lamp, clear);

    // Petals leave it on the side they are going to, and are blown away in the end.
    let flight = Flight {
        // All of a word from the same side of it, each word from another.
        from: &|word, k| {
            let way = Vec2::from_angle((word % 1000) as f32 * 2.4 + (hash(k, 31) - 0.5) * 1.5);
            let rim = way * vec2(0.98, 0.68) * lerp(0.62, 1.0, hash(k, 32));
            (bloom + rim * size, (way * 0.75 + way.perp() * 0.95) * size)
        },
        to: &|phrase, k, at| wind(phrase, k, at, em),
        gone: 0.72,
        color: [f.theme.highlight.mix(light, 0.5), f.theme.highlight.mix(f.theme.secondary, 0.3)],
        tumble: true,
    };
    flight.spell(f, c, words, em);
}

/// Where something in space is on the screen, before it is as large as it will be.
fn screen(p: Vec3) -> Vec2 {
    vec2(p.x, -p.y)
}

/// How much is left of a dot next to the pointer, which goes into the bloom like a finger.
fn apart(f: &Frame, p: Vec2) -> f32 {
    f.pointer.map_or(1.0, |m| smooth((p.distance(m) / f.em - 0.35) / 0.5))
}

/// The stem, a round tube, with thorns.
fn stalk(f: &Frame, c: &mut Canvas, stem: &impl Fn(f32) -> Vec2, u: f32, grain: f32, greens: &Ramp, clear: impl Fn(Vec2) -> f32) {
    const ROWS: usize = 74;
    c.flock(807_000, stem(0.5), |c| {
        for i in 0..ROWS {
            let h = (i as f32 + 0.5) / ROWS as f32;
            let (at, on) = (stem(h), stem(h + 0.01));
            let along = (on - at).normalize_or(Vec2::NEG_Y);
            let wide = u * 0.04 * lerp(1.15, 0.85, h);
            for j in 0..4 {
                let round = (j as f32 / 3.0 - 0.5) * 2.4;
                // Lit from the left.
                let lit = (round - 0.6).cos().max(0.0).powi(2);
                let p = part(f, at + along.perp() * -wide * round.sin() + along * (j % 2) as f32 * u * 0.024);
                c.speck(p, grain * (0.65 + 0.55 * lit), greens.at(0.12 + 0.75 * lit, (0.35 + 0.6 * lit) * clear(p)));
            }
        }
        for (h, side) in [(0.78f32, 1.0f32), (0.56, -1.0), (0.45, 1.0), (0.13, -1.0)] {
            let at = stem(h);
            for a in 0..5 {
                for b in 0..5 - a {
                    let q = vec2(side * (0.045 + a as f32 * 0.017), (b as f32 - (4 - a) as f32 * 0.5) * 0.019 - (a * a) as f32 * 0.004);
                    let p = part(f, at + q * u);
                    c.speck(p, grain * 0.95, greens.at(0.3 + 0.13 * a as f32, 0.85 * clear(p)));
                }
            }
        }
    });
}

/// Every now and then it loses a petal, which sails down.
fn falling(f: &Frame, c: &mut Canvas, bloom: Vec2, u: f32, l: &Laid, lamp: Vec3, clear: impl Fn(Vec2) -> f32) {
    const EVERY: f64 = 5.3;
    for back in 0..2 {
        let n = (f.wall / EVERY).floor() - back as f64;
        if n < 0.0 {
            continue;
        }
        let x = (f.wall - n * EVERY) as f32;
        let id = n as usize % 100_000;
        let own = |k: usize| hash(id, 995 + k);
        let side = if own(0) < 0.5 { -1.0 } else { 1.0 };
        let life = lerp(6.5, 8.5, own(1));
        // Not from a bud.
        let shown = smooth(x / 0.7) * (1.0 - smooth((x - life + 1.6) / 1.6)) * smooth(f.since(5.0 + x as f64) / 0.5);
        if shown <= 0.0 {
            continue;
        }
        // From side to side, and slowest where it turns.
        let swing = (x * lerp(1.5, 2.0, own(2)) + own(5)).sin();
        let at = bloom + vec2(side * (0.75 + x * 0.17) + swing * 0.3, 0.2 + x * 0.36 + swing * swing * 0.1) * u;
        let turn = Quat::from_rotation_z(own(3) * TAU + swing * 0.7) * Quat::from_rotation_x(x * lerp(0.8, 1.4, own(4)) + 0.6 * swing) * Quat::from_rotation_y(0.5 * swing + own(6) * 2.0);
        let p = &BLOOM.petals[PETALS - 6 + id % 5];
        let middle = p.net.at(0.0, 0.6);
        let turn = Mat3::from_quat(turn);
        let l = Laid { at: at - screen(turn * middle) * l.scale, ..*l };
        c.flock(840_000 + id % 1000, at, |c| lay(c, BLOOM.dots[p.dots.clone()].iter().map(|d| (d, shown)), &Sight { turn, lamp }, &l, &clear));
    }
}
