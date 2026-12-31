//! A part of a texture on the screen.

use crate::{Texture, TexturePart, picture::Vertex};

/// Each pixel of the texture becomes one pixel of the screen.
#[derive(Clone, Copy)]
pub struct Image<'a> {
    /// In pixels, from the left of the screen. The image is only sharp at whole numbers.
    pub x: f32,
    /// In pixels, from the top of the screen.
    pub y: f32,
    pub texture: &'a Texture,
    pub part: TexturePart,
    /// Red, green, blue and alpha.
    pub color: [u8; 4],
}

impl Image<'_> {
    /// The four corners, clockwise from the top left.
    pub fn create_vertices(&self) -> [Vertex; 4] {
        let width = self.part.width;
        let height = self.part.height;

        [[0, 0], [width, 0], [width, height], [0, height]].map(|[x, y]| {
            let position = [self.x + x as f32, self.y + y as f32];
            let texture_place = [
                (self.part.x + x) as f32 / self.texture.width as f32,
                (self.part.y + y) as f32 / self.texture.height as f32,
            ];

            Vertex::new(position, self.color, texture_place)
        })
    }
}
