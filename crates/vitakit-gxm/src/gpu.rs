//! Starts the GPU and draws pictures.

use vitasdk_sys::*;

use crate::{
    Rectangle, context::Context, frame::Frame, gpu_memory::GpuMemory, rectangle, setup,
    setup::RenderTarget, shader::ColorShader,
};

/// One frame is on the screen, one waits for its turn and one is drawn.
pub const FRAME_COUNT: usize = 3;

/// The GPU. An app can only start it once, and keeps it until the app ends.
pub struct Gpu {
    context: Context,
    render_target: RenderTarget,
    color_shader: ColorShader,
    rectangle_indices: GpuMemory,
    frames: Vec<Frame>,
    /// The index of the frame that is drawn next.
    next_frame: usize,
}

impl Gpu {
    pub fn start() -> anyhow::Result<Self> {
        setup::start_library()?;

        Ok(Self {
            context: Context::new()?,
            render_target: setup::create_render_target()?,
            color_shader: ColorShader::new()?,
            rectangle_indices: rectangle::create_indices()?,
            frames: (0..FRAME_COUNT)
                .map(Frame::new)
                .collect::<anyhow::Result<_>>()?,
            next_frame: 0,
        })
    }

    /// Shows a black screen with rectangles, the last one in front. Waits while two earlier
    /// pictures are not on the screen yet.
    pub fn show(&mut self, rectangles: &[Rectangle]) -> anyhow::Result<()> {
        let vertices = rectangle::create_vertices(rectangles)?;

        let previous_frame = (self.next_frame + FRAME_COUNT - 1) % FRAME_COUNT;
        let previous_sync_object = self.frames[previous_frame].sync_object;
        let frame = &mut self.frames[self.next_frame];

        frame.wait_until_drawn()?;
        frame.vertices.write(&vertices);

        self.context.begin_scene(&self.render_target, frame)?;
        let drawn = self.context.draw(
            &self.color_shader,
            &frame.vertices,
            &self.rectangle_indices,
            rectangle::count_indices(&vertices),
        );
        // A scene has to be ended even if drawing failed.
        self.context.end_scene(frame)?;
        drawn?;

        frame.show_after(previous_sync_object)?;
        self.next_frame = (self.next_frame + 1) % FRAME_COUNT;

        Ok(())
    }
}

impl Drop for Gpu {
    /// Waits until the last picture is on the screen.
    fn drop(&mut self) {
        unsafe { sceGxmDisplayQueueFinish() };
    }
}
