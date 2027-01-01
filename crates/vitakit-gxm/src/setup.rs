//! Prepares the GPU, once, when it is started. These are fixed steps with fixed numbers that are
//! known to work on a real Vita. Drawing something new does not change them.

use std::{ffi, mem, ptr};

use vitasdk_sys::*;

use crate::{
    SCREEN_HEIGHT, SCREEN_WIDTH,
    gpu::FRAME_COUNT,
    gpu_memory::{GpuMemory, MemoryKind},
};

/// The GPU works on squares of this many pixels.
const TILE_SIZE: u32 = 32;

/// The size of the memory where the context keeps its own state.
const CONTEXT_STATE_SIZE: usize = 2 * 1024;

/// What the GPU needs to draw a picture, besides the pixels. All frames share it.
pub struct RenderTarget {
    pub target: *mut SceGxmRenderTarget,
    pub depth_surface: SceGxmDepthStencilSurface,
}

/// Starts the system library, which has to happen before anything else.
pub fn start_library() -> anyhow::Result<()> {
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

/// The context takes the commands for the GPU.
pub fn create_context() -> anyhow::Result<*mut SceGxmContext> {
    // `leak` keeps the memory until the app ends, as the system goes on using it.
    let state = vec![0_u64; CONTEXT_STATE_SIZE / size_of::<u64>()].leak();
    let commands = GpuMemory::allocate(MemoryKind::Data, 128 * 1024)?;
    let vertex_data = GpuMemory::allocate(MemoryKind::Data, 2 * 1024 * 1024)?;
    let fragment_data = GpuMemory::allocate(MemoryKind::Data, 512 * 1024)?;
    let fragment_code = GpuMemory::allocate(MemoryKind::FragmentCode, 16 * 1024)?;

    let parameters = SceGxmContextParams {
        hostMem: state.as_mut_ptr().cast(),
        hostMemSize: CONTEXT_STATE_SIZE as u32,
        vdmRingBufferMem: commands.address,
        vdmRingBufferMemSize: commands.size,
        vertexRingBufferMem: vertex_data.address,
        vertexRingBufferMemSize: vertex_data.size,
        fragmentRingBufferMem: fragment_data.address,
        fragmentRingBufferMemSize: fragment_data.size,
        fragmentUsseRingBufferMem: fragment_code.address,
        fragmentUsseRingBufferMemSize: fragment_code.size,
        fragmentUsseRingBufferOffset: fragment_code.code_offset,
    };
    let mut context = ptr::null_mut();
    crate::check("sceGxmCreateContext", unsafe {
        sceGxmCreateContext(&parameters, &mut context)
    })?;

    Ok(context)
}

pub fn create_render_target() -> anyhow::Result<RenderTarget> {
    Ok(RenderTarget {
        target: create_target()?,
        depth_surface: create_depth_surface()?,
    })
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

/// A place for the depth of each pixel. At the start of a picture, the GPU sets all of them to the
/// farthest depth by itself.
fn create_depth_surface() -> anyhow::Result<SceGxmDepthStencilSurface> {
    let width = SCREEN_WIDTH.next_multiple_of(TILE_SIZE);
    let height = SCREEN_HEIGHT.next_multiple_of(TILE_SIZE);
    let bytes_per_pixel = 4;
    let size = width * height * bytes_per_pixel;
    let depth = GpuMemory::allocate(MemoryKind::Data, size)?;
    let stencil = GpuMemory::allocate(MemoryKind::Data, size)?;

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

/// The patcher adapts compiled programs to the vertices and to the way that colors are mixed.
pub fn create_shader_patcher() -> anyhow::Result<*mut SceGxmShaderPatcher> {
    let data = GpuMemory::allocate(MemoryKind::Data, 64 * 1024)?;
    let vertex_code = GpuMemory::allocate(MemoryKind::VertexCode, 64 * 1024)?;
    let fragment_code = GpuMemory::allocate(MemoryKind::FragmentCode, 64 * 1024)?;

    let parameters = SceGxmShaderPatcherParams {
        hostAllocCallback: Some(allocate_for_patcher),
        hostFreeCallback: Some(free_for_patcher),
        bufferMem: data.address,
        bufferMemSize: data.size,
        vertexUsseMem: vertex_code.address,
        vertexUsseMemSize: vertex_code.size,
        vertexUsseOffset: vertex_code.code_offset,
        fragmentUsseMem: fragment_code.address,
        fragmentUsseMemSize: fragment_code.size,
        fragmentUsseOffset: fragment_code.code_offset,
        // The other callbacks are for programs that hand out this memory themselves.
        ..unsafe { mem::zeroed() }
    };
    let mut patcher = ptr::null_mut();
    crate::check("sceGxmShaderPatcherCreate", unsafe {
        sceGxmShaderPatcherCreate(&parameters, &mut patcher)
    })?;

    Ok(patcher)
}

unsafe extern "C" fn allocate_for_patcher(_: *mut ffi::c_void, size: u32) -> *mut ffi::c_void {
    unsafe { libc::malloc(size as usize) }
}

unsafe extern "C" fn free_for_patcher(_: *mut ffi::c_void, address: *mut ffi::c_void) {
    unsafe { libc::free(address) }
}
