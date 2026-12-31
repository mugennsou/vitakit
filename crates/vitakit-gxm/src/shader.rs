//! The shader that fills triangles with a color. A shader is a pair of programs that run on
//! the GPU: the vertex program places the corners, and the fragment program colors the pixels.
//!
//! The programs come from libvita2d. Apps have to ship their license, which is next to them.

use std::{ffi, mem, ptr};

use vitasdk_sys::*;

use crate::{
    SCREEN_HEIGHT, SCREEN_WIDTH,
    gpu_memory::{GpuMemory, MemoryKind},
    rectangle::Vertex,
};

static VERTEX_CODE: Aligned<[u8; 344]> = Aligned(*include_bytes!("../shaders/color_v.gxp"));
static FRAGMENT_CODE: Aligned<[u8; 216]> = Aligned(*include_bytes!("../shaders/color_f.gxp"));

/// The GPU only accepts programs at an address that is a multiple of 16.
#[repr(align(16))]
struct Aligned<Code>(Code);

/// The GPU counts from -1 to 1 and upwards, in both directions from the center of the screen.
/// The vertex program multiplies positions in pixels with this matrix, which is written column
/// by column.
#[rustfmt::skip]
pub const PIXELS_TO_GPU: [f32; 16] = [
    2.0 / SCREEN_WIDTH as f32, 0.0, 0.0, 0.0,
    0.0, -2.0 / SCREEN_HEIGHT as f32, 0.0, 0.0,
    0.0, 0.0, 1.0, 0.0,
    -1.0, 1.0, 0.0, 1.0,
];

pub struct ColorShader {
    pub vertex_program: *mut SceGxmVertexProgram,
    pub fragment_program: *mut SceGxmFragmentProgram,
    /// Where the vertex program expects [`PIXELS_TO_GPU`].
    pub matrix: *const SceGxmProgramParameter,
}

impl ColorShader {
    pub fn new() -> anyhow::Result<Self> {
        let patcher = create_patcher()?;
        let vertex_code: *const SceGxmProgram = (&raw const VERTEX_CODE).cast();
        let fragment_code: *const SceGxmProgram = (&raw const FRAGMENT_CODE).cast();

        Ok(Self {
            vertex_program: create_vertex_program(patcher, vertex_code)?,
            fragment_program: create_fragment_program(patcher, fragment_code, vertex_code)?,
            matrix: find_parameter(vertex_code, c"wvp")?,
        })
    }
}

/// The patcher adapts compiled programs to the vertices and to the way that colors are mixed.
fn create_patcher() -> anyhow::Result<*mut SceGxmShaderPatcher> {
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

fn create_vertex_program(
    patcher: *mut SceGxmShaderPatcher,
    code: *const SceGxmProgram,
) -> anyhow::Result<*mut SceGxmVertexProgram> {
    let position = SceGxmVertexAttribute {
        streamIndex: 0,
        offset: mem::offset_of!(Vertex, position) as u16,
        format: SCE_GXM_ATTRIBUTE_FORMAT_F32 as u8,
        componentCount: 3,
        regIndex: find_register(code, c"aPosition")?,
    };
    let color = SceGxmVertexAttribute {
        streamIndex: 0,
        offset: mem::offset_of!(Vertex, color) as u16,
        // A byte from 0 to 255 becomes a number from 0 to 1.
        format: SCE_GXM_ATTRIBUTE_FORMAT_U8N as u8,
        componentCount: 4,
        regIndex: find_register(code, c"aColor")?,
    };
    let attributes = [position, color];
    let stream = SceGxmVertexStream {
        stride: size_of::<Vertex>() as u16,
        indexSource: SCE_GXM_INDEX_SOURCE_INDEX_16BIT as u16,
    };

    let mut program = ptr::null_mut();
    crate::check("sceGxmShaderPatcherCreateVertexProgram", unsafe {
        sceGxmShaderPatcherCreateVertexProgram(
            patcher,
            register(patcher, code)?,
            attributes.as_ptr(),
            attributes.len() as u32,
            &stream,
            1,
            &mut program,
        )
    })?;

    Ok(program)
}

/// `vertex_code` is the other program of the shader.
fn create_fragment_program(
    patcher: *mut SceGxmShaderPatcher,
    code: *const SceGxmProgram,
    vertex_code: *const SceGxmProgram,
) -> anyhow::Result<*mut SceGxmFragmentProgram> {
    // The usual way to draw something half transparent: the more alpha it has, the less is
    // left of what is behind.
    let mut blending: SceGxmBlendInfo = unsafe { mem::zeroed() };
    blending.colorMask = SCE_GXM_COLOR_MASK_ALL as u8;
    blending.set_colorFunc(SCE_GXM_BLEND_FUNC_ADD as u8);
    blending.set_colorSrc(SCE_GXM_BLEND_FACTOR_SRC_ALPHA as u8);
    blending.set_colorDst(SCE_GXM_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA as u8);
    blending.set_alphaFunc(SCE_GXM_BLEND_FUNC_ADD as u8);
    blending.set_alphaSrc(SCE_GXM_BLEND_FACTOR_ONE as u8);
    blending.set_alphaDst(SCE_GXM_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA as u8);

    let mut program = ptr::null_mut();
    crate::check("sceGxmShaderPatcherCreateFragmentProgram", unsafe {
        sceGxmShaderPatcherCreateFragmentProgram(
            patcher,
            register(patcher, code)?,
            SCE_GXM_OUTPUT_REGISTER_FORMAT_UCHAR4,
            SCE_GXM_MULTISAMPLE_NONE,
            &blending,
            vertex_code,
            &mut program,
        )
    })?;

    Ok(program)
}

fn register(
    patcher: *mut SceGxmShaderPatcher,
    code: *const SceGxmProgram,
) -> anyhow::Result<SceGxmShaderPatcherId> {
    crate::check("sceGxmProgramCheck", unsafe { sceGxmProgramCheck(code) })?;

    let mut id = ptr::null_mut();
    crate::check("sceGxmShaderPatcherRegisterProgram", unsafe {
        sceGxmShaderPatcherRegisterProgram(patcher, code, &mut id)
    })?;

    Ok(id)
}

unsafe extern "C" fn allocate_for_patcher(_: *mut ffi::c_void, size: u32) -> *mut ffi::c_void {
    unsafe { libc::malloc(size as usize) }
}

unsafe extern "C" fn free_for_patcher(_: *mut ffi::c_void, address: *mut ffi::c_void) {
    unsafe { libc::free(address) }
}

/// Finds an input of a program by its name.
fn find_parameter(
    code: *const SceGxmProgram,
    name: &ffi::CStr,
) -> anyhow::Result<*const SceGxmProgramParameter> {
    let parameter = unsafe { sceGxmProgramFindParameterByName(code, name.as_ptr()) };
    anyhow::ensure!(!parameter.is_null(), "the shader has no {name:?}");

    Ok(parameter)
}

/// Finds the place where a vertex program reads an input.
fn find_register(code: *const SceGxmProgram, name: &ffi::CStr) -> anyhow::Result<u16> {
    let parameter = find_parameter(code, name)?;

    Ok(unsafe { sceGxmProgramParameterGetResourceIndex(parameter) } as u16)
}
