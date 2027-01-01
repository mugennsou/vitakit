//! Lets the user scroll with a finger. The content follows the finger, and slides on for a while
//! when the finger lets go. For the arrow buttons, it glides to where it should be. The sticks move
//! it as long as they are pushed.

use std::collections;

use vitakit_input::{Sticks, TouchEvent};

use crate::views::Views;

/// A finger that moves farther than this, in pixels, scrolls. It does not press anything then.
pub const DRAG_DISTANCE: f32 = 10.0;

/// How many screens it takes to measure the speed of a finger.
const MEASURED_SCREENS: usize = 5;

/// How much of its speed the content keeps from one screen to the next.
const KEPT_SPEED: f32 = 0.967;

/// The content stops when it is slower than this, in pixels per screen.
const MIN_SPEED: f32 = 0.5;

/// How many screens the content takes to glide to its place. An arrow button that is held repeats
/// about as often, so the content moves at the same speed all the time.
const GLIDE_SCREENS: u32 = 6;

/// How far a stick that is fully pushed scrolls, in pixels per screen.
const STICK_SPEED: f32 = 16.0;

pub struct Scrolling {
    /// A finger on content that can scroll.
    finger: Option<Finger>,
    /// Content that slides on without a finger.
    slide: Option<Slide>,
    /// Content that moves for an arrow button.
    glide: Option<Glide>,
}

struct Finger {
    scroll_view: nsh_core::NodeId,
    start_y: f32,
    y: f32,
    /// How far it moved for each of the last screens.
    moves: collections::VecDeque<f32>,
    is_dragging: bool,
}

struct Slide {
    scroll_view: nsh_core::NodeId,
    /// In pixels per screen. Above 0, the content moves up.
    speed: f32,
}

struct Glide {
    scroll_view: nsh_core::NodeId,
    /// How far it still has to go, in pixels. Above 0, the content moves up.
    distance: f32,
    screens_left: u32,
}

impl Scrolling {
    pub fn new() -> Self {
        Self {
            finger: None,
            slide: None,
            glide: None,
        }
    }

    /// Has to be called for each screen. Returns whether the finger scrolls, so that it must not
    /// press anything.
    pub fn update(&mut self, touch_event: Option<TouchEvent>, views: &mut Views) -> bool {
        self.slide_on(views);
        self.glide_on(views);

        match touch_event {
            Some(TouchEvent::Pressed { x, y }) => self.touch(x, y, views),
            Some(TouchEvent::Moved { y, .. }) => self.follow_finger(y, views),
            Some(TouchEvent::Released) => self.release(),
            None => false,
        }
    }

    /// Has to be called for each screen. The left stick scrolls what is on the left, and the right
    /// stick what is on the right. If only one view scrolls, both do.
    pub fn push(&mut self, sticks: Sticks, views: &mut Views) {
        if sticks.left_y == 0.0 && sticks.right_y == 0.0 {
            return;
        }

        let scroll_places = views.scroll_places();
        let left_place = scroll_places
            .iter()
            .min_by(|a, b| a.center_x().total_cmp(&b.center_x()));
        let right_place = scroll_places
            .iter()
            .max_by(|a, b| a.center_x().total_cmp(&b.center_x()));

        for (place, push) in [(left_place, sticks.left_y), (right_place, sticks.right_y)] {
            if let Some(place) = place
                && push != 0.0
            {
                self.slide = None;
                self.glide = None;
                views.scroll_by(place.id, push * STICK_SPEED);
            }
        }
    }

    fn slide_on(&mut self, views: &mut Views) {
        let Some(slide) = &mut self.slide else {
            return;
        };

        let has_moved = views.scroll_by(slide.scroll_view, slide.speed);
        slide.speed *= KEPT_SPEED;

        let is_at_end = !has_moved;
        if is_at_end || slide.speed.abs() < MIN_SPEED {
            self.slide = None;
        }
    }

    /// Scrolls by a distance, but not at once, so that the user can follow it with the eyes.
    pub fn glide(&mut self, scroll_view: nsh_core::NodeId, distance: f32) {
        self.slide = None;
        self.glide = Some(Glide {
            scroll_view,
            distance,
            screens_left: GLIDE_SCREENS,
        });
    }

    pub fn is_gliding(&self) -> bool {
        self.glide.is_some()
    }

    fn glide_on(&mut self, views: &mut Views) {
        let Some(glide) = &mut self.glide else {
            return;
        };

        let step = glide.distance / glide.screens_left as f32;
        glide.distance -= step;
        glide.screens_left -= 1;

        let is_at_end = !views.scroll_by(glide.scroll_view, step);
        if is_at_end || glide.screens_left == 0 {
            self.glide = None;
        }
    }

    /// The content stays where it is, if it slides.
    pub fn stop_sliding(&mut self) {
        self.slide = None;
    }

    fn touch(&mut self, x: f32, y: f32, views: &Views) -> bool {
        let stopped_slide = self.slide.take();
        self.glide = None;

        let touched_place = views.find_front_place(x, y);
        let Some(scroll_view) = touched_place.and_then(|place| place.scroll_view) else {
            return false;
        };

        // A finger on content that was sliding can drag it at once.
        let was_sliding = stopped_slide.is_some_and(|slide| slide.scroll_view == scroll_view);
        self.finger = Some(Finger {
            scroll_view,
            start_y: y,
            y,
            moves: collections::VecDeque::new(),
            is_dragging: was_sliding,
        });

        was_sliding
    }

    fn follow_finger(&mut self, y: f32, views: &mut Views) -> bool {
        let Some(finger) = &mut self.finger else {
            return false;
        };

        // The content moves up when the finger does, which shows what is further down.
        let distance = finger.y - y;
        finger.y = y;
        finger.moves.push_back(distance);
        if finger.moves.len() > MEASURED_SCREENS {
            finger.moves.pop_front();
        }

        if finger.is_dragging {
            views.scroll_by(finger.scroll_view, distance);
        } else {
            finger.is_dragging = (y - finger.start_y).abs() > DRAG_DISTANCE;
        }

        finger.is_dragging
    }

    fn release(&mut self) -> bool {
        let Some(finger) = self.finger.take() else {
            return false;
        };

        let speed = finger.moves.iter().sum::<f32>() / MEASURED_SCREENS as f32;
        if finger.is_dragging && speed.abs() >= MIN_SPEED {
            self.slide = Some(Slide {
                scroll_view: finger.scroll_view,
                speed,
            });
        }

        finger.is_dragging
    }
}
