//! Lyra: animated lyrics over the Windows desktop, for whatever is playing.
#![cfg_attr(windows, windows_subsystem = "windows")]
// Away from Windows only the drawing can be worked on; the rest has no caller.
#![cfg_attr(not(windows), allow(dead_code))]

mod app;
mod audio;
mod gfx;
mod lyrics;
mod model;
mod overlay;
mod player;
mod system;
mod tray;
mod ui;

use app::{App, Start, Wake};
use tray::Act;
use winit::event_loop::EventLoop;

fn logo(png: &[u8]) -> Option<(Vec<u8>, u32)> {
    lyra_engine::gpu::decode(png).map(|(px, w, _)| (px, w))
}

const HELP: &str = concat!(
    "Lyra ",
    env!("CARGO_PKG_VERSION"),
    " shows animated lyrics for what is playing.

  Lyra                      open the window
  Lyra --tray               start in the tray
  Lyra --demo               play the built-in demo
  Lyra --stage              open the full-screen stage
  Lyra --page <name>        open on now, styles, look, light, stage or settings
  Lyra --probe <artist> <title> [seconds]
                            look lyrics up and print what was found
  Lyra /s                   run as a screen saver"
);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |f: &str| args.iter().any(|a| a.eq_ignore_ascii_case(f));
    let after = |f: &str| args.iter().position(|a| a == f).and_then(|i| args.get(i + 1)).cloned();

    if has("--help") || has("-h") || has("/?") {
        return system::message(HELP);
    }
    if let Some(i) = args.iter().position(|a| a == "--probe") {
        std::process::exit(probe(&args[i + 1..]));
    }
    // Windows asks a screen saver to draw a thumbnail in its settings; ours stays black.
    if args.first().is_some_and(|a| a.to_lowercase().starts_with("/p")) {
        return;
    }
    let mut start = Start {
        tray: has("--tray"),
        demo: has("--demo"),
        stage: has("--stage"),
        saver: args.first().is_some_and(|a| a.to_lowercase().starts_with("/s")),
        page: after("--page").and_then(|p| ui::Page::from_name(&p)),
    };
    // "/c", or the .scr opened by hand, asks for the screen saver's settings.
    let scr = std::env::current_exe().is_ok_and(|e| e.extension().is_some_and(|x| x.eq_ignore_ascii_case("scr")));
    if !start.saver && (scr || args.first().is_some_and(|a| a.to_lowercase().starts_with("/c"))) {
        start.page = Some(ui::Page::Stage);
    }

    let events = match EventLoop::<Wake>::with_user_event().build() {
        Ok(e) => e,
        Err(e) => return system::message(&format!("Lyra could not start: {e}")),
    };
    let proxy = events.create_proxy();
    if !start.saver {
        let [show, leave] = [Act::Show, Act::Quit].map(|act| {
            let proxy = proxy.clone();
            move || drop(proxy.send_event(Wake::Act(act)))
        });
        if !system::first_instance(show, leave) {
            return;
        }
    }
    let mut app = App::new(start, proxy);
    if let Err(e) = events.run_app(&mut app) {
        system::message(&format!("Lyra stopped: {e}"));
    }
    app.close();
}

fn probe(args: &[String]) -> i32 {
    let track = lyra_core::Track {
        artist: args.first().cloned().unwrap_or_default(),
        title: args.get(1).cloned().unwrap_or_default(),
        album: String::new(),
        duration: args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0.0),
    };
    if track.title.is_empty() {
        println!("usage: --probe <artist> <title> [seconds]");
        return 2;
    }
    match lyrics::search(&track, true) {
        Err(e) => {
            println!("could not look: {e}");
            1
        }
        Ok(list) => {
            println!("{} results", list.len());
            for f in list.iter().take(8) {
                let l = &f.lyrics;
                println!(
                    "{:.2}  {:?}  {}  {} by {} ({:.0} s), {} lines",
                    f.score, l.sync, l.source, f.track.title, f.track.artist, f.track.duration, l.lines.len()
                );
            }
            list.is_empty() as i32
        }
    }
}
