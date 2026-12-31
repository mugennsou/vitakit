//! Turns the shapes of a picture into triangles, the only shape that the GPU can fill.
//!
//! On the way there, everything is made of pieces with four corners. A plain rectangle and an
//! image are one piece each, and a rectangle with round corners is many.

use std::ptr;

use crate::{
    Image, Rectangle, SCREEN_HEIGHT, SCREEN_WIDTH, Texture,
    gpu_memory::{GpuMemory, MemoryKind},
};

/// How many pieces one picture can have, with its background. The indices are 16-bit numbers,
/// which cannot count more corners than these have.
const MAX_PIECES: usize = 16384;

const CORNERS_PER_PIECE: usize = 4;
/// Two triangles, each given by the numbers of its three corners.
const PIECE_INDICES: [u16; 6] = [0, 1, 2, 0, 2, 3];

/// The memory that the corners of one picture can take.
pub const VERTICES_SIZE: usize = MAX_PIECES * CORNERS_PER_PIECE * size_of::<Vertex>();

/// The shaders want a depth, from 0 to 1. Nothing depends on it.
const DEPTH: f32 = 0.5;

/// Something that can be drawn.
#[derive(Clone, Copy)]
pub enum Shape<'a> {
    Rectangle(Rectangle),
    Image(Image<'a>),
}

/// A corner, as the shaders read it. Each shader uses what it needs.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Vertex {
    pub position: [f32; 3],
    /// For the color shader.
    pub color: [u8; 4],
    /// For the texture shader: the place in the texture, from 0 to 1 across it.
    pub texture_place: [f32; 2],
}

impl Vertex {
    pub fn new([x, y]: [f32; 2], color: [u8; 4], texture_place: [f32; 2]) -> Self {
        Self {
            position: [x, y, DEPTH],
            color,
            texture_place,
        }
    }
}

/// The shapes of one picture, as the GPU can draw them.
pub struct Triangles<'a> {
    pub vertices: Vec<Vertex>,
    /// They cover all vertices, from back to front.
    pub batches: Vec<Batch<'a>>,
}

/// Neighboring pieces that are painted in the same way. The GPU draws them in one go, which is
/// much faster than one by one.
pub struct Batch<'a> {
    pub paint: Paint<'a>,
    pub first_index: usize,
    pub index_count: usize,
}

/// What the pixels of a piece get their color from.
#[derive(Clone, Copy)]
pub enum Paint<'a> {
    /// The colors of the vertices.
    VertexColors,
    /// A texture, which is drawn in this color.
    Texture(&'a Texture, [u8; 4]),
}

impl<'a> Triangles<'a> {
    /// Puts the shapes in front of a black background. Without it, the previous picture in the
    /// same memory would shine through.
    pub fn new(shapes: &[Shape<'a>]) -> anyhow::Result<Self> {
        let background = Rectangle {
            x: 0.0,
            y: 0.0,
            width: SCREEN_WIDTH as f32,
            height: SCREEN_HEIGHT as f32,
            color: [0, 0, 0, 255],
            corner_radii: [0.0; 4],
        };

        let mut triangles = Self {
            vertices: Vec::new(),
            batches: Vec::new(),
        };
        triangles.add(Paint::VertexColors, &background.create_vertices());
        for shape in shapes {
            match shape {
                Shape::Rectangle(rectangle) => {
                    triangles.add(Paint::VertexColors, &rectangle.create_vertices());
                }
                Shape::Image(image) => {
                    let paint = Paint::Texture(image.texture, image.color);
                    triangles.add(paint, &image.create_vertices());
                }
            }
        }
        anyhow::ensure!(
            triangles.vertices.len() <= MAX_PIECES * CORNERS_PER_PIECE,
            "the {} shapes have too many corners for one picture",
            shapes.len()
        );

        Ok(triangles)
    }

    /// Adds pieces to the last batch, or starts a new one if they are painted differently.
    fn add(&mut self, paint: Paint<'a>, vertices: &[Vertex]) {
        let first_index = count_indices(self.vertices.len());
        let index_count = count_indices(vertices.len());
        self.vertices.extend(vertices);

        match self.batches.last_mut() {
            Some(batch) if batch.paint.is_same(paint) => batch.index_count += index_count,
            _ => self.batches.push(Batch {
                paint,
                first_index,
                index_count,
            }),
        }
    }
}

impl Paint<'_> {
    fn is_same(self, other: Paint) -> bool {
        match (self, other) {
            (Self::VertexColors, Paint::VertexColors) => true,
            (Self::Texture(texture, color), Paint::Texture(other_texture, other_color)) => {
                ptr::eq(texture, other_texture) && color == other_color
            }
            _ => false,
        }
    }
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

/// How many indices it takes to draw this many vertices.
fn count_indices(vertex_count: usize) -> usize {
    vertex_count / CORNERS_PER_PIECE * PIECE_INDICES.len()
}
