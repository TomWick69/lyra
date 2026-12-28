struct Globals {
    size: vec2f,
    time: f32,
    atlas: f32,
};
@group(0) @binding(0) var<uniform> g: Globals;
@group(1) @binding(0) var atlas: texture_2d<f32>;
@group(1) @binding(1) var smp: sampler;
@group(1) @binding(2) var cover: texture_2d<f32>;
@group(1) @binding(3) var soft: texture_2d<f32>;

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
    return o;
}

fn noise(p: vec2f) -> f32 {
    return fract(52.9829189 * fract(dot(p, vec2f(0.06711056, 0.00583715))));
}

// Distance to the letter's edge in atlas texels, positive inside.
fn glyph(uv: vec2f, r: vec4f) -> f32 {
    let c = clamp(uv, r.xy + 0.5, r.zw - 0.5);
    return textureSampleLevel(atlas, smp, c / g.atlas, 0.0).r - length(uv - c);
}

fn box(p: vec2f, half: vec2f, r: f32) -> f32 {
    let q = abs(p) - half + r;
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2f(0.0))) - r;
}

fn rect_cover(p: vec2f, a: vec4f, edge: f32) -> f32 {
    var d = box(p, a.xy, a.z);
    if a.w > 0.0 {
        d = abs(d + a.w * 0.5) - a.w * 0.5;
    }
    return clamp(0.5 - d / edge, 0.0, 1.0);
}

const TAPS: i32 = 14;

// Pixels between two samples along the motion.
fn step_of(m: vec4f) -> f32 {
    return length(m.xy) / f32(TAPS);
}

// The offset of one of many samples that together make motion and focus blur.
fn tap(i: i32, n: f32, m: vec4f) -> vec2f {
    let f = f32(i);
    // Even steps leave no grain; far-apart ones need a little to hide the gaps.
    let grain = clamp(step_of(m) - 1.2, 0.0, 1.0) * (n - 0.5);
    let along = (f + 0.5 + grain) / f32(TAPS) - 0.5;
    let a = f * 2.39996323 + n * 6.2831853;
    let r = sqrt((f + 0.5) / f32(TAPS)) * max(m.z, 0.0) * 1.35;
    return m.xy * along + r * vec2f(cos(a), sin(a));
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

fn backdrop(v: V) -> vec3f {
    let t = g.time * 0.05;
    let p = v.uv;
    let a = vec2f(sin(t * 1.3 + p.y * 2.1), cos(t + p.x * 1.7)) * 0.22;
    let b = vec2f(cos(t * 0.7 - p.y * 1.3), sin(t * 1.1 + p.x * 2.3)) * 0.27;
    let c1 = textureSampleLevel(soft, smp, fold(p * 0.6 + 0.2 + a), 0.0).rgb;
    let c2 = textureSampleLevel(soft, smp, fold(1.0 - p * 0.55 - 0.2 + b), 0.0).rgb;
    let m = 0.5 + 0.5 * sin(t * 1.9 + p.x * 3.0 - p.y * 2.0);
    let c = mix(c1, c2, m);
    let vignette = 1.0 - 0.55 * dot(p - 0.5, p - 0.5) * 2.0;
    return c * v.color.rgb * vignette + (noise(v.pos.xy) - 0.5) / 160.0;
}

@fragment
fn fs(v: V) -> @location(0) vec4f {
    let dx = dpdx(v.uv);
    let dy = dpdy(v.uv);
    // Local units per screen pixel.
    let unit = max(sqrt(abs(dx.x * dy.y - dx.y * dy.x)), 1e-5);
    let kind = v.m.w;
    let moving = dot(v.m.xy, v.m.xy) > 0.2 || v.m.z > 0.35;
    var c = v.color;
    var k = 0.0;

    if kind < 0.5 {
        if v.m.z < -0.5 {
            // The dark halo behind a letter.
            let d = glyph(v.uv - dy * 1.5, v.b) + v.a.x;
            k = pow(clamp(1.0 + min(d, 0.0) / (v.a.y * 0.92), 0.0, 1.0), 2.0);
            return vec4f(0.0, 0.0, 0.0, k * c.a);
        }
        if moving {
            let n = noise(v.pos.xy);
            let edge = unit * max(max(1.0, v.m.z * 1.1), min(step_of(v.m) * 1.2, 2.5));
            for (var i = 0; i < TAPS; i++) {
                let o = tap(i, n, v.m);
                k += clamp((glyph(v.uv + dx * o.x + dy * o.y, v.b) + v.a.x) / edge + 0.5, 0.0, 1.0);
            }
            k /= f32(TAPS);
        } else {
            k = clamp((glyph(v.uv, v.b) + v.a.x) / unit + 0.5, 0.0, 1.0);
        }
        if v.a.z > 0.0 {
            let d = glyph(v.uv, v.b) + v.a.x;
            let halo = pow(clamp(1.0 + min(d, 0.0) / (v.a.y * 0.95), 0.0, 1.0), 2.4) * 0.62 * v.a.z;
            k = k + (1.0 - k) * min(halo, 1.0);
        }
        if v.a.w > -9000.0 {
            c = mix(v.color, v.color2, clamp((v.uv.x - v.a.w) / unit + 0.5, 0.0, 1.0));
        } else {
            let span = v.b.zw - v.b.xy;
            c = mix(v.color, v.color2, clamp((v.uv.x - v.b.x - v.a.y) / max(span.x - 2.0 * v.a.y, 1.0), 0.0, 1.0));
        }
        k *= c.a;
    } else if kind < 1.5 {
        let edge = unit * max(1.0, min(step_of(v.m) * 1.2, 2.5)) + v.b.x * 2.0;
        if moving {
            let n = noise(v.pos.xy);
            for (var i = 0; i < TAPS; i++) {
                let o = tap(i, n, v.m);
                k += rect_cover(v.uv + dx * o.x + dy * o.y, v.a, edge);
            }
            k /= f32(TAPS);
        } else {
            k = rect_cover(v.uv, v.a, edge);
        }
        if v.b.x > 0.0 {
            k = k * k * (3.0 - 2.0 * k);
        }
        c = mix(v.color, v.color2, clamp(v.uv.y / (2.0 * max(v.a.y, 0.001)) + 0.5, 0.0, 1.0));
        k *= c.a;
    } else if kind < 2.5 {
        let uv = mix(v.b.xy, v.b.zw, v.uv / (2.0 * v.a.xy) + 0.5);
        let sharp = textureSampleLevel(cover, smp, uv, clamp(log2(unit * 640.0 / (2.0 * v.a.x) * (v.b.z - v.b.x)), 0.0, 6.0));
        let blurry = textureSampleLevel(soft, smp, uv, 0.0);
        c = vec4f(mix(sharp.rgb, blurry.rgb, v.a.w) * v.color.rgb, v.color.a);
        // color2.xy: how far the sides, and the bottom, fade in from the edge.
        let inset = v.a.xy - abs(v.uv);
        let sides = smoothstep(0.0, max(v.color2.x, 0.001), inset.x);
        let bottom = smoothstep(0.0, max(v.color2.y, 0.001), v.a.y - v.uv.y);
        k = clamp(0.5 - box(v.uv, v.a.xy, v.a.z) / unit, 0.0, 1.0) * c.a;
        if v.color2.x > 0.0 { k *= sides; }
        if v.color2.y > 0.0 { k *= bottom; }
    } else if kind < 3.5 {
        let l = light(v);
        return vec4f(l.rgb * l.a, l.a);
    } else {
        let b = backdrop(v);
        return vec4f(b * v.color.a, v.color.a);
    }
    return vec4f(c.rgb * k, k);
}
