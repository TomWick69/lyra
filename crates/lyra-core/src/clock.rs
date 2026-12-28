//! Turns the occasional, slightly wrong positions players report into a smooth clock.

use std::time::Instant;

/// Beyond this the listener has seeked, and the clock jumps instead of drifting.
const JUMP: f64 = 0.9;
/// Seconds over which a small error is absorbed.
const SETTLE: f64 = 1.2;

#[derive(Clone, Debug)]
pub struct PlaybackClock {
    base: f64,
    at: Instant,
    playing: bool,
    /// Error still to be absorbed, as of `at`.
    error: f64,
}

impl PlaybackClock {
    pub fn new(now: Instant) -> Self {
        Self { base: 0.0, at: now, playing: false, error: 0.0 }
    }

    pub fn playing(&self) -> bool {
        self.playing
    }

    pub fn position(&self, now: Instant) -> f64 {
        let dt = now.saturating_duration_since(self.at).as_secs_f64();
        if !self.playing {
            return self.base + self.error;
        }
        self.base + dt + self.error * (1.0 - (-dt / SETTLE).exp())
    }

    /// `position` is where the player said it was at `at`.
    pub fn report(&mut self, position: f64, at: Instant, playing: bool, now: Instant) {
        let reported = if playing {
            position + now.saturating_duration_since(at).as_secs_f64()
        } else {
            position
        };
        let shown = self.position(now);
        let error = reported - shown;
        let was_playing = self.playing;
        self.at = now;
        self.playing = playing;
        if error.abs() > JUMP || (!was_playing && playing && error.abs() > 0.25) {
            self.base = reported;
            self.error = 0.0;
        } else {
            self.base = shown;
            self.error = error;
        }
    }

    /// A new song: nothing about the old one matters.
    pub fn reset(&mut self, position: f64, playing: bool, now: Instant) {
        *self = Self { base: position, at: now, playing, error: 0.0 };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn small_errors_are_absorbed_without_going_backwards() {
        let t0 = Instant::now();
        let mut c = PlaybackClock::new(t0);
        c.reset(10.0, true, t0);
        let t1 = t0 + Duration::from_secs(2);
        c.report(11.7, t1, true, t1); // 0.3 s behind what is shown
        let mut last = c.position(t1);
        assert!((last - 12.0).abs() < 1e-6, "no visible step");
        for i in 1..400 {
            let p = c.position(t1 + Duration::from_millis(i * 16));
            assert!(p >= last, "went backwards");
            last = p;
        }
        let late = c.position(t1 + Duration::from_secs(10));
        assert!((late - 21.7).abs() < 0.01);
    }

    #[test]
    fn seeks_jump_and_pauses_hold() {
        let t0 = Instant::now();
        let mut c = PlaybackClock::new(t0);
        c.reset(10.0, true, t0);
        c.report(90.0, t0, true, t0);
        assert!((c.position(t0) - 90.0).abs() < 1e-6);
        c.report(90.0, t0, false, t0);
        assert_eq!(c.position(t0 + Duration::from_secs(9)), 90.0);
    }
}
