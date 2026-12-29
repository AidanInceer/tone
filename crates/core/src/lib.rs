//! Edit parameters, edit history and geometry. No UI, GPU or file code lives here.
pub mod changes;
pub mod curve;
pub mod geometry;
pub mod history;
pub mod lens;
pub mod params;

pub use history::{Commit, History, Version};
pub use params::{EditState, Param, SPECS, Section};
