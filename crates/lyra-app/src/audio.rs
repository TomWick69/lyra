//! Listens to what the computer is playing, to move the light with the beat.
//! Nothing is recorded: each block of sound becomes one number and is dropped.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

#[derive(Clone, Default)]
pub struct Beat {
    level: Arc<AtomicU32>,
    /// Goes up each time listening starts or stops, and is odd while it goes on. A listener
    /// goes on for as long as the number is still its own.
    turn: Arc<AtomicU32>,
}

impl Beat {
    /// How strong the beat is right now, 0 to 1.
    pub fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed))
    }

    /// Call as often as you like; only a change does anything.
    pub fn listen(&self, on: bool) {
        let turn = self.turn.load(Ordering::Relaxed);
        if (turn % 2 == 1) == on {
            return;
        }
        self.turn.store(turn.wrapping_add(1), Ordering::Relaxed);
        #[cfg(windows)]
        if on {
            let me = self.clone();
            let _ = std::thread::Builder::new().name("beat".into()).spawn(move || me.run(turn.wrapping_add(1)));
        }
    }

    /// Whether the listener that started on this turn is still wanted.
    #[cfg_attr(not(windows), allow(dead_code))]
    fn wanted(&self, turn: u32) -> bool {
        self.turn.load(Ordering::Relaxed) == turn
    }

    #[cfg(windows)]
    fn run(&self, turn: u32) {
        use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
        use std::sync::atomic::AtomicBool;
        use std::time::Duration;
        while self.wanted(turn) {
            let broken = Arc::new(AtomicBool::new(false));
            let host = cpal::default_host();
            let name = |d: &cpal::Device| d.id().map(|i| i.to_string()).unwrap_or_default();
            let Some(device) = host.default_output_device() else {
                std::thread::sleep(Duration::from_secs(3));
                continue;
            };
            let current = name(&device);
            // An input stream on an output device hears what it plays.
            let stream = device.default_output_config().ok().and_then(|c| {
                let mut ear = Ear::new(c.sample_rate() as f32, c.channels() as usize);
                let level = self.level.clone();
                let bad = broken.clone();
                let config = c.config();
                (c.sample_format() == cpal::SampleFormat::F32)
                    .then(|| {
                        device.build_input_stream(
                            config,
                            move |data: &[f32], _: &_| level.store(ear.hear(data).to_bits(), Ordering::Relaxed),
                            move |_| bad.store(true, Ordering::Relaxed),
                            None,
                        )
                    })
                    .and_then(|s| s.ok())
            });
            let running = stream.as_ref().is_some_and(|s| s.play().is_ok());
            while self.wanted(turn) && running && !broken.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_secs(1));
                // Headphones plugged in: follow the sound.
                if host.default_output_device().is_some_and(|d| name(&d) != current) {
                    break;
                }
            }
            drop(stream);
            self.level.store(0f32.to_bits(), Ordering::Relaxed);
            if !running {
                std::thread::sleep(Duration::from_secs(3));
            }
        }
    }
}

/// Turns sound into a beat: how far the bass is above its recent average.
#[cfg_attr(not(windows), allow(dead_code))]
struct Ear {
    channels: usize,
    low: f32,
    low2: f32,
    k: f32,
    block: usize,
    filled: usize,
    energy: f32,
    average: f32,
    out: f32,
    rate: f32,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl Ear {
    fn new(rate: f32, channels: usize) -> Ear {
        let k = 1.0 - (-std::f32::consts::TAU * 140.0 / rate).exp();
        let block = (rate / 90.0) as usize;
        Ear { channels: channels.max(1), low: 0.0, low2: 0.0, k, block: block.max(1), filled: 0, energy: 0.0, average: 0.0, out: 0.0, rate }
    }

    fn hear(&mut self, data: &[f32]) -> f32 {
        for frame in data.chunks(self.channels) {
            let x = frame.iter().sum::<f32>() / self.channels as f32;
            self.low += (x - self.low) * self.k;
            self.low2 += (self.low - self.low2) * self.k;
            self.energy += self.low2 * self.low2;
            self.filled += 1;
            if self.filled < self.block {
                continue;
            }
            let rms = (self.energy / self.filled as f32).sqrt();
            let dt = self.filled as f32 / self.rate;
            (self.energy, self.filled) = (0.0, 0);
            // The average takes a second and a half to follow, so a kick stands out.
            self.average += (rms - self.average) * (1.0 - (-dt / 1.5).exp());
            let kick = if self.average > 1e-4 { ((rms / self.average - 0.9) / 1.4).clamp(0.0, 1.0) } else { 0.0 };
            self.out = if kick > self.out { kick } else { self.out * (-dt / 0.14).exp() };
        }
        self.out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_pause_does_not_leave_a_second_listener_behind() {
        let b = Beat::default();
        b.listen(true);
        let first = b.turn.load(Ordering::Relaxed);
        b.listen(true);
        assert!(b.wanted(first));
        // Between two songs: off and on again before the first listener has looked.
        b.listen(false);
        b.listen(true);
        let second = b.turn.load(Ordering::Relaxed);
        assert!(!b.wanted(first) && b.wanted(second));
        b.listen(false);
        assert!(!b.wanted(second));
    }

    #[test]
    fn hears_kicks_and_ignores_steady_sound() {
        let rate = 48_000.0;
        let tone = |hz: f32, i: usize| (std::f32::consts::TAU * hz * i as f32 / rate).sin();
        // Two kicks a second over a quiet hum.
        let mut ear = Ear::new(rate, 1);
        let (mut on, mut off) = (0.0f32, 1.0f32);
        for b in 0..600 {
            let block: Vec<f32> = (0..480)
                .map(|k| {
                    let i = b * 480 + k;
                    let t = (i % 24_000) as f32 / rate;
                    0.05 * tone(60.0, i) + 0.8 * tone(60.0, i) * (-t * 18.0).exp()
                })
                .collect();
            let v = ear.hear(&block);
            if b > 300 {
                on = on.max(v);
                off = off.min(v);
            }
        }
        assert!(on > 0.8 && off < 0.15, "{on} {off}");
        let mut ear = Ear::new(rate, 1);
        let v = (0..500).map(|b| ear.hear(&(0..480).map(|k| 0.5 * tone(60.0, b * 480 + k)).collect::<Vec<_>>())).last().unwrap();
        assert!(v < 0.25, "{v}");
        assert_eq!(Ear::new(rate, 2).hear(&[0.0; 9600]), 0.0);
    }
}
