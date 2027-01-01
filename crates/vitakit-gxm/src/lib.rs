//! Draws on the PlayStation Vita's screen with its GPU, through the system library sceGxm.

mod area;
mod context;
mod frame;
mod gpu;
mod gpu_memory;
mod rectangle;
mod scene;
mod setup;
mod shader;
mod texture;
mod triangles;

use std::ffi;

pub use area::Area;
pub use gpu::{DrawingTimes, Gpu};
pub use rectangle::{Border, Rectangle, Shadow};
pub use scene::{Matrix, Model, PlacedModel, Scene};
pub use texture::{Image, PixelKind, Texture, TexturePart};
pub use triangles::{Paint, Shape, Vertex};

/// In pixels.
pub const SCREEN_WIDTH: u32 = 960;
/// In pixels.
pub const SCREEN_HEIGHT: u32 = 544;

/// Turns the error code of a system function into an error.
fn check(function_name: &str, result: ffi::c_int) -> anyhow::Result<()> {
    anyhow::ensure!(result >= 0, "{function_name} failed: {result:#010x}");

    Ok(())
}
