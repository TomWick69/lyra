//! Renders frames without a window:
//!   preview <style|all|edit> <out dir> <from> <to> <fps> [WxH] [lyrics file] [flags]
//! edit changes the style within the song, with home=style, seed=N, moves=0..1, energy=0..1, joy=0..1,
//! cut=Into|OutOf|Pan|Roll|Turn|Fall|Burst|Slice|Flip|Focus
//! flags: light, shutter (average 5 frames, as a phone camera would), bg=RRGGBB, title=..., album=..., font=...,
//! camera=0..1, cover=FILE, picture=FILE, dim=0..1 (the cover's colours behind), beat=0..1,
//! pointer=X:Y (shares of the screen),
//! stage=classic|stacked|flip|dial|words|small|none, with backdrop=black|art|cover|picture, blur=0..1,
//! opacity=0..1, dark=0..1, time=H:M:S, 24h, paused=0..1, solid, thick=0..1, hint (how to leave)

use lyra_core::settings::{Backdrop, ClockFace, Stage};
use lyra_core::{demo, parse, Rgb, Settings, Song, Theme, Track, Vibe};
use lyra_engine::edit::Brief;
use lyra_engine::frame::Reel;
use lyra_engine::light::{self, Runner};
use lyra_engine::*;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (style, out) = (&args[0], std::path::PathBuf::from(&args[1]));
    let num = |i: usize, d: f64| args.get(i).and_then(|a| a.parse().ok()).unwrap_or(d);
    let (from, to, fps) = (num(2, 0.0), num(3, 4.0), num(4, 24.0));
    let (w, h) = args
        .get(5)
        .and_then(|s| s.split_once('x'))
        .map_or((960, 600), |(a, b)| (a.parse().unwrap(), b.parse::<u32>().unwrap()));
    let flag = |f: &str| args.iter().any(|a| a == f);
    let opt = |k: &str| args.iter().find_map(|a| a.strip_prefix(k).and_then(|a| a.strip_prefix('=')));
    std::fs::create_dir_all(&out).unwrap();

    let mut track = demo::track();
    let mut lyrics = demo::lyrics();
    let mut theme = Theme::from_cover(&demo::cover(64));
    if let Some(text) = args.get(6).and_then(|p| std::fs::read_to_string(p).ok()) {
        lyrics = parse::parse_any(&text, "file").unwrap();
        track = Track { title: opt("title").unwrap_or("").into(), album: opt("album").unwrap_or("").into(), ..Default::default() };
        theme = Theme::default();
    }
    let song = Song::new(&track, &lyrics);

    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).expect("a GPU or llvmpipe");
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    let mut gpu = Gpu::new(device, queue);
    let file = |k: &str| opt(k).map(|f| std::fs::read(f).unwrap());
    let cover = file("cover").map_or(demo::cover(gpu::COVER as usize), |b| gpu::decode_cover(&b).unwrap());
    if opt("cover").is_some() {
        theme = Theme::from_cover(&cover);
    }
    gpu.set_cover(&cover, gpu::COVER);
    if let Some(p) = file("picture").and_then(|b| gpu::Picture::read(&b)) {
        gpu.set_picture(&p);
    }
    let share = |k: &str, d: f32| opt(k).map_or(d, |v| v.parse().unwrap());
    let day = Stage::default();
    let on_stage = opt("stage").map(|face| Stage {
        clock: face != "none",
        face: match face {
            "stacked" => ClockFace::Stacked,
            "flip" => ClockFace::Flip,
            "dial" => ClockFace::Dial,
            "words" => ClockFace::Words,
            "small" => ClockFace::Small,
            _ => ClockFace::Classic,
        },
        backdrop: match opt("backdrop") {
            Some("black") => Backdrop::Black,
            Some("cover") => Backdrop::Cover,
            Some("picture") => Backdrop::Picture,
            _ => Backdrop::Art,
        },
        blur: share("blur", day.blur),
        opacity: share("opacity", day.opacity),
        darkness: share("dark", day.darkness),
        glass: !flag("solid"),
        glass_thickness: share("thick", day.glass_thickness),
        ..day.clone()
    });
    let time: Vec<f64> = opt("time").unwrap_or("13:32:20").split(':').map(|n| n.parse().unwrap()).collect();
    let clock = |t: f64| {
        let all = time[0] * 3600.0 + time[1] * 60.0 + time[2] + t - from;
        stage::Time {
            hour: (all / 3600.0) as u32 % 24,
            minute: (all / 60.0) as u32 % 60,
            second: (all % 60.0) as f32,
            day: 22,
            month: 12,
            weekday: 2,
            twelve: !flag("24h"),
            month_first: !flag("24h"),
        }
    };
    let pointer = opt("pointer").and_then(|p| p.split_once(':')).map(|(x, y)| (x.parse::<f32>().unwrap() * w as f32, y.parse::<f32>().unwrap() * h as f32));
    let mut text = Text::new();
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = target.create_view(&Default::default());
    let mut slot = gpu::Slot::default();
    let bg = opt("bg").map_or(Rgb(0.0, 0.0, 0.0), |h| Rgb::hex(u32::from_str_radix(h, 16).unwrap()));
    let clear = wgpu::Color { r: bg.0 as f64, g: bg.1 as f64, b: bg.2 as f64, a: 1.0 };

    let which: Vec<usize> = match style.as_str() {
        "all" => (0..STYLES.len()).collect(),
        "edit" => vec![styles::index(opt("home").unwrap_or("butter"))],
        one => vec![styles::index(one)],
    };
    for s in which {
        let mut settings = Settings { font: opt("font").unwrap_or("sans").into(), style: STYLES[s].id.into(), camera: share("camera", 0.5), ..Default::default() };
        if let Some(stage) = &on_stage {
            settings.stage = stage.clone();
        }
        let mut look = Look::new(&settings, theme);
        if let Some(stage) = &on_stage {
            look = look.on_stage(stage);
        }
        look.style = s;
        settings.within.on = style == "edit";
        settings.within.moves = share("moves", settings.within.moves);
        let vibe = Vibe { energy: share("energy", 0.6), joy: share("joy", 0.6), ..Vibe::of(&song, None) };
        let brief = Brief { song: &song, vibe: &vibe, within: &settings.within, home: s, list: &[], seed: share("seed", 1.0) as usize };
        let mut edit = Edit::plan(&brief, None, false);
        for shot in &mut edit.shots {
            if let Some(how) = opt("cut").and_then(|c| cut::MOVES.into_iter().find(|m| format!("{m:?}") == c)) {
                shot.cut.how = how;
            }
        }
        for shot in edit.shots.iter().filter(|_| style == "edit") {
            let c = &shot.cut;
            let said = shot.said.as_ref().map_or(String::new(), |said| format!(", for “{said}”"));
            println!("{:7.2}  {:<16} {:?}, {:.2}, by {:?} {:?} {:.2}: {}{said}", shot.from.max(0.0), STYLES[shot.style].id, shot.kind, shot.level, c.how, c.way.to_array(), c.strength, shot.song.line_text(0));
        }
        look.shadow = if opt("bg").is_some() { 0.35 } else { 0.0 };
        let (sub, open) = if flag("shutter") { (5, 5.0) } else { (1, 1.0) };
        if flag("shutter") {
            look.motion_blur = false;
        }
        let mut run = Runner::default();
        let lsettings = lyra_core::settings::Light { motion: lyra_core::settings::LightMotion::Flow, ..Default::default() };
        let frames = ((to - from) * fps).round() as usize;
        let started = std::time::Instant::now();
        let mut most = 0;
        for i in 0..frames {
            let mut sum = vec![0u32; (w * h * 4) as usize];
            for k in 0..sub {
                let t = from + (i as f64 + k as f64 / open) / fps;
                let m = frame::Moment { t, wall: t, size: (w as f32, h as f32), time: Some(clock(t)), beat: share("beat", 0.0), pointer, ..Default::default() };
                let mut quads = Vec::new();
                if let Some(dim) = opt("dim") {
                    let mut c = Canvas::new(&mut text, glam::vec2(w as f32, h as f32));
                    frame::Scenery::colours(dim.parse().unwrap(), t).draw(&mut c);
                    quads.extend(c.finish().quads);
                }
                let words = |text: &mut Text| match style.as_str() {
                    "edit" => Director::film(text, &[Reel { edit: &edit, t, cut: None }], &look, &m, 1.0),
                    _ => Director::draw(text, &song, &look, &m, 1.0),
                };
                if on_stage.is_some() {
                    let playing = stage::Playing {
                        here: 1.0,
                        title: &track.title,
                        artist: &track.artist,
                        before: ("The Song Before", "Someone Else"),
                        age: t as f32,
                        cover: 1.0 - share("bare", 0.0),
                        progress: Some((t / demo::LENGTH) as f32),
                        paused: share("paused", 0.0),
                    };
                    let scene = stage::Scene {
                        size: (w as f32, h as f32),
                        alpha: 1.0,
                        settings: &settings,
                        theme,
                        time: clock(t),
                        wall: t,
                        age: t as f32,
                        art: 1.0,
                        layout: stage::Layout::between(edit.change(t).unwrap_or((s, s, 1.0))),
                        lean: Director::lean(&[Reel { edit: &edit, t, cut: None }], &look, &m),
                        hit: edit.hit(t),
                        song: Some(playing),
                        hint: if flag("hint") { "Press Esc or click to close.  Space plays and pauses." } else { "" },
                    };
                    quads.extend(stage::draw(&mut text, &scene, words));
                    quads.extend(stage::hint(&mut text, &scene));
                } else {
                    quads.extend(words(&mut text));
                }
                if flag("light") {
                    run.step((1.0 / fps / open) as f32, &lsettings, 0.0, edit.hit(t));
                    let mut c = Canvas::new(&mut text, glam::vec2(w as f32, h as f32));
                    let all = [glam::Vec2::ZERO, c.size];
                    light::draw(&mut c, &lsettings, [&theme; 2], &run, all, 1.0);
                    quads.extend(c.finish().quads);
                }
                most = most.max(quads.len());
                gpu.upload(&mut text);
                gpu.prepare(&mut slot, (w as f32, h as f32), &quads);
                gpu.pipeline(format);
                gpu.wait();
                gpu.render(&view, format, &slot, clear);
                for (s, v) in sum.iter_mut().zip(read(&gpu, &target, w, h)) {
                    *s += v as u32;
                }
            }
            let px: Vec<u8> = sum.into_iter().map(|v| (v / sub as u32) as u8).collect();
            let name = out.join(format!("{}_{i:04}.png", if style == "edit" { "edit" } else { STYLES[s].id }));
            image::save_buffer(name, &px, w, h, image::ColorType::Rgba8).unwrap();
        }
        println!("{}: {frames} frames, {most} quads, {:.0} ms each", STYLES[s].id, started.elapsed().as_secs_f64() * 1000.0 / frames.max(1) as f64);
    }
}

fn read(gpu: &Gpu, tex: &wgpu::Texture, w: u32, h: u32) -> Vec<u8> {
    let row = (w * 4).next_multiple_of(256);
    let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: (row * h) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        tex.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buf,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) },
        },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    gpu.queue.submit([enc.finish()]);
    buf.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
    gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let data = buf.slice(..).get_mapped_range().unwrap();
    data.chunks(row as usize).flat_map(|r| r[..(w * 4) as usize].to_vec()).collect()
}
