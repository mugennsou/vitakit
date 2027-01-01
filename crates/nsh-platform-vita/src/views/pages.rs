//! Pages and dialogs. The user leaves them with the button that cancels.
//!
//! A stack holds pages, and only shows the last one. A dialog covers the whole screen, wherever the
//! app puts it.

use super::{Place, View, Views};

impl Views {
    /// Has to be called after the app has changed something. Finds out which pages are shown, and
    /// tells NSH how large pages and dialogs are.
    pub fn update_pages(&mut self) {
        let stacks: Vec<nsh_core::NodeId> = self
            .views
            .iter()
            .filter(|(_, view)| view.kind == nsh_core::ViewKind::Stack)
            .map(|(id, _)| *id)
            .collect();
        for stack in stacks {
            self.update_stack(stack);
        }

        let screen_size = nsh_core::Size::new(
            nsh_core::Points(vitakit_gxm::SCREEN_WIDTH as f32),
            nsh_core::Points(vitakit_gxm::SCREEN_HEIGHT as f32),
        );
        for dialog in self.dialogs.clone() {
            self.set_page_size(dialog, screen_size);
        }
    }

    /// Leaves the page or closes the dialog that the user sees. The first page always stays.
    pub fn go_back(&mut self) {
        let front_places = self.front_places();
        let stack = front_places.iter().rfind(|place| {
            let stack = &self.views[&place.id].stack;
            // NSH gives no size to what the app does not show, such as a tab that is not chosen.
            let is_shown = place.width > 0.0 && place.height > 0.0;

            is_shown && stack.takes_back(|page| self.views[&page].keeps_user)
        });

        if let Some(stack) = stack {
            self.leave_page(stack.id);
        } else if let Some(dialog) = self.find_front_dialog() {
            self.close_dialog(dialog);
        }
    }

    /// The views that hear a button: the one with the focus and those around it, up to the page or
    /// the dialog that they are on. The closest to the focus comes first. If no view has the focus,
    /// only the page or the dialog hears it.
    pub fn find_listening_views(
        &self,
        focused_view: Option<nsh_core::NodeId>,
    ) -> Vec<nsh_core::NodeId> {
        let mut listening_views = Vec::new();
        let mut next = focused_view.or_else(|| self.find_front_page());
        while let Some(id) = next
            && let Some(view) = self.views.get(&id)
        {
            if view.listens_to_buttons && !view.is_disabled {
                listening_views.push(id);
            }

            next = match view.kind {
                nsh_core::ViewKind::Screen | nsh_core::ViewKind::Modal => None,
                _ => view.parent,
            };
        }

        listening_views
    }

    /// The views on the screen that show content which can be longer than them. Leaves out those
    /// inside another one.
    pub fn scroll_places(&self) -> Vec<Place> {
        let mut places = self.front_places();
        places.retain(|place| {
            place.is_visible()
                && self.views[&place.id].scroll.is_some()
                && !self.is_inside_scroll(place.id)
        });

        places
    }

    /// A dialog is in front of everything, so what is around it does not count.
    fn is_inside_scroll(&self, id: nsh_core::NodeId) -> bool {
        let mut view = &self.views[&id];
        while view.kind != nsh_core::ViewKind::Modal
            && let Some(parent) = view.parent
        {
            view = &self.views[&parent];
            if view.scroll.is_some() {
                return true;
            }
        }

        false
    }

    /// The places that the user can reach: those in the dialog in front, or all if there is none.
    pub(super) fn front_places(&self) -> Vec<Place> {
        let mut places = self.places();
        let dialog = self.find_front_dialog();
        if let Some(index) = places.iter().position(|place| Some(place.id) == dialog) {
            places.drain(..index);
        }

        places
    }

    /// Has to be called when the app puts a dialog somewhere. It can be one that was closed before.
    pub(super) fn open_dialog(&mut self, dialog: nsh_core::NodeId) {
        self.edit(dialog, |view| view.is_away = false);

        // The last one is in front.
        self.dialogs.retain(|other| *other != dialog);
        self.dialogs.push(dialog);
    }

    /// Whether a dialog is part of the app at the moment, and not on a page that is covered.
    pub(super) fn is_dialog_open(&self, dialog: nsh_core::NodeId) -> bool {
        let mut id = dialog;
        while id != nsh_core::ROOT_ID {
            let view = &self.views[&id];
            match view.parent {
                Some(parent) if !view.is_hidden && !view.is_away => id = parent,
                _ => return false,
            }
        }

        true
    }

    /// The page that the user sees, or the dialog in front if it has no pages.
    fn find_front_page(&self) -> Option<nsh_core::NodeId> {
        let front_places = self.front_places();
        let page = front_places.iter().rfind(|place| {
            let is_page = self.views[&place.id].kind == nsh_core::ViewKind::Screen;

            is_page && place.is_visible()
        });

        page.or(front_places.first()).map(|place| place.id)
    }

    fn find_front_dialog(&self) -> Option<nsh_core::NodeId> {
        let mut open_dialogs = self.dialogs.iter().filter(|id| self.is_dialog_open(**id));

        open_dialogs.next_back().copied()
    }

    fn update_stack(&mut self, stack: nsh_core::NodeId) {
        let pages: Vec<nsh_core::NodeId> = self.views[&stack]
            .children
            .iter()
            .filter(|child| self.views[child].kind == nsh_core::ViewKind::Screen)
            .copied()
            .collect();

        let Some(view) = self.views.get_mut(&stack) else {
            return;
        };
        // A page that the user has left stays away until the app removes it.
        view.stack.reconcile(&pages);
        let front_page = view.stack.top();
        let size = view.frame.size;

        for page in pages {
            self.edit(page, |view| view.is_away = Some(page) != front_page);
            self.set_page_size(page, size);
            self.choose_header(page);
        }
    }

    /// A page can have several headers, and shows the one that the app has chosen.
    fn choose_header(&mut self, page: nsh_core::NodeId) {
        let header = self.views[&page].header;
        for child in self.views[&page].children.clone() {
            self.edit(child, |view| {
                if view.kind == nsh_core::ViewKind::HeaderItem {
                    view.is_away = Some(child) != header;
                }
            });
        }
    }

    /// NSH arranges what is on a page or a dialog once it knows the size.
    fn set_page_size(&mut self, id: nsh_core::NodeId, size: nsh_core::Size<nsh_core::Points>) {
        self.edit(id, |view| {
            view.frame = nsh_core::Bounds::new(nsh_core::Point::default(), size);
        });
        // NSH does nothing if it has that size already.
        self.nsh
            .set_root_size(id, size, nsh_core::EdgeInsets::default());
    }

    fn leave_page(&mut self, stack: nsh_core::NodeId) {
        let Some(page) = self.views[&stack].stack.top() else {
            return;
        };
        self.send(page, nsh_core::EventKind::BackRequest);
        if self.views[&page].keeps_user {
            return;
        }

        // Shows the page below at once. The app removes this one when it gets the event.
        self.edit(stack, |view| {
            view.stack.pop();
        });
        self.update_stack(stack);
        self.have_changed = true;
        self.send(page, nsh_core::EventKind::Dismiss);
    }

    fn close_dialog(&mut self, dialog: nsh_core::NodeId) {
        let reason = nsh_core::PayloadValue::Str("cancel".into());
        self.nsh.dispatch_event(
            dialog,
            nsh_core::EventKind::RequestClose,
            nsh_core::EventPayload::Map(vec![("reason", reason)]),
        );
        if self.views[&dialog].keeps_user {
            return;
        }

        self.edit(dialog, |view| view.is_away = true);
        self.have_changed = true;
        self.send(dialog, nsh_core::EventKind::Dismiss);
    }

    fn send(&self, view: nsh_core::NodeId, event: nsh_core::EventKind) {
        self.nsh
            .dispatch_event(view, event, nsh_core::EventPayload::None);
    }

    fn edit(&mut self, id: nsh_core::NodeId, change: impl FnOnce(&mut View)) {
        if let Some(view) = self.views.get_mut(&id) {
            change(view);
        }
    }
}
