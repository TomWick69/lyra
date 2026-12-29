//! Curves. All take progress and return progress; input outside 0..1 is clamped.

pub fn sat(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
pub fn smooth(x: f32) -> f32 {
    let x = sat(x);
    x * x * (3.0 - 2.0 * x)
}
pub fn in_out(x: f32) -> f32 {
    let x = sat(x);
    if x < 0.5 { 4.0 * x * x * x } else { 1.0 - (-2.0 * x + 2.0).powi(3) / 2.0 }
}
pub fn in_out_sine(x: f32) -> f32 {
    0.5 - 0.5 * (sat(x) * std::f32::consts::PI).cos()
}
pub fn out_cubic(x: f32) -> f32 {
    1.0 - (1.0 - sat(x)).powi(3)
}
pub fn out_quart(x: f32) -> f32 {
    1.0 - (1.0 - sat(x)).powi(4)
}
pub fn out_expo(x: f32) -> f32 {
    let x = sat(x);
    if x >= 1.0 { 1.0 } else { 1.0 - 2f32.powf(-10.0 * x) }
}
pub fn in_cubic(x: f32) -> f32 {
    sat(x).powi(3)
}
/// Overshoots by about `s` tenths before settling.
pub fn out_back(x: f32, s: f32) -> f32 {
    let x = sat(x) - 1.0;
    1.0 + (s + 1.0) * x * x * x + s * x * x
}
/// Quick to leave, slow to arrive: the highlight box.
pub fn sweep(x: f32) -> f32 {
    let x = sat(x);
    let x = x + 0.55 * x * (1.0 - x);
    x * x * (3.0 - 2.0 * x)
}
/// A damped spring from 0 to 1; `x` in seconds.
pub fn spring(x: f32, stiffness: f32, damping: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    let w = stiffness.sqrt();
    let z = damping / (2.0 * w);
    if z >= 1.0 {
        return 1.0 - (1.0 + w * x) * (-w * x).exp();
    }
    let wd = w * (1.0 - z * z).sqrt();
    1.0 - (-z * w * x).exp() * ((wd * x).cos() + z * w / wd * (wd * x).sin())
}

thread_local! {
    static LUCK: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Until it is dropped, [`hash`] gives other numbers, though always the same for the same luck.
pub struct Luck(u64);

impl Luck {
    pub fn new(luck: usize) -> Luck {
        Luck(LUCK.replace((luck as u64).wrapping_mul(0x2545_f491_4f6c_dd1d)))
    }
}

impl Drop for Luck {
    fn drop(&mut self) {
        LUCK.set(self.0);
    }
}

/// A repeatable number in 0..1 for a pair of integers.
pub fn hash(a: usize, b: usize) -> f32 {
    let mut h = LUCK.get() ^ (a as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (b as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f);
    h ^= h >> 29;
    h = h.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h ^= h >> 32;
    (h & 0xff_ffff) as f32 / 0xff_ffff as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_start_and_end_where_they_should() {
        for f in [smooth, in_out, in_out_sine, out_cubic, out_quart, out_expo, in_cubic, sweep] {
            assert!(f(-1.0).abs() < 1e-3 && (f(2.0) - 1.0).abs() < 1e-3);
            let mut last = 0.0;
            for i in 0..=100 {
                let v = f(i as f32 / 100.0);
                assert!(v >= last - 1e-4, "not monotonic");
                last = v;
            }
        }
        assert!((spring(3.0, 180.0, 18.0) - 1.0).abs() < 1e-3);
    }

    #[test]
    fn luck_is_only_borrowed() {
        let plain = hash(3, 4);
        let other = {
            let _luck = Luck::new(7);
            hash(3, 4)
        };
        assert!(other != plain && hash(3, 4) == plain);
        let _luck = Luck::new(7);
        assert_eq!(hash(3, 4), other);
    }
}
