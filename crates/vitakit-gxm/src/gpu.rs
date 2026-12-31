//! Starts the GPU and draws pictures.

use std::ffi;

use vitasdk_sys::*;

use crate::{
    Rectangle, SCREEN_HEIGHT, SCREEN_WIDTH, context::Context, frame::Frame, gpu_memory::GpuMemory,
    rectangle, shader::ColorShader, target::RenderTarget,
};

/// One frame is on the screen, one waits for its turn and one is drawn.
const FRAME_COUNT: usize = 3;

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
        start_library()?;

        Ok(Self {
            context: Context::new()?,
            render_target: RenderTarget::new()?,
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

/// Starts the system library, which has to happen before anything else.
fn start_library() -> anyhow::Result<()> {
    let parameters = SceGxmInitializeParams {
        flags: 0,
        displayQueueMaxPendingCount: FRAME_COUNT as u32 - 1,
        displayQueueCallback: Some(put_on_screen),
        displayQueueCallbackDataSize: size_of::<*mut ffi::c_void>() as u32,
        parameterBufferSize: 16 * 1024 * 1024,
    };

    crate::check("sceGxmInitialize", unsafe { sceGxmInitialize(&parameters) })
}

/// Called by the system, on a thread of its own, when it is the turn of a frame that the GPU
/// has finished. `data` points to the address of the frame's pixels.
unsafe extern "C" fn put_on_screen(data: *const ffi::c_void) {
    let frame_buffer = SceDisplayFrameBuf {
        size: size_of::<SceDisplayFrameBuf>() as u32,
        base: unsafe { *data.cast() },
        pitch: SCREEN_WIDTH,
        pixelformat: SCE_DISPLAY_PIXELFORMAT_A8B8G8R8,
        width: SCREEN_WIDTH,
        height: SCREEN_HEIGHT,
    };

    unsafe {
        sceDisplaySetFrameBuf(&frame_buffer, SCE_DISPLAY_SETBUF_NEXTFRAME);
        // The screen changes at its next refresh. Until then the earlier frame is still
        // visible, and must not be drawn on.
        sceDisplayWaitVblankStart();
    }
}
