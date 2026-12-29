//! What each style costs, per frame at 1920 by 1080:
//!   speed [style|all] [gpu] [frames=2800]
//! Processor time and allocations while building a frame of a short song, and of a long
//! one near its start and its end; with `gpu`, also the time to draw it, which without a
//! graphics card is the processor's, but still says which styles paint the most. After
//! the styles come the edge light and the stage, by themselves.

use lyra_core::settings::Backdrop;
use lyra_core::{demo, parse, Settings, Song, Theme, Track};
use lyra_engine::canvas::Canvas;
use lyra_engine::frame::Moment;
use lyra_engine::light::{self, Runner};
use lyra_engine::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

struct Counting;
static MADE: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        MADE.fetch_add(1, Ordering::Relaxed);
        System.alloc(l)
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        System.dealloc(p, l)
    }
}
#[global_allocator]
static ALLOC: Counting = Counting;

const SIZE: (f32, f32) = (1920.0, 1080.0);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let only = args.first().filter(|a| *a != "all" && *a != "gpu" && !a.contains('='));
    let frames = args.iter().find_map(|a| a.strip_prefix("frames=")?.parse().ok()).unwrap_or(2800usize);
    let short = Song::new(&demo::track(), &demo::lyrics());
    // Eight minutes of rap: more words than any style should have to look at.
    let words = "paper boats on a silver river turning under every window light we ever left burning low";
    let lrc: String = (0..240).map(|i| format!("[{:02}:{:02}.00]{words}\n", i * 2 / 60, i * 2 % 60)).collect();
    let long = Song::new(&Track::default(), &parse::parse_lrc(&lrc, "t").unwrap());

    let mut gpu = args.iter().any(|a| a == "gpu").then(Screen::new);
    println!("{:18}{:>9}{:>9}{:>9}{:>9}{:>9}{:>9}{:>9}", "", "mean us", "worst", "long us", "its end", "allocs", "quads", "draw ms");
    let mut sums = [0.0; 4];
    let mut n = 0.0;
    for (i, s) in STYLES.iter().enumerate().filter(|(_, s)| only.is_none_or(|o| o == s.id)) {
        let mut look = Look::new(&Settings::default(), Theme::default());
        look.style = i;
        let mut text = Text::new();
        let mut run = |song: &Song, from: f64, frames: usize| {
            let mut took = Vec::with_capacity(frames);
            let mut quads = 0;
            let before = MADE.load(Ordering::Relaxed);
            for k in 0..frames {
                let t = from + k as f64 / 60.0;
                let m = Moment { t, wall: t, size: SIZE, beat: 0.4, ..Default::default() };
                let at = Instant::now();
                quads = quads.max(Director::draw(&mut text, song, &look, &m, 1.0).len());
                took.push(at.elapsed().as_secs_f64() * 1e6);
            }
            let made = (MADE.load(Ordering::Relaxed) - before) as f64 / frames as f64;
            took.sort_by(f64::total_cmp);
            (took.iter().sum::<f64>() / frames as f64, took[frames * 99 / 100], made, quads)
        };
        // Once to shape the words and draw the letters, then for the clock.
        run(&short, 0.0, frames);
        let (mean, worst, made, quads) = run(&short, 0.0, frames);
        let [early, late] = [12.0, 460.0].map(|from| {
            run(&long, from, 300.min(frames));
            run(&long, from, 300.min(frames)).0
        });
        let drawn = gpu.as_mut().map_or(0.0, |g| {
            text.uploads.clear();
            text = Text::new();
            g.time(&mut text, |text, t| {
                let m = Moment { t, wall: t, size: SIZE, beat: 0.4, ..Default::default() };
                Director::draw(text, &short, &look, &m, 1.0)
            })
        });
        println!("{:18}{mean:9.1}{worst:9.1}{early:9.1}{late:9.1}{made:9.0}{quads:9}{drawn:9.1}", s.id);
        sums = [sums[0] + mean, sums[1] + early, sums[2] + late, sums[3] + drawn];
        n += 1.0;
    }
    let [mean, early, late, drawn] = sums.map(|s| s / n);
    println!("{:18}{mean:9.1}{:>9}{early:9.1}{late:9.1}{:>9}{:>9}{drawn:9.1}", "average", "", "", "");
    if only.is_some() {
        return;
    }
    let mut text = Text::new();
    let mut row = |name: &str, draw: &dyn Fn(&mut Text, f64) -> Vec<Quad>| {
        let mut run = || {
            let at = Instant::now();
            let quads = (0..frames).map(|k| draw(&mut text, 5.0 + k as f64 / 60.0).len()).max();
            (at.elapsed().as_secs_f64() * 1e6 / frames as f64, quads.unwrap_or(0))
        };
        run();
        let (mean, quads) = run();
        let drawn = gpu.as_mut().map_or(0.0, |g| {
            text.uploads.clear();
            text = Text::new();
            g.time(&mut text, draw)
        });
        println!("{name:18}{mean:9.1}{:>36}{quads:9}{drawn:9.1}", "");
    };
    let theme = Theme::default();
    row("edge light", &|text, t| {
        let mut c = Canvas::new(text, SIZE.into());
        let run = Runner { phase: (t * 0.4).fract() as f32, level: 0.4, time: t as f32 };
        light::draw(&mut c, &Settings::default().light, [&theme; 2], &run, [[0.0; 2].into(), SIZE.into()], 1.0);
        c.finish().quads
    });
    for (name, backdrop, glass) in [
        ("stage, album art", Backdrop::Art, true),
        ("stage, painted", Backdrop::Art, false),
        ("stage, colours", Backdrop::Cover, true),
    ] {
        let mut settings = Settings::default();
        settings.stage.backdrop = backdrop;
        settings.stage.glass = glass;
        row(name, &|text, t| {
            let time = stage::Time { hour: 13, minute: 32, second: 20.0, day: 22, month: 12, weekday: 2, ..Default::default() };
            let song = stage::Playing {
                here: 1.0, title: "Paper Boats", artist: "Lyra", before: ("", ""), age: 30.0, cover: 1.0, progress: Some(0.4), paused: 0.0,
            };
            let scene = stage::Scene {
                size: SIZE, alpha: 1.0, settings: &settings, theme, time, wall: t, age: 30.0, art: 1.0, layout: stage::Layout::of(0), lean: Default::default(), hit: 0.0, song: Some(song), hint: "",
            };
            stage::draw(text, &scene, |_| Vec::new())
        });
    }
}

struct Screen {
    gpu: Gpu,
    view: wgpu::TextureView,
    slot: gpu::Slot,
}

impl Screen {
    fn new() -> Screen {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).expect("a graphics device");
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let mut gpu = Gpu::new(device, queue);
        gpu.pipeline(wgpu::TextureFormat::Rgba8Unorm);
        gpu.wait();
        gpu.set_cover(&demo::cover(gpu::COVER as usize), gpu::COVER);
        let view = gpu
            .device
            .create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d { width: SIZE.0 as u32, height: SIZE.1 as u32, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&Default::default());
        Screen { gpu, view, slot: Default::default() }
    }

    /// Milliseconds a frame, over a dozen spread through the song.
    fn time(&mut self, text: &mut Text, draw: impl Fn(&mut Text, f64) -> Vec<Quad>) -> f64 {
        let mut total = 0.0;
        const FRAMES: usize = 12;
        for k in 0..FRAMES {
            let quads = draw(text, 5.0 + k as f64 * 3.17);
            self.gpu.upload(text);
            self.gpu.prepare(&mut self.slot, SIZE, &quads);
            let at = Instant::now();
            self.gpu.render(&self.view, wgpu::TextureFormat::Rgba8Unorm, &self.slot, wgpu::Color::BLACK);
            self.gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            total += at.elapsed().as_secs_f64() * 1000.0;
        }
        total / FRAMES as f64
    }
}
