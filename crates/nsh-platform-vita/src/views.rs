//! The views of the app, as NSH last described them.

use std::collections;

use anyhow::Context as _;

use crate::text::{GlyphPictures, TextBlock};

pub struct Views {
    views: collections::HashMap<nsh_core::NodeId, View>,
    glyph_pictures: GlyphPictures,
}

#[derive(Default)]
struct View {
    /// The place in the parent and the size.
    frame: nsh_core::Bounds<nsh_core::Points>,
    background: nsh_core::Color,
    corner_radii: nsh_core::CornerRadii,
    text: Option<Text>,
    /// Whether the app wants to know when the user presses the view.
    is_pressable: bool,
    /// From back to front.
    children: Vec<nsh_core::NodeId>,
}

struct Text {
    /// Always a [`TextBlock`], from our text engine.
    layout: nsh_core::TextLayout,
    /// Where the text starts in the view, which can have a padding.
    start: nsh_core::Point<nsh_core::Points>,
}

/// Where a view is on the screen.
pub struct Place {
    pub id: nsh_core::NodeId,
    /// What a finger on this view presses: the view itself, or else the closest one around it
    /// that can be pressed.
    pressed_view: Option<nsh_core::NodeId>,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Views {
    /// Holds only the root, which NSH expects to exist.
    pub fn new(glyph_pictures: GlyphPictures) -> Self {
        Self {
            views: collections::HashMap::from([(nsh_core::ROOT_ID, View::default())]),
            glyph_pictures,
        }
    }

    pub fn apply(&mut self, change: nsh_core::MountItem) -> anyhow::Result<()> {
        match change {
            nsh_core::MountItem::Create {
                id,
                kind: nsh_core::ViewKind::View | nsh_core::ViewKind::Text,
            } => {
                self.views.insert(id, View::default());
            }
            nsh_core::MountItem::Insert {
                parent,
                child,
                before: None,
            } => self.insert(parent, child)?,
            nsh_core::MountItem::Frame { id, frame } => self.view(id)?.frame = frame,
            nsh_core::MountItem::ViewStyle { id, style } if is_supported(&style) => {
                let view = self.view(id)?;
                view.background = style.background_color;
                view.corner_radii = style.radii();
            }
            nsh_core::MountItem::Text {
                id,
                layout,
                content,
                ..
            } => {
                self.view(id)?.text = Some(Text {
                    layout,
                    start: content.origin,
                });
            }
            nsh_core::MountItem::Events { id, events } if are_supported(events) => {
                self.view(id)?.is_pressable = events.contains(nsh_core::EventKind::Press);
            }
            // The states in which the view looks different, such as pressed. `focus` tells NSH
            // about them without being asked. Only hovering is left out, as the Vita has no mouse.
            nsh_core::MountItem::TrackStates { .. } => {}
            nsh_core::MountItem::LayoutDirection { rtl: false } => {}
            // The language of the app. Each text also comes with its own.
            nsh_core::MountItem::Command {
                command: nsh_core::Command::TextLocale(_),
                ..
            } => {}
            _ => anyhow::bail!("nsh-platform-vita does not support this yet: {change:?}"),
        }

        Ok(())
    }

    /// The views that can be pressed, from back to front.
    pub fn pressable_places(&self) -> Vec<Place> {
        let mut places = self.places();
        places.retain(|place| place.pressed_view == Some(place.id));

        places
    }

    /// The view that a finger at this place presses. None if the view in front there has
    /// nothing to press, even if there is something behind it.
    pub fn find_touched(&self, x: f32, y: f32) -> Option<nsh_core::NodeId> {
        let places = self.places();
        let front = places.iter().rfind(|place| place.contains(x, y))?;

        front.pressed_view
    }

    /// What to draw, from back to front.
    pub fn shapes(&mut self) -> anyhow::Result<Vec<vitakit_gxm::Shape<'_>>> {
        self.glyph_pictures.start_screen();
        for view in self.views.values() {
            if let Some(text) = &view.text {
                self.glyph_pictures.prepare(text_block(&text.layout)?)?;
            }
        }

        let mut shapes = Vec::new();
        self.add_shapes(nsh_core::ROOT_ID, 0.0, 0.0, &mut shapes)?;

        Ok(shapes)
    }

    fn insert(&mut self, parent: nsh_core::NodeId, child: nsh_core::NodeId) -> anyhow::Result<()> {
        // NSH also inserts a view that is somewhere already, to move it.
        let is_move = self
            .views
            .values()
            .any(|view| view.children.contains(&child));
        anyhow::ensure!(!is_move, "nsh-platform-vita cannot move views yet");

        self.view(parent)?.children.push(child);

        Ok(())
    }

    fn view(&mut self, id: nsh_core::NodeId) -> anyhow::Result<&mut View> {
        self.views
            .get_mut(&id)
            .with_context(|| format!("NSH changed the view {id:?}, which does not exist"))
    }

    /// Where all views are, from back to front.
    fn places(&self) -> Vec<Place> {
        let mut places = Vec::new();
        self.add_places(nsh_core::ROOT_ID, 0.0, 0.0, None, &mut places);

        places
    }

    /// Adds the place of a view and then those of its children. `parent_x` and `parent_y` are
    /// the place of its parent on the screen, and `pressed_parent` is what a finger on the
    /// parent presses.
    fn add_places(
        &self,
        id: nsh_core::NodeId,
        parent_x: f32,
        parent_y: f32,
        pressed_parent: Option<nsh_core::NodeId>,
        places: &mut Vec<Place>,
    ) {
        let view = &self.views[&id];
        let x = parent_x + view.frame.origin.x.0;
        let y = parent_y + view.frame.origin.y.0;
        let pressed_view = match view.is_pressable {
            true => Some(id),
            false => pressed_parent,
        };

        places.push(Place {
            id,
            pressed_view,
            x,
            y,
            width: view.frame.size.width.0,
            height: view.frame.size.height.0,
        });

        for child in &view.children {
            self.add_places(*child, x, y, pressed_view, places);
        }
    }

    /// Adds a view and then its children, which are in front of it. `parent_x` and `parent_y`
    /// are the place of its parent on the screen.
    fn add_shapes<'a>(
        &'a self,
        id: nsh_core::NodeId,
        parent_x: f32,
        parent_y: f32,
        shapes: &mut Vec<vitakit_gxm::Shape<'a>>,
    ) -> anyhow::Result<()> {
        let view = &self.views[&id];
        let x = parent_x + view.frame.origin.x.0;
        let y = parent_y + view.frame.origin.y.0;
        // Makes radii smaller that are too large for the view, as in CSS.
        let corner_radii = view.corner_radii.fit(view.frame.size).to_array();

        shapes.push(vitakit_gxm::Shape::Rectangle(vitakit_gxm::Rectangle {
            x,
            y,
            width: view.frame.size.width.0,
            height: view.frame.size.height.0,
            color: view.background.0.to_be_bytes(),
            corner_radii: corner_radii.map(|radius| radius.0),
        }));

        if let Some(text) = &view.text {
            let block = text_block(&text.layout)?;
            let text_x = x + text.start.x.0;
            let text_y = y + text.start.y.0;
            shapes.extend(self.glyph_pictures.show(block, text_x, text_y));
        }

        for child in &view.children {
            self.add_shapes(*child, x, y, shapes)?;
        }

        Ok(())
    }
}

impl Place {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        let is_in_width = x >= self.x && x < self.x + self.width;
        let is_in_height = y >= self.y && y < self.y + self.height;

        is_in_width && is_in_height
    }

    pub fn center_x(&self) -> f32 {
        self.x + self.width / 2.0
    }

    pub fn center_y(&self) -> f32 {
        self.y + self.height / 2.0
    }
}

/// What our text engine put into a layout.
fn text_block(layout: &nsh_core::TextLayout) -> anyhow::Result<&TextBlock> {
    layout
        .downcast()
        .context("the text does not come from the text engine of nsh-platform-vita")
}

/// Whether a style has nothing but a background and round corners.
fn is_supported(style: &nsh_core::ViewStyle) -> bool {
    let supported_part = nsh_core::ViewStyle {
        background_color: style.background_color,
        border_radius: style.border_radius,
        corner_radius: style.corner_radius,
        ..nsh_core::ViewStyle::default()
    };

    *style == supported_part
}

/// Whether an app only wants to know about events that `focus` sends. It sends them to views
/// that can be pressed.
fn are_supported(events: nsh_core::EventMask) -> bool {
    let mut other_events = events;
    for event in [
        nsh_core::EventKind::Press,
        nsh_core::EventKind::PressDown,
        nsh_core::EventKind::PressUp,
        nsh_core::EventKind::Focus,
        nsh_core::EventKind::Blur,
    ] {
        other_events.set(event, false);
    }

    let is_pressable = events.contains(nsh_core::EventKind::Press);

    events.is_empty() || (is_pressable && other_events.is_empty())
}
