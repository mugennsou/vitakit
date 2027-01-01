//! Runs code of the app when the user presses a button of the Vita, such as triangle for details.
//!
//! The app gives a view the code for a button. The view hears the button while it has the focus,
//! or while the focus is on a view inside it. So we ask the views from the focus outwards, and the
//! first one that has code for the button uses it. An arrow button that none uses moves the focus.

use std::{cell::RefCell, mem};

use nsh_core::element;
use tokio::sync::watch;
use vitakit_input::{PadButton, PadEvent};

use crate::{focus::Focus, views::Views};

/// Asks a view about buttons. NSH has no event for that, but this one only reaches the view itself,
/// and is for screen readers, which the Vita does not have.
pub const QUESTION: nsh_core::EventKind = nsh_core::EventKind::AccessibilityAction;

thread_local! {
    /// NSH runs the code of the app later, but on the same thread. This is how both share answers.
    static ANSWERS: RefCell<Answers> = RefCell::new(Answers::new());
}

/// What the views have answered since they were asked.
struct Answers {
    /// The buttons that the user pressed, and that no view has used yet.
    unused_presses: Vec<PadButton>,
    /// The buttons that views have code for, those of the closest view first.
    active_buttons: Vec<ActiveButton>,
    /// Tells the app about the active buttons.
    sender: watch::Sender<Vec<ActiveButton>>,
}

/// A button that does something at the moment.
#[derive(Clone, Debug, PartialEq)]
pub struct ActiveButton {
    pub button: PadButton,
    /// What the button does, in the words of the app.
    pub label: element::SharedString,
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
        assert!(
            is_for_apps(button),
            "an app cannot use the button {button:?}, which confirms or cancels"
        );
        let active_button = ActiveButton {
            button,
            label: label.into(),
        };

        self.on(QUESTION, move |_: &nsh_core::EventPayload| {
            let is_pressed = ANSWERS.with_borrow_mut(|answers| answers.add(&active_button));
            if is_pressed {
                on_press();
            }
        })
    }
}

impl<View: element::Interactive> ButtonListener for View {}

/// The buttons that do something at the moment, such as to show them at the bottom of the screen.
/// Has to be called in a component.
pub fn active_buttons() -> element::Signal<Vec<ActiveButton>> {
    let mut receiver = ANSWERS.with_borrow(|answers| answers.sender.subscribe());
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

/// Asks the views about the buttons.
pub struct Buttons {
    nsh: nsh_engine::EngineControl,
    /// The views that were asked last, the closest to the focus first.
    asked_views: Vec<nsh_core::NodeId>,
}

impl Buttons {
    pub fn new(nsh: nsh_engine::EngineControl) -> Self {
        Self {
            nsh,
            asked_views: Vec::new(),
        }
    }

    /// Has to be called for each screen, after NSH has run the code of the app. Takes the events
    /// that views may use, and adds those that the views asked last did not use.
    pub fn update(
        &mut self,
        pad_events: Vec<PadEvent>,
        focus: &Focus,
        views: &Views,
    ) -> Vec<PadEvent> {
        let unused_presses = ANSWERS.with_borrow_mut(Answers::finish);
        let mut events_for_focus: Vec<PadEvent> =
            unused_presses.into_iter().map(PadEvent::Pressed).collect();

        let listening_views = views.find_listening_views(focus.view);
        // Nothing else can be pressed while a view is held down.
        let takes_presses = !listening_views.is_empty() && !focus.is_holding_view();
        let mut presses = Vec::new();
        for event in pad_events {
            match event {
                PadEvent::Pressed(button) | PadEvent::Repeated(button)
                    if is_for_apps(button) && takes_presses =>
                {
                    presses.push(button);
                }
                _ => events_for_focus.push(event),
            }
        }

        let has_question =
            !presses.is_empty() || views.have_changed || listening_views != self.asked_views;
        if has_question {
            self.ask(listening_views, presses);
        }

        events_for_focus
    }

    /// The views answer when the engine runs next.
    fn ask(&mut self, listening_views: Vec<nsh_core::NodeId>, presses: Vec<PadButton>) {
        ANSWERS.with_borrow_mut(|answers| answers.start(presses));

        for view in &listening_views {
            self.nsh
                .dispatch_event(*view, QUESTION, nsh_core::EventPayload::None);
        }
        self.asked_views = listening_views;
    }
}

impl Answers {
    fn new() -> Self {
        Self {
            unused_presses: Vec::new(),
            active_buttons: Vec::new(),
            sender: watch::Sender::new(Vec::new()),
        }
    }

    fn start(&mut self, presses: Vec<PadButton>) {
        self.unused_presses = presses;
        self.active_buttons.clear();
    }

    /// Adds the button of a view. Returns whether the view has to run its code now.
    fn add(&mut self, active_button: &ActiveButton) -> bool {
        let is_used_by_closer_view = self
            .active_buttons
            .iter()
            .any(|closer| closer.button == active_button.button);
        if is_used_by_closer_view {
            return false;
        }

        self.active_buttons.push(active_button.clone());
        let press = self
            .unused_presses
            .iter()
            .position(|button| *button == active_button.button);
        if let Some(index) = press {
            self.unused_presses.remove(index);
        }

        press.is_some()
    }

    /// Returns the presses that no view has used.
    fn finish(&mut self) -> Vec<PadButton> {
        let active_buttons = &self.active_buttons;
        self.sender.send_if_modified(|sent_buttons| {
            let have_changed = sent_buttons != active_buttons;
            if have_changed {
                sent_buttons.clone_from(active_buttons);
            }

            have_changed
        });

        mem::take(&mut self.unused_presses)
    }
}

/// Circle and cross confirm and cancel.
fn is_for_apps(button: PadButton) -> bool {
    !matches!(button, PadButton::Circle | PadButton::Cross)
}
