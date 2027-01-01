//! Textures, which hold pixels for the GPU to draw from, and images, which show a part of one.

use std::mem;

use vitasdk_sys::*;

use crate::{
    Rectangle,
    gpu_memory::{GpuMemory, MemoryKind},
    triangles::Vertex,
};

/// In the memory, the length of a row is a multiple of this.
const ROW_ALIGNMENT: u32 = 8;

/// What a texture knows about each of its pixels.
#[derive(Clone, Copy)]
pub enum PixelKind {
    /// One byte, from 0 for nothing to 255 for all of the color that the texture is drawn in.
    Strength,
    /// Four bytes: red, green, blue and alpha.
    Color,
}

/// Pixels in the memory of the GPU. [`crate::Gpu::free_texture`] gives the memory back.
pub struct Texture {
    pixels: GpuMemory,
    /// Describes the pixels to the GPU.
    pub description: SceGxmTexture,
    pixel_kind: PixelKind,
    pub width: u32,
    pub height: u32,
}

/// A part of a texture, in pixels from its top left corner.
#[derive(Clone, Copy, Debug)]
pub struct TexturePart {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// A part of a texture on the screen.
#[derive(Clone, Copy)]
pub struct Image<'a> {
    /// In pixels, from the left of the screen. If the image is as large as the part of the
    /// texture, it is only sharp at whole numbers.
    pub x: f32,
    /// In pixels, from the top of the screen.
    pub y: f32,
    /// The part of the texture is stretched to this size.
    pub width: f32,
    pub height: f32,
    pub texture: &'a Texture,
    pub part: TexturePart,
    /// Red, green, blue and alpha. Colors of the texture are multiplied with it, so white leaves
    /// them as they are.
    pub color: [u8; 4],
    /// As in [`Rectangle`].
    pub corner_radii: [f32; 4],
}

impl Texture {
    /// Creates an empty texture. No side can be longer than 4096.
    pub fn new(pixel_kind: PixelKind, width: u32, height: u32) -> anyhow::Result<Self> {
        let size = find_row_length(width) * height * pixel_kind.size();
        let mut pixels = GpuMemory::allocate(MemoryKind::Pixels, size)?;
        pixels.write(&vec![0_u8; size as usize]);
        let description = describe_pixels(&pixels, pixel_kind, width, height)?;

        Ok(Self {
            pixels,
            description,
            pixel_kind,
            width,
            height,
        })
    }

    /// Replaces the pixels of a part, row by row. The GPU can still be drawing the last two
    /// pictures. If they use this part, call [`crate::Gpu::wait_until_drawn`] first.
    pub fn write(&mut self, part: TexturePart, pixels: &[u8]) {
        let pixel_size = self.pixel_kind.size();
        assert!(part.x + part.width <= self.width && part.y + part.height <= self.height);
        assert_eq!(
            pixels.len(),
            (part.width * part.height * pixel_size) as usize
        );

        let row_length = find_row_length(self.width);
        let part_row_size = (part.width * pixel_size) as usize;
        for (index, row) in pixels.chunks(part_row_size).enumerate() {
            let y = part.y + index as u32;
            let start = (y * row_length + part.x) * pixel_size;
            self.pixels.write_at(start as usize, row);
        }
    }

    /// How much memory the texture takes, in bytes. The system gives it 256 KB at least.
    pub fn memory_size(&self) -> usize {
        self.pixels.size as usize
    }

    /// The GPU must not use the texture anymore.
    pub fn free(self) -> anyhow::Result<()> {
        self.pixels.free()
    }
}

impl PixelKind {
    /// In bytes.
    fn size(self) -> u32 {
        match self {
            Self::Strength => 1,
            Self::Color => 4,
        }
    }
}

impl<'a> Image<'a> {
    /// An image in which each pixel of the texture becomes one pixel of the screen.
    pub fn new(x: f32, y: f32, texture: &'a Texture, part: TexturePart, color: [u8; 4]) -> Self {
        Self {
            x,
            y,
            width: part.width as f32,
            height: part.height as f32,
            texture,
            part,
            color,
            corner_radii: [0.0; 4],
        }
    }

    /// Lists the corners of the pieces, four for each.
    pub fn create_vertices(&self) -> Vec<Vertex> {
        let shape = Rectangle {
            x: self.x,
            y: self.y,
            width: self.width,
            height: self.height,
            color: self.color,
            corner_radii: self.corner_radii,
        };

        // The texture has one color for the whole image, so no band can fade out.
        let mut vertices = shape.create_vertices_without_band();
        for vertex in &mut vertices {
            vertex.texture_place = self.find_texture_place(vertex.position);
        }

        vertices
    }

    /// The place in the texture that is shown at a place on the screen.
    fn find_texture_place(&self, [x, y, _]: [f32; 3]) -> [f32; 2] {
        let part_x = (x - self.x) / self.width * self.part.width as f32;
        let part_y = (y - self.y) / self.height * self.part.height as f32;

        [
            (self.part.x as f32 + part_x) / self.texture.width as f32,
            (self.part.y as f32 + part_y) / self.texture.height as f32,
        ]
    }
}

/// How many pixels a row takes in memory. The last ones can be unused.
fn find_row_length(width: u32) -> u32 {
    width.next_multiple_of(ROW_ALIGNMENT)
}

fn describe_pixels(
    pixels: &GpuMemory,
    pixel_kind: PixelKind,
    width: u32,
    height: u32,
) -> anyhow::Result<SceGxmTexture> {
    let format = match pixel_kind {
        // The byte becomes the alpha, and the color is white.
        PixelKind::Strength => SCE_GXM_TEXTURE_FORMAT_U8_R111,
        // The name lists the bytes from the last to the first.
        PixelKind::Color => SCE_GXM_TEXTURE_FORMAT_U8U8U8U8_ABGR,
    };

    let mut description = unsafe { mem::zeroed() };
    unsafe {
        crate::check(
            "sceGxmTextureInitLinear",
            sceGxmTextureInitLinear(&mut description, pixels.address, format, width, height, 0),
        )?;

        // Between two pixels, their mix is drawn. Outside of the texture, its edge goes on.
        sceGxmTextureSetMinFilter(&mut description, SCE_GXM_TEXTURE_FILTER_LINEAR);
        sceGxmTextureSetMagFilter(&mut description, SCE_GXM_TEXTURE_FILTER_LINEAR);
        sceGxmTextureSetUAddrMode(&mut description, SCE_GXM_TEXTURE_ADDR_CLAMP);
        sceGxmTextureSetVAddrMode(&mut description, SCE_GXM_TEXTURE_ADDR_CLAMP);
    }

    Ok(description)
}
