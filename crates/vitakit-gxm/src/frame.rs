//! One picture of the size of the screen.

use std::{ffi, ptr};

use vitasdk_sys::*;

use crate::{SCREEN_HEIGHT, SCREEN_WIDTH, video_memory::VideoMemory};

const BYTES_PER_PIXEL: u32 = 4;

pub struct Frame {
    pixels: VideoMemory,
    /// Makes the GPU wait while the frame is on the screen, and the screen wait while the
    /// GPU draws the frame.
    sync_object: *mut SceGxmSyncObject,
}

impl Frame {
    pub fn new() -> anyhow::Result<Self> {
        let pixels = VideoMemory::allocate(SCREEN_WIDTH * SCREEN_HEIGHT * BYTES_PER_PIXEL)?;

        let mut sync_object = ptr::null_mut();
        crate::check("sceGxmSyncObjectCreate", unsafe {
            sceGxmSyncObjectCreate(&mut sync_object)
        })?;

        Ok(Self {
            pixels,
            sync_object,
        })
    }

    /// Tells the GPU to fill the frame with a color, and does not wait for it.
    pub fn fill(&self, [red, green, blue]: [u8; 3]) -> anyhow::Result<()> {
        let filled = unsafe {
            sceGxmTransferFill(
                u32::from_le_bytes([red, green, blue, 255]),
                SCE_GXM_TRANSFER_FORMAT_U8U8U8U8_ABGR,
                self.pixels.address(),
                0,
                0,
                SCREEN_WIDTH,
                SCREEN_HEIGHT,
                (SCREEN_WIDTH * BYTES_PER_PIXEL) as i32,
                self.sync_object,
                SCE_GXM_TRANSFER_FRAGMENT_SYNC,
                ptr::null(),
            )
        };

        crate::check("sceGxmTransferFill", filled)
    }

    /// Queues the frame for the screen, where it replaces the previous one.
    pub fn show_after(&self, previous_frame: &Self) -> anyhow::Result<()> {
        // The system copies the address, and passes it on when it is the frame's turn.
        let address: *mut ffi::c_void = self.pixels.address();
        let queued = unsafe {
            sceGxmDisplayQueueAddEntry(
                previous_frame.sync_object,
                self.sync_object,
                (&raw const address).cast(),
            )
        };

        crate::check("sceGxmDisplayQueueAddEntry", queued)
    }
}

impl Drop for Frame {
    fn drop(&mut self) {
        unsafe { sceGxmSyncObjectDestroy(self.sync_object) };
    }
}
