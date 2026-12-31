//! Draws glyphs into a texture, each one once.

use std::{cell::RefCell, collections, rc::Rc};

use anyhow::Context as _;

use crate::text::TextBlock;

/// The width and the height of the texture. A letter of usual size takes about 20 x 20 pixels.
const TEXTURE_SIZE: u32 = 1024;

pub struct GlyphPictures {
    fonts: Rc<RefCell<cosmic_text::FontSystem>>,
    /// Draws glyphs.
    drawer: cosmic_text::SwashCache,
    texture: vitakit_gxm::Texture,
    /// Knows which parts of the texture are still free.
    free_parts: etagere::AtlasAllocator,
    /// Glyphs that show nothing, such as a space, have no picture.
    pictures: collections::HashMap<cosmic_text::CacheKey, Option<GlyphPicture>>,
}

struct GlyphPicture {
    part: vitakit_gxm::TexturePart,
    /// Where the picture starts, from the place of the glyph.
    x: i32,
    y: i32,
}

impl GlyphPictures {
    pub fn new(fonts: Rc<RefCell<cosmic_text::FontSystem>>) -> anyhow::Result<Self> {
        let size = etagere::size2(TEXTURE_SIZE as i32, TEXTURE_SIZE as i32);

        Ok(Self {
            fonts,
            drawer: cosmic_text::SwashCache::new(),
            texture: vitakit_gxm::Texture::new(TEXTURE_SIZE, TEXTURE_SIZE)?,
            free_parts: etagere::AtlasAllocator::new(size),
            pictures: collections::HashMap::new(),
        })
    }

    /// Draws the glyphs of a text that no text before it had.
    pub fn add_missing(&mut self, text: &TextBlock) -> anyhow::Result<()> {
        for glyph in &text.glyphs {
            if !self.pictures.contains_key(&glyph.picture) {
                let picture = self.draw(glyph.picture)?;
                self.pictures.insert(glyph.picture, picture);
            }
        }

        Ok(())
    }

    /// The images that show a text, whose top left corner is at `x` and `y`.
    pub fn show(&self, text: &TextBlock, x: f32, y: f32) -> Vec<vitakit_gxm::Shape<'_>> {
        let mut images = Vec::new();
        for glyph in &text.glyphs {
            let Some(picture) = &self.pictures[&glyph.picture] else {
                continue;
            };

            images.push(vitakit_gxm::Shape::Image(vitakit_gxm::Image {
                // Images are only sharp at whole pixels.
                x: x.round() + (glyph.x + picture.x) as f32,
                y: y.round() + (glyph.y + picture.y) as f32,
                texture: &self.texture,
                part: picture.part,
                color: text.color,
            }));
        }

        images
    }

    fn draw(&mut self, glyph: cosmic_text::CacheKey) -> anyhow::Result<Option<GlyphPicture>> {
        let image = self
            .drawer
            .get_image_uncached(&mut self.fonts.borrow_mut(), glyph);
        let Some(image) = image else {
            return Ok(None);
        };
        let width = image.placement.width;
        let height = image.placement.height;
        if width == 0 || height == 0 {
            return Ok(None);
        }
        anyhow::ensure!(
            image.content == cosmic_text::SwashContent::Mask,
            "nsh-platform-vita does not support glyphs with colors yet"
        );

        let place = self
            .free_parts
            .allocate(etagere::size2(width as i32, height as i32))
            .context("the app shows more different glyphs than fit into the texture")?;
        let part = vitakit_gxm::TexturePart {
            x: place.rectangle.min.x as u32,
            y: place.rectangle.min.y as u32,
            width,
            height,
        };
        self.texture.write(part, &image.data);

        Ok(Some(GlyphPicture {
            part,
            x: image.placement.left,
            // The font counts upwards.
            y: -image.placement.top,
        }))
    }
}
