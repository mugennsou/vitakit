//! Lets the user scroll with a finger. The content follows the finger, and slides on for a while
//! when the finger lets go.

use std::collections;

use vitakit_input::TouchEvent;

use crate::views::Views;

/// A finger that moves farther than this, in pixels, scrolls. It does not press anything then.
const DRAG_DISTANCE: f32 = 10.0;

/// How many screens it takes to measure the speed of a finger.
const MEASURED_SCREENS: usize = 5;

/// How much of its speed the content keeps from one screen to the next.
const KEPT_SPEED: f32 = 0.967;

/// The content stops when it is slower than this, in pixels per screen.
const MIN_SPEED: f32 = 0.5;

pub struct Scrolling {
    /// A finger on content that can scroll.
    finger: Option<Finger>,
    /// Content that slides on without a finger.
    slide: Option<Slide>,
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

impl Scrolling {
    pub fn new() -> Self {
        Self {
            finger: None,
            slide: None,
        }
    }

    /// Has to be called for each screen. Returns whether the finger scrolls, so that it must not
    /// press anything.
    pub fn update(&mut self, touch_event: Option<TouchEvent>, views: &mut Views) -> bool {
        self.slide_on(views);

        match touch_event {
            Some(TouchEvent::Pressed { x, y }) => self.touch(x, y, views),
            Some(TouchEvent::Moved { y, .. }) => self.follow_finger(y, views),
            Some(TouchEvent::Released) => self.release(),
            None => false,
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

    /// The content stays where it is, if it slides.
    pub fn stop(&mut self) {
        self.slide = None;
    }

    fn touch(&mut self, x: f32, y: f32, views: &Views) -> bool {
        let stopped_slide = self.slide.take();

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
