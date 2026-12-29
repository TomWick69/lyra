//! Lyra's look: how words are laid out, how they move, and how they reach the GPU.

pub mod canvas;
pub mod cast;
pub mod cut;
pub mod ease;
pub mod edit;
pub mod frame;
pub mod gpu;
pub mod light;
pub mod soul;
pub mod stage;
pub mod styles;
pub mod text;

pub use canvas::{Canvas, Ink, Quad};
pub use cut::Cut;
pub use edit::Edit;
pub use frame::{Director, Frame, Look};
pub use gpu::Gpu;
pub use soul::Mood;
pub use styles::{StyleInfo, STYLES};
pub use text::Text;
