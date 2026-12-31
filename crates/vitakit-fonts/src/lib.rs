//! Reads the fonts of the PlayStation Vita, and finds one for each character.
//!
//! No font has all characters. So [`Fonts::split`] cuts a text into parts that one font family
//! can show, and reads the families that it needs. The crate `cosmic-text` then turns the parts
//! into lines and pictures, with [`Fonts::system`] and the name of each family.

mod fonts;

pub use fonts::{Family, Fonts, Run};
