//! Lets a view take the focus by itself.

use nsh_core::element;

/// Lets views take the focus, such as a button of a dialog that opens. The view has to be one that
/// can be pressed.
///
/// Each of these functions puts an `ElementRef` on the view, which can only have one. For a view that
/// has its own, call `focus` of that `ElementRef` instead.
pub trait TakeFocus: element::Element {
    /// Gives the focus to this view once, when it appears.
    fn focus_when_shown(self) -> Self {
        self.focus_when(|| true)
    }

    /// Gives the focus to this view each time the condition becomes true, and when the view appears
    /// while it is true. Signals that the condition reads are followed.
    fn focus_when(self, condition: impl Fn() -> bool + 'static) -> Self {
        let element = element::element_ref();

        // Only changes when the answer does, not each time a signal changes.
        let is_wanted = element::computed(condition);
        element::effect(move || {
            if is_wanted.get() {
                // NSH ignores the call as long as the view does not exist.
                element::after_render(move || element.focus());
            }
        });

        self.element_ref(&element)
    }
}

impl<View: element::Element> TakeFocus for View {}
