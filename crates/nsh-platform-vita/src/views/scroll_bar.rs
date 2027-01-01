//! The bar at the right edge of a view that scrolls. It tells the user how long the content is and
//! which part of it they see. It appears when the content moves, and disappears soon after.

use super::{Place, Scroll};

/// How many screens the bar stays after the content has stopped, which takes a second.
const SHOWN_SCREENS: u32 = 60;

/// How many screens the bar then takes to disappear.
const FADING_SCREENS: u32 = 20;

/// In pixels, as all sizes here.
const THICKNESS: f32 = 4.0;

/// The space between the bar and the edges of the view.
const MARGIN: f32 = 3.0;

/// The bar of very long content would be too short to see.
const MIN_LENGTH: f32 = 24.0;

/// A grey that is visible in front of both dark and light content, which shines through.
const COLOR: [u8; 4] = [0x88, 0x88, 0x88, 0xc0];

#[derive(Default)]
pub struct ScrollBar {
    /// The app does not want a bar here.
    pub is_turned_off: bool,
    /// Whether there is more content than the view can show.
    is_needed: bool,
    /// Until the bar is gone.
    screens_left: u32,
}

impl ScrollBar {
    pub fn show(&mut self) {
        self.screens_left = SHOWN_SCREENS + FADING_SCREENS;
    }

    /// Has to be called when the size of the view or its content changes. Shows the bar when the
    /// content starts to be too long, such as on a page that opens, so that the user notices.
    pub fn set_needed(&mut self, is_needed: bool) {
        if is_needed && !self.is_needed {
            self.show();
        }
        self.is_needed = is_needed;
    }

    /// Has to be called for each screen. Returns whether the bar looks different now.
    pub fn fade(&mut self) -> bool {
        let is_fading = self.is_visible() && self.screens_left <= FADING_SCREENS;
        self.screens_left = self.screens_left.saturating_sub(1);

        is_fading
    }

    pub fn is_visible(&self) -> bool {
        self.is_needed && !self.is_turned_off && self.screens_left > 0
    }

    /// From 0 for invisible to 1.
    fn opacity(&self) -> f32 {
        (self.screens_left as f32 / FADING_SCREENS as f32).min(1.0)
    }
}

/// `place` is where the view is that scrolls.
pub fn find_shape(scroll: &Scroll, place: &Place) -> vitakit_gxm::Shape<'static> {
    let track_length = (place.height - MARGIN * 2.0).max(0.0);
    let shown_part = place.height / scroll.content_height;
    let length = (track_length * shown_part)
        .max(MIN_LENGTH)
        .min(track_length);

    let scrolled_part = scroll.offset / (scroll.content_height - place.height);
    let distance = (track_length - length) * scrolled_part;

    let [red, green, blue, alpha] = COLOR;
    let opacity = scroll.bar.opacity() * place.opacity;

    vitakit_gxm::Shape::Rectangle(vitakit_gxm::Rectangle {
        x: place.x + place.width - MARGIN - THICKNESS,
        y: place.y + MARGIN + distance,
        width: THICKNESS,
        height: length,
        color: [red, green, blue, (f32::from(alpha) * opacity).round() as u8],
        corner_radii: [THICKNESS.min(length) / 2.0; 4],
    })
}
