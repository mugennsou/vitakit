//! Turns rectangles into triangles, the only shape that the GPU can fill.
//!
//! On the way there, everything is made of pieces with four corners. A plain rectangle is one
//! piece, and one with round corners is many.

use crate::{
    SCREEN_HEIGHT, SCREEN_WIDTH,
    gpu_memory::{GpuMemory, MemoryKind},
    round_corners,
};

/// How many pieces one picture can have, with its background. The indices are 16-bit numbers,
/// which cannot count more corners than these have.
const MAX_PIECES: usize = 16384;

const CORNERS_PER_PIECE: usize = 4;
/// Two triangles, each given by the numbers of its three corners.
const PIECE_INDICES: [u16; 6] = [0, 1, 2, 0, 2, 3];

/// The memory that the corners of one picture can take.
pub const VERTICES_SIZE: usize = MAX_PIECES * CORNERS_PER_PIECE * size_of::<Vertex>();

/// The shader wants a depth, from 0 to 1. Nothing depends on it.
const DEPTH: f32 = 0.5;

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

/// A corner, as the shader reads it.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Vertex {
    pub position: [f32; 3],
    pub color: [u8; 4],
}

impl Vertex {
    pub fn new([x, y]: [f32; 2], color: [u8; 4]) -> Self {
        Self {
            position: [x, y, DEPTH],
            color,
        }
    }
}

/// Lists the corners of all rectangles, after those of a black background. Without it, the
/// previous picture in the same memory would shine through.
pub fn create_vertices(rectangles: &[Rectangle]) -> anyhow::Result<Vec<Vertex>> {
    let background = Rectangle {
        x: 0.0,
        y: 0.0,
        width: SCREEN_WIDTH as f32,
        height: SCREEN_HEIGHT as f32,
        color: [0, 0, 0, 255],
        corner_radii: [0.0; 4],
    };

    let mut vertices = background.corners().to_vec();
    for rectangle in rectangles {
        if rectangle.corner_radii == [0.0; 4] {
            vertices.extend(rectangle.corners());
        } else {
            vertices.extend(round_corners::create_vertices(rectangle));
        }
    }
    anyhow::ensure!(
        vertices.len() <= MAX_PIECES * CORNERS_PER_PIECE,
        "the {} rectangles have too many corners for one picture",
        rectangles.len()
    );

    Ok(vertices)
}

/// The indices of as many pieces as a picture can have. They are the same for each picture.
pub fn create_indices() -> anyhow::Result<GpuMemory> {
    let mut indices = Vec::new();
    for piece in 0..MAX_PIECES {
        let first_corner = (piece * CORNERS_PER_PIECE) as u16;
        indices.extend(PIECE_INDICES.map(|corner| first_corner + corner));
    }

    let mut memory = GpuMemory::allocate(MemoryKind::Data, size_of_val(indices.as_slice()) as u32)?;
    memory.write(&indices);

    Ok(memory)
}

/// How many indices it takes to draw all of the vertices.
pub fn count_indices(vertices: &[Vertex]) -> u32 {
    (vertices.len() / CORNERS_PER_PIECE * PIECE_INDICES.len()) as u32
}

impl Rectangle {
    /// Clockwise from the top left.
    fn corners(&self) -> [Vertex; CORNERS_PER_PIECE] {
        let right = self.x + self.width;
        let bottom = self.y + self.height;

        [
            [self.x, self.y],
            [right, self.y],
            [right, bottom],
            [self.x, bottom],
        ]
        .map(|position| Vertex::new(position, self.color))
    }
}
