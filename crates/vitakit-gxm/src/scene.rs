//! Scenes with depth, in which near things cover those behind them.

use crate::{
    gpu_memory::{GpuMemory, MemoryKind},
    triangles::{Paint, Vertex},
};

/// Turns a place in the scene into one on the screen: four columns with four numbers each. The crate
/// `vitakit-scene` calculates it from a camera.
pub type Matrix = [f32; 16];

/// A view of a three-dimensional world. It fills the whole screen. A picture should only have one,
/// as a second one could end up behind the first.
pub struct Scene<'a> {
    /// Near models cover those behind them in any order. Only a half transparent one has to come
    /// after what is behind it, which would not shine through otherwise.
    pub models: Vec<PlacedModel<'a>>,
    /// Pieces with four corners each, filled with the colors of the corners. They can be different in
    /// each picture. Models cover them, but they do not cover each other, so all of them shine
    /// through if they are half transparent.
    pub lights: Vec<Vertex>,
    pub lights_matrix: Matrix,
}

/// A model at one place in a scene. The same model can be at many.
pub struct PlacedModel<'a> {
    pub model: &'a Model,
    pub paint: Paint<'a>,
    pub matrix: Matrix,
}

/// Triangles that stay the same, so the GPU gets them only once. [`crate::Gpu::free_model`] gives the
/// memory back.
pub struct Model {
    pub(crate) vertices: GpuMemory,
    pub(crate) indices: GpuMemory,
    pub(crate) index_count: usize,
}

impl Model {
    /// Each index is the number of a vertex, and three make a triangle.
    pub fn new(vertices: &[Vertex], indices: &[u16]) -> anyhow::Result<Self> {
        let vertices_size = size_of_val(vertices) as u32;
        let mut vertex_memory = GpuMemory::allocate(MemoryKind::Data, vertices_size)?;
        vertex_memory.write(vertices);

        let indices_size = size_of_val(indices) as u32;
        let mut index_memory = GpuMemory::allocate(MemoryKind::Data, indices_size)?;
        index_memory.write(indices);

        Ok(Self {
            vertices: vertex_memory,
            indices: index_memory,
            index_count: indices.len(),
        })
    }

    /// The GPU must not use the model anymore.
    pub(crate) fn free(self) -> anyhow::Result<()> {
        self.vertices.free()?;

        self.indices.free()
    }
}
