//! Lets the user choose a view with the arrow buttons, and press it with the confirm button.
//!
//! The chosen view has the "focus". We only tell NSH which view that is and when it is pressed.
//! NSH changes how the view looks, and runs the code that the app has for a press.

use nsh_core::{platform, tailwind::state};

use crate::{
    pad::{PadButton, PadEvent},
    views::{Place, Views},
};

/// A view that is not straight ahead counts as farther away, by this many times the distance
/// to the side.
const SIDEWAYS_FACTOR: f32 = 3.0;

/// Small, so that it only decides between views that are equally far otherwise.
const CENTER_FACTOR: f32 = 0.01;

pub struct Focus {
    /// Tells NSH what the user does.
    nsh: nsh_engine::EngineControl,
    /// The view with the focus. None if the app has no view that can be pressed.
    view: Option<nsh_core::NodeId>,
    /// Whether the confirm button is held on it.
    is_pressed: bool,
}

impl Focus {
    pub fn new(nsh: nsh_engine::EngineControl) -> Self {
        // NSH only shows the focus to users who do not point at things.
        nsh.set_input_modality(platform::InputModality::Keyboard);

        Self {
            nsh,
            view: None,
            is_pressed: false,
        }
    }

    /// Has to be called for each screen, also without events, as the app can change its views.
    pub fn update(&mut self, events: &[PadEvent], views: &Views) {
        let places = views.pressable_places();
        self.check_view(&places);

        for event in events {
            match event {
                PadEvent::Pressed(PadButton::Up) => self.move_to(0.0, -1.0, &places),
                PadEvent::Pressed(PadButton::Down) => self.move_to(0.0, 1.0, &places),
                PadEvent::Pressed(PadButton::Left) => self.move_to(-1.0, 0.0, &places),
                PadEvent::Pressed(PadButton::Right) => self.move_to(1.0, 0.0, &places),
                PadEvent::Pressed(PadButton::Confirm) => self.press(),
                PadEvent::Released(PadButton::Confirm) => self.release(),
                PadEvent::Released(_) => {}
            }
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

    /// Moves the focus to the closest view in a direction, if there is one.
    fn move_to(&mut self, direction_x: f32, direction_y: f32, places: &[Place]) {
        // The view under a held confirm button keeps the focus until the button comes up.
        if self.is_pressed {
            return;
        }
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
            self.nsh.set_states(old_view, 0);
            // The press ends without counting.
            if self.is_pressed {
                self.send(nsh_core::EventKind::PressUp);
            }
            self.send(nsh_core::EventKind::Blur);
        }

        self.view = view;
        self.is_pressed = false;

        if let Some(new_view) = self.view {
            self.nsh.set_states(new_view, state::FOCUSED);
            self.send(nsh_core::EventKind::Focus);
        }
    }

    fn press(&mut self) {
        if let Some(view) = self.view {
            self.is_pressed = true;
            self.nsh.set_states(view, state::FOCUSED | state::PRESSED);
            self.send(nsh_core::EventKind::PressDown);
        }
    }

    /// The press counts when the button comes up, as with a mouse.
    fn release(&mut self) {
        if let Some(view) = self.view
            && self.is_pressed
        {
            self.is_pressed = false;
            self.nsh.set_states(view, state::FOCUSED);
            self.send(nsh_core::EventKind::PressUp);
            self.send(nsh_core::EventKind::Press);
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
