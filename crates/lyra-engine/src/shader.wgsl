struct Globals {
    size: vec2f,
    // From the cover before, at 0, to this one, at 1.
    fade: f32,
    atlas: f32,
    // The picture behind everything, for glass to be seen through: its time, its blur, which one
    // it is, below 0 for none, and how bright. Then how dark it is, and where the words are, and
    // how the camera has moved it: across, down, and closer.
    back: vec4f,
    shade: vec4f,
    lean: vec4f,
};
@group(0) @binding(0) var<uniform> g: Globals;
@group(1) @binding(0) var atlas: texture_2d<f32>;
@group(1) @binding(1) var smp: sampler;
@group(1) @binding(2) var cover: texture_2d<f32>;
@group(1) @binding(3) var soft: texture_2d<f32>;
// The cover before it, and a picture of the listener's own.
@group(1) @binding(4) var old_cover: texture_2d<f32>;
@group(1) @binding(5) var old_soft: texture_2d<f32>;
@group(1) @binding(6) var picture: texture_2d<f32>;
// What is behind the stage, and the cover before it, blurred beforehand.
@group(1) @binding(7) var haze: texture_2d<f32>;
@group(1) @binding(8) var old_haze: texture_2d<f32>;

struct In {
    @location(0) p0: vec4f,
    @location(1) p1: vec4f,
    @location(2) p2: vec4f,
    @location(3) p3: vec4f,
    @location(4) uv: vec4f,
    @location(5) color: vec4f,
    @location(6) color2: vec4f,
    @location(7) a: vec4f,
    @location(8) b: vec4f,
    @location(9) m: vec4f,
};

struct V {
    @builtin(position) pos: vec4f,
    @location(0) uv: vec2f,
    @location(1) @interpolate(flat) color: vec4f,
    @location(2) @interpolate(flat) color2: vec4f,
    @location(3) @interpolate(flat) a: vec4f,
    @location(4) @interpolate(flat) b: vec4f,
    @location(5) @interpolate(flat) m: vec4f,
    // A band to stay inside: a direction, and how far along it the band starts and ends.
    @location(6) @interpolate(flat) band: vec4f,
    @location(7) at: vec2f,
};

@vertex
fn vs(@builtin(vertex_index) i: u32, q: In) -> V {
    // A strip: top left, top right, bottom left, bottom right.
    var p = q.p0;
    var uv = q.uv.xy;
    if i == 1u { p = q.p1; uv = q.uv.zy; }
    if i == 2u { p = q.p3; uv = q.uv.xw; }
    if i == 3u { p = q.p2; uv = q.uv.zw; }
    var o: V;
    let ndc = vec2f(p.x / g.size.x * 2.0 - 1.0, 1.0 - p.y / g.size.y * 2.0);
    o.pos = vec4f(ndc * p.z, 0.0, p.z);
    o.uv = uv;
    o.color = q.color;
    o.color2 = q.color2;
    o.a = q.a;
    o.b = q.b;
    o.m = q.m;
    o.band = vec4f(q.p0.w, q.p1.w, q.p2.w, q.p3.w);
    o.at = p.xy;
    return o;
}

fn in_band(v: V) -> f32 {
    if v.band.x == 0.0 && v.band.y == 0.0 { return 1.0; }
    let d = dot(v.band.xy, v.at);
    return clamp(d - v.band.z + 0.5, 0.0, 1.0) * clamp(v.band.w - d + 0.5, 0.0, 1.0);
}

fn noise(p: vec2f) -> f32 {
    return fract(52.9829189 * fract(dot(p, vec2f(0.06711056, 0.00583715))));
}

// How bright each colour is to the eye.
const LUMA: vec3f = vec3f(0.2126, 0.7152, 0.0722);
const TAU: f32 = 6.2831853;
// How far outside a letter its distances reach, in atlas texels.
const SPREAD: f32 = 24.0;

// Distance to the letter's edge in atlas texels, positive inside.
fn glyph(uv: vec2f, r: vec4f) -> f32 {
    let c = clamp(uv, r.xy + 0.5, r.zw - 0.5);
    return textureSampleLevel(atlas, smp, c / g.atlas, 0.0).r - length(uv - c);
}

// Texels a pixel covers, measured across the letter's nearest edge. A stretched letter
// has fine edges one way and coarse ones the other.
fn edge_of(uv: vec2f, r: vec4f, dx: vec2f, dy: vec2f, unit: f32) -> f32 {
    let wide = length(vec2f(dx.x, dy.x));
    let tall = length(vec2f(dx.y, dy.y));
    if max(wide, tall) < 1.3 * min(wide, tall) { return unit; }
    let slope = vec2f(
        glyph(uv + vec2f(0.75, 0.0), r) - glyph(uv - vec2f(0.75, 0.0), r),
        glyph(uv + vec2f(0.0, 0.75), r) - glyph(uv - vec2f(0.0, 0.75), r),
    );
    let steep = length(slope);
    if steep < 0.05 { return unit; }
    let n = slope / steep;
    return length(vec2f(dot(n, dx), dot(n, dy)));
}

// How much of a pixel the letter covers. `hollow` leaves only its outline.
fn ink(d: f32, hollow: f32, edge: f32) -> f32 {
    let k = clamp(d / edge + 0.5, 0.0, 1.0);
    if hollow <= 0.0 { return k; }
    let line = max(2.1, edge * 1.35);
    return k - hollow * clamp((d - line) / edge + 0.5, 0.0, 1.0);
}

fn box(p: vec2f, half: vec2f, r: f32) -> f32 {
    let q = abs(p) - half + r;
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2f(0.0))) - r;
}

// Distance to a box's edge, or to that of its outline. Negative inside.
fn rect_edge(p: vec2f, a: vec4f) -> f32 {
    let d = box(p, a.xy, a.z);
    if a.w <= 0.0 { return d; }
    return abs(d + a.w * 0.5) - a.w * 0.5;
}

const TAPS: i32 = 14;

// One of many samples that together make motion and focus blur: how far along the way it
// moved, and pixels to the side. `stride` is the pixels between two samples along the way.
fn tap(i: i32, n: f32, stride: f32, blur: f32) -> vec3f {
    let f = f32(i);
    // Even steps leave no grain; far-apart ones need a little to hide the gaps.
    let grain = clamp(stride - 1.2, 0.0, 1.0) * (n - 0.5);
    let along = (f + 0.5 + grain) / f32(TAPS) - 0.5;
    let a = f * 2.39996323 + n * 6.2831853;
    let r = sqrt((f + 0.5) / f32(TAPS)) * max(blur, 0.0) * 1.35;
    return vec3f(along, r * cos(a), r * sin(a));
}

fn hash21(p: vec2f) -> f32 {
    return fract(sin(dot(p, vec2f(127.1, 311.7))) * 43758.5453);
}

fn light(v: V) -> vec4f {
    let size = v.m.xy;
    let thick = v.a.x;
    let glow = v.a.y;
    let phase = v.a.z;
    let span = v.a.w;
    let level = v.b.x;
    let still = v.b.y;
    let t = v.b.z;
    let half = size * 0.5;
    let p = v.uv - half;
    let radius = min(size.x, size.y) * 0.012;
    let d = max(-box(p, half, radius), 0.0);

    // Position along the edge, 0 to 1, counter-clockwise from the top left.
    let q = p / half;
    let per = 2.0 * (size.x + size.y);
    var s: f32;
    let to_side = half - abs(p);
    if to_side.x < to_side.y {
        if p.x < 0.0 { s = v.uv.y; } else { s = size.y + size.x + (size.y - v.uv.y); }
    } else {
        if p.y > 0.0 { s = size.y + v.uv.x; } else { s = 2.0 * size.y + size.x + (size.x - v.uv.x); }
    }
    s = s / per;

    // The band thins to a point at both ends.
    let u = fract(s - phase);
    if u > span && still < 0.5 { return vec4f(0.0); }
    var body = smoothstep(0.0, 0.3 * span, u) * (1.0 - smoothstep(0.7 * span, span, u));
    let tip = body;
    body = mix(body, 0.82 + 0.18 * sin(t * 1.3 + s * 6.2831853), still);

    // It is not a ruler line: the inner edge ripples.
    let w = 6.2831853;
    let ripple = 0.5 + 0.5 * (0.5 * sin(w * 5.0 * s + t * 1.7) + 0.32 * sin(w * 9.0 * s - t * 2.3) + 0.18 * sin(w * 17.0 * s + t * 3.1));
    let swell = 1.0 + 1.5 * level;
    let th = thick * body * (0.55 + 0.7 * ripple) * swell + 0.001;
    // Brightest on the very edge, gone by the end of its thickness.
    let core = pow(1.0 - smoothstep(0.0, th * 1.9, d), 1.25);
    let g2 = glow * (0.3 + 0.7 * body) * (0.7 + 0.6 * ripple) * (1.0 + 1.1 * level) + 0.001;
    let halo = exp(-d / g2 * 2.6) * smoothstep(0.0, 0.4, body) * step(0.002, glow);
    let k = clamp(core * smoothstep(0.0, 0.08, body) * 0.92 + halo * 0.42, 0.0, 1.0);

    let blend = mix(smoothstep(0.05, 0.75, tip), 0.5 + 0.5 * sin(w * s + t * 0.7), still);
    var c = mix(v.color2.rgb, v.color.rgb, blend);
    // Hottest right at the edge.
    c = c + (1.0 - c) * core * core * (0.08 + 0.3 * level);
    let a = k * v.color.a + (noise(v.pos.xy) - 0.5) / 255.0;
    return vec4f(c, clamp(a, 0.0, 1.0));
}

// Folds a position back inside the picture without a crease.
fn fold(p: vec2f) -> vec2f {
    return 0.5 + 0.47 * sin((p - 0.5) * 2.3);
}

// The cover's colours, and nothing of its shapes.
fn colours(p: vec2f, t: f32) -> vec3f {
    let a = vec2f(sin(t * 1.3 + p.y * 2.1), cos(t + p.x * 1.7)) * 0.22;
    let b = vec2f(cos(t * 0.7 - p.y * 1.3), sin(t * 1.1 + p.x * 2.3)) * 0.27;
    let p1 = fold(p * 0.6 + 0.2 + a);
    let p2 = fold(1.0 - p * 0.55 - 0.2 + b);
    let m = 0.5 + 0.5 * sin(t * 1.9 + p.x * 3.0 - p.y * 2.0);
    let c = mix(textureSampleLevel(soft, smp, p1, 0.0).rgb, textureSampleLevel(soft, smp, p2, 0.0).rgb, m);
    if g.fade >= 1.0 { return c; }
    return mix(mix(textureSampleLevel(old_soft, smp, p1, 0.0).rgb, textureSampleLevel(old_soft, smp, p2, 0.0).rgb, m), c, g.fade);
}

// One level of a picture as a smooth surface through its texels, however far it is enlarged.
fn spline(t: texture_2d<f32>, uv: vec2f, level: f32) -> vec3f {
    let size = vec2f(textureDimensions(t, i32(level)));
    let p = uv * size - 0.5;
    let f = fract(p);
    let near = (4.0 - 6.0 * f * f + 3.0 * f * f * f) / 6.0;
    let far = f * f * f / 6.0;
    let first = near + pow(1.0 - f, vec2f(3.0)) / 6.0;
    let a = (p - f - 0.5 + near / first) / size;
    let b = (p - f + 1.5 + far / (1.0 - first)) / size;
    return mix(
        mix(textureSampleLevel(t, smp, b, level).rgb, textureSampleLevel(t, smp, vec2f(a.x, b.y), level).rgb, first.x),
        mix(textureSampleLevel(t, smp, vec2f(b.x, a.y), level).rgb, textureSampleLevel(t, smp, a, level).rgb, first.x),
        first.y,
    );
}

// How far down its smaller sizes a picture is taken from, to be blurred so much.
fn depth(t: texture_2d<f32>, blur: f32) -> f32 {
    let size = vec2f(textureDimensions(t, 0));
    return blur * (log2(max(size.x, size.y)) - 3.6);
}

fn blurred(t: texture_2d<f32>, uv: vec2f, depth: f32) -> vec3f {
    let last = f32(textureNumLevels(t)) - 1.0;
    let level = clamp(depth, 0.0, last);
    let k = fract(level);
    let sharp = spline(t, uv, floor(level));
    if k < 0.01 { return sharp; }
    return mix(sharp, spline(t, uv, min(floor(level) + 1.0, last)), k);
}

// How much of a picture is seen where it fills the screen, as a share of both its sides.
fn seen_of(size: vec2f, screen: vec2f, time: f32) -> vec2f {
    let wide = screen.x / screen.y * size.y / size.x;
    return select(vec2f(wide, 1.0), vec2f(1.0, 1.0 / wide), wide > 1.0) * (0.9 + 0.03 * sin(time * 0.6));
}

// Which place in it is at `p` on the screen: it drifts a little, and `lean` is how the camera has
// moved it.
fn drift(p: vec2f, part: vec2f, lean: vec3f, time: f32) -> vec2f {
    // However it moves, its own edges are never seen.
    let half = min(part * 0.5 * exp(-lean.z), vec2f(0.5));
    let mid = 0.5 + (1.0 - part) * 0.25 * vec2f(sin(time * 0.4), cos(time * 0.5)) - lean.xy * part;
    return clamp(mid, half, 1.0 - half) + (p - 0.5) * 2.0 * half;
}

// A picture that fills the screen, out of focus by `blur`. `hazy` is the same picture with that
// done already, and `frost` blurs it further, for glass that is not clear.
fn filling(t: texture_2d<f32>, hazy: texture_2d<f32>, p: vec2f, lean: vec3f, screen: vec2f, time: f32, blur: f32, frost: f32) -> vec3f {
    let size = vec2f(textureDimensions(t, 0));
    let part = seen_of(size, screen, time);
    let uv = drift(p, part, lean, time);
    let deep = depth(t, blur);
    // Never finer than the screen can show.
    var level = max(deep, log2(max(part.x * size.x / screen.x, 1.0)));
    if frost > blur {
        level = depth(t, frost);
    } else if max(size.x, size.y) <= 160.0 * exp2(floor(deep)) {
        // With at least four of its pixels to every one that is left of the picture.
        return textureSampleLevel(hazy, smp, uv, 0.0).rgb;
    }
    return blurred(t, uv, level);
}

// Fills a small texture with a blurred picture. `g.fade` is how blurred.
@vertex
fn vs_haze(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    return vec4f(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}
@fragment
fn fs_haze(@builtin(position) at: vec4f) -> @location(0) vec4f {
    return vec4f(blurred(picture, at.xy / g.size, depth(picture, g.fade)), 1.0);
}

// A picture behind everything at `p`, a share of the screen, as it is.
fn pictured(p: vec2f, how: vec3f, lean: vec3f, screen: vec2f, frost: f32) -> vec3f {
    if how.z > 1.5 { return filling(picture, haze, p, lean, screen, how.x, how.y, frost); }
    let c = filling(cover, haze, p, lean, screen, how.x, how.y, frost);
    if g.fade >= 1.0 { return c; }
    return mix(filling(old_cover, old_haze, p, lean, screen, how.x, how.y, frost), c, g.fade);
}

// The colours of the cover there.
fn coloured(p: vec2f, how: vec3f, lean: vec3f) -> vec3f {
    return colours(0.5 + (p - 0.5) * exp(-lean.z) - lean.xy, how.x);
}

// Makes it step back behind the words. `shade` is how dark it is and where the words are.
fn shaded(seen: vec3f, p: vec2f, how: vec3f, shade: vec3f) -> vec3f {
    var c = seen;
    let grey = dot(c, LUMA);
    // Blur and shade both take some of the colour with them.
    if how.z > 0.5 { c = max(mix(vec3f(grey), c, 1.0 + 0.4 * how.y + 0.3 * shade.x), vec3f(0.0)); }
    // Bright parts give way most, and what is behind the words more than the rest.
    let far = (p - shade.yz) / vec2f(0.42, 0.26);
    let words = exp(-dot(far, far) * 0.5);
    c *= (1.0 - 0.42 * shade.x) / (1.0 + shade.x * (2.1 * grey + 0.9 * words));
    let corner = 1.0 - 1.1 * dot(p - 0.5, p - 0.5);
    return c * corner;
}

// What is behind everything. `how` is its time, its blur, and which one it is.
fn scenery(p: vec2f, how: vec3f, shade: vec3f, lean: vec3f, screen: vec2f, frost: f32) -> vec3f {
    var c: vec3f;
    if how.z < 0.5 { c = coloured(p, how, lean); } else { c = pictured(p, how, lean, screen, frost); }
    return shaded(c, p, how, shade);
}

// The same as it is seen from in front of it, at a place in pixels.
fn behind(at: vec2f, frost: f32) -> vec3f {
    let p = at / g.size;
    // On a black stage glass still has the colours of the cover in it.
    if g.back.z < -0.5 {
        let c = colours(p * vec2f(1.8, 2.4), 0.0);
        return max(mix(vec3f(dot(c, LUMA)), c, 1.7), vec3f(0.0)) * 0.4;
    }
    return scenery(p, g.back.xyz, g.shade.xyz, g.lean.xyz, g.size, frost) * g.back.w;
}

// A place in a sheet of glass.
struct Piece {
    // In pixels, where it is, how far inside the nearest edge, and the way there, shorter where
    // another edge is as near.
    at: vec2f,
    deep: f32,
    out: vec2f,
    // Both in pixels: how far in from its edge it is round, and how thick it is.
    rim: f32,
    thick: f32,
    tint: vec3f,
    milk: f32,
    // How much of something bright it keeps back, so that white can be read on it.
    smoke: f32,
    frost: f32,
    // The angle the light comes from.
    lamp: f32,
    // How much there is of what only thick glass does.
    heavy: f32,
};

// How much light glass has of its own over something dark, or nobody could read it.
fn lift(seen: vec3f) -> f32 {
    return 1.0 - smoothstep(0.0, 0.42, dot(seen, LUMA));
}

// Glass as it is on a Mac: an even sheet that lets three quarters of what is behind it through,
// with a third of white on top, and one fine line of light along its edge. `seen` is what is
// behind it there.
fn glass(q: Piece, seen: vec3f) -> vec3f {
    let y = 1.0 - clamp(q.deep / q.rim, 0.0, 1.0);
    var through = seen;
    var n = vec3f(0.0, 0.0, 1.0);
    if y > 0.0 {
        // The rim is a quarter of a squircle: upright at the edge, and flat well before the middle.
        let rest = max(1.0 - y * y * y * y, 0.002);
        let rise = sqrt(sqrt(rest));
        n = normalize(vec3f(q.out * (y * y * y * rise / rest), 1.0));
        // Light turns towards the thick part, and each colour a little differently.
        let into = refract(vec3f(0.0, 0.0, -1.0), n, 0.667);
        let bend = into.xy / max(-into.z, 0.2) * (q.thick + q.rim * rise);
        // In one place, or the whole scenery would be built into the program three times.
        through = vec3f(0.0);
        for (var i = 0; i < 3; i++) {
            let one = vec3f(vec3i(0, 1, 2) == vec3i(i));
            through += behind(q.at + bend * (0.94 + 0.06 * f32(i)), q.frost) * one;
        }
    }
    var c = through * (1.0 - q.smoke * dot(through, LUMA)) * (1.0 - 0.645 * q.milk);
    c += q.tint * (q.milk + 0.14 * lift(seen));
    let to = vec2f(cos(q.lamp), sin(q.lamp));
    if q.heavy > 0.0 && y > 0.0 {
        // The thicker it is, the more light gathers in its rim, and the more of what is around
        // it is mirrored there.
        let lit = dot(q.out, to);
        let around = colours(vec2f(0.5) + n.xy * 0.45, g.back.x);
        let gather = y * y * y * (0.35 + 0.65 * lit) + pow(1.0 - n.z, 3.0) * (0.3 + 0.3 * lit);
        c += (1.0 - c) * mix(around, q.tint, 0.5) * clamp(gather, 0.0, 1.0) * 0.75 * q.heavy;
        c *= 1.0 - 0.28 * q.heavy * y * y * clamp(-lit, 0.0, 1.0);
        let near = normalize(normalize(vec3f(to * 0.8, 0.6)) + vec3f(0.0, 0.0, 1.0));
        c += (1.0 - c) * 0.45 * q.heavy * pow(max(dot(n, near), 0.0), 40.0);
    }
    // The line is brightest where the edge faces the light or looks away from it, and there is
    // none between the two.
    let wide = max(1.15, 0.00125 * min(g.size.x, g.size.y));
    let line = 1.0 - smoothstep(0.6 * wide, 1.4 * wide, q.deep);
    let bright = pow(abs(dot(q.out, to)) / max(length(q.out), 0.001), 1.8);
    c += (0.18 + 0.2 * lift(seen)) * line * bright;
    return clamp(c, vec3f(0.0), vec3f(1.0));
}

// How deep inside a slab a place is, negative outside, and the way to its edge. Its corners are
// rounder than a circle's, unless it is one.
fn slab(p: vec2f, half: vec2f, r: f32) -> vec3f {
    let q = abs(p) - half + r;
    let e = select(2.5, 2.0, r > 0.96 * min(half.x, half.y));
    let c = max(q, vec2f(0.0));
    let side = sign(p);
    if q.x <= 0.0 || q.y <= 0.0 {
        let across = q.x > q.y;
        return vec3f(r - max(q.x, q.y), select(vec2f(0.0, side.y), vec2f(side.x, 0.0), across));
    }
    let long = pow(pow(c.x, e) + pow(c.y, e), 1.0 / e);
    return vec3f(r - long, normalize(pow(c / long, vec2f(e - 1.0))) * side);
}

fn backdrop(v: V, seen: vec3f) -> vec4f {
    let c = shaded(seen, v.uv, v.a.xyz, v.b.xyz) * v.color.rgb + (noise(v.pos.xy) - 0.5) / 160.0;
    return vec4f(c * v.color.a, v.color.a);
}

// How deep inside a letter of glass a place is, in texels, while it turns into another one.
fn liquid(v: V, uv: vec2f) -> f32 {
    let turn = v.a.y;
    var d = 0.0;
    if turn < 1.0 { d += (1.0 - turn) * glyph(uv, v.b); }
    if turn > 0.0 { d += turn * glyph(uv + v.a.zw, v.color2); }
    // On its way it gathers like a drop, or it would tear.
    return d + v.a.x + 5.0 * turn * (1.0 - turn);
}

// How far around itself a letter of glass looks for its corners, in texels.
const ROUND: f32 = 1.7;

// A thread along the curve from (0, 0) to (a.x, 0), pulled towards a.yz.
fn thread(v: V, dx: vec2f, dy: vec2f, unit: f32) -> vec4f {
    let end = vec2f(v.a.x, 0.0);
    let b = 2.0 * v.a.yz;
    let c = end - b;
    // From the nearest point of the straight line, close in on the nearest of the curve.
    var t = clamp(v.uv.x / max(end.x, 0.001), 0.0, 1.0);
    for (var i = 0; i < 3; i++) {
        let r = (b + c * t) * t - v.uv;
        let along = b + 2.0 * c * t;
        let speed = dot(along, along);
        t = clamp(t - dot(r, along) / max(speed + 2.0 * dot(r, c), 0.25 * speed + 0.001), 0.0, 1.0);
    }
    let off = v.uv - (b + c * t) * t;
    let d = length(off);
    // Moving sideways, or out of focus, it is spread thinner over more pixels.
    let sweep = abs(dot(dx * v.m.x + dy * v.m.y, off / max(d, 0.0001)));
    let f = unit * (1.0 + 2.0 * max(v.m.z, 0.0)) + sweep;
    // A leaf swells in the middle; anything else goes evenly from one width to the other.
    let half = 0.5 * mix(mix(v.b.x, v.b.y, t), v.b.x * 4.0 * t * (1.0 - t), v.b.z);
    let sharp = max(min(half, d + 0.5 * f) - max(-half, d - 0.5 * f), 0.0) / f;
    // Wide smears fade out at the sides instead of ending in an edge.
    let wide = clamp((f - 2.0 * half) / unit - 1.0, 0.0, 1.0);
    var k = mix(sharp, min(2.0 * half / (0.8 * f), 1.0) * exp(-4.0 * d * d / (0.56 * f * f)), wide);
    // Fine and smeared threads are cut square, so that pieces meet without a bright spot.
    let past = abs(dot(off, normalize(b + 2.0 * c * t + vec2f(0.0001, 0.0))));
    k *= mix(1.0, clamp(1.0 - past / unit, 0.0, 1.0), clamp(2.0 - half / unit + sweep / unit, 0.0, 1.0));
    let col = mix(v.color, v.color2, t);
    return vec4f(col.rgb, 1.0) * (col.a * k);
}

// How a place inside something changes from one pixel to the next, and how it moved.
struct Step {
    // One pixel to the right, and one down, in local units.
    dx: vec2f,
    dy: vec2f,
    // Local units per pixel.
    unit: f32,
    // Which way it moved, in local units, and the pixels between two samples along it.
    way: vec2f,
    stride: f32,
    // The furthest a sample lands from here. Where the edge is further away still, one is as
    // good as all of them.
    far: f32,
    moving: bool,
};

// The pieces of a letter bent by a lens are told which way they moved, as each would work it out
// a little differently, and the letter would come apart.
fn step_of(v: V, told: bool) -> Step {
    var s: Step;
    s.dx = dpdx(v.uv);
    s.dy = dpdy(v.uv);
    s.unit = max(sqrt(abs(s.dx.x * s.dy.y - s.dx.y * s.dy.x)), 1e-5);
    s.way = select(s.dx * v.m.x + s.dy * v.m.y, v.m.xy, told);
    s.stride = length(s.way) / s.unit / f32(TAPS);
    s.far = 0.5 * length(s.way) + length(vec4f(s.dx, s.dy)) * (1.0 + 2.0 * max(v.m.z, 0.0));
    s.moving = dot(v.m.xy, v.m.xy) > 0.2 || v.m.z > 0.35;
    return s;
}

// Every kind of thing has a program of its own: it is built sooner, and where no graphics card
// draws, the processor goes through all of a program for every pixel. This one is for letters.
@fragment
fn fs_letters(v: V) -> @location(0) vec4f {
    let s = step_of(v, v.m.w > 0.1);
    var c = v.color;
    if v.m.z < -0.5 {
        // The dark halo behind a letter.
        let d = glyph(v.uv - s.dy * 1.5, v.b) + v.a.x;
        let k = pow(clamp(1.0 + min(d, 0.0) / (SPREAD * 0.92), 0.0, 1.0), 2.0) * (1.0 - 0.7 * v.a.y);
        return vec4f(0.0, 0.0, 0.0, k * c.a * in_band(v));
    }
    var k = 0.0;
    let d = glyph(v.uv, v.b) + v.a.x;
    if d < -s.far - 1.0 || v.a.y <= 0.0 && d > s.far + 1.0 {
        k = step(0.0, d);
    } else if s.moving {
        let n = noise(v.pos.xy);
        let edge = s.unit * max(max(1.0, v.m.z * 1.1), min(s.stride * 1.2, 2.5));
        for (var i = 0; i < TAPS; i++) {
            let o = tap(i, n, s.stride, v.m.z);
            k += ink(glyph(v.uv + s.way * o.x + s.dx * o.y + s.dy * o.z, v.b) + v.a.x, v.a.y, edge);
        }
        k /= f32(TAPS);
    } else {
        k = ink(d, v.a.y, edge_of(v.uv, v.b, s.dx, s.dy, s.unit));
    }
    if v.a.z > 0.0 {
        let halo = pow(clamp(1.0 + min(d, 0.0) / (SPREAD * 0.95), 0.0, 1.0), 2.4) * 0.62 * v.a.z;
        k = k + (1.0 - k) * min(halo, 1.0);
    }
    if v.a.w > -9000.0 {
        c = mix(v.color, v.color2, clamp((v.uv.x - v.a.w) / s.unit + 0.5, 0.0, 1.0));
    } else {
        let span = v.b.zw - v.b.xy;
        c = mix(v.color, v.color2, clamp((v.uv.x - v.b.x - SPREAD) / max(span.x - 2.0 * SPREAD, 1.0), 0.0, 1.0));
    }
    k *= c.a;
    return vec4f(c.rgb * k, k) * in_band(v);
}

// Boxes, covers and threads.
@fragment
fn fs_shapes(v: V) -> @location(0) vec4f {
    let s = step_of(v, false);
    if v.m.w > 2.5 { return thread(v, s.dx, s.dy, s.unit) * in_band(v); }
    var c = v.color;
    var k = 0.0;
    if v.m.w < 1.5 {
        let edge = s.unit * max(1.0, min(s.stride * 1.2, 2.5)) + v.b.x * 2.0;
        let d = rect_edge(v.uv, v.a);
        if s.moving && abs(d) < s.far + 0.5 * edge {
            let n = noise(v.pos.xy);
            for (var i = 0; i < TAPS; i++) {
                let o = tap(i, n, s.stride, v.m.z);
                k += clamp(0.5 - rect_edge(v.uv + s.way * o.x + s.dx * o.y + s.dy * o.z, v.a) / edge, 0.0, 1.0);
            }
            k /= f32(TAPS);
        } else {
            k = clamp(0.5 - d / edge, 0.0, 1.0);
        }
        if v.b.x > 0.0 {
            k = k * k * (3.0 - 2.0 * k);
        }
        c = mix(v.color, v.color2, clamp(v.uv.y / (2.0 * max(v.a.y, 0.001)) + 0.5, 0.0, 1.0));
        k *= c.a;
    } else {
        let uv = mix(v.b.xy, v.b.zw, v.uv / (2.0 * v.a.xy) + 0.5);
        let level = clamp(log2(s.unit * 640.0 / (2.0 * v.a.x) * (v.b.z - v.b.x)), 0.0, 6.0);
        var art = textureSampleLevel(cover, smp, uv, level).rgb;
        if g.fade < 1.0 { art = mix(textureSampleLevel(old_cover, smp, uv, level).rgb, art, g.fade); }
        c = vec4f(art * v.color.rgb, v.color.a);
        // color2.xy: how far the sides, and the bottom, fade in from the edge.
        let inset = v.a.xy - abs(v.uv);
        let sides = smoothstep(0.0, max(v.color2.x, 0.001), inset.x);
        let bottom = smoothstep(0.0, max(v.color2.y, 0.001), v.a.y - v.uv.y);
        k = clamp(0.5 - box(v.uv, v.a.xy, v.a.z) / s.unit, 0.0, 1.0) * c.a;
        if v.color2.x > 0.0 { k *= sides; }
        if v.color2.y > 0.0 { k *= bottom; }
    }
    return vec4f(c.rgb * k, k) * in_band(v);
}

// The light around the edges.
@fragment
fn fs_light(v: V) -> @location(0) vec4f {
    let l = light(v);
    return vec4f(l.rgb * l.a, l.a);
}

// Only the stage and the app's window need what is from here on, so that lyrics on the desktop
// never wait for it to be built. The cover's colours behind everything.
@fragment
fn fs_colours(v: V) -> @location(0) vec4f {
    return backdrop(v, coloured(v.uv, v.a.xyz, v.color2.xyz));
}

// A picture behind everything of which all that is left has been worked out beforehand.
@fragment
fn fs_hazy(v: V) -> @location(0) vec4f {
    let own = v.a.z > 1.5;
    let size = vec2f(select(textureDimensions(cover, 0), textureDimensions(picture, 0), own));
    let uv = drift(v.uv, seen_of(size, v.m.xy, v.a.x), v.color2.xyz, v.a.x);
    var c = textureSampleLevel(haze, smp, uv, 0.0).rgb;
    if g.fade < 1.0 && !own { c = mix(textureSampleLevel(old_haze, smp, uv, 0.0).rgb, c, g.fade); }
    return backdrop(v, c);
}

// Any other picture.
@fragment
fn fs_picture(v: V) -> @location(0) vec4f {
    return backdrop(v, pictured(v.uv, v.a.xyz, v.color2.xyz, v.m.xy, 0.0));
}

// Slabs and letters of glass.
@fragment
fn fs_glass(v: V) -> @location(0) vec4f {
    let dx = dpdx(v.uv);
    let dy = dpdy(v.uv);
    let unit = max(sqrt(abs(dx.x * dy.y - dx.y * dy.x)), 1e-5);
    let thick = v.m.y;
    var q: Piece;
    q.at = v.at;
    q.tint = v.color.rgb;
    q.lamp = v.m.x;
    q.heavy = clamp((thick - 0.6) / 0.4, 0.0, 1.0);
    // How much light is taken away from it, and how dark its shadow is, where it is dark and
    // over something as bright as itself.
    var shade: f32;
    var under: vec2f;
    if v.m.w < 6.5 {
        let s = slab(v.uv, v.a.xy, v.a.z);
        q.deep = s.x;
        q.out = vec2f(dot(s.yz, dx), dot(s.yz, dy)) / unit;
        q.rim = v.a.w;
        q.thick = v.a.w * (0.4 + 2.4 * thick);
        q.milk = v.b.x;
        q.smoke = 0.36;
        q.frost = v.color2.x;
        shade = v.m.z;
        let low = slab(v.uv - dy * v.a.w * 0.45 / unit, v.a.xy, v.a.z).x;
        let soft = clamp(1.0 + min(low, 0.0) / (v.a.w * 1.9), 0.0, 1.0);
        under = vec2f(1.0, 2.5) * v.color2.y * soft * soft;
    } else {
        // What is all around it makes the outer corners round, and leaves the inner ones sharp.
        var all = 0.0;
        var slope = vec2f(0.0);
        for (var i = 0; i < 8; i++) {
            let side = vec2f(cos(f32(i) * TAU / 8.0), sin(f32(i) * TAU / 8.0));
            let d = liquid(v, v.uv + side * ROUND);
            all += d / 8.0;
            slope += side * d / (4.0 * ROUND);
        }
        q.deep = min(all, liquid(v, v.uv));
        q.out = -vec2f(dot(slope, dx), dot(slope, dy)) / unit;
        // Of the letter's own size: as much of its strokes as there is.
        q.rim = 3.0 + 9.0 * thick;
        q.thick = 2.0 + 34.0 * thick * thick;
        q.milk = fract(v.m.z);
        q.frost = 0.16;
        shade = floor(v.m.z) / 100.0;
        let soft = clamp(1.0 + min(q.deep, 0.0) / (SPREAD * 0.9), 0.0, 1.0);
        under = vec2f(0.0, 0.3) * soft * soft * soft;
    }
    q.deep /= unit;
    q.rim /= unit;
    q.thick /= unit;
    if q.deep < -0.5 && under.y < 0.002 { return vec4f(0.0); }
    let seen = behind(q.at, q.frost);
    let dark = mix(under.x, under.y, smoothstep(0.58, 0.95, dot(seen, LUMA)));
    let k = clamp(q.deep + 0.5, 0.0, 1.0);
    var c = vec3f(0.0);
    if thick < 0.0 {
        // As thin as ink: only light, added to what is there.
        c = min(seen + q.tint * (q.milk + 0.3 * lift(seen)), vec3f(1.0));
    } else if k > 0.0 {
        c = glass(q, seen);
    }
    return vec4f(c * (1.0 - shade) * k, k + (1.0 - k) * dark) * v.color.a * in_band(v);
}
