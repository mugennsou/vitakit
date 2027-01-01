//! Three-dimensional scenes: a camera, simple models, and lights. `vitakit-gxm` draws them.
//!
//! In a scene, x goes to the right, y goes up, and z comes towards the user. The ground is where y is
//! 0. A scene has no certain unit: an app decides what a length of 1 is, such as one meter.

mod camera;
mod models;

/// For places and directions, which are `Vec3`, and for moving and turning models with a `Mat4`.
pub use glam;

pub use camera::{Camera, CameraOptions};
pub use models::{create_block_sides, create_plate};
