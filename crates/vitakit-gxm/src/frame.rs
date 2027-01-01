//! One picture of the size of the screen.

use std::{ffi, mem, ptr};

use vitasdk_sys::*;

use crate::{
    SCREEN_HEIGHT, SCREEN_WIDTH,
    gpu_memory::{GpuMemory, MemoryKind},
    triangles::Vertex,
};

const BYTES_PER_PIXEL: u32 = 4;

/// Enough for most pictures. A frame gets more when it needs it.
const FIRST_VERTICES_SIZE: u32 = 1024 * 1024;

pub struct Frame {
    pixels: GpuMemory,
    /// Describes the pixels to the GPU.
    pub surface: SceGxmColorSurface,
    /// What is drawn on the frame. The GPU reads it until it has drawn the frame.
    pub vertices: GpuMemory,
    /// Makes the GPU wait while the frame is on the screen, and the screen wait while the
    /// GPU draws the frame.
    pub sync_object: *mut SceGxmSyncObject,
    /// A number that the GPU writes to an address when it has drawn the frame.
    drawn: SceGxmNotification,
}

impl Frame {
    /// `index` is different for each frame.
    pub fn new(index: usize) -> anyhow::Result<Self> {
        let pixels = GpuMemory::allocate(
            MemoryKind::Pixels,
            SCREEN_WIDTH * SCREEN_HEIGHT * BYTES_PER_PIXEL,
        )?;
        let surface = describe_pixels(&pixels)?;
        let vertices = GpuMemory::allocate(MemoryKind::Data, FIRST_VERTICES_SIZE)?;

        // The system has a place for these numbers, with room for many more than one a frame.
        let drawn = SceGxmNotification {
            address: unsafe { sceGxmGetNotificationRegion().add(index) },
            value: 0,
        };
        unsafe { drawn.address.write_volatile(drawn.value) };

        let mut sync_object = ptr::null_mut();
        crate::check("sceGxmSyncObjectCreate", unsafe {
            sceGxmSyncObjectCreate(&mut sync_object)
        })?;

        Ok(Self {
            pixels,
            surface,
            vertices,
            sync_object,
            drawn,
        })
    }

    /// Waits until the GPU does not need the vertices anymore.
    pub fn wait_until_drawn(&self) -> anyhow::Result<()> {
        crate::check("sceGxmNotificationWait", unsafe {
            sceGxmNotificationWait(&self.drawn)
        })
    }

    /// Replaces the vertices. The GPU must have drawn the frame.
    pub fn write_vertices(&mut self, vertices: &[Vertex]) -> anyhow::Result<()> {
        let size = size_of_val(vertices) as u32;
        if size > self.vertices.size {
            // Twice the size, so that a picture that grows slowly does not need this each time.
            let larger = GpuMemory::allocate(MemoryKind::Data, size.max(2 * self.vertices.size))?;
            mem::replace(&mut self.vertices, larger).free()?;
        }

        self.vertices.write(vertices);

        Ok(())
    }

    /// What the GPU should write when it has drawn the frame. The number is a new one each
    /// time, to tell the pictures apart.
    pub fn next_notification(&mut self) -> &SceGxmNotification {
        self.drawn.value = self.drawn.value.wrapping_add(1);

        &self.drawn
    }

    /// Lets the system draw its open dialog in front of everything.
    pub fn draw_dialog(&self) -> anyhow::Result<()> {
        let settings = SceCommonDialogUpdateParam {
            renderTarget: SceCommonDialogRenderTargetInfo {
                depthSurfaceData: ptr::null_mut(),
                colorSurfaceData: self.pixels.address,
                surfaceType: SCE_GXM_COLOR_SURFACE_LINEAR,
                colorFormat: SCE_GXM_COLOR_FORMAT_A8B8G8R8,
                width: SCREEN_WIDTH,
                height: SCREEN_HEIGHT,
                strideInPixels: SCREEN_WIDTH,
                reserved: [0; 32],
            },
            displaySyncObject: self.sync_object,
            reserved: [0; 32],
        };

        crate::check("sceCommonDialogUpdate", unsafe {
            sceCommonDialogUpdate(&settings)
        })
    }

    /// Queues the frame for the screen, where it replaces the previous one.
    pub fn show_after(&self, previous_sync_object: *mut SceGxmSyncObject) -> anyhow::Result<()> {
        // The system copies the address, and passes it on when it is the frame's turn.
        let address: *mut ffi::c_void = self.pixels.address;
        let queued = unsafe {
            sceGxmDisplayQueueAddEntry(
                previous_sync_object,
                self.sync_object,
                (&raw const address).cast(),
            )
        };

        crate::check("sceGxmDisplayQueueAddEntry", queued)
    }
}

fn describe_pixels(pixels: &GpuMemory) -> anyhow::Result<SceGxmColorSurface> {
    let mut surface = unsafe { mem::zeroed() };
    crate::check("sceGxmColorSurfaceInit", unsafe {
        sceGxmColorSurfaceInit(
            &mut surface,
            SCE_GXM_COLOR_FORMAT_A8B8G8R8,
            SCE_GXM_COLOR_SURFACE_LINEAR,
            SCE_GXM_COLOR_SURFACE_SCALE_NONE,
            SCE_GXM_OUTPUT_REGISTER_SIZE_32BIT,
            SCREEN_WIDTH,
            SCREEN_HEIGHT,
            SCREEN_WIDTH,
            pixels.address,
        )
    })?;

    Ok(surface)
}
