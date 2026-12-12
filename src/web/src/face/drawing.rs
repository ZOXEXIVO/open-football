//! The profile renderer shared by the game and standalone match viewer.

mod beard;
mod body;
mod canvas;
mod color;
mod features;
mod generator;
mod geometry;
mod hair;
mod identity;
mod shading;
mod tones;

/// Cache-busting version for /face.svg URLs. Responses are served
/// `immutable`, so bump this whenever generator output changes — every
/// template injects it via `{{ crate::face::FACE_VERSION }}`.
pub const FACE_VERSION: u32 = 16;

pub use generator::{FaceFrame, FacePortrait};
