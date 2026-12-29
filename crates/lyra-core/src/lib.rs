//! Everything about Lyra that has no pixels and no operating system in it.

pub mod breaks;
pub mod chain;
pub mod clock;
pub mod demo;
pub mod icons;
pub mod lexicon;
pub mod matcher;
pub mod model;
pub mod palette;
pub mod parse;
pub mod parts;
pub mod prepare;
pub mod quick;
pub mod settings;
pub mod timing;
pub mod topics;
pub mod versions;
pub mod vibe;

pub use clock::PlaybackClock;
pub use model::{Line, Lyrics, Section, Sync, Track, Word};
pub use palette::{Rgb, Theme};
pub use prepare::{Phrase, Song};
pub use settings::Settings;
pub use topics::Topic;
pub use vibe::{Facts, Genre, Vibe};
