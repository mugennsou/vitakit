//! Reads the fonts of the PlayStation Vita, and finds one for each character.
//!
//! [`Fonts::draw_text`] turns a text into a picture. Apps that lay out text themselves use
//! the parts below.
//!
//! No font has all characters. So [`Fonts::split`] cuts a text into parts that one font family
//! can show, and reads the families that it needs. The crate `cosmic-text` then turns the parts
//! into lines and pictures, with [`Fonts::system`] and what
//! [`Fonts::find_closest`] says about each family.
//!
//! Apps can bring their own fonts along with [`Fonts::add_app_font`].

mod draw_text;
mod fonts;

pub use fonts::{Family, Fonts, Run};
