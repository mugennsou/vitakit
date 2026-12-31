//! Shows what `vitakit-input` reads. There is a square for each arrow button and a circle for the
//! confirm button, which are orange while the button is held. A white circle follows the finger.

use vitakit_gxm::{Rectangle, Shape};
use vitakit_input::{Pad, PadButton, PadEvent, TouchEvent, TouchScreen};

const GRAY: [u8; 4] = [70, 70, 90, 255];
const ORANGE: [u8; 4] = [255, 100, 10, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];

/// The width and the height of everything that is shown, in pixels.
const SIZE: f32 = 100.0;

/// Where the middle of each button is shown.
const BUTTONS: [(PadButton, f32, f32); 5] = [
    (PadButton::Up, 260.0, 160.0),
    (PadButton::Down, 260.0, 384.0),
    (PadButton::Left, 148.0, 272.0),
    (PadButton::Right, 372.0, 272.0),
    (PadButton::Confirm, 700.0, 272.0),
];

fn main() -> anyhow::Result<()> {
    let mut gpu = vitakit_gxm::Gpu::start()?;
    let mut pad = Pad::new()?;
    let mut touch_screen = TouchScreen::new()?;

    let mut held_buttons = Vec::new();
    let mut finger = None;
    loop {
        for event in pad.read()? {
            match event {
                PadEvent::Pressed(button) => held_buttons.push(button),
                PadEvent::Released(button) => held_buttons.retain(|held| *held != button),
            }
        }

        match touch_screen.read()? {
            Some(TouchEvent::Pressed { x, y } | TouchEvent::Moved { x, y }) => {
                finger = Some((x, y))
            }
            Some(TouchEvent::Released) => finger = None,
            None => {}
        }

        gpu.show(&create_shapes(&held_buttons, finger))?;
    }
}

fn create_shapes(held_buttons: &[PadButton], finger: Option<(f32, f32)>) -> Vec<Shape<'static>> {
    let mut shapes = Vec::new();
    for (button, x, y) in BUTTONS {
        let color = match held_buttons.contains(&button) {
            true => ORANGE,
            false => GRAY,
        };
        let corner_radius = match button {
            PadButton::Confirm => SIZE / 2.0,
            _ => 12.0,
        };
        shapes.push(square(x, y, color, corner_radius));
    }

    if let Some((x, y)) = finger {
        shapes.push(square(x, y, WHITE, SIZE / 2.0));
    }

    shapes
}

/// A square with its middle at `x` and `y`. It becomes a circle if the corner radius is half of
/// its size.
fn square(x: f32, y: f32, color: [u8; 4], corner_radius: f32) -> Shape<'static> {
    Shape::Rectangle(Rectangle {
        x: x - SIZE / 2.0,
        y: y - SIZE / 2.0,
        width: SIZE,
        height: SIZE,
        color,
        corner_radii: [corner_radius; 4],
    })
}
