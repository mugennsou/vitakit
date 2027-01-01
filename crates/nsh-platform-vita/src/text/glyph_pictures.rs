//! Draws glyphs into textures, and keeps them there as long as they are needed.

use std::{cell::RefCell, collections, rc::Rc};

use anyhow::Context as _;
use vitakit_fonts::Fonts;

use crate::text::TextBlock;

/// The width and the height of a texture. A Chinese character of usual size takes about
/// 24 x 24 pixels, so there is room for more than fit on the screen.
const TEXTURE_SIZE: u32 = 1024;

/// The GPU can still be drawing this many earlier screens, whose glyphs have to stay.
const SCREENS_IN_WORK: u64 = 2;

pub struct GlyphPictures {
    fonts: Rc<RefCell<Fonts>>,
    /// Draws glyphs.
    drawer: cosmic_text::SwashCache,
    /// Usually one. Another is added if the glyphs of a single screen do not fit.
    textures: Vec<GlyphTexture>,
    pictures: collections::HashMap<cosmic_text::CacheKey, GlyphPicture>,
    /// Counts the screens that were drawn.
    screen_number: u64,
}

struct GlyphTexture {
    texture: vitakit_gxm::Texture,
    /// Knows which parts of the texture are still free.
    free_parts: etagere::AtlasAllocator,
}

struct GlyphPicture {
    /// None for glyphs that show nothing, such as a space.
    place: Option<PicturePlace>,
    /// The number of the last screen with this glyph.
    last_screen: u64,
}

struct PicturePlace {
    texture_index: usize,
    part: vitakit_gxm::TexturePart,
    /// Gives the part back to [`GlyphTexture::free_parts`].
    id: etagere::AllocId,
    /// Where the picture starts, from the place of the glyph.
    x: i32,
    y: i32,
}

impl GlyphPictures {
    pub fn new(fonts: Rc<RefCell<Fonts>>) -> Self {
        Self {
            fonts,
            drawer: cosmic_text::SwashCache::new(),
            textures: Vec::new(),
            pictures: collections::HashMap::new(),
            screen_number: 0,
        }
    }

    /// Has to be called before the texts of each screen are prepared.
    pub fn start_screen(&mut self) {
        self.screen_number += 1;
    }

    /// Draws the glyphs of a text that are not in a texture. All texts of a screen have to be
    /// prepared before the first is shown.
    pub fn prepare(&mut self, text: &TextBlock) -> anyhow::Result<()> {
        for glyph in &text.glyphs {
            if let Some(picture) = self.pictures.get_mut(&glyph.picture) {
                picture.last_screen = self.screen_number;
                continue;
            }

            let picture = GlyphPicture {
                place: self.draw(glyph.picture)?,
                last_screen: self.screen_number,
            };
            self.pictures.insert(glyph.picture, picture);
        }

        Ok(())
    }

    /// The images that show a text, whose top left corner is at `x` and `y`.
    pub fn show(&self, text: &TextBlock, x: f32, y: f32) -> Vec<vitakit_gxm::Shape<'_>> {
        let mut images = Vec::new();
        for glyph in &text.glyphs {
            let Some(place) = &self.pictures[&glyph.picture].place else {
                continue;
            };

            // Images are only sharp at whole pixels.
            let glyph_x = x.round() + (glyph.x + place.x) as f32;
            let glyph_y = y.round() + (glyph.y + place.y) as f32;
            let texture = &self.textures[place.texture_index].texture;

            images.push(vitakit_gxm::Shape::Image(vitakit_gxm::Image::new(
                glyph_x, glyph_y, texture, place.part, text.color,
            )));
        }

        images
    }

    fn draw(&mut self, glyph: cosmic_text::CacheKey) -> anyhow::Result<Option<PicturePlace>> {
        let image = self
            .drawer
            .get_image_uncached(&mut self.fonts.borrow_mut().system, glyph);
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

        let (texture_index, allocation) = self.make_room(width, height)?;
        let part = vitakit_gxm::TexturePart {
            x: allocation.rectangle.min.x as u32,
            y: allocation.rectangle.min.y as u32,
            width,
            height,
        };
        self.textures[texture_index]
            .texture
            .write(part, &image.data);

        Ok(Some(PicturePlace {
            texture_index,
            part,
            id: allocation.id,
            x: image.placement.left,
            // The font counts upwards.
            y: -image.placement.top,
        }))
    }

    /// Finds a free part in a texture. If there is none, glyphs that are not on the screen
    /// anymore make room. If that is not enough, there will be another texture.
    fn make_room(
        &mut self,
        width: u32,
        height: u32,
    ) -> anyhow::Result<(usize, etagere::Allocation)> {
        if let Some(room) = self.find_room(width, height) {
            return Ok(room);
        }

        self.remove_unused();
        if let Some(room) = self.find_room(width, height) {
            return Ok(room);
        }

        self.textures.push(GlyphTexture::new()?);
        self.find_room(width, height)
            .context("a glyph is larger than a texture")
    }

    fn find_room(&mut self, width: u32, height: u32) -> Option<(usize, etagere::Allocation)> {
        let size = etagere::size2(width as i32, height as i32);
        for (index, texture) in self.textures.iter_mut().enumerate() {
            if let Some(allocation) = texture.free_parts.allocate(size) {
                return Some((index, allocation));
            }
        }

        None
    }

    fn remove_unused(&mut self) {
        self.pictures.retain(|_, picture| {
            let is_used = picture.last_screen + SCREENS_IN_WORK >= self.screen_number;
            if !is_used && let Some(place) = &picture.place {
                self.textures[place.texture_index]
                    .free_parts
                    .deallocate(place.id);
            }

            is_used
        });
    }
}

impl GlyphTexture {
    fn new() -> anyhow::Result<Self> {
        let size = etagere::size2(TEXTURE_SIZE as i32, TEXTURE_SIZE as i32);

        Ok(Self {
            texture: vitakit_gxm::Texture::new(
                vitakit_gxm::PixelKind::Strength,
                TEXTURE_SIZE,
                TEXTURE_SIZE,
            )?,
            free_parts: etagere::AtlasAllocator::new(size),
        })
    }
}
