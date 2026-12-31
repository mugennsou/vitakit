//! Lets the user press views: with the arrow buttons and the confirm button, or with a finger.
//! Both ways choose a view first, and then share the functions `press` and `release`.
//!
//! The chosen view has the "focus". We only tell NSH which view that is and when it is pressed.
//! NSH changes how the view looks, and runs the code that the app has for a press.

use nsh_core::{platform, tailwind::state};
use vitakit_input::{PadButton, PadEvent, TouchEvent};

use crate::views::{Place, Views};

/// A view that is not straight ahead counts as farther away, by this many times the distance
/// to the side.
const SIDEWAYS_FACTOR: f32 = 3.0;

/// Small, so that it only decides between views that are equally far otherwise.
const CENTER_FACTOR: f32 = 0.01;

pub struct Focus {
    /// Tells NSH what the user does.
    nsh: nsh_engine::EngineControl,
    /// The button that presses the view with the focus.
    confirm_button: PadButton,
    /// The view with the focus. None if the app has no view that can be pressed.
    view: Option<nsh_core::NodeId>,
    /// What holds the view down at the moment.
    pressed_with: Option<PressedWith>,
}

/// While one of them holds a view down, the other does nothing.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PressedWith {
    ConfirmButton,
    Finger,
}

impl Focus {
    pub fn new(nsh: nsh_engine::EngineControl, confirm_button: PadButton) -> Self {
        // NSH shows the focus to users who press buttons, and not to those who use a finger.
        nsh.set_input_modality(platform::InputModality::Keyboard);

        Self {
            nsh,
            confirm_button,
            view: None,
            pressed_with: None,
        }
    }

    /// Has to be called for each screen, also without events, as the app can change its views.
    pub fn update(
        &mut self,
        pad_events: &[PadEvent],
        touch_event: Option<TouchEvent>,
        views: &Views,
    ) {
        let places = views.pressable_places();
        self.check_view(&places);

        for event in pad_events {
            match event {
                PadEvent::Pressed(button) => self.press_button(*button, &places),
                PadEvent::Released(button) if *button == self.confirm_button => {
                    self.release(PressedWith::ConfirmButton);
                }
                PadEvent::Released(_) => {}
            }
        }

        match touch_event {
            Some(TouchEvent::Pressed { x, y }) => self.touch(views.find_touched(x, y)),
            Some(TouchEvent::Moved { x, y }) => self.check_finger(x, y, &places),
            Some(TouchEvent::Released) => self.release(PressedWith::Finger),
            None => {}
        }
    }

    /// Gives the focus to the first view if none has it, or if the one that had it cannot be
    /// pressed anymore.
    fn check_view(&mut self, places: &[Place]) {
        let is_there = places.iter().any(|place| Some(place.id) == self.view);
        if !is_there {
            self.set_view(places.first().map(|place| place.id));
        }
    }

    fn press_button(&mut self, button: PadButton, places: &[Place]) {
        // The view that is held down keeps the focus until it is released.
        if self.pressed_with.is_some() {
            return;
        }
        self.nsh
            .set_input_modality(platform::InputModality::Keyboard);

        match button {
            PadButton::Up => self.move_to(0.0, -1.0, places),
            PadButton::Down => self.move_to(0.0, 1.0, places),
            PadButton::Left => self.move_to(-1.0, 0.0, places),
            PadButton::Right => self.move_to(1.0, 0.0, places),
            _ if button == self.confirm_button => self.press(PressedWith::ConfirmButton),
            _ => {}
        }
    }

    /// Gives the focus to the view under the finger, and presses it.
    fn touch(&mut self, touched_view: Option<nsh_core::NodeId>) {
        if self.pressed_with.is_some() {
            return;
        }
        let Some(view) = touched_view else {
            return;
        };

        self.nsh
            .set_input_modality(platform::InputModality::Pointer);

        // NSH decides whether to show the focus when a view gets it. So a view that has it
        // already has to lose it first.
        self.nsh.set_states(view, 0);
        self.set_view(Some(view));
        self.press(PressedWith::Finger);
    }

    /// The press ends without counting when the finger leaves the view.
    fn check_finger(&mut self, x: f32, y: f32, places: &[Place]) {
        if self.pressed_with != Some(PressedWith::Finger) {
            return;
        }

        let is_on_view = places
            .iter()
            .any(|place| Some(place.id) == self.view && place.contains(x, y));
        if !is_on_view {
            self.end_press();
        }
    }

    /// Moves the focus to the closest view in a direction, if there is one.
    fn move_to(&mut self, direction_x: f32, direction_y: f32, places: &[Place]) {
        let Some(from) = places.iter().find(|place| Some(place.id) == self.view) else {
            return;
        };

        let mut closest = None;
        let mut closest_distance = f32::INFINITY;
        for place in places {
            if let Some(distance) = find_distance(from, place, direction_x, direction_y)
                && distance < closest_distance
            {
                closest = Some(place.id);
                closest_distance = distance;
            }
        }

        if closest.is_some() {
            self.set_view(closest);
        }
    }

    fn set_view(&mut self, view: Option<nsh_core::NodeId>) {
        if self.view == view {
            return;
        }

        if let Some(old_view) = self.view {
            self.end_press();
            self.nsh.set_states(old_view, 0);
            self.send(nsh_core::EventKind::Blur);
        }

        self.view = view;
        if let Some(new_view) = self.view {
            self.nsh.set_states(new_view, state::FOCUSED);
            self.send(nsh_core::EventKind::Focus);
        }
    }

    fn press(&mut self, pressed_with: PressedWith) {
        if let Some(view) = self.view {
            self.pressed_with = Some(pressed_with);
            self.nsh.set_states(view, state::FOCUSED | state::PRESSED);
            self.send(nsh_core::EventKind::PressDown);
        }
    }

    /// The press counts when the button or the finger comes up, as with a mouse.
    fn release(&mut self, pressed_with: PressedWith) {
        if self.pressed_with == Some(pressed_with) {
            self.end_press();
            self.send(nsh_core::EventKind::Press);
        }
    }

    /// Ends a press, if there is one. It has not counted yet.
    fn end_press(&mut self) {
        if let Some(view) = self.view
            && self.pressed_with.is_some()
        {
            self.pressed_with = None;
            self.nsh.set_states(view, state::FOCUSED);
            self.send(nsh_core::EventKind::PressUp);
        }
    }

    /// Sends an event to the view with the focus. NSH runs the code that the app has for it.
    fn send(&self, event: nsh_core::EventKind) {
        if let Some(view) = self.view {
            self.nsh
                .dispatch_event(view, event, nsh_core::EventPayload::None);
        }
    }
}

/// How far it is from one view to another in a direction, which is 1 or -1 along one axis and 0
/// along the other. None if the other view is not in that direction.
fn find_distance(from: &Place, to: &Place, direction_x: f32, direction_y: f32) -> Option<f32> {
    let x = to.center_x() - from.center_x();
    let y = to.center_y() - from.center_y();

    // The center of the other view has to be past the edge of this one.
    let ahead = x * direction_x + y * direction_y;
    let edge = (from.width * direction_x + from.height * direction_y).abs() / 2.0;
    if ahead <= edge {
        return None;
    }

    // The free space between the views to the side. There is none if one is straight ahead of
    // the other, even if one is much wider.
    let space_x = x.abs() - (from.width + to.width) / 2.0;
    let space_y = y.abs() - (from.height + to.height) / 2.0;
    let sideways = match direction_x == 0.0 {
        true => space_x.max(0.0),
        false => space_y.max(0.0),
    };

    // Of two views that are equally far, the one whose center is closer wins.
    let center_offset = (x * direction_y).abs() + (y * direction_x).abs();

    Some(ahead + sideways * SIDEWAYS_FACTOR + center_offset * CENTER_FACTOR)
}
