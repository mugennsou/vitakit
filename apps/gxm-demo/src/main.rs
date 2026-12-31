//! Fills the screen with red, green, blue and white, each for 2 seconds.

use std::{thread, time};

fn main() -> anyhow::Result<()> {
    let mut gpu = vitakit_gxm::Gpu::start()?;

    for color in [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 255]] {
        gpu.show_color(color)?;
        thread::sleep(time::Duration::from_secs(2));
    }

    Ok(())
}
