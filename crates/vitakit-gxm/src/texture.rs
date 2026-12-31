//! Textures, which hold pixels for the GPU to draw from, and images, which show a part of one.

use std::mem;

use vitasdk_sys::*;

use crate::{
    gpu_memory::{GpuMemory, MemoryKind},
    triangles::Vertex,
};

/// The GPU reads rows whose length is a multiple of this.
const ROW_ALIGNMENT: u32 = 8;

/// Pixels without colors. Each pixel is one byte, from 0 for nothing to 255 for all of the
/// color that the texture is drawn in. Its memory is not freed before the app ends.
pub struct Texture {
    pixels: GpuMemory,
    /// Describes the pixels to the GPU.
    pub description: SceGxmTexture,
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

/// A part of a texture on the screen. Each pixel of the texture becomes one pixel of the screen.
#[derive(Clone, Copy)]
pub struct Image<'a> {
    /// In pixels, from the left of the screen. The image is only sharp at whole numbers.
    pub x: f32,
    /// In pixels, from the top of the screen.
    pub y: f32,
    pub texture: &'a Texture,
    pub part: TexturePart,
    /// Red, green, blue and alpha.
    pub color: [u8; 4],
}

impl Texture {
    /// Creates an empty texture. No side can be longer than 4096, and the width has to be a
    /// multiple of 8.
    pub fn new(width: u32, height: u32) -> anyhow::Result<Self> {
        anyhow::ensure!(
            width.is_multiple_of(ROW_ALIGNMENT),
            "the width of a texture has to be a multiple of {ROW_ALIGNMENT}, not {width}"
        );

        let mut pixels = GpuMemory::allocate(MemoryKind::Pixels, width * height)?;
        pixels.write(&vec![0_u8; (width * height) as usize]);
        let description = describe_pixels(&pixels, width, height)?;

        Ok(Self {
            pixels,
            description,
            width,
            height,
        })
    }

    /// Replaces the pixels of a part, row by row. The GPU can still be drawing the last two
    /// pictures. If they use this part, call [`crate::Gpu::wait_until_drawn`] first.
    pub fn write(&mut self, part: TexturePart, pixels: &[u8]) {
        assert!(part.x + part.width <= self.width && part.y + part.height <= self.height);
        assert_eq!(pixels.len(), (part.width * part.height) as usize);

        for (index, row) in pixels.chunks(part.width as usize).enumerate() {
            let y = part.y + index as u32;
            self.pixels
                .write_at((y * self.width + part.x) as usize, row);
        }
    }
}

impl Image<'_> {
    /// The four corners, clockwise from the top left.
    pub fn create_vertices(&self) -> [Vertex; 4] {
        let width = self.part.width;
        let height = self.part.height;

        [[0, 0], [width, 0], [width, height], [0, height]].map(|[x, y]| {
            let position = [self.x + x as f32, self.y + y as f32];
            let texture_place = [
                (self.part.x + x) as f32 / self.texture.width as f32,
                (self.part.y + y) as f32 / self.texture.height as f32,
            ];

            Vertex::new(position, self.color, texture_place)
        })
    }
}

fn describe_pixels(pixels: &GpuMemory, width: u32, height: u32) -> anyhow::Result<SceGxmTexture> {
    let mut description = unsafe { mem::zeroed() };
    unsafe {
        crate::check(
            "sceGxmTextureInitLinear",
            sceGxmTextureInitLinear(
                &mut description,
                pixels.address,
                // The byte becomes the alpha, and the color is white.
                SCE_GXM_TEXTURE_FORMAT_U8_R111,
                width,
                height,
                0,
            ),
        )?;

        // Between two pixels, their mix is drawn. Outside of the texture, its edge goes on.
        sceGxmTextureSetMinFilter(&mut description, SCE_GXM_TEXTURE_FILTER_LINEAR);
        sceGxmTextureSetMagFilter(&mut description, SCE_GXM_TEXTURE_FILTER_LINEAR);
        sceGxmTextureSetUAddrMode(&mut description, SCE_GXM_TEXTURE_ADDR_CLAMP);
        sceGxmTextureSetVAddrMode(&mut description, SCE_GXM_TEXTURE_ADDR_CLAMP);
    }

    Ok(description)
}
