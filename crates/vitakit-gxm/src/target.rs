//! What the GPU needs to draw a picture, besides the pixels. All frames share it.

use std::{mem, ptr};

use vitasdk_sys::*;

use crate::{
    SCREEN_HEIGHT, SCREEN_WIDTH,
    gpu_memory::{GpuMemory, MemoryKind},
};

/// The GPU works on squares of this many pixels.
const TILE_SIZE: u32 = 32;

pub struct RenderTarget {
    pub target: *mut SceGxmRenderTarget,
    pub depth_surface: SceGxmDepthStencilSurface,
}

impl RenderTarget {
    pub fn new() -> anyhow::Result<Self> {
        Ok(Self {
            target: create_target()?,
            depth_surface: create_depth_surface()?,
        })
    }
}

fn create_target() -> anyhow::Result<*mut SceGxmRenderTarget> {
    let parameters = SceGxmRenderTargetParams {
        flags: 0,
        width: SCREEN_WIDTH as u16,
        height: SCREEN_HEIGHT as u16,
        scenesPerFrame: 1,
        multisampleMode: SCE_GXM_MULTISAMPLE_NONE as u16,
        multisampleLocations: 0,
        // Lets the system allocate the memory.
        driverMemBlock: -1,
    };
    let mut target = ptr::null_mut();
    crate::check("sceGxmCreateRenderTarget", unsafe {
        sceGxmCreateRenderTarget(&parameters, &mut target)
    })?;

    Ok(target)
}

/// The GPU wants a place for the depth of each pixel, although nothing here uses the depth.
fn create_depth_surface() -> anyhow::Result<SceGxmDepthStencilSurface> {
    let width = SCREEN_WIDTH.next_multiple_of(TILE_SIZE);
    let height = SCREEN_HEIGHT.next_multiple_of(TILE_SIZE);
    let depth = GpuMemory::allocate(MemoryKind::Data, width * height * 4)?;
    let stencil = GpuMemory::allocate(MemoryKind::Data, width * height * 4)?;

    let mut surface = unsafe { mem::zeroed() };
    crate::check("sceGxmDepthStencilSurfaceInit", unsafe {
        sceGxmDepthStencilSurfaceInit(
            &mut surface,
            SCE_GXM_DEPTH_STENCIL_FORMAT_S8D24,
            SCE_GXM_DEPTH_STENCIL_SURFACE_TILED,
            width,
            depth.address,
            stencil.address,
        )
    })?;

    Ok(surface)
}
