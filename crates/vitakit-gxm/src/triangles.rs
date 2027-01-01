//! Turns the shapes of a picture into triangles, the only shape that the GPU can fill.
//!
//! On the way there, everything is made of pieces with four corners. A plain rectangle and an
//! image are one piece each, and a rectangle with round corners is many.

use std::{array, ptr};

use crate::{
    Area, Border, Image, Rectangle, Shadow, Texture,
    gpu_memory::{GpuMemory, MemoryKind},
};

/// How many pieces one picture can have, with its background.
const MAX_PIECES: usize = 32768;

pub const CORNERS_PER_PIECE: usize = 4;
/// Two triangles, each given by the numbers of its three corners.
const PIECE_INDICES: [u16; 6] = [0, 1, 2, 0, 2, 3];

/// The indices are 16-bit numbers, which cannot count more corners than these.
const MAX_VERTICES_PER_BATCH: usize = 65536;

/// The memory that the corners of one picture can take.
pub const VERTICES_SIZE: usize = MAX_PIECES * CORNERS_PER_PIECE * size_of::<Vertex>();

/// The shaders want a depth, from 0 to 1. Nothing depends on it.
const DEPTH: f32 = 0.5;

/// Something that can be drawn.
#[derive(Clone, Copy)]
pub enum Shape<'a> {
    Rectangle(Rectangle),
    Border(Border),
    Shadow(Shadow),
    Image(Image<'a>),
    /// Draws nothing. The shapes after it are only shown in this area, until the next one.
    Clip(Area),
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

    /// A corner on the line to another one. `part` is how far it is along the line, from 0 to 1.
    pub fn mix(&self, other: &Self, part: f32) -> Self {
        let mix = |from: f32, to: f32| from + (to - from) * part;
        let mix_color = |index: usize| {
            mix(f32::from(self.color[index]), f32::from(other.color[index])).round() as u8
        };

        Self {
            position: array::from_fn(|index| mix(self.position[index], other.position[index])),
            color: array::from_fn(mix_color),
            texture_place: array::from_fn(|index| {
                mix(self.texture_place[index], other.texture_place[index])
            }),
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
    /// The number of its first corner in all vertices.
    pub first_vertex: usize,
    vertex_count: usize,
}

impl Batch<'_> {
    /// How many indices it takes to draw the pieces.
    pub fn index_count(&self) -> usize {
        self.vertex_count / CORNERS_PER_PIECE * PIECE_INDICES.len()
    }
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
            x: Area::SCREEN.x,
            y: Area::SCREEN.y,
            width: Area::SCREEN.width,
            height: Area::SCREEN.height,
            color: [0, 0, 0, 255],
            corner_radii: [0.0; 4],
        };

        let mut triangles = Self {
            vertices: Vec::new(),
            batches: Vec::new(),
        };
        triangles.add(Paint::VertexColors, &background.create_vertices());

        let mut area = Area::SCREEN;
        for shape in shapes {
            match shape {
                Shape::Rectangle(rectangle) => {
                    let vertices = area.cut(&rectangle.create_vertices());
                    triangles.add(Paint::VertexColors, &vertices);
                }
                Shape::Border(border) => {
                    let vertices = area.cut(&border.create_vertices());
                    triangles.add(Paint::VertexColors, &vertices);
                }
                Shape::Shadow(shadow) => {
                    let vertices = area.cut(&shadow.create_vertices());
                    triangles.add(Paint::VertexColors, &vertices);
                }
                Shape::Image(image) => {
                    let paint = Paint::Texture(image.texture, image.color);
                    triangles.add(paint, &area.cut(&image.create_vertices()));
                }
                Shape::Clip(new_area) => area = *new_area,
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
        // Nothing is left of a shape outside of its area.
        if vertices.is_empty() {
            return;
        }

        let first_vertex = self.vertices.len();
        self.vertices.extend(vertices);

        match self.batches.last_mut() {
            Some(batch)
                if batch.paint.is_same(paint)
                    && batch.vertex_count + vertices.len() <= MAX_VERTICES_PER_BATCH =>
            {
                batch.vertex_count += vertices.len();
            }
            _ => self.batches.push(Batch {
                paint,
                first_vertex,
                vertex_count: vertices.len(),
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

/// The indices of as many pieces as a batch can have. They are the same for each batch.
pub fn create_indices() -> anyhow::Result<GpuMemory> {
    let mut indices = Vec::new();
    for piece in 0..MAX_VERTICES_PER_BATCH / CORNERS_PER_PIECE {
        let first_corner = (piece * CORNERS_PER_PIECE) as u16;
        indices.extend(PIECE_INDICES.map(|corner| first_corner + corner));
    }

    let mut memory = GpuMemory::allocate(MemoryKind::Data, size_of_val(indices.as_slice()) as u32)?;
    memory.write(&indices);

    Ok(memory)
}
