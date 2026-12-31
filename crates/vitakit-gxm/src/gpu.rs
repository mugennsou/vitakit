//! Starts the GPU, shows pictures and stops the GPU again.

use std::{ffi, ptr};

use vitasdk_sys::*;

use crate::{SCREEN_HEIGHT, SCREEN_WIDTH, frame::Frame};

/// One frame is on the screen, one waits for its turn and one is drawn.
const FRAME_COUNT: usize = 3;

/// The GPU, from its start until this value is dropped. There can be only one at a time.
pub struct Gpu {
    frames: Vec<Frame>,
    /// The index of the frame that is drawn next.
    next_frame: usize,
}

impl Gpu {
    pub fn start() -> anyhow::Result<Self> {
        initialize()?;

        // Exists before its frames, so that the GPU is stopped if one cannot be created.
        let mut gpu = Self {
            frames: Vec::new(),
            next_frame: 0,
        };
        for _ in 0..FRAME_COUNT {
            gpu.frames.push(Frame::new()?);
        }

        Ok(gpu)
    }

    /// Fills the screen with a color, given as red, green and blue. Waits while two earlier
    /// pictures are not on the screen yet.
    pub fn show_color(&mut self, color: [u8; 3]) -> anyhow::Result<()> {
        let previous_frame = &self.frames[(self.next_frame + FRAME_COUNT - 1) % FRAME_COUNT];
        let frame = &self.frames[self.next_frame];

        frame.fill(color)?;
        frame.show_after(previous_frame)?;

        self.next_frame = (self.next_frame + 1) % FRAME_COUNT;

        Ok(())
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        unsafe {
            sceGxmTransferFinish();
            sceGxmDisplayQueueFinish();

            // The last frame is still visible. Turn the screen black before it is freed.
            sceDisplaySetFrameBuf(ptr::null(), SCE_DISPLAY_SETBUF_NEXTFRAME);
            sceDisplayWaitVblankStart();
        }

        self.frames.clear();

        unsafe { sceGxmTerminate() };
    }
}

fn initialize() -> anyhow::Result<()> {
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
