//! The context, which takes the commands for the GPU.

use std::ptr;

use vitasdk_sys::*;

use crate::{
    frame::Frame, gpu_memory::GpuMemory, setup, setup::RenderTarget, shader, shader::ColorShader,
};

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

        // Whatever is drawn later is in front, so the depth is neither compared nor kept.
        unsafe {
            sceGxmSetFrontDepthFunc(self.context, SCE_GXM_DEPTH_FUNC_ALWAYS);
            sceGxmSetFrontDepthWriteEnable(self.context, SCE_GXM_DEPTH_WRITE_DISABLED);
        }

        Ok(())
    }

    /// Draws with a shader from here on.
    pub fn use_shader(&self, shader: &ColorShader) -> anyhow::Result<()> {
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
                shader::PIXELS_TO_GPU.len() as u32,
                shader::PIXELS_TO_GPU.as_ptr(),
            )
        })
    }

    /// Draws triangles. Each index is the number of a vertex, and three make a triangle.
    pub fn draw(
        &self,
        vertices: &GpuMemory,
        indices: &GpuMemory,
        index_count: u32,
    ) -> anyhow::Result<()> {
        crate::check("sceGxmSetVertexStream", unsafe {
            sceGxmSetVertexStream(self.context, 0, vertices.address)
        })?;

        crate::check("sceGxmDraw", unsafe {
            sceGxmDraw(
                self.context,
                SCE_GXM_PRIMITIVE_TRIANGLES,
                SCE_GXM_INDEX_FORMAT_U16,
                indices.address,
                index_count,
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
