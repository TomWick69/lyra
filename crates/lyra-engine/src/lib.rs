//! Lyra's look: how words are laid out, how they move, and how they reach the GPU.

pub mod canvas;
pub mod ease;
pub mod frame;
pub mod gpu;
pub mod light;
pub mod styles;
pub mod text;

pub use canvas::{Canvas, Ink, Quad};
pub use frame::{Director, Frame, Look};
pub use gpu::Gpu;
pub use styles::{StyleInfo, STYLES};
pub use text::Text;
