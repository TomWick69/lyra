//! Lyra's own window.

mod kit;
mod light;
mod look;
mod now;
mod settings;
mod stage;
mod styles;

use crate::gfx::{Engine, Gfx, Target};
use crate::model::Model;
use crate::player::Command;
use crate::system;
use crate::tray::{spell, Act};
use egui::{pos2, vec2, Color32, FontData, FontDefinitions, FontFamily, FontId, Rect, Sense, Ui as Eui};
use kit::*;
use lyra_core::settings::{Backdrop, Taskbar, Within};
use lyra_core::{Rgb, Song, Theme, Vibe};
use lyra_engine::canvas::Canvas;
use lyra_engine::edit::{self, Brief};
use lyra_engine::frame::{Moment, Reel, Scenery};
use lyra_engine::light::Runner;
use lyra_engine::{Director, Edit, Look, Quad, Text};
use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::window::{Icon, Window, WindowId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Now,
    Styles,
    Look,
    Light,
    Stage,
    Settings,
}

impl Page {
    const ALL: [(Page, &'static str, &'static str, &'static str); 6] = [
        (Page::Now, "now", "Now playing", "music-notes"),
        (Page::Styles, "styles", "Styles", "squares-four"),
        (Page::Look, "look", "Look", "palette"),
        (Page::Light, "light", "Edge light", "sparkle"),
        (Page::Stage, "stage", "Stage", "monitor-play"),
        (Page::Settings, "settings", "Settings", "gear-six"),
    ];

    pub fn from_name(n: &str) -> Option<Page> {
        Page::ALL.iter().find(|p| p.1 == n).map(|p| p.0)
    }
}

/// What the pages remember between frames.
pub struct Memory {
    pub page: Page,
    /// The cover fills the page.
    pub big_cover: bool,
    /// Lyrics play inside the window too.
    pub words_here: bool,
    pub searching: bool,
    /// The shortcut being typed.
    pub recording: Option<&'static str>,
    pub keys_changed: bool,
    pub fonts: Option<Vec<String>>,
    pub font_filter: String,
    /// Where the seek bar is held while it is dragged.
    pub seeking: Option<f64>,
    pub seek_sent: Option<(f64, Instant)>,
    pub saver_on: Option<bool>,
    /// The demo song's edit, and the settings it was made with.
    demo_edit: Option<((String, Within, Vec<String>), Arc<Edit>)>,
}

pub struct Ui {
    window: Arc<Window>,
    target: Target,
    ctx: egui::Context,
    state: egui_winit::State,
    renderer: egui_wgpu::Renderer,
    icons: Icons,
    memory: Memory,
    scripts: Vec<usize>,
    visible: bool,
    focused: bool,
    /// When it next needs drawing.
    pub next: Option<Instant>,
    pub keys_changed: bool,
    began: Instant,
}

/// Everything a page can see and touch.
pub struct Cx<'a> {
    pub model: &'a mut Model,
    pub text: &'a mut Text,
    pub demo: &'a Arc<Song>,
    pub commands: &'a Sender<Command>,
    pub acts: Vec<Act>,
    pub icons: &'a mut Icons,
    pub mem: &'a mut Memory,
    pub skin: Skin,
    pub runner: Runner,
    pub now: Instant,
    pub wall: f64,
    engine: Arc<Mutex<Engine>>,
    format: wgpu::TextureFormat,
    slots: usize,
}

const FALLBACKS: [(&[(u32, u32)], &[&str]); 7] = [
    // Kana first: Japanese titles also use the Chinese range.
    (&[(0x3040, 0x30ff)], &["YuGothM.ttc", "meiryo.ttc", "msgothic.ttc"]),
    (&[(0xac00, 0xd7af), (0x1100, 0x11ff)], &["malgun.ttf"]),
    (&[(0x4e00, 0x9fff), (0x3400, 0x4dbf)], &["msyh.ttc", "simsun.ttc", "YuGothM.ttc"]),
    (&[(0x0900, 0x0dff)], &["Nirmala.ttc", "Nirmala.ttf", "NirmalaS.ttf"]),
    (&[(0x0590, 0x077f)], &["segoeui.ttf"]),
    (&[(0x0e00, 0x0e7f)], &["LeelawUI.ttf", "tahoma.ttf"]),
    (&[(0x1f000, 0x1faff), (0x2600, 0x27bf)], &["seguisym.ttf"]),
];

impl Ui {
    pub fn window(el: &ActiveEventLoop) -> Result<Arc<Window>, String> {
        let icon = crate::logo(include_bytes!("../../../../assets/logo/lyra.png"))
            .and_then(|(px, side)| Icon::from_rgba(px, side, side).ok());
        #[allow(unused_mut)]
        let mut attrs = Window::default_attributes()
            .with_title("Lyra")
            .with_visible(false)
            .with_inner_size(LogicalSize::new(1080.0, 720.0))
            .with_min_inner_size(LogicalSize::new(860.0, 600.0))
            .with_window_icon(icon);
        #[cfg(windows)]
        {
            use winit::platform::windows::WindowAttributesExtWindows;
            attrs = attrs.with_class_name("LyraWindow");
        }
        let w = Arc::new(el.create_window(attrs).map_err(|e| e.to_string())?);
        system::dark_title(&w);
        Ok(w)
    }

    pub fn new(window: Arc<Window>, gfx: &Gfx, page: Page) -> Result<Ui, String> {
        let target = gfx.target(window.clone(), false, false)?;
        let ctx = egui::Context::default();
        style(&ctx);
        ctx.set_fonts(fonts(&[]));
        let state = egui_winit::State::new(
            ctx.clone(),
            egui::ViewportId::ROOT,
            &*window,
            Some(window.scale_factor() as f32),
            None,
            Some(gfx.device.limits().max_texture_dimension_2d as usize),
        );
        let options = egui_wgpu::RendererOptions { dithering: false, ..Default::default() };
        let renderer = egui_wgpu::Renderer::new(&gfx.device, target.config.format, options);
        Ok(Ui {
            window,
            target,
            ctx,
            state,
            renderer,
            icons: Icons::default(),
            memory: Memory {
                page,
                big_cover: false,
                words_here: false,
                searching: false,
                recording: None,
                keys_changed: false,
                fonts: None,
                font_filter: String::new(),
                seeking: None,
                seek_sent: None,
                saver_on: None,
                demo_edit: None,
            },
            scripts: Vec::new(),
            visible: false,
            focused: false,
            next: None,
            keys_changed: false,
            began: Instant::now(),
        })
    }

    pub fn id(&self) -> WindowId {
        self.window.id()
    }
    pub fn visible(&self) -> bool {
        self.visible
    }
    pub fn page(&self) -> Page {
        self.memory.page
    }
    /// In use: the overlay goes under it, so the lyrics do not cover the controls.
    pub fn in_front(&self) -> Option<&Window> {
        (self.visible && self.focused).then_some(&*self.window)
    }
    pub fn handle(&self) -> &Window {
        &self.window
    }
    pub fn recording(&self) -> bool {
        self.visible && self.memory.recording.is_some()
    }

    pub fn show(&mut self) {
        self.visible = true;
        self.window.set_visible(true);
        self.window.set_minimized(false);
        self.window.focus_window();
        self.poke();
    }

    pub fn hide(&mut self) {
        self.visible = false;
        self.focused = false;
        self.memory.recording = None;
        self.window.set_visible(false);
        self.next = None;
    }

    /// Something changed: draw soon.
    pub fn poke(&mut self) {
        if self.visible {
            self.next = Some(Instant::now());
        }
    }

    pub fn event(&mut self, e: &WindowEvent) {
        match e {
            WindowEvent::Focused(on) => self.focused = *on,
            WindowEvent::Resized(s) => self.target.resize(s.width, s.height),
            WindowEvent::DroppedFile(p) => self.memory.page = if crate::model::is_picture(p) { Page::Stage } else { Page::Now },
            _ => {}
        }
        if self.state.on_window_event(&self.window, e).repaint {
            self.poke();
        }
    }

    /// Titles in other scripts need fonts Lyra does not carry; Windows has them.
    fn scripts(&mut self, model: &Model) {
        if !cfg!(windows) {
            return;
        }
        let mut seen = format!("{}{}{}", model.track.title, model.track.artist, model.search.title);
        for f in &model.search.results {
            seen.push_str(&f.track.title);
            seen.push_str(&f.track.artist);
        }
        let mut added = false;
        for (i, (ranges, _)) in FALLBACKS.iter().enumerate() {
            if !self.scripts.contains(&i)
                && seen.chars().any(|c| ranges.iter().any(|r| (r.0..=r.1).contains(&(c as u32))))
            {
                self.scripts.push(i);
                added = true;
            }
        }
        if added {
            self.scripts.sort();
            self.ctx.set_fonts(fonts(&self.scripts));
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn frame(
        &mut self,
        gfx: &Gfx,
        model: &mut Model,
        text: &mut Text,
        demo: &Arc<Song>,
        commands: &Sender<Command>,
        runner: Runner,
        paced: bool,
    ) -> Vec<Act> {
        self.next = None;
        if self.window.is_minimized() == Some(true) {
            return Vec::new();
        }
        self.scripts(model);
        let raw = self.state.take_egui_input(&self.window);
        let now = Instant::now();
        let ctx = self.ctx.clone();
        let mut acts = Vec::new();
        let theme = if model.settings.match_cover || !model.settings.on {
            model.cover_theme(now)
        } else {
            Theme::from_colors(model.settings.lyric, model.settings.highlight, model.settings.secondary)
        };
        let skin = Skin::new(&theme);
        skin.apply(&ctx);
        let (icons, mem) = (&mut self.icons, &mut self.memory);
        let format = self.target.config.format;
        let wall = now.saturating_duration_since(self.began).as_secs_f64();
        let out = ctx.run_ui(raw, |ui| {
            let mut cx = Cx {
                model,
                text,
                demo,
                commands,
                acts: Vec::new(),
                icons,
                mem,
                skin,
                runner,
                now,
                wall,
                engine: gfx.engine.clone(),
                format,
                slots: 0,
            };
            shell(ui, &mut cx);
            acts.extend(cx.acts);
        });
        self.keys_changed |= std::mem::take(&mut self.memory.keys_changed);

        self.state.handle_platform_output(&self.window, out.platform_output);
        let delay = out.viewport_output.get(&egui::ViewportId::ROOT).map_or(Duration::MAX, |v| v.repaint_delay);
        // Sixty a second is plenty in here; the overlay is what must be smooth.
        self.next = now.checked_add(delay.max(Duration::from_micros(16_000))).filter(|_| delay < Duration::from_secs(600));

        let (device, queue) = (&gfx.device, &gfx.queue);
        // egui sends each picture once, so take it in even if this frame is not shown.
        let mut pictures = out.textures_delta;
        for (id, all) in &pictures.set {
            for delta in all {
                self.renderer.update_texture(device, queue, *id, delta);
            }
        }
        let gone: Vec<_> = pictures.free.iter().copied().collect();
        pictures.clear();

        self.target.set_paced(paced);
        let Some(frame) = self.target.frame(&gfx.device) else {
            self.next = Some(now + Duration::from_millis(60));
            return acts;
        };
        let jobs = ctx.tessellate(out.shapes, out.pixels_per_point);
        gfx.engine.lock().unwrap().gpu.upload(text);
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [self.target.config.width, self.target.config.height],
            pixels_per_point: out.pixels_per_point,
        };
        let mut enc = device.create_command_encoder(&Default::default());
        let more = self.renderer.update_buffers(device, queue, &mut enc, &jobs, &screen);
        let view = frame.texture.create_view(&Default::default());
        {
            let pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            });
            self.renderer.render(&mut pass.forget_lifetime(), &jobs, &screen);
        }
        queue.submit(more.into_iter().chain([enc.finish()]));
        self.window.pre_present_notify();
        queue.present(frame);
        for id in &gone {
            self.renderer.free_texture(id);
        }
        acts
    }
}

fn fonts(scripts: &[usize]) -> FontDefinitions {
    let mut f = FontDefinitions::empty();
    let mut add = |name: &str, data: &'static [u8]| {
        f.font_data.insert(name.into(), Arc::new(FontData::from_static(data)));
    };
    add("text", include_bytes!("../../../../assets/fonts/Inter-Medium.otf"));
    for (id, _, data) in lyra_engine::text::FACES {
        add(id, data);
    }
    let mut extra: Vec<String> = Vec::new();
    let dir = std::env::var_os("WINDIR").map(|w| std::path::PathBuf::from(w).join("Fonts"));
    for &i in scripts {
        if let Some(data) = dir.as_ref().and_then(|d| FALLBACKS[i].1.iter().find_map(|n| std::fs::read(d.join(n)).ok())) {
            let name = format!("extra-{i}");
            f.font_data.insert(name.clone(), Arc::new(FontData::from_owned(data)));
            extra.push(name);
        }
    }
    let with = |first: &str| -> Vec<String> { [first, "text"].iter().map(|s| s.to_string()).chain(extra.clone()).collect() };
    f.families.insert(FontFamily::Proportional, with("text"));
    f.families.insert(FontFamily::Monospace, with("mono"));
    f.families.insert(FontFamily::Name("bold".into()), with("sans"));
    for (id, _, _) in lyra_engine::text::FACES {
        f.families.insert(FontFamily::Name(id.into()), with(id));
    }
    f
}

/// The frame around every page: names on the left, the page on the right.
fn shell(ui: &mut Eui, cx: &mut Cx) {
    let all = ui.max_rect();
    ui.painter().rect_filled(all, 0.0, BG);
    let side = Rect::from_min_size(all.min, vec2(212.0, all.height()));
    let body = Rect::from_min_max(pos2(side.right(), all.top()), all.max);
    let mut left = ui.new_child(egui::UiBuilder::new().max_rect(side).id_salt("side"));
    sidebar(&mut left, cx);
    let mut page = ui.new_child(egui::UiBuilder::new().max_rect(body).id_salt(("page", cx.mem.page as u8)));
    page.set_clip_rect(body);
    match cx.mem.page {
        Page::Now => now::page(&mut page, cx),
        Page::Styles => styles::page(&mut page, cx),
        Page::Look => look::page(&mut page, cx),
        Page::Light => light::page(&mut page, cx),
        Page::Stage => stage::page(&mut page, cx),
        Page::Settings => settings::page(&mut page, cx),
    }
    if cx.mem.searching {
        now::search(ui, cx);
    }
    notice(ui, cx, body);
}

fn sidebar(ui: &mut Eui, cx: &mut Cx) {
    let r = ui.max_rect();
    ui.painter().rect_filled(r, 0.0, SIDE);
    // Name and mark.
    let y = r.top() + 38.0;
    let p = ui.painter();
    for (dy, w, h, a) in [(-7.5, 13.0, 4.0, 0.45), (0.0, 20.0, 6.0, 1.0), (7.5, 10.0, 4.0, 0.45)] {
        let bar = Rect::from_min_size(pos2(r.left() + 26.0, y + dy - h / 2.0), vec2(w, h));
        p.rect_filled(bar, h / 2.0, cx.skin.accent.gamma_multiply(a));
    }
    let name = p.text(pos2(r.left() + 56.0, y), egui::Align2::LEFT_CENTER, "Lyra", bold(20.0), TEXT);
    p.text(pos2(name.right() + 7.0, y + 2.5), egui::Align2::LEFT_CENTER, system::VERSION, plain(12.0), DIM);

    let mut top = r.top() + 78.0;
    for (page, _, name, icon) in Page::ALL {
        let row = Rect::from_min_size(pos2(r.left() + 14.0, top), vec2(r.width() - 28.0, 40.0));
        let resp = ui.interact(row, ui.scope_id().with(name), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, cx.mem.page == page, name));
        let here = cx.mem.page == page;
        let lit = ui.ctx().animate_bool(resp.id.with("lit"), here);
        let over = ui.ctx().animate_bool(resp.id.with("over"), resp.hovered() || resp.has_focus());
        ui.painter().rect_filled(row, 10.0, Color32::WHITE.gamma_multiply(0.075 * lit + 0.035 * over * (1.0 - lit)));
        let ink = DIM.lerp_to_gamma(TEXT, lit.max(over * 0.6));
        let tint = ink.lerp_to_gamma(cx.skin.accent, lit);
        cx.icons.paint(ui, icon, pos2(row.left() + 22.0, row.center().y), 18.0, tint);
        ui.painter().text(pos2(row.left() + 44.0, row.center().y), egui::Align2::LEFT_CENTER, name, plain(14.0), ink);
        if resp.clicked() {
            cx.mem.page = page;
        }
        top += 44.0;
    }

    // The switch for everything.
    let on = cx.model.settings.on;
    let card = Rect::from_min_max(pos2(r.left() + 14.0, r.bottom() - 82.0), pos2(r.right() - 14.0, r.bottom() - 14.0));
    let resp = ui.interact(card, ui.scope_id().with("power"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, "Lyra"));
    let lit = ui.ctx().animate_bool(resp.id.with("lit"), on);
    let fill = PANEL.lerp_to_gamma(cx.skin.wash, lit);
    ui.painter().rect_filled(card, 14.0, if resp.hovered() || resp.has_focus() { fill.lerp_to_gamma(Color32::WHITE, 0.04) } else { fill });
    let keys = cx.model.settings.hotkeys.get("toggle").filter(|k| !k.is_empty()).map(|k| spell(k)).unwrap_or_default();
    let mid = card.center().y;
    ui.painter().text(
        pos2(card.left() + 16.0, if keys.is_empty() { mid } else { mid - 9.0 }),
        egui::Align2::LEFT_CENTER,
        if on { "Lyra is on" } else { "Lyra is off" },
        bold(15.0),
        TEXT,
    );
    ui.painter().text(pos2(card.left() + 16.0, mid + 10.0), egui::Align2::LEFT_CENTER, keys, plain(11.5), DIM);
    paint_switch(ui, Rect::from_center_size(pos2(card.right() - 34.0, mid), vec2(40.0, 23.0)), lit, &cx.skin);
    if resp.clicked() {
        cx.acts.push(Act::Toggle);
    }
}

/// A line at the bottom that says what just happened.
fn notice(ui: &mut Eui, cx: &mut Cx, body: Rect) {
    let Some((words, at)) = cx.model.notice.clone() else { return };
    let age = cx.now.saturating_duration_since(at).as_secs_f32();
    let stay = 2.0 + words.len() as f32 * 0.04;
    if age > stay + 0.3 {
        cx.model.notice = None;
        return;
    }
    let a = (age / 0.15).min(1.0) * ((stay + 0.3 - age) / 0.3).clamp(0.0, 1.0);
    let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("notice")));
    let g = p.layout(words, plain(13.5), TEXT, body.width() - 120.0);
    let at = pos2(body.center().x, body.top() + 34.0 + (a - 1.0) * 8.0);
    let r = Rect::from_center_size(at, g.size() + vec2(36.0, 20.0));
    p.rect(r, r.height() / 2.0, RAISED.gamma_multiply(a), egui::Stroke::new(1.0, LINE.gamma_multiply(a)), egui::StrokeKind::Inside);
    p.galley_with_override_text_color(r.center() - g.size() / 2.0, g, TEXT.gamma_multiply(a));
    ui.ctx().request_repaint();
}

/// Pictures drawn by the engine, placed in the window by egui.
struct Scene {
    engine: Arc<Mutex<Engine>>,
    slot: usize,
    size: (f32, f32),
    quads: Vec<Quad>,
    format: wgpu::TextureFormat,
}

impl egui_wgpu::CallbackTrait for Scene {
    fn prepare(
        &self,
        _: &wgpu::Device,
        _: &wgpu::Queue,
        _: &egui_wgpu::ScreenDescriptor,
        _: &mut wgpu::CommandEncoder,
        _: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let e = &mut *self.engine.lock().unwrap();
        while e.slots.len() <= self.slot {
            e.slots.push(Default::default());
        }
        e.gpu.pipeline(self.format);
        e.gpu.wait();
        e.gpu.prepare(&mut e.slots[self.slot], self.size, &self.quads);
        Vec::new()
    }

    fn paint(
        &self,
        info: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        _: &egui_wgpu::CallbackResources,
    ) {
        let (v, p) = (info.viewport, info.pixels_per_point);
        let e = self.engine.lock().unwrap();
        pass.set_viewport(v.left() * p, v.top() * p, self.size.0, self.size.1, 0.0, 1.0);
        e.gpu.draw(&e.slots[self.slot], self.format, pass);
    }
}

/// What to show in a small picture of the screen.
pub struct Preview {
    pub look: Look,
    pub words: bool,
    /// With other styles within the song, if that is set, and not only the one in `look`.
    pub edit: bool,
    pub light: bool,
    pub behind: Backing,
}

pub enum Backing {
    /// A desktop in the cover's colours, this bright, with a taskbar when there is light to see by it.
    Desktop(f32),
    /// The stage, the way it is set.
    Stage,
}

impl Cx<'_> {
    /// Marks the settings as changed when `yes`.
    pub fn saved(&mut self, yes: bool) {
        if yes {
            self.model.touch();
        }
    }

    pub fn send(&self, c: Command) {
        let _ = self.commands.send(c);
    }

    pub fn can_seek(&self) -> bool {
        self.model.duration() > 1.0 && (self.model.demo || self.model.playing.as_ref().is_some_and(|p| p.can_seek))
    }

    /// Goes to another place in the song.
    pub fn seek(&mut self, to: f64) {
        if self.model.demo {
            self.model.seek_demo(to);
        } else {
            self.send(Command::Seek(to));
            self.mem.seek_sent = Some((to, self.now));
        }
    }

    pub fn look(&self) -> Look {
        Look::new(&self.model.settings, self.model.cover_theme(self.now))
    }

    /// Runs `draw` with the size in pixels and puts the result at `rect`.
    pub fn scene(&mut self, ui: &Eui, rect: Rect, draw: impl FnOnce(&mut Text, glam::Vec2) -> Vec<Quad>) {
        if !ui.is_rect_visible(rect) || rect.width() < 4.0 || rect.height() < 4.0 {
            return;
        }
        let ppp = ui.ctx().pixels_per_point();
        let size = glam::vec2((rect.width() * ppp).round(), (rect.height() * ppp).round());
        let quads = draw(self.text, size);
        let scene = Scene {
            engine: self.engine.clone(),
            slot: self.slots,
            size: (size.x, size.y),
            quads,
            format: self.format,
        };
        self.slots += 1;
        let clip = ui.clip_rect().intersect(rect);
        ui.painter().with_clip_rect(clip).add(egui_wgpu::Callback::new_paint_callback(rect, scene));
    }

    /// The demo song, cut the way any song would be with these settings.
    fn demo_edit(&mut self) -> Arc<Edit> {
        let s = &self.model.settings;
        let key = (s.style.clone(), s.within.clone(), s.chain.styles.clone());
        if let Some((_, e)) = self.mem.demo_edit.as_ref().filter(|(k, _)| *k == key) {
            return e.clone();
        }
        let vibe = Vibe::of(self.demo, Some(&lyra_core::demo::facts()));
        let list = edit::numbers(&s.chain.styles);
        let home = lyra_engine::styles::index(&s.style);
        let made = Arc::new(Edit::plan(&Brief { song: self.demo, vibe: &vibe, within: &s.within, home, list: &list, seed: 1 }, None, false));
        self.mem.demo_edit = Some((key, made.clone()));
        made
    }

    /// The demo song's time in previews: skips its quiet opening.
    pub fn demo_time(&self) -> f64 {
        4.0 + self.wall % 38.0
    }

    /// A live, small version of what the screen will look like.
    pub fn preview(&mut self, ui: &Eui, rect: Rect, radius: f32, v: Preview) {
        let staged = matches!(v.behind, Backing::Stage);
        // The stage is shown with the song that is on, everything else with the demo.
        let real = staged && !self.model.demo && self.model.is_playing() && !self.model.song.words.is_empty();
        let edit = v.edit.then(|| if real { self.model.edit.clone() } else { self.demo_edit() });
        let m = &*self.model;
        let cover = m.cover_theme(self.now);
        let (song, t) = if real { (m.song.clone(), m.lyric_time(self.now) + 0.016) } else { (self.demo.clone(), self.demo_time()) };
        let wall = self.wall;
        let settings = m.settings.clone();
        let light = &settings.light;
        let beat = if real { m.beat.level() } else { crate::app::demo_beat(t) };
        let time = system::now();
        let hit = edit.as_ref().map_or(0.0, |e| e.hit(t));
        // Without music the real light stands still, so the preview runs its own.
        let mut run = self.runner;
        if v.light && !m.is_playing() {
            let turns = (light.speed * 2.0).powi(2).clamp(0.05, 4.0) / 2.2;
            run.phase = (wall as f32 * turns).fract();
            run.time = (wall % 3600.0) as f32;
            run.level = lyra_engine::light::swell(light, beat, hit);
        }
        let demo = lyra_core::demo::track();
        let (track, done) = if real { (m.track.clone(), m.position(self.now) / m.duration().max(1.0)) } else { (demo, t / lyra_core::demo::LENGTH) };
        let age = if real { 60.0 } else { (t - 2.5) as f32 };
        let playing = lyra_engine::stage::Playing {
            here: 1.0,
            title: &track.title,
            artist: &track.artist,
            before: ("", ""),
            age,
            cover: (!real || m.cover.is_some()) as u8 as f32,
            progress: Some(done as f32),
            paused: 0.0,
        };
        let art = if settings.stage.backdrop == Backdrop::Picture { m.has_picture as u8 as f32 } else { 1.0 };
        let styles = edit.as_ref().and_then(|e| e.change(t)).unwrap_or((v.look.style, v.look.style, 1.0));
        let hover = ui.ctx().pointer_hover_pos().filter(|p| rect.contains(*p));
        let ppp = ui.ctx().pixels_per_point();
        self.scene(ui, rect, |text, size| {
            let moment = Moment {
                t,
                wall,
                size: size.into(),
                beat,
                pointer: hover.filter(|_| !staged).map(|p| ((p.x - rect.left()) * ppp, (p.y - rect.top()) * ppp)),
                time: Some(time),
                floor: 0.0,
            };
            let reel = edit.as_ref().map(|edit| [Reel { edit, t, cut: None }]);
            let words = |text: &mut Text| match &reel {
                _ if !v.words => Vec::new(),
                Some(reel) => Director::film(text, reel, &v.look, &moment, 1.0),
                None => Director::draw(text, &song, &v.look, &moment, 1.0),
            };
            let mut quads = match v.behind {
                Backing::Stage => lyra_engine::stage::draw(text, &lyra_engine::stage::Scene {
                    size: size.into(),
                    alpha: 1.0,
                    settings: &settings,
                    theme: v.look.theme,
                    time,
                    wall,
                    age,
                    art,
                    layout: lyra_engine::stage::Layout::between(styles),
                    lean: reel.as_ref().map_or(Default::default(), |r| Director::lean(r, &v.look, &moment)),
                    hit,
                    song: Some(playing),
                    hint: "",
                }, words),
                Backing::Desktop(level) => {
                    let mut c = Canvas::new(text, size);
                    Scenery::colours(level, wall).draw(&mut c);
                    let mut quads = c.finish().quads;
                    quads.extend(words(text));
                    quads
                }
            };
            if v.light {
                let bar = if staged { None } else { Some(light.taskbar) };
                let mut c = Canvas::new(text, size);
                if bar == Some(Taskbar::Over) {
                    taskbar(&mut c);
                }
                let free = size - glam::vec2(0.0, if bar == Some(Taskbar::Beside) { taskbar_height(size) } else { 0.0 });
                lyra_engine::light::draw(&mut c, light, [&cover, &v.look.theme], &run, [glam::Vec2::ZERO, free], 1.0);
                if matches!(bar, Some(Taskbar::Behind | Taskbar::Beside)) {
                    taskbar(&mut c);
                }
                quads.extend(c.finish().quads);
            }
            quads
        });
        round_corners(ui, rect, radius, BG);
        ui.ctx().request_repaint();
    }
}

/// A little larger than life, or nobody would know it.
fn taskbar_height(size: glam::Vec2) -> f32 {
    size.y * 0.062
}

/// Something that is clearly a taskbar.
fn taskbar(c: &mut Canvas) {
    use lyra_engine::canvas::RectLook;
    let (size, h) = (c.size, taskbar_height(c.size));
    let mid = glam::vec2(size.x * 0.5, size.y - h * 0.5);
    // Not quite solid: Windows lets a little of what is behind shine through.
    c.rect(mid, glam::vec2(size.x * 0.5 + 2.0, h * 0.5), RectLook::fill(Rgb(0.13, 0.12, 0.13).a(0.9)));
    let icon = h * 0.26;
    for i in -3..=3 {
        let grey = if i == -3 { 0.62 } else { 0.36 };
        let at = mid + glam::vec2(i as f32 * icon * 3.3, 0.0);
        c.rect(at, glam::Vec2::splat(icon), RectLook::fill(Rgb(grey, grey, grey).a(1.0)).radius(icon * 0.4));
    }
}

pub fn plain(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

/// Icons as textures, one per size.
#[derive(Default)]
pub struct Icons {
    made: HashMap<(&'static str, u32), egui::TextureHandle>,
}

impl Icons {
    pub fn paint(&mut self, ui: &Eui, name: &'static str, center: egui::Pos2, size: f32, tint: Color32) {
        // These four are only lines; the icon set draws them inside boxes.
        let h = size * 0.36;
        let line = |a: (f32, f32), b: (f32, f32)| {
            let s = egui::Stroke::new((size * 0.13).max(1.5), tint);
            ui.painter().line_segment([center + vec2(a.0, a.1) * h, center + vec2(b.0, b.1) * h], s);
        };
        match name {
            "plus" | "minus" => {
                line((-1.0, 0.0), (1.0, 0.0));
                if name == "plus" {
                    line((0.0, -1.0), (0.0, 1.0));
                }
                return;
            }
            "x" => {
                line((-0.8, -0.8), (0.8, 0.8));
                line((-0.8, 0.8), (0.8, -0.8));
                return;
            }
            "check" => {
                line((-1.0, 0.05), (-0.3, 0.75));
                line((-0.3, 0.75), (1.0, -0.65));
                return;
            }
            _ => {}
        }
        let ppp = ui.ctx().pixels_per_point();
        let px = (size * ppp).round().max(8.0) as u32;
        let tex = self.made.entry((name, px)).or_insert_with(|| {
            let a = Text::icon_image(name, px as usize);
            let image = egui::ColorImage::new([px as usize; 2], a.into_iter().map(Color32::from_white_alpha).collect());
            ui.ctx().load_texture(name, image, egui::TextureOptions::LINEAR)
        });
        // On whole pixels, or a small icon turns soft.
        let half = px as f32 / ppp / 2.0;
        let snap = |v: f32| ((v - half) * ppp).round() / ppp;
        let r = Rect::from_min_size(pos2(snap(center.x), snap(center.y)), vec2(half * 2.0, half * 2.0));
        ui.painter().image(tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), tint);
    }
}
