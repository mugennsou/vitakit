//! What to draw for the style and the picture of one view.

use super::{Image, Place, View};
use crate::pictures::ReadyPicture;

/// From back to front.
pub fn find_shadows(view: &View, place: &Place) -> Vec<vitakit_gxm::Shape<'static>> {
    let mut shapes = Vec::new();
    for shadow in view.shadows.iter().rev() {
        let spread = shadow.spread.0;
        let width = place.width + spread * 2.0;
        let height = place.height + spread * 2.0;
        if width <= 0.0 || height <= 0.0 {
            continue;
        }

        let corner_radii = view.find_corner_radii().map(|radius| match radius > 0.0 {
            true => (radius + spread).max(0.0),
            false => 0.0,
        });

        shapes.push(vitakit_gxm::Shape::Shadow(vitakit_gxm::Shadow {
            rectangle: vitakit_gxm::Rectangle {
                x: place.x + shadow.offset_x.0 - spread,
                y: place.y + shadow.offset_y.0 - spread,
                width,
                height,
                color: shadow.color.0.to_be_bytes(),
                corner_radii,
            },
            blur: shadow.blur.0,
        }));
    }

    shapes
}

pub fn find_background(view: &View, place: &Place) -> vitakit_gxm::Shape<'static> {
    vitakit_gxm::Shape::Rectangle(vitakit_gxm::Rectangle {
        x: place.x,
        y: place.y,
        width: place.width,
        height: place.height,
        color: view.background.0.to_be_bytes(),
        corner_radii: view.find_corner_radii(),
    })
}

/// The picture of a view. It can be smaller than the view, or be cut off at its edges.
pub fn find_image<'a>(
    view: &View,
    place: &Place,
    image: &Image,
    picture: &'a ReadyPicture,
) -> vitakit_gxm::Shape<'a> {
    let fitted = image
        .resize_mode
        .fit(picture.natural_size, view.frame.size, image.position);
    let whole = vitakit_gxm::Area {
        // Pictures are only sharp at whole pixels.
        x: (place.x + fitted.origin.x.0).round(),
        y: (place.y + fitted.origin.y.0).round(),
        width: fitted.size.width.0,
        height: fitted.size.height.0,
    };
    let shown = whole.overlap(&place.area());

    // How many pixels of the texture there are for each pixel of the screen.
    let scale_x = picture.texture.width as f32 / whole.width;
    let scale_y = picture.texture.height as f32 / whole.height;

    // The corners of the view, but not rounder than a picture that is smaller than the view.
    let max_radius = shown.width.min(shown.height) / 2.0;
    let corner_radii = view
        .find_corner_radii()
        .map(|radius| radius.min(max_radius));

    vitakit_gxm::Shape::Image(vitakit_gxm::Image {
        x: shown.x,
        y: shown.y,
        width: shown.width,
        height: shown.height,
        texture: &picture.texture,
        part: vitakit_gxm::TexturePart {
            x: ((shown.x - whole.x) * scale_x) as u32,
            y: ((shown.y - whole.y) * scale_y) as u32,
            width: (shown.width * scale_x).round().max(1.0) as u32,
            height: (shown.height * scale_y).round().max(1.0) as u32,
        },
        color: [255; 4],
        corner_radii,
    })
}

/// One line around the view if all sides are the same. Otherwise one straight line for each side,
/// which does not follow round corners.
pub fn find_borders(view: &View, place: &Place) -> Vec<vitakit_gxm::Shape<'static>> {
    if !view.borders.is_visible() {
        return Vec::new();
    }

    let whole = vitakit_gxm::Rectangle {
        x: place.x,
        y: place.y,
        width: place.width,
        height: place.height,
        ..vitakit_gxm::Rectangle::default()
    };

    if let Some((thickness, color)) = view.borders.uniform() {
        return vec![vitakit_gxm::Shape::Border(vitakit_gxm::Border {
            rectangle: vitakit_gxm::Rectangle {
                color: color.0.to_be_bytes(),
                corner_radii: view.find_corner_radii(),
                ..whole
            },
            thickness: thickness.0,
        })];
    }

    let widths = view.borders.widths;
    let sides = [
        vitakit_gxm::Rectangle {
            height: widths.top.0,
            ..whole
        },
        vitakit_gxm::Rectangle {
            x: whole.x + whole.width - widths.right.0,
            width: widths.right.0,
            ..whole
        },
        vitakit_gxm::Rectangle {
            y: whole.y + whole.height - widths.bottom.0,
            height: widths.bottom.0,
            ..whole
        },
        vitakit_gxm::Rectangle {
            width: widths.left.0,
            ..whole
        },
    ];

    // The colors are in the same order.
    sides
        .into_iter()
        .zip(view.borders.colors)
        .map(|(side, color)| {
            vitakit_gxm::Shape::Rectangle(vitakit_gxm::Rectangle {
                color: color.0.to_be_bytes(),
                ..side
            })
        })
        .collect()
}

/// Makes a shape more transparent. An opacity of 1 leaves it as it is.
pub fn fade(shape: &mut vitakit_gxm::Shape, opacity: f32) {
    let color = match shape {
        vitakit_gxm::Shape::Rectangle(rectangle) => &mut rectangle.color,
        vitakit_gxm::Shape::Border(border) => &mut border.rectangle.color,
        vitakit_gxm::Shape::Shadow(shadow) => &mut shadow.rectangle.color,
        vitakit_gxm::Shape::Image(image) => &mut image.color,
        _ => return,
    };

    color[3] = (f32::from(color[3]) * opacity).round() as u8;
}
