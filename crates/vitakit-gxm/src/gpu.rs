//! Starts the GPU and draws pictures.

use vitasdk_sys::*;

use crate::{
    Shape, Texture, context::Context, frame::Frame, gpu_memory::GpuMemory, setup,
    setup::RenderTarget, shader::Shaders, triangles, triangles::Paint, triangles::Triangles,
};

/// One frame is on the screen, one waits for its turn and one is drawn.
pub const FRAME_COUNT: usize = 3;

/// The GPU. An app can only start it once, and keeps it until the app ends.
pub struct Gpu {
    context: Context,
    render_target: RenderTarget,
    shaders: Shaders,
    indices: GpuMemory,
    frames: Vec<Frame>,
    /// The index of the frame that is drawn next.
    next_frame: usize,
    /// Whether the last picture had all shapes.
    was_complete: bool,
}

impl Gpu {
    pub fn start() -> anyhow::Result<Self> {
        setup::start_library()?;

        let context = Context::new()?;
        let render_target = setup::create_render_target()?;
        let shaders = Shaders::new()?;
        let indices = triangles::create_indices()?;

        let mut frames = Vec::new();
        for index in 0..FRAME_COUNT {
            frames.push(Frame::new(index)?);
        }

        Ok(Self {
            context,
            render_target,
            shaders,
            indices,
            frames,
            next_frame: 0,
            was_complete: true,
        })
    }

    /// Shows a black screen with shapes, the last one in front. Waits while two earlier
    /// pictures are not on the screen yet.
    pub fn show(&mut self, shapes: &[Shape]) -> anyhow::Result<()> {
        self.draw(shapes)?;

        self.show_next_frame()
    }

    /// The same, with the open dialog of the system in front, such as the keyboard. A dialog only
    /// appears and moves while the app calls this for each screen.
    pub fn show_behind_dialog(&mut self, shapes: &[Shape]) -> anyhow::Result<()> {
        self.draw(shapes)?;
        self.frames[self.next_frame].draw_dialog()?;

        self.show_next_frame()
    }

    /// Draws the shapes on the next frame.
    fn draw(&mut self, shapes: &[Shape]) -> anyhow::Result<()> {
        let triangles = Triangles::new(shapes);
        // Only once, as an app can draw 60 such pictures a second.
        if self.was_complete && !triangles.is_complete {
            log::error!("There is too much to draw, so the shapes in front are left out");
        }
        self.was_complete = triangles.is_complete;

        let frame = &mut self.frames[self.next_frame];

        frame.wait_until_drawn()?;
        frame.write_vertices(&triangles.vertices)?;

        self.context.begin_scene(&self.render_target, frame)?;
        for batch in &triangles.batches {
            match batch.paint {
                Paint::VertexColors => self.context.use_vertex_colors(&self.shaders)?,
                Paint::Texture(texture, color) => {
                    self.context.use_texture(&self.shaders, texture, color)?;
                }
            }
            self.context.draw(
                &frame.vertices,
                batch.first_vertex,
                &self.indices,
                batch.index_count(),
            )?;
        }

        self.context.end_scene(frame)
    }

    fn show_next_frame(&mut self) -> anyhow::Result<()> {
        let previous_frame = (self.next_frame + FRAME_COUNT - 1) % FRAME_COUNT;
        let previous_sync_object = self.frames[previous_frame].sync_object;

        self.frames[self.next_frame].show_after(previous_sync_object)?;
        self.next_frame = (self.next_frame + 1) % FRAME_COUNT;

        Ok(())
    }

    /// Waits for the next refresh of the screen, and leaves the last picture on it. An app whose
    /// picture stays the same calls this instead of [`Self::show`], which saves the battery.
    pub fn wait_for_refresh(&self) -> anyhow::Result<()> {
        crate::check("sceDisplayWaitVblankStart", unsafe {
            sceDisplayWaitVblankStart()
        })
    }

    /// Gives back the memory of a texture that is not needed anymore.
    pub fn free_texture(&self, texture: Texture) -> anyhow::Result<()> {
        self.wait_until_drawn()?;

        texture.free()
    }

    /// Waits until the GPU has drawn all pictures, so that textures can be written.
    pub fn wait_until_drawn(&self) -> anyhow::Result<()> {
        for frame in &self.frames {
            frame.wait_until_drawn()?;
        }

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
