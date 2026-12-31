//! Reads the fonts of the PlayStation Vita, and finds one for each character.
//!
//! [`Fonts::draw_text`] turns a text into a picture. Apps that lay out text themselves use
//! the parts below.
//!
//! No font has all characters. So [`Fonts::split`] cuts a text into parts that one font family
//! can show, and reads the families that it needs. The crate `cosmic-text` then turns the parts
//! into lines and pictures, with [`Fonts::system`] and the name of each family.

mod draw_text;
mod fonts;

pub use fonts::{Family, Fonts, Run};
