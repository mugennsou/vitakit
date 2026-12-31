//! Shows a line of English and Chinese for 8 seconds, with the fonts that `vitakit-fonts` finds.

use vitakit_fonts::Fonts;
use vitakit_gxm::{Image, Shape, Texture, TexturePart};

const TEXT: &str = "Hello, PS Vita! 你好，世界！";

/// In pixels.
const FONT_SIZE: f32 = 48.0;

/// The part of the screen that the line can take.
const LINE: TexturePart = TexturePart {
    x: 0,
    y: 0,
    width: 800,
    height: 80,
};

fn main() -> anyhow::Result<()> {
    let mut gpu = vitakit_gxm::Gpu::start()?;

    let mut fonts = Fonts::new();
    let mut line = lay_out(&mut fonts)?;
    let pixels = draw(&mut line, &mut fonts);

    let mut texture = Texture::new(LINE.width, LINE.height)?;
    texture.write(LINE, &pixels);

    // There are 60 pictures a second.
    for _ in 0..8 * 60 {
        gpu.show(&[Shape::Image(Image {
            x: 80.0,
            y: 232.0,
            texture: &texture,
            part: LINE,
            color: [255, 255, 255, 255],
        })])?;
    }

    Ok(())
}

/// Finds a font for each part of the text, and the place of each character.
fn lay_out(fonts: &mut Fonts) -> anyhow::Result<cosmic_text::Buffer> {
    let is_japanese = false;
    let runs = fonts.split(TEXT, is_japanese)?;
    let parts = runs.iter().map(|run| {
        let family = cosmic_text::Family::Name(run.family.name());
        (run.text, cosmic_text::Attrs::new().family(family))
    });

    let metrics = cosmic_text::Metrics::new(FONT_SIZE, LINE.height as f32);
    let mut line = cosmic_text::Buffer::new_empty(metrics);
    line.set_rich_text(
        parts,
        &cosmic_text::Attrs::new(),
        cosmic_text::Shaping::Advanced,
        None,
    );

    Ok(line)
}

/// How much the text covers each pixel, from 0 to 255.
fn draw(line: &mut cosmic_text::Buffer, fonts: &mut Fonts) -> Vec<u8> {
    let mut pixels = vec![0; (LINE.width * LINE.height) as usize];
    let white = cosmic_text::Color::rgb(255, 255, 255);

    line.draw(
        &mut fonts.system,
        &mut cosmic_text::SwashCache::new(),
        white,
        |x, y, _, _, color| {
            let is_in_line =
                (0..LINE.width as i32).contains(&x) && (0..LINE.height as i32).contains(&y);
            if is_in_line {
                pixels[(y as u32 * LINE.width + x as u32) as usize] = color.a();
            }
        },
    );

    pixels
}
