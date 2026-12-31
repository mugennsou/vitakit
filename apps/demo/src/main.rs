//! Logs what the user presses and touches, and shows the end of the log on the screen.

use vitakit_fonts::Fonts;
use vitakit_gxm::{Gpu, Image, Shape, Texture, TexturePart};
use vitakit_input::{Pad, PadEvent, TouchEvent, TouchScreen};

const FONT_SIZE: f32 = 24.0;

/// How many lines of the log fit on the screen, below the title.
const LOG_LINE_COUNT: usize = 10;

/// The part of the texture that has the text, which is all of it. In pixels.
const TEXT_AREA: TexturePart = TexturePart {
    x: 0,
    y: 0,
    width: 880,
    height: 464,
};

fn main() -> anyhow::Result<()> {
    let log = vitakit_log::start();

    let mut gpu = Gpu::start()?;
    let mut pad = Pad::new()?;
    let mut touch_screen = TouchScreen::new()?;
    let mut fonts = Fonts::new();
    let mut texture = Texture::new(TEXT_AREA.width, TEXT_AREA.height)?;

    log::info!("press a button or touch the screen");
    let mut shown_text = String::new();

    // Runs 60 times a second, until the user closes the app.
    loop {
        for event in pad.read()? {
            if let PadEvent::Pressed(button) = event {
                log::info!("pressed {button:?}");
            }
        }

        if let Some(TouchEvent::Pressed { x, y }) = touch_screen.read()? {
            log::info!("touched {x:.0}, {y:.0}");
        }

        let log_lines = log.latest_lines(LOG_LINE_COUNT);
        let text = format!("hello vitakit\n\n{}", log_lines.join("\n"));
        if text != shown_text {
            let pixels = fonts.draw_text(&text, FONT_SIZE, TEXT_AREA.width, TEXT_AREA.height)?;
            gpu.wait_until_drawn()?;
            texture.write(TEXT_AREA, &pixels);
            shown_text = text;
        }

        gpu.show(&[Shape::Image(Image {
            x: 40.0,
            y: 40.0,
            texture: &texture,
            part: TEXT_AREA,
            color: [255, 255, 255, 255],
        })])?;
    }
}
