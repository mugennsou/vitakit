//! Reads the buttons, the sticks, the touch screen and the keyboard of the PlayStation Vita.
//!
//! An app creates a [`Pad`] and a [`TouchScreen`] when it starts, and reads both once for each
//! picture. They answer with what the user did since the last time. A [`Keyboard`] is only there
//! while the user writes.

mod keyboard;
mod pad;
mod touch_screen;

pub use keyboard::{Keyboard, KeyboardKind, KeyboardOptions, KeyboardState};
pub use pad::{Pad, PadButton, PadEvent, Sticks};
pub use touch_screen::{TouchEvent, TouchScreen};
