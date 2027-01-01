//! Lets the user press views: with the arrow buttons and the confirm button, or with a finger.
//! Both ways choose a view first, and then share the functions `press` and `release`.
//!
//! The chosen view has the "focus". We only tell NSH which view that is and when it is pressed.
//! NSH changes how the view looks, and runs the code that the app has for a press.

use std::time;

use nsh_core::{platform, tailwind::state};
use vitakit_input::{PadButton, PadEvent, TouchEvent};

use crate::{
    scrolling::{DRAG_DISTANCE, Scrolling},
    views::{Place, Views},
};

/// How many screens a finger has to stay on content that can scroll until it presses. Before that,
/// it can still be about to scroll.
const SCREENS_BEFORE_PRESS: u32 = 8;

/// How long a press is shown at least. A short touch would not be seen otherwise.
const SHOWN_PRESS: time::Duration = time::Duration::from_millis(80);

/// How far an arrow button scrolls if there is no view to go to, in pixels.
const SCROLL_DISTANCE: f32 = 200.0;

/// A view that is not straight ahead counts as farther away, by this many times the distance
/// to the side.
const SIDEWAYS_FACTOR: f32 = 3.0;

/// Small, so that it only decides between views that are equally far otherwise.
const CENTER_FACTOR: f32 = 0.01;

/// How many views to remember that had the focus.
const MAX_EARLIER_VIEWS: usize = 100;

pub struct Focus {
    /// Tells NSH what the user does.
    nsh: nsh_engine::EngineControl,
    /// The button that presses the view with the focus.
    confirm_button: PadButton,
    /// The view with the focus. None if the app has no view that can be pressed.
    pub view: Option<nsh_core::NodeId>,
    /// The user touched the screen last, so NSH does not know which view has the focus, and does not
    /// show it.
    is_hidden: bool,
    /// The views that had the focus before, the newest last.
    earlier_views: Vec<nsh_core::NodeId>,
    /// The view that is held down at the moment.
    press: Option<Press>,
    /// A finger that does not press yet.
    waiting_finger: Option<WaitingFinger>,
    /// Where and when the finger touched the screen last.
    last_touch: Option<Touch>,
}

struct Touch {
    x: f32,
    y: f32,
    started: time::Instant,
    /// The finger has moved since then.
    has_moved: bool,
}

struct Press {
    /// Has the focus, unless it is one that never gets it.
    view: nsh_core::NodeId,
    pressed_with: PressedWith,
    started: time::Instant,
    /// The press has counted as a long one, so nothing happens when it ends.
    is_long: bool,
}

struct WaitingFinger {
    view: nsh_core::NodeId,
    /// The view never gets the focus.
    keeps_focus: bool,
    screens_left: u32,
}

/// How far it is to a view. Any view that is straight ahead counts as closer than one that is not.
#[derive(Clone, Copy, PartialEq, PartialOrd)]
struct Distance {
    is_to_the_side: bool,
    length: f32,
}

/// While one of them holds a view down, the other does nothing.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PressedWith {
    ConfirmButton,
    Finger,
}

impl Focus {
    pub fn new(nsh: nsh_engine::EngineControl, confirm_button: PadButton) -> Self {
        // NSH only shows the focus to users who press buttons. We hide it ourselves, as NSH would
        // still show it on a text input.
        nsh.set_input_modality(platform::InputModality::Keyboard);

        Self {
            nsh,
            confirm_button,
            view: None,
            is_hidden: false,
            earlier_views: Vec::new(),
            press: None,
            waiting_finger: None,
            last_touch: None,
        }
    }

    /// Has to be called for each screen, also without events, as the app can change its views.
    /// Returns the view that was pressed, if there is one.
    pub fn update(
        &mut self,
        pad_events: &[PadEvent],
        touch_event: Option<TouchEvent>,
        views: &mut Views,
        scrolling: &mut Scrolling,
    ) -> Option<nsh_core::NodeId> {
        let places = views.pressable_places();
        let focusable_places = find_focusable(&places);
        self.check_press(&places);
        self.check_view(&focusable_places);
        self.check_waiting_finger(&places);
        self.wait_for_press();

        let mut pressed_view = None;
        for event in pad_events {
            match event {
                PadEvent::Pressed(button) | PadEvent::Repeated(button) => {
                    self.press_button(*button, &focusable_places, views, scrolling);
                }
                PadEvent::Released(button) if *button == self.confirm_button => {
                    pressed_view = self.release(PressedWith::ConfirmButton);
                }
                PadEvent::Released(_) => {}
            }
        }

        match touch_event {
            Some(TouchEvent::Pressed { x, y }) => {
                self.last_touch = Some(Touch {
                    x,
                    y,
                    started: time::Instant::now(),
                    has_moved: false,
                });
                self.touch(views.find_front_place(x, y));
            }
            Some(TouchEvent::Moved { x, y }) => self.check_finger(x, y, &places),
            Some(TouchEvent::Released) => {
                self.stop_waiting();
                pressed_view = pressed_view.or(self.release(PressedWith::Finger));
            }
            None => {}
        }
        self.check_long_press(views);

        pressed_view
    }

    /// Has to be called after the app has changed something. Moves the focus to the view that the app
    /// has asked for, if the user can reach it. Otherwise the focus stays where it is.
    pub fn follow_app(&mut self, views: &mut Views, scrolling: &mut Scrolling) {
        let Some(view) = views.requested_focus.take() else {
            return;
        };

        let places = find_focusable(&views.pressable_places());
        if let Some(place) = places.iter().find(|place| place.id == view) {
            self.move_to_place(place, views, scrolling);
        }
    }

    /// Has to be called when the user touches the screen, with the place in front there.
    pub fn hide(&mut self, touched_place: Option<Place>) {
        let keeps_focus = touched_place.is_some_and(|place| place.keeps_focus);
        // A button that holds a view down goes first.
        if keeps_focus || self.is_holding_view() {
            return;
        }

        self.is_hidden = true;
        self.show_state();
    }

    /// Has to be called with the events of the buttons before they do anything. If the user pressed
    /// one but did not see the focus, this shows it again, or brings it to where the user has
    /// scrolled. The first press of an arrow button or the confirm button only does that, so this
    /// takes out its event. Returns whether the user did not see the focus until now.
    pub fn show_again(
        &mut self,
        pad_events: &mut Vec<PadEvent>,
        views: &Views,
        scrolling: &mut Scrolling,
    ) -> bool {
        let is_pressed = pad_events
            .iter()
            .any(|event| !matches!(event, PadEvent::Released(_)));
        // While the content glides, the focus may not be visible yet.
        if !is_pressed || self.is_holding_view() || scrolling.is_gliding() {
            return false;
        }

        let places = find_focusable(&views.pressable_places());
        let visible_view = self.find_view_near_user(&places);
        if !self.is_hidden && visible_view.is_none() {
            return false;
        }

        self.is_hidden = false;
        self.show_state();

        // The view may be cut off at an edge. If the user does not see it at all, the content stays
        // where the user has scrolled to.
        let shown_view = visible_view.or(self.view);
        let shown_place = places.iter().find(|place| Some(place.id) == shown_view);
        if let Some(place) = shown_place
            && place.is_mostly_visible()
        {
            self.move_to_place(place, views, scrolling);
        }

        let confirm_button = self.confirm_button;
        pad_events.retain(|event| match event {
            PadEvent::Pressed(button) | PadEvent::Repeated(button) => {
                !button.is_arrow() && *button != confirm_button
            }
            PadEvent::Released(_) => true,
        });

        true
    }

    /// The same for the events of the buttons that the app pressed, such as when the user taps a
    /// hint. They work without showing the focus, unless the user has scrolled away from it. Then
    /// they would reach a view that the user does not see.
    pub fn show_again_for_app(
        &mut self,
        app_events: &mut Vec<PadEvent>,
        views: &Views,
        scrolling: &mut Scrolling,
    ) -> bool {
        let places = find_focusable(&views.pressable_places());
        if self.find_view_near_user(&places).is_none() {
            return false;
        }

        self.show_again(app_events, views, scrolling)
    }

    /// Tells NSH whether the view has the focus.
    fn show_state(&self) {
        if let Some(view) = self.view {
            self.nsh.set_states(view, self.find_focus_state(view));
        }
    }

    /// A view for the focus where the user is now, if the user has scrolled away from it.
    fn find_view_near_user(&self, places: &[Place]) -> Option<nsh_core::NodeId> {
        let focused_place = places.iter().find(|place| Some(place.id) == self.view)?;
        if focused_place.is_mostly_visible() {
            return None;
        }

        find_visible(focused_place, places)
            .filter(|place| place.is_mostly_visible())
            .map(|place| place.id)
    }

    /// Whether a button or a finger is on a view at the moment.
    pub fn is_holding_view(&self) -> bool {
        self.press.is_some() || self.waiting_finger.is_some()
    }

    /// Has to be called when the finger turns out to scroll.
    pub fn cancel_touch(&mut self) {
        self.waiting_finger = None;
        if self.is_pressed_with(PressedWith::Finger) {
            self.end_press();
        }
    }

    fn is_pressed_with(&self, pressed_with: PressedWith) -> bool {
        self.press
            .as_ref()
            .is_some_and(|press| press.pressed_with == pressed_with)
    }

    /// A view that is gone or covered by now, such as by a dialog, is not pressed anymore.
    fn check_press(&mut self, places: &[Place]) {
        let is_gone = self
            .press
            .as_ref()
            .is_some_and(|press| !places.iter().any(|place| place.id == press.view));
        if is_gone {
            self.end_press();
        }
    }

    /// Finds another view for the focus if none has it, or if the one that had it cannot be pressed
    /// anymore. After a page or a dialog, this is the view that had it before.
    fn check_view(&mut self, places: &[Place]) {
        let is_there = places.iter().any(|place| Some(place.id) == self.view);
        if !is_there {
            let mut earlier_views = self.earlier_views.iter().rev();
            let earlier_view = earlier_views
                .find(|view| places.iter().any(|place| place.id == **view))
                .copied();
            let first_view = places.first().map(|place| place.id);

            self.set_view(earlier_view.or(first_view));
        }
    }

    fn press_button(
        &mut self,
        button: PadButton,
        places: &[Place],
        views: &mut Views,
        scrolling: &mut Scrolling,
    ) {
        // The view that is held down keeps the focus until it is released.
        if self.is_holding_view() {
            return;
        }

        match button {
            PadButton::Up => self.move_to(0.0, -1.0, places, views, scrolling),
            PadButton::Down => self.move_to(0.0, 1.0, places, views, scrolling),
            PadButton::Left => self.move_to(-1.0, 0.0, places, views, scrolling),
            PadButton::Right => self.move_to(1.0, 0.0, places, views, scrolling),
            _ if button == self.confirm_button => {
                let is_visible = places
                    .iter()
                    .any(|place| Some(place.id) == self.view && place.is_visible());
                if let Some(view) = self.view
                    && is_visible
                {
                    self.press(view, PressedWith::ConfirmButton);
                }
            }
            // The other one of these two cancels.
            PadButton::Circle | PadButton::Cross => views.go_back(),
            _ => {}
        }
    }

    fn touch(&mut self, touched_place: Option<Place>) {
        if self.press.is_some() {
            return;
        }
        let Some(place) = touched_place else {
            return;
        };
        let Some(view) = place.pressed_view else {
            return;
        };

        if place.scroll_view.is_some() {
            self.waiting_finger = Some(WaitingFinger {
                view,
                keeps_focus: place.keeps_focus,
                screens_left: SCREENS_BEFORE_PRESS,
            });
        } else {
            self.press_with_finger(view, place.keeps_focus);
        }
    }

    /// A finger that is still waiting to press stops waiting if its view is gone or covered by now.
    fn check_waiting_finger(&mut self, places: &[Place]) {
        self.waiting_finger
            .take_if(|finger| !places.iter().any(|place| place.id == finger.view));
    }

    fn wait_for_press(&mut self) {
        if let Some(finger) = &mut self.waiting_finger {
            finger.screens_left -= 1;
            if finger.screens_left == 0 {
                self.stop_waiting();
            }
        }
    }

    /// Lets the finger press now, if it was waiting for that.
    fn stop_waiting(&mut self) {
        if let Some(finger) = self.waiting_finger.take() {
            self.press_with_finger(finger.view, finger.keeps_focus);
        }
    }

    /// Presses a view, and gives it the focus unless it never gets it.
    fn press_with_finger(&mut self, view: nsh_core::NodeId, keeps_focus: bool) {
        if !keeps_focus {
            self.set_view(Some(view));
        }
        self.press(view, PressedWith::Finger);

        // A finger that had to wait has been there for longer.
        if let (Some(press), Some(touch)) = (&mut self.press, &self.last_touch) {
            press.started = touch.started;
        }
    }

    /// A press that is long enough counts at once, if the app has code for that. A finger has to
    /// stay where it is.
    fn check_long_press(&mut self, views: &Views) {
        let Some(press) = &mut self.press else {
            return;
        };
        let Some(delay) = views.find_long_press_delay(press.view) else {
            return;
        };
        let has_moved = press.pressed_with == PressedWith::Finger
            && self
                .last_touch
                .as_ref()
                .is_some_and(|touch| touch.has_moved);
        if press.is_long || has_moved || press.started.elapsed() < delay {
            return;
        }

        press.is_long = true;
        let view = press.view;
        self.send(view, nsh_core::EventKind::LongPress);
    }

    /// A press ends without counting when the finger leaves the view, and one that has not started
    /// yet never will.
    fn check_finger(&mut self, x: f32, y: f32, places: &[Place]) {
        if let Some(touch) = &mut self.last_touch {
            touch.has_moved |= (x - touch.x).hypot(y - touch.y) > DRAG_DISTANCE;
        }

        let pressed_view = match &self.waiting_finger {
            Some(finger) => Some(finger.view),
            None => self.press.as_ref().map(|press| press.view),
        };

        let is_on_view = places
            .iter()
            .any(|place| Some(place.id) == pressed_view && place.contains(x, y));
        if !is_on_view {
            self.cancel_touch();
        }
    }

    /// Moves the focus to the closest view in a direction, and scrolls there. If there is none,
    /// only scrolls, so that the user can read on.
    fn move_to(
        &mut self,
        direction_x: f32,
        direction_y: f32,
        places: &[Place],
        views: &Views,
        scrolling: &mut Scrolling,
    ) {
        let focused_place = places.iter().find(|place| Some(place.id) == self.view);
        let next_place = match focused_place {
            // While the content glides, the focus may not be visible yet.
            Some(from) if from.is_visible() || scrolling.is_gliding() => {
                find_closest(from, places, direction_x, direction_y)
            }
            // The user has scrolled away from the focus, so it comes to where the user is now.
            Some(from) => find_visible(from, places),
            None => None,
        };

        if let Some(place) = next_place {
            self.move_to_place(place, views, scrolling);
        } else {
            scroll_middle(direction_y * SCROLL_DISTANCE, views, scrolling);
        }
    }

    /// Scrolls too, until the view is fully visible.
    fn move_to_place(&mut self, place: &Place, views: &Views, scrolling: &mut Scrolling) {
        self.set_view(Some(place.id));
        if let Some(scroll_view) = place.scroll_view {
            scrolling.glide(scroll_view, views.find_hidden_distance(place));
        }
    }

    fn set_view(&mut self, view: Option<nsh_core::NodeId>) {
        if self.view == view {
            return;
        }

        if let Some(old_view) = self.view {
            self.nsh.set_states(old_view, 0);
            self.send(old_view, nsh_core::EventKind::Blur);

            self.earlier_views.retain(|view| *view != old_view);
            self.earlier_views.push(old_view);
            if self.earlier_views.len() > MAX_EARLIER_VIEWS {
                self.earlier_views.remove(0);
            }
        }

        self.view = view;
        if let Some(new_view) = self.view {
            self.show_state();
            self.send(new_view, nsh_core::EventKind::Focus);
        }
    }

    fn press(&mut self, view: nsh_core::NodeId, pressed_with: PressedWith) {
        self.press = Some(Press {
            view,
            pressed_with,
            started: time::Instant::now(),
            is_long: false,
        });
        self.nsh
            .set_states(view, self.find_focus_state(view) | state::PRESSED);
        self.send(view, nsh_core::EventKind::PressDown);
    }

    /// The press counts when the button or the finger comes up, as with a mouse, unless it was a long
    /// one. Returns the view that was pressed then.
    fn release(&mut self, pressed_with: PressedWith) -> Option<nsh_core::NodeId> {
        if !self.is_pressed_with(pressed_with) {
            return None;
        }

        let is_long = self.press.as_ref().is_some_and(|press| press.is_long);
        let view = self.end_press()?;
        if is_long {
            return None;
        }

        self.send(view, nsh_core::EventKind::Press);

        Some(view)
    }

    /// Ends a press, if there is one. It has not counted yet. Returns the view that was held down.
    fn end_press(&mut self) -> Option<nsh_core::NodeId> {
        let view = self.press.take()?.view;
        self.nsh
            .release_states_after(view, self.find_focus_state(view), SHOWN_PRESS);
        self.send(view, nsh_core::EventKind::PressUp);

        Some(view)
    }

    fn find_focus_state(&self, view: nsh_core::NodeId) -> u16 {
        match self.view == Some(view) && !self.is_hidden {
            true => state::FOCUSED,
            false => 0,
        }
    }

    /// Sends an event to a view. NSH runs the code that the app has for it.
    fn send(&self, view: nsh_core::NodeId, event: nsh_core::EventKind) {
        self.nsh
            .dispatch_event(view, event, nsh_core::EventPayload::None);
    }
}

/// The places of the views that can get the focus.
fn find_focusable(places: &[Place]) -> Vec<Place> {
    let focusable_places = places.iter().filter(|place| !place.keeps_focus);

    focusable_places.cloned().collect()
}

/// A visible view for the focus, if it is on one that the user has scrolled away. Prefers one in the
/// same view that scrolls, as the user is there, and one that is not cut off.
fn find_visible<'a>(focused_place: &Place, places: &'a [Place]) -> Option<&'a Place> {
    let visible_places = places.iter().filter(|place| place.is_visible());

    visible_places.min_by_key(|place| {
        let is_elsewhere = place.scroll_view != focused_place.scroll_view;

        (is_elsewhere, !place.is_mostly_visible())
    })
}

fn find_closest<'a>(
    from: &Place,
    places: &'a [Place],
    direction_x: f32,
    direction_y: f32,
) -> Option<&'a Place> {
    let mut closest = None;
    let mut closest_distance = None;
    for place in places {
        // What is hidden in another view that scrolls may seem close, but the user cannot see it.
        let can_scroll_there = place.scroll_view.is_some() && place.scroll_view == from.scroll_view;
        if !place.is_visible() && !can_scroll_there {
            continue;
        }

        if let Some(distance) = find_distance(from, place, direction_x, direction_y)
            && closest_distance.is_none_or(|closest| distance < closest)
        {
            closest = Some(place);
            closest_distance = Some(distance);
        }
    }

    closest
}

/// Scrolls what is in the middle of the screen.
fn scroll_middle(distance: f32, views: &Views, scrolling: &mut Scrolling) {
    let middle_x = vitakit_gxm::SCREEN_WIDTH as f32 / 2.0;
    let middle_y = vitakit_gxm::SCREEN_HEIGHT as f32 / 2.0;

    let middle_place = views.find_front_place(middle_x, middle_y);
    if let Some(scroll_view) = middle_place.and_then(|place| place.scroll_view) {
        scrolling.glide(scroll_view, distance);
    }
}

/// How far it is from one view to another in a direction, which is 1 or -1 along one axis and 0
/// along the other. None if the other view is not in that direction, or so far away that the user
/// would miss what is in between.
fn find_distance(from: &Place, to: &Place, direction_x: f32, direction_y: f32) -> Option<Distance> {
    let x = to.center_x() - from.center_x();
    let y = to.center_y() - from.center_y();

    // The center of the other view has to be past the edge of this one.
    let ahead = x * direction_x + y * direction_y;
    let edge = (from.width * direction_x + from.height * direction_y).abs() / 2.0;
    let screen = match direction_x == 0.0 {
        true => vitakit_gxm::SCREEN_HEIGHT as f32,
        false => vitakit_gxm::SCREEN_WIDTH as f32,
    };
    if ahead <= edge || ahead > screen {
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

    Some(Distance {
        is_to_the_side: sideways > 0.0,
        length: ahead + sideways * SIDEWAYS_FACTOR + center_offset * CENTER_FACTOR,
    })
}
