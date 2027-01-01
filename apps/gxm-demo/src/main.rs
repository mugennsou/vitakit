//! Shows everything that `vitakit-gxm` can do, each picture for 4 seconds.

use vitakit_gxm::{Area, Border, Image, PixelKind, Rectangle, Shadow, Shape, Texture, TexturePart};
use vitakit_input::{Keyboard, KeyboardKind, KeyboardOptions, KeyboardState};

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const HALF_WHITE: [u8; 4] = [255, 255, 255, 128];

/// The width and the height of the texture, in pixels.
const TEXTURE_SIZE: u32 = 240;

const WHOLE_TEXTURE: TexturePart = TexturePart {
    x: 0,
    y: 0,
    width: TEXTURE_SIZE,
    height: TEXTURE_SIZE,
};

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
            rounded(80.0, 72.0, 240.0, 240.0, RED, [40.0; 4]),
            // With half of its width as the radius, a square becomes a circle.
            rounded(360.0, 72.0, 240.0, 240.0, GREEN, [120.0; 4]),
            // Each corner can be different.
            rounded(640.0, 72.0, 240.0, 240.0, BLUE, [0.0, 20.0, 60.0, 120.0]),
            rounded(40.0, 192.0, 880.0, 280.0, HALF_WHITE, [24.0; 4]),
        ],
    )?;

    let texture = create_checkered_texture()?;
    // The lower right quarter.
    let quarter = TexturePart {
        x: TEXTURE_SIZE / 2,
        y: TEXTURE_SIZE / 2,
        width: TEXTURE_SIZE / 2,
        height: TEXTURE_SIZE / 2,
    };
    show_for_4_seconds(
        &mut gpu,
        &[
            image(80.0, 72.0, &texture, WHOLE_TEXTURE, RED),
            image(360.0, 72.0, &texture, WHOLE_TEXTURE, GREEN),
            image(640.0, 72.0, &texture, quarter, BLUE),
            rectangle(40.0, 192.0, 880.0, 280.0, HALF_WHITE),
            image(360.0, 252.0, &texture, WHOLE_TEXTURE, HALF_WHITE),
        ],
    )?;

    // The same rectangles as before and an image, of which only the middle is shown.
    let middle = Area {
        x: 200.0,
        y: 132.0,
        width: 560.0,
        height: 280.0,
    };
    show_for_4_seconds(
        &mut gpu,
        &[
            Shape::Clip(middle),
            rounded(80.0, 72.0, 240.0, 240.0, RED, [40.0; 4]),
            rounded(360.0, 72.0, 240.0, 240.0, GREEN, [120.0; 4]),
            rounded(640.0, 72.0, 240.0, 240.0, BLUE, [0.0, 20.0, 60.0, 120.0]),
            image(360.0, 252.0, &texture, WHOLE_TEXTURE, HALF_WHITE),
            // This one is shown as a whole again.
            Shape::Clip(Area::SCREEN),
            rounded(40.0, 432.0, 880.0, 60.0, HALF_WHITE, [24.0; 4]),
        ],
    )?;

    // A texture with colors: as it is, larger with round corners, and as a small circle.
    let colored_texture = create_colored_texture()?;
    let white = [255; 4];
    show_for_4_seconds(
        &mut gpu,
        &[
            image(40.0, 152.0, &colored_texture, WHOLE_TEXTURE, white),
            Shape::Image(Image {
                x: 320.0,
                y: 72.0,
                width: 400.0,
                height: 400.0,
                texture: &colored_texture,
                part: WHOLE_TEXTURE,
                color: white,
                corner_radii: [60.0; 4],
            }),
            Shape::Image(Image {
                x: 760.0,
                y: 192.0,
                width: 160.0,
                height: 160.0,
                texture: &colored_texture,
                part: WHOLE_TEXTURE,
                color: HALF_WHITE,
                corner_radii: [80.0; 4],
            }),
        ],
    )?;

    gpu.free_texture(colored_texture)?;

    show_borders_and_shadows(&mut gpu)?;

    show_keyboard(&mut gpu)
}

fn show_borders_and_shadows(gpu: &mut vitakit_gxm::Gpu) -> anyhow::Result<()> {
    let white = [255; 4];
    let half_black = [0, 0, 0, 128];
    let sharp = Rectangle {
        x: 80.0,
        y: 152.0,
        width: 240.0,
        height: 240.0,
        color: white,
        corner_radii: [0.0; 4],
    };
    let round = Rectangle {
        x: 360.0,
        corner_radii: [40.0; 4],
        ..sharp
    };
    let circle = Rectangle {
        x: 640.0,
        corner_radii: [120.0; 4],
        ..sharp
    };

    let mut shapes = vec![rectangle(0.0, 0.0, 960.0, 544.0, white)];
    for (rectangle, blur, thickness) in
        [(sharp, 8.0, 1.0), (round, 24.0, 4.0), (circle, 60.0, 60.0)]
    {
        // Lower than the rectangle, as if the light came from above.
        let shadow = Rectangle {
            y: rectangle.y + blur / 2.0,
            color: half_black,
            ..rectangle
        };
        let line = Rectangle {
            color: BLUE,
            ..rectangle
        };

        shapes.push(Shape::Shadow(Shadow {
            rectangle: shadow,
            blur,
        }));
        shapes.push(Shape::Rectangle(rectangle));
        shapes.push(Shape::Border(Border {
            rectangle: line,
            thickness,
        }));
    }

    show_for_4_seconds(gpu, &shapes)
}

/// The keyboard of the system in front of a blue picture.
fn show_keyboard(gpu: &mut vitakit_gxm::Gpu) -> anyhow::Result<()> {
    let keyboard = Keyboard::open(&KeyboardOptions {
        title: "title",
        text: "text",
        kind: KeyboardKind::All,
        is_multiline: false,
        is_password: false,
        max_length: 20,
    })?;

    for _ in 0..4 * 60 {
        gpu.show_behind_dialog(&[rectangle(0.0, 0.0, 960.0, 544.0, BLUE)])?;
    }

    keyboard.cancel();
    while matches!(keyboard.read()?, KeyboardState::Open) {
        gpu.show_behind_dialog(&[rectangle(0.0, 0.0, 960.0, 544.0, BLUE)])?;
    }

    Ok(())
}

/// There are 60 refreshes of the screen a second. The picture is drawn again for each, as a game
/// does, and after half of the time it only stays on the screen.
fn show_for_4_seconds(gpu: &mut vitakit_gxm::Gpu, shapes: &[Shape]) -> anyhow::Result<()> {
    for _ in 0..2 * 60 {
        gpu.show(shapes)?;
    }

    for _ in 0..2 * 60 {
        gpu.wait_for_refresh()?;
    }

    Ok(())
}

/// Every other square is empty. The filled ones get stronger from the left to the right.
fn create_checkered_texture() -> anyhow::Result<Texture> {
    let square_size = 30;

    let mut pixels = Vec::new();
    for y in 0..TEXTURE_SIZE {
        for x in 0..TEXTURE_SIZE {
            let is_filled = (x / square_size + y / square_size) % 2 == 0;
            let strength = 255 * (x + 1) / TEXTURE_SIZE;
            pixels.push(if is_filled { strength as u8 } else { 0 });
        }
    }

    let mut texture = Texture::new(PixelKind::Strength, TEXTURE_SIZE, TEXTURE_SIZE)?;
    texture.write(WHOLE_TEXTURE, &pixels);

    Ok(texture)
}

/// Gets more red to the right and more green to the bottom.
fn create_colored_texture() -> anyhow::Result<Texture> {
    let mut pixels = Vec::new();
    for y in 0..TEXTURE_SIZE {
        for x in 0..TEXTURE_SIZE {
            let red = 255 * x / TEXTURE_SIZE;
            let green = 255 * y / TEXTURE_SIZE;
            pixels.extend([red as u8, green as u8, 128, 255]);
        }
    }

    let mut texture = Texture::new(PixelKind::Color, TEXTURE_SIZE, TEXTURE_SIZE)?;
    texture.write(WHOLE_TEXTURE, &pixels);

    Ok(texture)
}

fn rectangle(x: f32, y: f32, width: f32, height: f32, color: [u8; 4]) -> Shape<'static> {
    rounded(x, y, width, height, color, [0.0; 4])
}

/// The radii of the corners are given clockwise from the top left.
fn rounded(
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    color: [u8; 4],
    corner_radii: [f32; 4],
) -> Shape<'static> {
    Shape::Rectangle(Rectangle {
        x,
        y,
        width,
        height,
        color,
        corner_radii,
    })
}

fn image(x: f32, y: f32, texture: &Texture, part: TexturePart, color: [u8; 4]) -> Shape<'_> {
    Shape::Image(Image::new(x, y, texture, part, color))
}
