//! The graphics device, and surfaces that can be see-through.

use lyra_engine::gpu::Slot;
use lyra_engine::Gpu;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use winit::window::Window;

pub struct Engine {
    pub gpu: Gpu,
    /// Buffers for the pictures inside the app window.
    pub slots: Vec<Slot>,
}

pub struct Gfx {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    pub engine: Arc<Mutex<Engine>>,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub lost: Arc<AtomicBool>,
    pub name: String,
}

pub struct Target {
    surface: wgpu::Surface<'static>,
    pub config: wgpu::SurfaceConfiguration,
    dirty: bool,
    can_skip: bool,
}

fn instance(backends: wgpu::Backends) -> wgpu::Instance {
    let mut d = wgpu::InstanceDescriptor::new_without_display_handle();
    d.backends = backends;
    // Direct3D windows are only see-through when shown through DirectComposition.
    d.backend_options.dx12.presentation_system = wgpu::Dx12SwapchainKind::DxgiFromVisual;
    wgpu::Instance::new(d)
}

impl Gfx {
    pub fn new(window: &Arc<Window>) -> Result<Gfx, String> {
        let order: &[wgpu::Backends] = if cfg!(windows) {
            &[wgpu::Backends::DX12, wgpu::Backends::VULKAN, wgpu::Backends::GL]
        } else {
            &[wgpu::Backends::VULKAN, wgpu::Backends::GL]
        };
        let mut why = String::from("no graphics device was found");
        for &b in order {
            let instance = instance(b);
            let surface = match instance.create_surface(window.clone()) {
                Ok(s) => s,
                Err(e) => {
                    why = e.to_string();
                    continue;
                }
            };
            // The laptop's own chip is plenty, and kinder to the battery.
            for software in [false, true] {
                let options = wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::LowPower,
                    compatible_surface: Some(&surface),
                    force_fallback_adapter: software,
                    ..Default::default()
                };
                let adapter = match pollster::block_on(instance.request_adapter(&options)) {
                    Ok(a) => a,
                    Err(e) => {
                        why = e.to_string();
                        continue;
                    }
                };
                let limits = wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits());
                let wanted = wgpu::DeviceDescriptor {
                    required_limits: limits,
                    memory_hints: wgpu::MemoryHints::MemoryUsage,
                    ..Default::default()
                };
                match pollster::block_on(adapter.request_device(&wanted)) {
                    Ok((device, queue)) => {
                        let lost = Arc::new(AtomicBool::new(false));
                        let flag = lost.clone();
                        device.set_device_lost_callback(move |reason, _| {
                            if reason != wgpu::DeviceLostReason::Destroyed {
                                flag.store(true, Ordering::Relaxed);
                            }
                        });
                        let info = adapter.get_info();
                        let gpu = Gpu::new(device.clone(), queue.clone());
                        return Ok(Gfx {
                            instance,
                            adapter,
                            engine: Arc::new(Mutex::new(Engine { gpu, slots: Vec::new() })),
                            device,
                            queue,
                            lost,
                            name: format!("{} ({:?})", info.name, info.backend),
                        });
                    }
                    Err(e) => why = e.to_string(),
                }
            }
        }
        Err(why)
    }

    /// `see_through` asks for real transparency; `paced` waits for the display.
    pub fn target(&self, window: Arc<Window>, see_through: bool, paced: bool) -> Result<Target, String> {
        let size = window.inner_size();
        let surface = self.instance.create_surface(window).map_err(|e| e.to_string())?;
        let caps = surface.get_capabilities(&self.adapter);
        let mut config = surface
            .get_default_config(&self.adapter, size.width.max(1), size.height.max(1))
            .ok_or("the display cannot be drawn on")?;
        // Colours are mixed as the desktop mixes them, not in linear light.
        config.format = *caps
            .formats
            .iter()
            .find(|f| matches!(f, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm))
            .unwrap_or(&caps.formats[0]);
        config.alpha_mode = if see_through && caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::PreMultiplied) {
            wgpu::CompositeAlphaMode::PreMultiplied
        } else {
            wgpu::CompositeAlphaMode::Auto
        };
        let can_skip = caps.present_modes.contains(&wgpu::PresentMode::Mailbox);
        config.present_mode =
            if paced || !can_skip { wgpu::PresentMode::Fifo } else { wgpu::PresentMode::Mailbox };
        config.desired_maximum_frame_latency = 1;
        surface.configure(&self.device, &config);
        self.engine.lock().unwrap().gpu.pipeline(config.format);
        Ok(Target { surface, config, dirty: false, can_skip })
    }
}

impl Target {
    pub fn resize(&mut self, w: u32, h: u32) {
        if w > 0 && h > 0 && (w, h) != (self.config.width, self.config.height) {
            (self.config.width, self.config.height) = (w, h);
            self.dirty = true;
        }
    }

    /// Only one window can wait for the display, or two would halve the frame rate.
    pub fn set_paced(&mut self, on: bool) {
        let mode = if on || !self.can_skip { wgpu::PresentMode::Fifo } else { wgpu::PresentMode::Mailbox };
        if self.config.present_mode != mode {
            self.config.present_mode = mode;
            self.dirty = true;
        }
    }

    pub fn size(&self) -> (f32, f32) {
        (self.config.width as f32, self.config.height as f32)
    }

    pub fn frame(&mut self, device: &wgpu::Device) -> Option<wgpu::SurfaceTexture> {
        if std::mem::take(&mut self.dirty) {
            self.surface.configure(device, &self.config);
        }
        use wgpu::CurrentSurfaceTexture as T;
        match self.surface.get_current_texture() {
            T::Success(t) => Some(t),
            T::Suboptimal(t) => {
                self.dirty = true;
                Some(t)
            }
            T::Outdated | T::Lost | T::Validation => {
                self.dirty = true;
                None
            }
            T::Timeout | T::Occluded => None,
        }
    }
}
