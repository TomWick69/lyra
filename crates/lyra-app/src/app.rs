//! Everything that runs on the main thread: events in, frames out.

use crate::gfx::Gfx;
use crate::model::Model;
use crate::overlay::{areas, Overlay};
use crate::player::{self, Command, Event};
use crate::stage::{self, Scene};
use crate::tray::{spell, Act, Keys, Tray};
use crate::ui::{Page, Ui};
use crate::{model, system};
use lyra_core::settings::LightMotion;
use lyra_core::{demo, Song, Theme};
use lyra_engine::canvas::Canvas;
use lyra_engine::frame::Moment;
use lyra_engine::light::{self, Runner};
use lyra_engine::{styles, Director, Look, Quad, Text, STYLES};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::keyboard::{Key, NamedKey};
use winit::window::WindowId;

#[derive(Debug)]
pub enum Wake {
    /// Something arrived from another thread.
    Data,
    Act(Act),
}

#[derive(Clone, Debug, Default)]
pub struct Start {
    pub tray: bool,
    pub demo: bool,
    pub stage: bool,
    pub saver: bool,
    pub page: Option<Page>,
}

/// The full-screen scene while it is open.
struct Stage {
    since: Instant,
    closing: Option<Instant>,
    /// Where the pointer was, to tell a real move from a nudge of the desk.
    pointer: Option<(i32, i32)>,
}

const STAGE_IN: f32 = 0.7;
const STAGE_OUT: f32 = 0.35;

pub struct App {
    start: Start,
    proxy: EventLoopProxy<Wake>,
    model: Model,
    events: Receiver<Event>,
    pub commands: Sender<Command>,
    text: Text,
    gfx: Option<Gfx>,
    ui: Option<Ui>,
    overlays: Vec<Overlay>,
    tray: Option<Tray>,
    keys: Option<Keys>,
    keys_set: bool,
    stage: Option<Stage>,
    runner: Runner,
    /// How visible the lyrics and the light are; they fade, never blink.
    lyrics_in: f32,
    light_in: f32,
    toast: Option<(String, Instant)>,
    fullscreen: Option<(i32, i32)>,
    saver_running: bool,
    awake: bool,
    battery: bool,
    warmed: (u64, String, String),
    cover_id: u64,
    last: Instant,
    /// Pauses with the music, so a paused picture is still.
    wall: f64,
    checks: Instant,
    slow_checks: Instant,
    next: Instant,
    demo_song: Arc<Song>,
    synced: String,
    failed: Option<String>,
}

impl App {
    pub fn new(start: Start, proxy: EventLoopProxy<Wake>) -> App {
        let (tx, events) = channel();
        let wake = |p: &EventLoopProxy<Wake>| {
            let p = p.clone();
            move || drop(p.send_event(Wake::Data))
        };
        let model = Model::new(system::data_dir(), Arc::new(wake(&proxy)));
        let commands = player::start(tx, wake(&proxy), model.settings.follow_browsers);
        let now = Instant::now();
        App {
            start,
            model,
            events,
            commands,
            text: Text::new(),
            gfx: None,
            ui: None,
            overlays: Vec::new(),
            tray: None,
            keys: None,
            keys_set: false,
            stage: None,
            runner: Runner::default(),
            lyrics_in: 0.0,
            light_in: 0.0,
            toast: None,
            fullscreen: None,
            saver_running: false,
            awake: false,
            battery: system::on_battery(),
            warmed: Default::default(),
            cover_id: u64::MAX,
            last: now,
            wall: 0.0,
            checks: now,
            slow_checks: now,
            next: now,
            demo_song: Arc::new(Song::new(&demo::track(), &demo::lyrics())),
            synced: String::new(),
            failed: None,
            proxy,
        }
    }

    pub fn close(&mut self) {
        self.model.save_if_due(true);
        if self.awake {
            system::keep_awake(false);
        }
        if let Some(why) = &self.failed {
            system::message(why);
        }
    }

    fn open(&mut self, el: &ActiveEventLoop) -> Result<(), String> {
        let ui = Ui::window(el)?;
        let gfx = Gfx::new(&ui)?;
        self.model.gpu_name = gfx.name.clone();
        self.ui = Some(Ui::new(ui, &gfx, self.start.page.unwrap_or(Page::Now))?);
        self.gfx = Some(gfx);
        self.make_overlays(el);
        if !self.start.saver {
            let act = |p: &EventLoopProxy<Wake>| {
                let p = p.clone();
                move |a| drop(p.send_event(Wake::Act(a)))
            };
            self.tray = Tray::new(act(&self.proxy));
            self.keys = Some(Keys::new(act(&self.proxy)));
        }
        if self.start.demo {
            self.model.start_demo();
        }
        if self.start.stage || self.start.saver {
            self.open_stage();
        } else if !self.start.tray {
            self.show_window();
        }
        Ok(())
    }

    fn make_overlays(&mut self, el: &ActiveEventLoop) {
        let Some(gfx) = &self.gfx else { return };
        let list = areas(el);
        self.overlays.retain(|o| list.contains(&o.area));
        for a in &list {
            if !self.overlays.iter().any(|o| o.area == *a) {
                match Overlay::new(el, gfx, a.clone()) {
                    Ok(o) => {
                        if self.stage.is_some() {
                            o.solid(true);
                        }
                        self.overlays.push(o)
                    }
                    Err(e) => self.model.say(format!("A display cannot be drawn on: {e}")),
                }
            }
        }
        self.overlays.sort_by_key(|o| !o.area.main);
        self.model.displays = list
            .iter()
            .enumerate()
            .map(|(i, a)| model::Display {
                id: a.id.clone(),
                label: format!(
                    "Display {}{}, {} × {}",
                    i + 1,
                    if a.main && list.len() > 1 { " (main)" } else { "" },
                    a.size.0,
                    a.size.1
                ),
            })
            .collect();
    }

    fn show_window(&mut self) {
        if let Some(ui) = &mut self.ui {
            ui.show();
        }
    }

    fn open_stage(&mut self) {
        if self.stage.is_none() {
            self.stage = Some(Stage { since: Instant::now(), closing: None, pointer: system::pointer() });
            for o in &mut self.overlays {
                o.show(true);
                o.solid(true);
            }
            if let Some(o) = self.overlays.first() {
                system::focus(&o.window);
            }
        }
    }

    fn close_stage(&mut self) {
        if let Some(s) = &mut self.stage {
            if s.closing.is_none() && s.since.elapsed().as_secs_f32() > 0.4 {
                s.closing = Some(Instant::now());
            }
        }
    }

    /// Puts the overlays above everything, except Lyra's own window while it is used.
    fn stack(&self) {
        let under = self.ui.as_ref().and_then(|u| u.in_front()).filter(|_| self.stage.is_none());
        for o in self.overlays.iter().filter(|o| o.shown) {
            match under {
                Some(w) => system::tuck(&o.window, w),
                None => system::raise(&o.window),
            }
        }
    }

    fn act(&mut self, a: Act, el: &ActiveEventLoop) {
        let step = |m: &Model, by: usize| (styles::index(&m.settings.style) + by) % STYLES.len();
        match a {
            Act::Toggle => {
                self.model.settings.on ^= true;
                self.tell(if self.model.settings.on { "Lyra on" } else { "Lyra off" });
            }
            Act::Lyrics => {
                self.model.settings.lyrics ^= true;
                self.model.settings.on |= self.model.settings.lyrics;
            }
            Act::Light => {
                self.model.settings.light.on ^= true;
                self.model.settings.on |= self.model.settings.light.on;
                self.tell(if self.model.settings.light.on { "Edge light on" } else { "Edge light off" });
            }
            Act::Stage if self.stage.is_some() => self.close_stage(),
            Act::Stage => self.open_stage(),
            Act::NextStyle => return self.act(Act::Style(step(&self.model, 1)), el),
            Act::PreviousStyle => return self.act(Act::Style(step(&self.model, STYLES.len() - 1)), el),
            Act::Style(i) => {
                self.model.settings.style = STYLES[i].id.into();
                self.tell(STYLES[i].name);
            }
            Act::Later => self.nudge(0.1),
            Act::Earlier => self.nudge(-0.1),
            Act::Demo if self.model.demo => self.model.stop_demo(),
            Act::Demo => self.model.start_demo(),
            Act::Show => self.show_window(),
            Act::Quit => el.exit(),
        }
        self.model.touch();
        self.next = Instant::now();
    }

    fn nudge(&mut self, by: f64) {
        self.model.nudge(by);
        if let Some((words, _)) = self.model.notice.clone() {
            self.tell(&words);
        }
    }

    /// Says something on the desktop, for when the window is closed.
    fn tell(&mut self, words: &str) {
        self.toast = Some((words.to_string(), Instant::now()));
    }

    fn housekeeping(&mut self, el: &ActiveEventLoop, now: Instant) {
        self.model.save_if_due(false);
        if now >= self.checks {
            self.checks = now + Duration::from_millis(500);
            self.fullscreen = if self.model.settings.hide_in_fullscreen { system::fullscreen_at() } else { None };
            self.saver_running = !self.start.saver && system::saver_running();
        }
        if now >= self.slow_checks {
            self.slow_checks = now + Duration::from_secs(2);
            self.battery = system::on_battery();
            let list = areas(el);
            if list.len() != self.overlays.len() || !self.overlays.iter().all(|o| list.contains(&o.area)) {
                self.make_overlays(el);
            }
            for o in self.overlays.iter_mut().filter(|o| o.shown) {
                o.settle();
            }
            // Other programs can come up above us; go back on top.
            self.stack();
        }
        // Shortcuts are let go while a new one is being typed.
        let recording = self.ui.as_ref().is_some_and(|u| u.recording());
        let changed = self.ui.as_mut().is_some_and(|u| std::mem::take(&mut u.keys_changed));
        if let Some(k) = &mut self.keys {
            if recording && self.keys_set {
                k.set(None);
                self.keys_set = false;
            } else if !recording && (!self.keys_set || changed) {
                self.model.key_errors = k.set(Some(&self.model.settings));
                self.keys_set = true;
            }
        }
        if let Some(t) = &self.tray {
            let s = &self.model.settings;
            let tip = match (self.model.has_song(), s.on) {
                (true, true) => format!("Lyra\n{}, {}", self.model.track.title, self.model.track.artist),
                (_, true) => "Lyra".into(),
                (_, false) => "Lyra is off".to_string(),
            };
            let tip: String = tip.chars().take(120).collect();
            let state = format!("{}{}{}{}{tip}", s.on, s.lyrics, s.light.on, s.style);
            if state != self.synced {
                t.sync(s, &tip);
                self.synced = state;
            }
        }
        let awake = self.model.is_playing() && self.model.settings.on && self.model.settings.keep_awake
            || self.stage.is_some();
        if awake != self.awake {
            self.awake = awake;
            system::keep_awake(awake);
        }
    }

    /// Gets letters and the cover ready for the GPU.
    fn prepare(&mut self) {
        let Some(gfx) = &self.gfx else { return };
        let m = &self.model;
        let want = (m.song_id, m.settings.font.clone(), m.settings.style.clone());
        if want != self.warmed {
            let fonts: Vec<_> = [m.settings.font.as_str(), "sans"].iter().map(|f| self.text.font(f)).collect();
            self.text.warm(&m.song, &fonts);
            if self.warmed == Default::default() {
                self.text.warm(&self.demo_song, &fonts);
            }
            self.warmed = want;
        }
        self.text.warm_poll();
        if m.cover_id != self.cover_id {
            self.cover_id = m.cover_id;
            let side = lyra_engine::gpu::COVER;
            let mut e = gfx.engine.lock().unwrap();
            match &m.cover {
                Some(px) => e.gpu.set_cover(px, side),
                None if m.has_song() => e.gpu.set_cover(&[46, 40, 42, 255].repeat(4), 2),
                None => e.gpu.set_cover(&demo::cover(side as usize), side),
            }
        }
    }

    /// Draws whatever has changed, then says when to come back.
    fn frame(&mut self, el: &ActiveEventLoop) {
        let now = Instant::now();
        if self.gfx.is_none() {
            return;
        }
        self.housekeeping(el, now);
        if self.gfx.as_ref().is_some_and(|g| g.lost.load(std::sync::atomic::Ordering::Relaxed)) {
            // A driver update or a sleep can take the device away; build it all again.
            self.overlays.clear();
            self.ui = None;
            self.gfx = None;
            let hidden = Start { tray: true, demo: false, stage: false, ..self.start.clone() };
            let start = std::mem::replace(&mut self.start, hidden);
            let old = self.stage.take();
            self.cover_id = u64::MAX;
            self.warmed = Default::default();
            self.text = Text::new();
            self.tray = None;
            self.keys = None;
            self.keys_set = false;
            self.synced.clear();
            let opened = self.open(el);
            self.start = start;
            self.stage = old;
            if let Err(e) = opened {
                self.failed = Some(format!("The graphics device was lost: {e}"));
                el.exit();
            }
            return;
        }
        self.prepare();

        let dt = now.saturating_duration_since(self.last).as_secs_f32().min(0.1);
        self.last = now;
        let busy = self.draw_overlays(now, dt);
        self.now_ui(now);

        // When to look again.
        let mut next = now + Duration::from_secs(3600);
        if let Some(b) = busy {
            next = next.min(b);
        }
        if let Some(u) = self.ui.as_ref().and_then(|u| u.next) {
            next = next.min(u);
        }
        if self.model.unsaved() {
            next = next.min(now + Duration::from_millis(800));
        }
        if self.model.is_playing() || self.overlays.iter().any(|o| o.shown) {
            next = next.min(now + Duration::from_millis(500));
        }
        self.next = next;
        el.set_control_flow(if next <= Instant::now() { ControlFlow::Poll } else { ControlFlow::WaitUntil(next) });
        // Paint requests keep arriving while a menu is open or a window is dragged,
        // when Windows runs its own loop and ours stands still.
        if busy.is_some_and(|b| b <= now + Duration::from_millis(40)) {
            if let Some(o) = self.overlays.iter().find(|o| o.shown) {
                o.window.request_redraw();
            }
        }
    }

    /// Returns when the overlays next need drawing, if they are moving.
    fn draw_overlays(&mut self, now: Instant, dt: f32) -> Option<Instant> {
        let m = &self.model;
        let s = &m.settings;
        let playing = m.is_playing();

        // The stage fades in, and out, then gives the screen back.
        let mut stage_a = 0.0;
        let mut stage_age = 0.0;
        if let Some(st) = &self.stage {
            stage_age = now.saturating_duration_since(st.since).as_secs_f32();
            stage_a = (stage_age / STAGE_IN).min(1.0);
            if let Some(c) = st.closing {
                stage_a = (1.0 - now.saturating_duration_since(c).as_secs_f32() / STAGE_OUT).clamp(0.0, 1.0) * stage_a;
                if stage_a <= 0.0 {
                    self.stage = None;
                    for o in &self.overlays {
                        o.solid(false);
                    }
                    if self.model.settings.stage.lock_on_exit {
                        system::lock();
                    }
                    if self.start.saver {
                        self.failed = None;
                        let _ = self.proxy.send_event(Wake::Act(Act::Quit));
                    }
                    self.next = now;
                    return Some(now);
                }
            }
        }
        let staged = self.stage.is_some();
        let hidden = self.saver_running && !staged;

        let want_lyrics = (s.on && s.lyrics || staged) && m.has_song() && (playing || !s.hide_when_paused || staged);
        let want_light = (s.on || staged) && s.light.on && (playing || s.light.always || staged);
        let toward = |v: &mut f32, on: bool, secs: f32| {
            let to = if on { 1.0 } else { 0.0 };
            *v = if *v < to { (*v + dt / secs).min(to) } else { (*v - dt / secs).max(to) };
        };
        toward(&mut self.lyrics_in, want_lyrics && !hidden, 0.3);
        toward(&mut self.light_in, want_light && !hidden, 0.8);

        let style = &STYLES[styles::index(&s.style)];
        let listen = playing
            && !m.demo
            && (self.light_in > 0.0 && s.light.motion == LightMotion::MusicSync || self.lyrics_in > 0.0 && style.hears());
        m.beat.listen(listen);
        let beat = if m.demo { demo_beat(m.position(now)) } else if listen { m.beat.level() } else { 0.0 };
        if self.light_in > 0.0 {
            self.runner.step(dt, &s.light, beat);
        }
        if playing || staged {
            self.wall += dt as f64;
        }

        let theme: Theme = m.cover_theme(now);
        let look = Look::new(s, theme);
        let t = m.lyric_time(now) + 0.016;
        let clock = system::clock();
        let pointer = system::pointer();
        let toast = self.toast.as_ref().map(|(w, at)| (w.as_str(), now.saturating_duration_since(*at).as_secs_f32()));
        let toast = toast.filter(|(_, age)| *age < 1.7);
        let hint = if self.start.saver { "" } else { "Press Esc or click to close.  Space plays and pauses." };

        let gfx = self.gfx.as_ref().unwrap();
        let mut paced = false;
        let mut presented = false;
        let mut waiting = false;
        let mut restack = false;
        let mut hz: f64 = 60.0;
        let mut frames: Vec<(usize, Vec<Quad>)> = Vec::new();
        for (i, o) in self.overlays.iter_mut().enumerate() {
            let blocked = !staged && self.fullscreen == Some(o.area.at);
            let words = self.lyrics_in > 0.0 && !blocked && !s.hidden_displays.contains(&o.area.id);
            let lit = self.light_in > 0.0 && !blocked && !s.light_hidden_displays.contains(&o.area.id);
            let note = toast.filter(|_| i == 0 && !staged);
            if !(words || lit || staged || note.is_some()) {
                if o.shown {
                    if o.changed(&[]) {
                        o.present(gfx, Vec::new(), 0.0);
                    }
                    o.show(false);
                }
                continue;
            }
            restack |= !o.shown;
            o.show(true);
            let size = o.size();
            let scene = Scene {
                size,
                alpha: lyra_engine::ease::smooth(stage_a),
                settings: s,
                theme: look.theme,
                clock: &clock,
                hint: if i == 0 { hint } else { "" },
                age: stage_age,
                has_cover: m.cover.is_some(),
            };
            let mut quads = if staged { stage::behind(&mut self.text, &scene) } else { Vec::new() };
            if words {
                let local = pointer.map(|p| ((p.0 - o.area.at.0) as f32, (p.1 - o.area.at.1) as f32));
                let on = |p: &(f32, f32)| p.0 >= 0.0 && p.1 >= 0.0 && p.0 < size.0 && p.1 < size.1;
                let moment = Moment {
                    t,
                    wall: self.wall,
                    size,
                    beat,
                    pointer: local.filter(|p| !staged && on(p)),
                    clock: clock.0.clone(),
                };
                let a = lyra_engine::ease::smooth(self.lyrics_in) * if staged { scene.alpha } else { s.opacity };
                quads.extend(Director::draw(&mut self.text, &m.song, &look, &moment, a));
            }
            if lit {
                let mut c = Canvas::new(&mut self.text, glam::vec2(size.0, size.1));
                let inset = if staged { 0.0 } else { o.taskbar };
                let a = lyra_engine::ease::smooth(self.light_in) * if staged { scene.alpha } else { 1.0 };
                light::draw(&mut c, &s.light, &look.theme, &self.runner, inset, a);
                quads.extend(c.finish().quads);
            }
            if staged {
                quads.extend(stage::hint(&mut self.text, &scene));
            }
            if let Some((words, age)) = note {
                quads.extend(stage::toast(&mut self.text, size, words, age, &look.theme));
            }
            waiting = true;
            hz = if i == 0 { o.area.hz } else { hz.max(o.area.hz) };
            if o.changed(&quads) {
                frames.push((i, quads));
            }
        }
        if !frames.is_empty() {
            gfx.engine.lock().unwrap().gpu.upload(&mut self.text);
        }
        for (i, quads) in frames {
            let o = &mut self.overlays[i];
            // One window waits for its display; the rest keep up with it.
            o.set_paced(!paced);
            let shown = o.present(gfx, quads, (self.wall % 3600.0) as f32);
            paced |= shown;
            presented |= shown;
        }
        if toast.is_none() {
            self.toast = None;
        }
        if restack {
            self.stack();
        }
        if !waiting {
            return None;
        }
        let still = !playing
            && !staged
            && self.toast.is_none()
            && !(self.light_in > 0.0)
            && (self.lyrics_in == 0.0 || self.lyrics_in == 1.0);
        if still {
            return None;
        }
        let limit = match (s.fps, self.battery) {
            (0, true) => 60.0,
            (0, false) => f64::MAX,
            (n, true) => (n as f64).min(60.0),
            (n, false) => n as f64,
        };
        let fps = hz.min(limit);
        // The display sets the pace when it can; otherwise the clock does.
        if presented && limit >= hz - 1.0 {
            return Some(now);
        }
        Some(now + Duration::from_secs_f64(1.0 / fps))
    }

    fn now_ui(&mut self, now: Instant) {
        let (Some(ui), Some(gfx)) = (&mut self.ui, &self.gfx) else { return };
        if !ui.visible() || ui.next.is_none_or(|n| n > now + Duration::from_millis(2)) {
            return;
        }
        let paced = !self.overlays.iter().any(|o| o.shown);
        let acts = ui.frame(gfx, &mut self.model, &mut self.text, &self.demo_song, &self.commands, self.runner, paced);
        for a in acts {
            let _ = self.proxy.send_event(Wake::Act(a));
        }
    }
}

/// A made-up beat for the demo, which has no sound.
pub fn demo_beat(t: f64) -> f32 {
    let beat = (t * 96.0 / 60.0).fract() as f32;
    let strong = if ((t * 96.0 / 60.0) as i64) % 2 == 0 { 0.9 } else { 0.55 };
    strong * (-beat * 4.5).exp()
}

impl ApplicationHandler<Wake> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.gfx.is_none() {
            if let Err(e) = self.open(el) {
                self.failed = Some(format!("Lyra needs a graphics device, and could not use yours: {e}"));
                el.exit();
            }
        }
    }

    fn user_event(&mut self, el: &ActiveEventLoop, w: Wake) {
        match w {
            Wake::Act(a) => self.act(a, el),
            Wake::Data => {
                while let Ok(e) = self.events.try_recv() {
                    self.model.on_player(e);
                }
                self.model.on_replies();
            }
        }
        if let Some(u) = &mut self.ui {
            u.poke();
        }
        self.next = Instant::now();
    }

    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, e: WindowEvent) {
        if self.ui.as_ref().is_some_and(|u| u.id() == id) {
            if let WindowEvent::RedrawRequested = e {
                if let Some(u) = &mut self.ui {
                    u.poke();
                }
                return self.frame(el);
            }
            if let WindowEvent::CloseRequested = e {
                // The tray keeps it going; without one, closing is quitting.
                if self.tray.is_none() {
                    return el.exit();
                }
                if let Some(u) = &mut self.ui {
                    u.hide();
                }
                if !self.model.settings.told_tray {
                    self.model.settings.told_tray = true;
                    self.model.touch();
                    let keys = self.model.settings.hotkeys.get("toggle").map(|k| spell(k)).unwrap_or_default();
                    self.tell(&format!("Lyra is still running, by the clock. {keys} turns it off."));
                }
                return;
            }
            if let WindowEvent::DroppedFile(path) = &e {
                self.model.drop_file(path);
            }
            if let Some(u) = &mut self.ui {
                u.event(&e);
            }
            if let WindowEvent::Focused(_) = e {
                self.stack();
            }
            self.next = Instant::now();
            return;
        }
        let Some(i) = self.overlays.iter().position(|o| o.window.id() == id) else { return };
        match e {
            WindowEvent::RedrawRequested if Instant::now() >= self.next => self.frame(el),
            WindowEvent::Resized(s) => self.overlays[i].resize(s.width, s.height),
            WindowEvent::MouseInput { state: ElementState::Pressed, .. } | WindowEvent::Touch(_) => self.close_stage(),
            WindowEvent::MouseWheel { delta, .. } if self.stage.is_some() && !self.start.saver => {
                let y = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32,
                };
                if y != 0.0 {
                    self.act(if y > 0.0 { Act::PreviousStyle } else { Act::NextStyle }, el);
                    self.toast = None;
                }
            }
            WindowEvent::CursorMoved { .. } if self.start.saver => {
                // Desks shake; a real move is more than a few pixels.
                let from = self.stage.as_ref().and_then(|s| s.pointer);
                if let (Some(a), Some(b)) = (from, system::pointer()) {
                    if (a.0 - b.0).abs() + (a.1 - b.1).abs() > 12 {
                        self.close_stage();
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && !event.repeat => {
                if self.start.saver {
                    return self.close_stage();
                }
                match event.logical_key {
                    Key::Named(NamedKey::Escape) => self.close_stage(),
                    Key::Named(NamedKey::Space | NamedKey::MediaPlayPause) => {
                        let _ = self.commands.send(Command::PlayPause);
                    }
                    Key::Named(NamedKey::ArrowRight) => drop(self.commands.send(Command::Next)),
                    Key::Named(NamedKey::ArrowLeft) => drop(self.commands.send(Command::Previous)),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let now = Instant::now();
        if now >= self.next || self.ui.as_ref().and_then(|u| u.next).is_some_and(|n| n <= now) {
            self.frame(el);
        } else {
            el.set_control_flow(ControlFlow::WaitUntil(self.next));
        }
    }
}
