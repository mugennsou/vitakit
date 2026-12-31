//! Shows everything that `vitakit-gxm` can do, each picture for 4 seconds.

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const HALF_WHITE: [u8; 4] = [255, 255, 255, 128];

fn main() -> anyhow::Result<()> {
    let mut gpu = vitakit_gxm::Gpu::start()?;

    show_for_4_seconds(&mut gpu, &[rectangle(0.0, 0.0, 960.0, 544.0, RED)])?;
    show_for_4_seconds(&mut gpu, &[rectangle(0.0, 0.0, 960.0, 544.0, GREEN)])?;
    show_for_4_seconds(&mut gpu, &[rectangle(0.0, 0.0, 960.0, 544.0, BLUE)])?;

    show_for_4_seconds(
        &mut gpu,
        &[
            rectangle(80.0, 72.0, 240.0, 240.0, RED),
            rectangle(360.0, 72.0, 240.0, 240.0, GREEN),
            rectangle(640.0, 72.0, 240.0, 240.0, BLUE),
            // Covers the lower half of the others, which stay visible behind it.
            rectangle(40.0, 192.0, 880.0, 280.0, HALF_WHITE),
        ],
    )?;

    show_for_4_seconds(
        &mut gpu,
        &[
            rounded(rectangle(80.0, 72.0, 240.0, 240.0, RED), [40.0; 4]),
            // With half of its width as the radius, a square becomes a circle.
            rounded(rectangle(360.0, 72.0, 240.0, 240.0, GREEN), [120.0; 4]),
            // Each corner can be different.
            rounded(
                rectangle(640.0, 72.0, 240.0, 240.0, BLUE),
                [0.0, 20.0, 60.0, 120.0],
            ),
            rounded(rectangle(40.0, 192.0, 880.0, 280.0, HALF_WHITE), [24.0; 4]),
        ],
    )
}

/// Draws the picture again for each refresh of the screen, as a game does. There are 60 a second.
fn show_for_4_seconds(
    gpu: &mut vitakit_gxm::Gpu,
    rectangles: &[vitakit_gxm::Rectangle],
) -> anyhow::Result<()> {
    for _ in 0..4 * 60 {
        gpu.show(rectangles)?;
    }

    Ok(())
}

fn rectangle(x: f32, y: f32, width: f32, height: f32, color: [u8; 4]) -> vitakit_gxm::Rectangle {
    vitakit_gxm::Rectangle {
        x,
        y,
        width,
        height,
        color,
        corner_radii: [0.0; 4],
    }
}

/// The radii of the corners are given clockwise from the top left.
fn rounded(rectangle: vitakit_gxm::Rectangle, corner_radii: [f32; 4]) -> vitakit_gxm::Rectangle {
    vitakit_gxm::Rectangle {
        corner_radii,
        ..rectangle
    }
}
