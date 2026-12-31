//! Turns rectangles into triangles, the only shape that the GPU can fill.

use crate::{
    SCREEN_HEIGHT, SCREEN_WIDTH,
    gpu_memory::{GpuMemory, MemoryKind},
};

/// How many rectangles one picture can have, with its background.
const MAX_RECTANGLES: usize = 8192;

const CORNERS_PER_RECTANGLE: usize = 4;
/// Two triangles, each given by the numbers of its three corners.
const RECTANGLE_INDICES: [u16; 6] = [0, 1, 2, 0, 2, 3];

/// The memory that the corners of one picture can take.
pub const VERTICES_SIZE: usize = MAX_RECTANGLES * CORNERS_PER_RECTANGLE * size_of::<Vertex>();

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
}

/// A corner, as the shader reads it.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Vertex {
    pub position: [f32; 3],
    pub color: [u8; 4],
}

/// Lists the corners of all rectangles, after those of a black background. Without it, the previous picture in the same memory would shine through.
pub fn create_vertices(rectangles: &[Rectangle]) -> anyhow::Result<Vec<Vertex>> {
    let background = Rectangle {
        x: 0.0,
        y: 0.0,
        width: SCREEN_WIDTH as f32,
        height: SCREEN_HEIGHT as f32,
        color: [0, 0, 0, 255],
    };

    let mut vertices = background.corners().to_vec();
    for rectangle in rectangles {
        vertices.extend(rectangle.corners());
    }
    anyhow::ensure!(
        vertices.len() <= MAX_RECTANGLES * CORNERS_PER_RECTANGLE,
        "{} rectangles are too many for one picture",
        rectangles.len()
    );

    Ok(vertices)
}

/// The indices of as many rectangles as a picture can have. They are the same for each picture.
pub fn create_indices() -> anyhow::Result<GpuMemory> {
    let mut indices = Vec::new();
    for rectangle in 0..MAX_RECTANGLES {
        let first_corner = (rectangle * CORNERS_PER_RECTANGLE) as u16;
        indices.extend(RECTANGLE_INDICES.map(|corner| first_corner + corner));
    }

    let mut memory = GpuMemory::allocate(MemoryKind::Data, size_of_val(indices.as_slice()) as u32)?;
    memory.write(&indices);

    Ok(memory)
}

/// How many indices it takes to draw all of the vertices.
pub fn count_indices(vertices: &[Vertex]) -> u32 {
    (vertices.len() / CORNERS_PER_RECTANGLE * RECTANGLE_INDICES.len()) as u32
}

impl Rectangle {
    /// Clockwise from the top left.
    fn corners(&self) -> [Vertex; CORNERS_PER_RECTANGLE] {
        let right = self.x + self.width;
        let bottom = self.y + self.height;

        [
            [self.x, self.y],
            [right, self.y],
            [right, bottom],
            [self.x, bottom],
        ]
        .map(|[x, y]| Vertex {
            position: [x, y, DEPTH],
            color: self.color,
        })
    }
}
