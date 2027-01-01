//! Lets a view have the focus as soon as it is on the screen.

use nsh_core::element;

/// Lets views take the focus when they appear, such as a button of a dialog that opens.
pub trait FocusWhenShown: element::Element {
    /// Gives the focus to this view once, when it appears. It has to be one that can be pressed.
    ///
    /// This puts an `ElementRef` on the view, which can only have one. For a view that has its own,
    /// or that is on the screen already, call `focus` of that `ElementRef` instead.
    fn focus_when_shown(self) -> Self {
        let element = element::element_ref();
        // NSH ignores the call as long as the view does not exist.
        element::after_render(move || element.focus());

        self.element_ref(&element)
    }
}

impl<View: element::Element> FocusWhenShown for View {}
