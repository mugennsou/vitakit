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

        let context = Context::new()?;
        let render_target = setup::create_render_target()?;
        let color_shader = ColorShader::new()?;
        let rectangle_indices = rectangle::create_indices()?;

        let mut frames = Vec::new();
        for index in 0..FRAME_COUNT {
            frames.push(Frame::new(index)?);
        }

        Ok(Self {
            context,
            render_target,
            color_shader,
            rectangle_indices,
            frames,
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
        self.context.use_shader(&self.color_shader)?;
        self.context.draw(
            &frame.vertices,
            &self.rectangle_indices,
            rectangle::count_indices(&vertices),
        )?;
        self.context.end_scene(frame)?;

        frame.show_after(previous_sync_object)?;
        self.next_frame = (self.next_frame + 1) % FRAME_COUNT;

        Ok(())
    }
}

impl Drop for Gpu {
    /// Waits until the last picture is on the screen. After this, Rust drops the context, which
    /// stops the GPU.
    fn drop(&mut self) {
        unsafe { sceGxmDisplayQueueFinish() };
    }
}
