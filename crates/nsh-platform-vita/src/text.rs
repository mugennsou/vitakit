//! Turns text into pictures of glyphs, which are the shapes that a font draws for characters.
//!
//! 1. `fonts` reads the fonts of the Vita, and finds one for each character.
//! 2. `text_engine` finds the glyphs of a text and breaks them into lines. NSH asks it how
//!    large the text is, and makes room for it in the app.
//! 3. `text_block` keeps the place of each glyph. NSH hands it over with the view of the text.
//! 4. `glyph_pictures` draws each glyph once into a texture, from where the GPU copies it to
//!    all places on the screen that need it. Glyphs that are not needed anymore make room.

mod fonts;
mod glyph_pictures;
mod text_block;
mod text_engine;

pub use fonts::{Family, Fonts, Run};
pub use glyph_pictures::GlyphPictures;
pub use text_block::TextBlock;
pub use text_engine::VitaTextEngine;
