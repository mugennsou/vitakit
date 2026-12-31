//! A rectangle in one color.

use crate::{picture::Vertex, round_corners};

/// In pixels, from the top left corner of the screen.
#[derive(Clone, Copy, Debug)]
pub struct Rectangle {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// Red, green, blue and alpha. An alpha of 255 hides what is behind.
    pub color: [u8; 4],
    /// How round the corners are, clockwise from the top left. 0 is a sharp corner. The radii of
    /// two corners on the same side must fit into it together.
    pub corner_radii: [f32; 4],
}

impl Rectangle {
    /// Lists the corners of the pieces, four for each.
    pub fn create_vertices(&self) -> Vec<Vertex> {
        if self.corner_radii != [0.0; 4] {
            return round_corners::create_vertices(self);
        }

        let right = self.x + self.width;
        let bottom = self.y + self.height;

        // Clockwise from the top left.
        vec![
            colored([self.x, self.y], self.color),
            colored([right, self.y], self.color),
            colored([right, bottom], self.color),
            colored([self.x, bottom], self.color),
        ]
    }
}

/// A corner that has a color and no texture.
pub fn colored(position: [f32; 2], color: [u8; 4]) -> Vertex {
    Vertex::new(position, color, [0.0; 2])
}
