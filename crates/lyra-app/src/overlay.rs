//! One see-through window per display.

use crate::gfx::{Gfx, Target};
use crate::system;
use lyra_engine::gpu::Slot;
use lyra_engine::Quad;
use std::sync::Arc;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event_loop::ActiveEventLoop;
use winit::monitor::MonitorHandle;
use winit::window::{Window, WindowAttributes, WindowLevel};

/// What a display is, as far as an overlay cares.
#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    pub id: String,
    pub at: (i32, i32),
    pub size: (u32, u32),
    /// Frames per second.
    pub hz: f64,
    pub main: bool,
}

pub fn areas(el: &ActiveEventLoop) -> Vec<Area> {
    let main = el.primary_monitor();
    let mut list: Vec<Area> = el
        .available_monitors()
        .enumerate()
        .map(|(i, m): (usize, MonitorHandle)| Area {
            id: m.name().unwrap_or_else(|| format!("display-{i}")),
            at: m.position().into(),
            size: m.size().into(),
            hz: m.refresh_rate_millihertz().map_or(60.0, |r| r as f64 / 1000.0).clamp(24.0, 500.0),
            main: main.as_ref().map_or(i == 0, |p| *p == m),
        })
        .filter(|a| a.size.0 > 0 && a.size.1 > 0)
        .collect();
    list.sort_by_key(|a| !a.main);
    list
}

pub struct Overlay {
    pub area: Area,
    pub window: Arc<Window>,
    target: Target,
    slot: Slot,
    pub shown: bool,
    /// What is on the glass now, and how far a new cover had faded in.
    last: (Vec<Quad>, f32),
    /// What the taskbar takes from each side: left, top, right, bottom.
    pub taskbar: [f32; 4],
}

impl Overlay {
    pub fn new(el: &ActiveEventLoop, gfx: &Gfx, area: Area) -> Result<Overlay, String> {
        #[allow(unused_mut)]
        let mut attrs: WindowAttributes = Window::default_attributes()
            .with_title("Lyra overlay")
            .with_visible(false)
            .with_decorations(false)
            .with_resizable(false)
            .with_transparent(true)
            .with_active(false)
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_position(PhysicalPosition::new(area.at.0, area.at.1))
            .with_inner_size(PhysicalSize::new(area.size.0, area.size.1));
        #[cfg(windows)]
        {
            use winit::platform::windows::WindowAttributesExtWindows;
            attrs = attrs
                .with_no_redirection_bitmap(true)
                .with_skip_taskbar(true)
                .with_drag_and_drop(false)
                .with_undecorated_shadow(false)
                .with_class_name("LyraOverlay");
        }
        let window = Arc::new(el.create_window(attrs).map_err(|e| e.to_string())?);
        // A display with another scale makes Windows resize the window as it arrives.
        window.set_outer_position(PhysicalPosition::new(area.at.0, area.at.1));
        let _ = window.request_inner_size(PhysicalSize::new(area.size.0, area.size.1));
        system::make_overlay(&window, true);
        let mut target = gfx.target(window.clone(), true, true)?;
        target.resize(area.size.0, area.size.1);
        let taskbar = system::taskbar(&window);
        Ok(Overlay { area, window, target, slot: Slot::default(), shown: false, last: Default::default(), taskbar })
    }

    pub fn size(&self) -> (f32, f32) {
        self.target.size()
    }

    pub fn resize(&mut self, w: u32, h: u32) {
        self.target.resize(w, h);
        self.last.0.clear();
    }

    /// Puts it over the display again if something moved it.
    pub fn settle(&mut self) {
        let size = self.window.inner_size();
        if (size.width, size.height) != self.area.size {
            let _ = self.window.request_inner_size(PhysicalSize::new(self.area.size.0, self.area.size.1));
        }
        if self.window.outer_position().is_ok_and(|p| (p.x, p.y) != self.area.at) {
            self.window.set_outer_position(PhysicalPosition::new(self.area.at.0, self.area.at.1));
        }
        self.taskbar = system::taskbar(&self.window);
    }

    /// Lets the pointer and keyboard in, or not. Has to be put in its place again after.
    pub fn solid(&self, on: bool) {
        self.window.set_cursor_visible(!on);
        system::make_overlay(&self.window, !on);
    }

    pub fn show(&mut self, on: bool) {
        if self.shown != on {
            self.shown = on;
            system::show(&self.window, on);
        }
    }

    pub fn changed(&self, quads: &[Quad], fade: f32) -> bool {
        self.last.1 != fade
            || self.last.0.len() != quads.len()
            || bytemuck::cast_slice::<Quad, u8>(&self.last.0) != bytemuck::cast_slice::<Quad, u8>(quads)
    }

    pub fn set_paced(&mut self, on: bool) {
        self.target.set_paced(on);
    }

    /// Draws, and says whether it reached the display.
    pub fn present(&mut self, gfx: &Gfx, quads: Vec<Quad>) -> bool {
        let Some(frame) = self.target.frame(&gfx.device) else { return false };
        let view = frame.texture.create_view(&Default::default());
        let format = self.target.config.format;
        let fade = {
            let mut e = gfx.engine.lock().unwrap();
            e.gpu.prepare(&mut self.slot, self.target.size(), &quads);
            e.gpu.render(&view, format, &self.slot, wgpu::Color::TRANSPARENT);
            e.gpu.fade
        };
        self.window.pre_present_notify();
        gfx.queue.present(frame);
        self.last = (quads, fade);
        true
    }
}
