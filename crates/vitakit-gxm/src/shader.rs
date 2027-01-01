//! The shaders. A shader is a pair of programs that run on the GPU: the vertex program places
//! the corners of triangles, and the fragment program colors the pixels in them.
//!
//! The programs come from libvita2d. Apps have to ship their license, which is next to them.

use std::{ffi, mem, ptr};

use vitasdk_sys::*;

use crate::{Matrix, SCREEN_HEIGHT, SCREEN_WIDTH, setup, triangles::Vertex};

static COLOR_VERTEX: Aligned<[u8; 344]> = Aligned(*include_bytes!("../shaders/color_v.gxp"));
static COLOR_FRAGMENT: Aligned<[u8; 216]> = Aligned(*include_bytes!("../shaders/color_f.gxp"));
static TEXTURE_VERTEX: Aligned<[u8; 344]> = Aligned(*include_bytes!("../shaders/texture_v.gxp"));
static TEXTURE_FRAGMENT: Aligned<[u8; 296]> =
    Aligned(*include_bytes!("../shaders/texture_tint_f.gxp"));

/// The GPU only accepts programs at an address that is a multiple of 16.
#[repr(align(16))]
struct Aligned<Code>(Code);

/// The GPU counts from -1 to 1 and upwards, in both directions from the center of the screen.
/// The vertex program multiplies positions in pixels with this matrix, which is written column
/// by column.
#[rustfmt::skip]
pub const PIXELS_TO_GPU: Matrix = [
    2.0 / SCREEN_WIDTH as f32, 0.0, 0.0, 0.0,
    0.0, -2.0 / SCREEN_HEIGHT as f32, 0.0, 0.0,
    0.0, 0.0, 1.0, 0.0,
    -1.0, 1.0, 0.0, 1.0,
];

pub struct Shaders {
    /// Fills triangles with the colors of their corners.
    pub color: Shader,
    /// Fills triangles with a texture, in one color.
    pub texture: Shader,
    /// Where the fragment program of [`Self::texture`] expects the color.
    pub texture_color: *const SceGxmProgramParameter,
}

pub struct Shader {
    pub vertex_program: *mut SceGxmVertexProgram,
    pub fragment_program: *mut SceGxmFragmentProgram,
    /// Where the vertex program expects the matrix, such as [`PIXELS_TO_GPU`].
    pub matrix: *const SceGxmProgramParameter,
}

impl Shaders {
    pub fn new() -> anyhow::Result<Self> {
        let patcher = setup::create_shader_patcher()?;

        let color_vertex: *const SceGxmProgram = (&raw const COLOR_VERTEX).cast();
        let color_fragment: *const SceGxmProgram = (&raw const COLOR_FRAGMENT).cast();
        let color_input = SceGxmVertexAttribute {
            streamIndex: 0,
            offset: mem::offset_of!(Vertex, color) as u16,
            // A byte from 0 to 255 becomes a number from 0 to 1.
            format: SCE_GXM_ATTRIBUTE_FORMAT_U8N as u8,
            componentCount: 4,
            regIndex: find_register(color_vertex, c"aColor")?,
        };

        let texture_vertex: *const SceGxmProgram = (&raw const TEXTURE_VERTEX).cast();
        let texture_fragment: *const SceGxmProgram = (&raw const TEXTURE_FRAGMENT).cast();
        let texture_input = SceGxmVertexAttribute {
            streamIndex: 0,
            offset: mem::offset_of!(Vertex, texture_place) as u16,
            format: SCE_GXM_ATTRIBUTE_FORMAT_F32 as u8,
            componentCount: 2,
            regIndex: find_register(texture_vertex, c"aTexcoord")?,
        };

        Ok(Self {
            color: Shader::new(patcher, color_vertex, color_fragment, color_input)?,
            texture: Shader::new(patcher, texture_vertex, texture_fragment, texture_input)?,
            texture_color: find_parameter(texture_fragment, c"uTintColor")?,
        })
    }
}

impl Shader {
    /// `input` is what the vertex program reads of each [`Vertex`] besides the position.
    fn new(
        patcher: *mut SceGxmShaderPatcher,
        vertex_code: *const SceGxmProgram,
        fragment_code: *const SceGxmProgram,
        input: SceGxmVertexAttribute,
    ) -> anyhow::Result<Self> {
        Ok(Self {
            vertex_program: create_vertex_program(patcher, vertex_code, input)?,
            fragment_program: create_fragment_program(patcher, fragment_code, vertex_code)?,
            matrix: find_parameter(vertex_code, c"wvp")?,
        })
    }
}

fn create_vertex_program(
    patcher: *mut SceGxmShaderPatcher,
    code: *const SceGxmProgram,
    input: SceGxmVertexAttribute,
) -> anyhow::Result<*mut SceGxmVertexProgram> {
    let position = SceGxmVertexAttribute {
        streamIndex: 0,
        offset: mem::offset_of!(Vertex, position) as u16,
        format: SCE_GXM_ATTRIBUTE_FORMAT_F32 as u8,
        componentCount: 3,
        regIndex: find_register(code, c"aPosition")?,
    };
    let attributes = [position, input];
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
