//! Scrolls the content of views, and tells NSH how far it is.

use super::{Place, Views};

/// How much is shown above or below a view that is scrolled to, in pixels. It tells the user that
/// there is more.
const SCROLL_MARGIN: f32 = 40.0;

impl Views {
    /// Scrolls down, or up if `distance` is negative, but not past the end of the content.
    /// Returns whether the content moved.
    pub fn scroll_by(&mut self, id: nsh_core::NodeId, distance: f32) -> bool {
        self.scroll_to(id, self.find_offset(id) + distance)
    }

    /// Tells NSH when the user starts and stops to scroll. A list that follows its last row needs
    /// this, as it must not move while the user reads further up.
    pub fn send_scroll_event(&self, id: nsh_core::NodeId, event: nsh_core::EventKind) {
        let payload = nsh_core::EventPayload::Scroll(self.find_position(id));

        self.nsh.dispatch_event(id, event, payload);
    }

    /// Scrolls because NSH wants it, and answers even if the content is there already.
    pub(super) fn scroll_on_request(
        &mut self,
        id: nsh_core::NodeId,
        offset: f32,
    ) -> anyhow::Result<()> {
        if let Some(scroll) = &mut self.view(id)?.scroll {
            scroll.requests += 1;
        }

        let is_reported = self.scroll_to(id, offset);
        if !is_reported {
            self.report_offset(id);
        }

        Ok(())
    }

    /// Has to be called when a view that may scroll, or its content, has a new size.
    pub(super) fn update_scroll(&mut self, id: nsh_core::NodeId) {
        // A view that gets larger can have less to scroll.
        self.scroll_by(id, 0.0);

        if let Some(view) = self.views.get_mut(&id) {
            let is_bar_needed = view.max_offset() > 0.0;
            if let Some(scroll) = &mut view.scroll {
                scroll.bar.set_needed(is_bar_needed);
            }
        }
    }

    fn scroll_to(&mut self, id: nsh_core::NodeId, offset: f32) -> bool {
        let Some(view) = self.views.get_mut(&id) else {
            return false;
        };
        let max_offset = view.max_offset();
        let Some(scroll) = &mut view.scroll else {
            return false;
        };

        let new_offset = offset.clamp(0.0, max_offset);
        if new_offset == scroll.offset {
            return false;
        }

        scroll.offset = new_offset;
        scroll.bar.show();
        self.have_changed = true;
        self.report_offset(id);

        true
    }

    /// NSH makes the rows of a long list only when the user comes near them.
    fn report_offset(&self, id: nsh_core::NodeId) {
        if let Some(scroll) = &self.views[&id].scroll {
            self.nsh.scroll(id, self.find_position(id), scroll.requests);
        }
    }

    /// The offset in the form that NSH has for it.
    fn find_position(&self, id: nsh_core::NodeId) -> nsh_core::Point<nsh_core::Points> {
        nsh_core::Point::new(
            nsh_core::Points(0.0),
            nsh_core::Points(self.find_offset(id)),
        )
    }

    pub(super) fn find_offset(&self, id: nsh_core::NodeId) -> f32 {
        let scroll = self.views.get(&id).and_then(|view| view.scroll.as_ref());

        scroll.map_or(0.0, |scroll| scroll.offset)
    }

    /// How far to scroll until a view is fully visible. Below 0, it is further up.
    pub fn find_hidden_distance(&self, place: &Place) -> f32 {
        let hidden_above = place.clip.y - (place.y - SCROLL_MARGIN);
        let hidden_below = place.y + place.height + SCROLL_MARGIN - place.clip.bottom();

        match hidden_above > 0.0 {
            true => -hidden_above,
            false => hidden_below.max(0.0),
        }
    }

    /// Has to be called for each screen. Lets the scroll bars disappear that are not needed anymore.
    pub fn fade_scroll_bars(&mut self) {
        for view in self.views.values_mut() {
            if let Some(scroll) = &mut view.scroll
                && scroll.bar.fade()
            {
                self.have_changed = true;
            }
        }
    }
}
