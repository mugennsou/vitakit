//! Reads the buttons and the touch screen of the PlayStation Vita.
//!
//! An app creates a [`Pad`] and a [`TouchScreen`] when it starts, and reads both once for each
//! picture. They answer with what the user did since the last time.

mod pad;
mod touch_screen;

pub use pad::{Pad, PadButton, PadEvent};
pub use touch_screen::{TouchEvent, TouchScreen};
