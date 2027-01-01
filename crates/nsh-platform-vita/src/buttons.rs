//! Runs code of the app when the user presses a button of the Vita, such as triangle for details.
//!
//! The app gives a view the code for a button. The view hears the button while it has the focus,
//! or while the focus is on a view inside it. So we ask the views from the focus outwards, and the
//! first one that has code for the button uses it. An arrow button that none uses moves the focus.

use std::{cell::RefCell, mem, time};

use nsh_core::{element, input};
use tokio::sync::watch;
use vitakit_input::{PadButton, PadEvent};

use crate::{focus::Focus, views::Views};

/// Asks a view about buttons. NSH has no event for that, but this one only reaches the view itself,
/// and is for screen readers, which the Vita does not have.
pub const QUESTION: nsh_core::EventKind = nsh_core::EventKind::AccessibilityAction;

/// How long a button has to be held for a long press. NSH uses the same time for its views.
const LONG_PRESS: time::Duration = time::Duration::from_millis(input::LONG_PRESS as u64);

thread_local! {
    /// NSH runs the code of the app later, but on the same thread.
    static SHARED: RefCell<Shared> = RefCell::new(Shared::new());
}

/// What the code of the app tells us, mostly what the views have answered since they were asked.
struct Shared {
    /// The buttons that the app has pressed itself.
    app_presses: Vec<PadButton>,
    /// What the user pressed, and no view has used yet.
    unused_presses: Vec<Press>,
    /// The buttons that views have code for, those of the closest view first.
    active_buttons: Vec<ActiveButton>,
    /// Whether all views that hear buttons were asked, and not only the page.
    are_complete: bool,
    /// Tells the app about the active buttons.
    sender: watch::Sender<Vec<ActiveButton>>,
}

/// A press of a button that views are asked about.
#[derive(Clone, Copy, PartialEq)]
struct Press {
    button: PadButton,
    is_long: bool,
}

/// A press of a button that was held for a while. It is known by now whether it is a long one.
struct EndedPress {
    press: Press,
    /// The user had scrolled away from the focus when the button went down.
    was_focus_away: bool,
}

/// A button that does something at the moment.
#[derive(Clone, Debug, PartialEq)]
pub struct ActiveButton {
    pub button: PadButton,
    /// What the button does, in the words of the app.
    pub label: element::SharedString,
    /// Whether the button has to be held for that.
    pub is_long_press: bool,
}

/// Lets views use the buttons of the Vita.
pub trait ButtonListener: element::Interactive {
    /// Runs code when the user presses a button while the focus is on this view or inside it.
    /// On a page or a dialog, the code also runs if nothing there has the focus.
    ///
    /// If several views have code for the button, only that of the view closest to the focus runs.
    /// Views around the dialog or the page that the user sees hear nothing. An arrow button that is
    /// held runs the code again and again.
    ///
    /// The label says what the button does, for [`active_buttons`].
    ///
    /// # Panics
    ///
    /// For circle and cross. One of them confirms and the other cancels, as the user has chosen in
    /// the settings of the Vita.
    fn on_button(
        self,
        button: PadButton,
        label: impl Into<element::SharedString>,
        on_press: impl Fn() + 'static,
    ) -> Self {
        let active_button = ActiveButton {
            button,
            label: label.into(),
            is_long_press: false,
        };

        listen(self, active_button, on_press)
    }

    /// Like [`on_button`](Self::on_button), but runs the code once when the user has held the button
    /// for half a second.
    ///
    /// While a button does something when it is held, a short press of it only counts when the user
    /// lets go, and an arrow button does not repeat.
    ///
    /// For the button that confirms, use `on_long_press` of NSH. It also works with a finger.
    ///
    /// # Panics
    ///
    /// For circle and cross.
    fn on_button_long_press(
        self,
        button: PadButton,
        label: impl Into<element::SharedString>,
        on_long_press: impl Fn() + 'static,
    ) -> Self {
        let active_button = ActiveButton {
            button,
            label: label.into(),
            is_long_press: true,
        };

        listen(self, active_button, on_long_press)
    }
}

impl<View: element::Interactive> ButtonListener for View {}

fn listen<View: element::Interactive>(
    view: View,
    active_button: ActiveButton,
    on_press: impl Fn() + 'static,
) -> View {
    let button = active_button.button;
    assert!(
        is_for_apps(button),
        "an app cannot use the button {button:?}, which confirms or cancels"
    );

    view.on(QUESTION, move |_: &nsh_core::EventPayload| {
        let is_pressed = SHARED.with_borrow_mut(|shared| shared.add(&active_button));
        if is_pressed {
            on_press();
        }
    })
}

/// The buttons that do something at the moment, such as to show them at the bottom of the screen.
/// Has to be called in a component.
pub fn active_buttons() -> element::Signal<Vec<ActiveButton>> {
    let mut receiver = SHARED.with_borrow(|shared| shared.sender.subscribe());
    let buttons = element::signal(receiver.borrow_and_update().clone());

    // This ends together with the component.
    element::spawn(async move {
        while receiver.changed().await.is_ok() {
            let new_buttons = receiver.borrow_and_update().clone();
            buttons.set(new_buttons);
        }
    });

    buttons
}

/// Does what happens when the user presses a button, such as when the user touches the line that
/// shows the button. Also works for circle and cross.
///
/// The view that the user touches should have `focusable(false)`. Otherwise it gets the focus, and
/// the view that had it does not hear the button anymore.
pub fn press_button(button: PadButton) {
    SHARED.with_borrow_mut(|shared| shared.app_presses.push(button));
}

/// The events of the buttons that the app has pressed since the last call.
pub fn take_app_events() -> Vec<PadEvent> {
    let presses = SHARED.with_borrow_mut(|shared| mem::take(&mut shared.app_presses));

    presses
        .into_iter()
        .flat_map(|button| [PadEvent::Pressed(button), PadEvent::Released(button)])
        .collect()
}

/// Asks the views about the buttons.
pub struct Buttons {
    nsh: nsh_engine::EngineControl,
    /// The views that were asked last, the closest to the focus first.
    asked_views: Vec<nsh_core::NodeId>,
    /// The buttons that are down, and that do something when they are held.
    held_buttons: Vec<HeldButton>,
}

/// It is not clear yet whether the press is a long one.
struct HeldButton {
    button: PadButton,
    started: time::Instant,
    /// The views that could hear the button when it went down.
    listening_views: Vec<nsh_core::NodeId>,
    /// The user had scrolled away from the focus when the button went down.
    was_focus_away: bool,
    /// The press was a long one, or does not count. Nothing happens until the user lets go.
    is_over: bool,
}

impl Buttons {
    pub fn new(nsh: nsh_engine::EngineControl) -> Self {
        Self {
            nsh,
            asked_views: Vec::new(),
            held_buttons: Vec::new(),
        }
    }

    /// Has to be called while something else reads the buttons. Those that are down do not count.
    pub fn forget_held_buttons(&mut self) {
        self.held_buttons.clear();
    }

    /// Has to be called for each screen, after NSH has run the code of the app. Takes the events
    /// that views may use, and adds those that the views asked last did not use.
    ///
    /// If the user had scrolled away from the focus until now, another view may have got it, which the
    /// user did not choose. Then only the page or the dialog may use a button.
    pub fn update(
        &mut self,
        mut pad_events: Vec<PadEvent>,
        focus: &Focus,
        was_focus_away: bool,
        views: &Views,
    ) -> Vec<PadEvent> {
        let unused_presses = SHARED.with_borrow_mut(Shared::finish);
        let mut events_for_focus: Vec<PadEvent> = unused_presses
            .into_iter()
            .filter(|press| !press.is_long)
            .map(|press| PadEvent::Pressed(press.button))
            .collect();

        let listening_views = views.find_listening_views(focus.view);
        self.check_held_buttons(focus, &listening_views);
        if !focus.is_holding_view() {
            self.hold_buttons(&mut pad_events, &listening_views, was_focus_away);
        }
        let ended_presses = self.end_held_presses(&mut pad_events);

        let was_focus_away =
            was_focus_away || ended_presses.iter().any(|ended| ended.was_focus_away);
        let pressed_views = match was_focus_away {
            true => views.find_listening_views(None),
            false => listening_views.clone(),
        };

        let mut presses: Vec<Press> = ended_presses.iter().map(|ended| ended.press).collect();
        // Nothing else can be pressed while a view is held down.
        if !pressed_views.is_empty() && !focus.is_holding_view() {
            presses.extend(take_presses(&mut pad_events));
        }
        events_for_focus.extend(pad_events);

        if !presses.is_empty() {
            let are_complete = pressed_views == listening_views;
            self.ask(pressed_views, presses, are_complete);
        } else if views.have_changed || listening_views != self.asked_views {
            self.ask(listening_views, presses, true);
        }

        events_for_focus
    }

    /// A button that is down does not count anymore if something else happens to what it is for, such
    /// as when a dialog opens.
    fn check_held_buttons(&mut self, focus: &Focus, listening_views: &[nsh_core::NodeId]) {
        for held_button in &mut self.held_buttons {
            if focus.is_holding_view() || held_button.listening_views != listening_views {
                held_button.is_over = true;
            }
        }
    }

    /// Takes out the events of the buttons that go down and do something when they are held.
    fn hold_buttons(
        &mut self,
        pad_events: &mut Vec<PadEvent>,
        listening_views: &[nsh_core::NodeId],
        was_focus_away: bool,
    ) {
        pad_events.retain(|event| match event {
            PadEvent::Pressed(button)
                if SHARED.with_borrow(|shared| shared.has_long_press(*button)) =>
            {
                self.held_buttons.push(HeldButton {
                    button: *button,
                    started: time::Instant::now(),
                    listening_views: listening_views.to_vec(),
                    was_focus_away,
                    is_over: false,
                });

                false
            }
            _ => true,
        });
    }

    /// Returns the short presses of the buttons that the user let go, and the presses that are long
    /// by now. Takes out the other events of these buttons.
    fn end_held_presses(&mut self, pad_events: &mut Vec<PadEvent>) -> Vec<EndedPress> {
        let mut presses = Vec::new();

        pad_events.retain(|event| {
            let (PadEvent::Pressed(button)
            | PadEvent::Repeated(button)
            | PadEvent::Released(button)) = event;
            let held_index = self
                .held_buttons
                .iter()
                .position(|held_button| held_button.button == *button);
            if let (Some(index), PadEvent::Released(_)) = (held_index, event) {
                let held_button = self.held_buttons.remove(index);
                if !held_button.is_over {
                    presses.push(held_button.end(false));
                }
            }

            held_index.is_none()
        });

        for held_button in &mut self.held_buttons {
            if !held_button.is_over && held_button.started.elapsed() >= LONG_PRESS {
                held_button.is_over = true;
                presses.push(held_button.end(true));
            }
        }

        presses
    }

    /// The views answer when the engine runs next.
    fn ask(&mut self, asked_views: Vec<nsh_core::NodeId>, presses: Vec<Press>, are_complete: bool) {
        SHARED.with_borrow_mut(|shared| shared.start(presses, are_complete));

        for view in &asked_views {
            self.nsh
                .dispatch_event(*view, QUESTION, nsh_core::EventPayload::None);
        }
        self.asked_views = asked_views;
    }
}

impl HeldButton {
    fn end(&self, is_long: bool) -> EndedPress {
        EndedPress {
            press: Press {
                button: self.button,
                is_long,
            },
            was_focus_away: self.was_focus_away,
        }
    }
}

impl Shared {
    fn new() -> Self {
        Self {
            app_presses: Vec::new(),
            unused_presses: Vec::new(),
            active_buttons: Vec::new(),
            are_complete: true,
            sender: watch::Sender::new(Vec::new()),
        }
    }

    fn start(&mut self, presses: Vec<Press>, are_complete: bool) {
        self.unused_presses = presses;
        self.are_complete = are_complete;
        self.active_buttons.clear();
    }

    /// Whether the button does something at the moment when it is held.
    fn has_long_press(&self, button: PadButton) -> bool {
        self.active_buttons
            .iter()
            .any(|active_button| active_button.button == button && active_button.is_long_press)
    }

    /// Adds the button of a view. Returns whether the view has to run its code now.
    fn add(&mut self, active_button: &ActiveButton) -> bool {
        let is_used_by_closer_view = self.active_buttons.iter().any(|closer| {
            closer.button == active_button.button
                && closer.is_long_press == active_button.is_long_press
        });
        if is_used_by_closer_view {
            return false;
        }

        self.active_buttons.push(active_button.clone());
        let press = self.unused_presses.iter().position(|press| {
            press.button == active_button.button && press.is_long == active_button.is_long_press
        });
        if let Some(index) = press {
            self.unused_presses.remove(index);
        }

        press.is_some()
    }

    /// Returns the presses that no view has used.
    fn finish(&mut self) -> Vec<Press> {
        let active_buttons = &self.active_buttons;
        self.sender.send_if_modified(|sent_buttons| {
            let have_changed = self.are_complete && sent_buttons != active_buttons;
            if have_changed {
                sent_buttons.clone_from(active_buttons);
            }

            have_changed
        });

        mem::take(&mut self.unused_presses)
    }
}

/// Takes out the presses that views may use.
fn take_presses(pad_events: &mut Vec<PadEvent>) -> Vec<Press> {
    let mut presses = Vec::new();

    pad_events.retain(|event| match event {
        PadEvent::Pressed(button) | PadEvent::Repeated(button) if is_for_apps(*button) => {
            presses.push(Press {
                button: *button,
                is_long: false,
            });

            false
        }
        _ => true,
    });

    presses
}

/// Circle and cross confirm and cancel.
fn is_for_apps(button: PadButton) -> bool {
    !matches!(button, PadButton::Circle | PadButton::Cross)
}
