//! The context, which takes the commands for the GPU.

use std::ptr;

use vitasdk_sys::*;

use crate::{
    Matrix, Paint, Texture, frame::Frame, gpu_memory::GpuMemory, setup, setup::RenderTarget,
    shader::Shader, shader::Shaders, triangles::Vertex,
};

/// What to do with the depth of each pixel, which is how far away it is.
pub enum Depth {
    /// Whatever is drawn later is in front.
    Ignore,
    /// Leaves out pixels behind those that were kept.
    Compare,
    /// Compares, and keeps the depth of the pixels that are drawn.
    CompareAndKeep,
}

pub struct Context {
    context: *mut SceGxmContext,
}

impl Context {
    pub fn new() -> anyhow::Result<Self> {
        Ok(Self {
            context: setup::create_context()?,
        })
    }

    /// Starts to draw on a frame.
    pub fn begin_scene(&self, target: &RenderTarget, frame: &Frame) -> anyhow::Result<()> {
        crate::check("sceGxmBeginScene", unsafe {
            sceGxmBeginScene(
                self.context,
                0,
                target.target,
                ptr::null(),
                ptr::null_mut(),
                frame.sync_object,
                &frame.surface,
                &target.depth_surface,
            )
        })?;

        Ok(())
    }

    /// For what is drawn from here on. In a new scene, all pixels are as far away as possible.
    pub fn use_depth(&self, depth: Depth) {
        let (comparison, writing) = match depth {
            Depth::Ignore => (SCE_GXM_DEPTH_FUNC_ALWAYS, SCE_GXM_DEPTH_WRITE_DISABLED),
            Depth::Compare => (SCE_GXM_DEPTH_FUNC_LESS_EQUAL, SCE_GXM_DEPTH_WRITE_DISABLED),
            Depth::CompareAndKeep => (SCE_GXM_DEPTH_FUNC_LESS_EQUAL, SCE_GXM_DEPTH_WRITE_ENABLED),
        };

        unsafe {
            sceGxmSetFrontDepthFunc(self.context, comparison);
            sceGxmSetFrontDepthWriteEnable(self.context, writing);
        }
    }

    /// Fills what is drawn from here on with this paint. `matrix` turns the positions of its
    /// corners into places on the screen.
    pub fn use_paint(
        &self,
        shaders: &Shaders,
        paint: Paint,
        matrix: &Matrix,
    ) -> anyhow::Result<()> {
        match paint {
            Paint::VertexColors => self.use_shader(&shaders.color, matrix),
            Paint::Texture(texture, color) => {
                self.use_shader(&shaders.texture, matrix)?;
                self.use_texture(shaders, texture, color)
            }
        }
    }

    fn use_texture(
        &self,
        shaders: &Shaders,
        texture: &Texture,
        color: [u8; 4],
    ) -> anyhow::Result<()> {
        // The color is the only setting of the fragment program, which counts from 0 to 1.
        let color = color.map(|part| f32::from(part) / 255.0);
        let mut settings = ptr::null_mut();
        crate::check("sceGxmReserveFragmentDefaultUniformBuffer", unsafe {
            sceGxmReserveFragmentDefaultUniformBuffer(self.context, &mut settings)
        })?;
        crate::check("sceGxmSetUniformDataF", unsafe {
            sceGxmSetUniformDataF(
                settings,
                shaders.texture_color,
                0,
                color.len() as u32,
                color.as_ptr(),
            )
        })?;

        crate::check("sceGxmSetFragmentTexture", unsafe {
            sceGxmSetFragmentTexture(self.context, 0, &texture.description)
        })
    }

    fn use_shader(&self, shader: &Shader, matrix: &Matrix) -> anyhow::Result<()> {
        unsafe {
            sceGxmSetVertexProgram(self.context, shader.vertex_program);
            sceGxmSetFragmentProgram(self.context, shader.fragment_program);
        }

        // The system hands out memory for the settings of the vertex program. The matrix is the
        // only setting.
        let mut settings = ptr::null_mut();
        crate::check("sceGxmReserveVertexDefaultUniformBuffer", unsafe {
            sceGxmReserveVertexDefaultUniformBuffer(self.context, &mut settings)
        })?;

        crate::check("sceGxmSetUniformDataF", unsafe {
            sceGxmSetUniformDataF(
                settings,
                shader.matrix,
                0,
                matrix.len() as u32,
                matrix.as_ptr(),
            )
        })
    }

    /// Draws triangles. Each index is the number of a vertex, and three make a triangle.
    /// The first index belongs to `first_vertex`.
    pub fn draw(
        &self,
        vertices: &GpuMemory,
        first_vertex: usize,
        indices: &GpuMemory,
        index_count: usize,
    ) -> anyhow::Result<()> {
        crate::check("sceGxmSetVertexStream", unsafe {
            let vertices: *const Vertex = vertices.address.cast();

            sceGxmSetVertexStream(self.context, 0, vertices.add(first_vertex).cast())
        })?;

        crate::check("sceGxmDraw", unsafe {
            sceGxmDraw(
                self.context,
                SCE_GXM_PRIMITIVE_TRIANGLES,
                SCE_GXM_INDEX_FORMAT_U16,
                indices.address,
                index_count as u32,
            )
        })
    }

    /// Hands the commands to the GPU, and does not wait for it.
    pub fn end_scene(&self, frame: &mut Frame) -> anyhow::Result<()> {
        let notification = frame.next_notification();

        crate::check("sceGxmEndScene", unsafe {
            sceGxmEndScene(self.context, ptr::null(), notification)
        })
    }
}

impl Drop for Context {
    /// Stops the GPU. The system frees the memory when the app ends.
    fn drop(&mut self) {
        unsafe {
            sceGxmFinish(self.context);
            // Vita3K crashes when the app ends without this.
            sceGxmDestroyContext(self.context);
        }
    }
}
