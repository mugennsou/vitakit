//! The views of the app, as NSH last described them.

use std::{collections, sync::Arc};

use anyhow::Context as _;

use crate::{
    pictures::Pictures,
    pictures::ReadyPicture,
    text::{GlyphPictures, TextBlock},
};

/// How much is shown above or below a view that is scrolled to, in pixels. It tells the user that
/// there is more.
const SCROLL_MARGIN: f32 = 40.0;

pub struct Views {
    views: collections::HashMap<nsh_core::NodeId, View>,
    glyph_pictures: GlyphPictures,
    pictures: Pictures,
    /// Tells NSH where the user scrolled to.
    nsh: nsh_engine::EngineControl,
    /// Whether the screen looks different now. Whoever draws it sets this back.
    pub have_changed: bool,
}

#[derive(Default)]
struct View {
    /// The place in the parent and the size.
    frame: nsh_core::Bounds<nsh_core::Points>,
    background: nsh_core::Color,
    corner_radii: nsh_core::CornerRadii,
    text: Option<Text>,
    image: Option<Image>,
    /// Whether the app wants to know when the user presses the view.
    is_pressable: bool,
    /// The app does not let the user press the view at the moment.
    is_disabled: bool,
    /// Neither the view nor its children are shown.
    is_hidden: bool,
    /// Only for views that scroll.
    scroll: Option<Scroll>,
    parent: Option<nsh_core::NodeId>,
    /// From back to front.
    children: Vec<nsh_core::NodeId>,
}

struct Text {
    /// Always a [`TextBlock`], from our text engine.
    layout: nsh_core::TextLayout,
    /// Where the text starts in the view, which can have a padding.
    start: nsh_core::Point<nsh_core::Points>,
}

struct Image {
    uri: Arc<str>,
    /// How the picture fills a view that has another shape.
    resize_mode: nsh_core::ResizeMode,
    /// Which part is shown if not all of it is, such as the middle.
    position: nsh_core::ObjectPosition,
}

#[derive(Default)]
struct Scroll {
    content_height: f32,
    /// How much of the content is hidden above the view.
    offset: f32,
    /// How many times NSH scrolled. NSH wants to know which of its requests an offset includes.
    requests: u32,
}

/// Where a view is on the screen.
pub struct Place {
    pub id: nsh_core::NodeId,
    /// What a finger on this view presses: the view itself, or else the closest one around it
    /// that can be pressed. None if there is none, even if there is something behind this view.
    pub pressed_view: Option<nsh_core::NodeId>,
    /// What a finger on this view scrolls: the view itself or the closest one around it, if it
    /// can scroll.
    pub scroll_view: Option<nsh_core::NodeId>,
    /// The view is only shown in this area, because a view around it scrolls.
    clip: vitakit_gxm::Area,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Views {
    /// Holds only the root, which NSH expects to exist.
    pub fn new(
        glyph_pictures: GlyphPictures,
        pictures: Pictures,
        nsh: nsh_engine::EngineControl,
    ) -> Self {
        Self {
            views: collections::HashMap::from([(nsh_core::ROOT_ID, View::default())]),
            glyph_pictures,
            pictures,
            nsh,
            have_changed: false,
        }
    }

    pub fn apply(&mut self, change: nsh_core::MountItem) -> anyhow::Result<()> {
        self.have_changed = true;

        match change {
            nsh_core::MountItem::Create {
                id,
                kind:
                    nsh_core::ViewKind::View | nsh_core::ViewKind::Text | nsh_core::ViewKind::Image,
            } => {
                self.views.insert(id, View::default());
            }
            nsh_core::MountItem::Create {
                id,
                kind: nsh_core::ViewKind::Scroll,
            } => {
                let view = View {
                    scroll: Some(Scroll::default()),
                    ..View::default()
                };
                self.views.insert(id, view);
            }
            nsh_core::MountItem::Insert {
                parent,
                child,
                before,
            } => self.insert(parent, child, before)?,
            nsh_core::MountItem::Remove { id } => self.remove(id),
            nsh_core::MountItem::Delete { id } => {
                self.remove(id);
                self.views.remove(&id);
            }
            nsh_core::MountItem::Frame { id, frame } => {
                self.view(id)?.frame = frame;
                // A view that gets larger can have less to scroll.
                self.scroll_by(id, 0.0);
            }
            nsh_core::MountItem::ScrollContent { id, size } => {
                if let Some(scroll) = &mut self.view(id)?.scroll {
                    scroll.content_height = size.height.0;
                }
                self.scroll_by(id, 0.0);
            }
            nsh_core::MountItem::ScrollBy { id, dy, .. } => {
                self.scroll_on_request(id, self.find_offset(id) + dy.0)?;
            }
            nsh_core::MountItem::Command {
                id,
                command: nsh_core::Command::ScrollTo { y, .. },
            } => {
                self.scroll_on_request(id, y.0)?;
            }
            // The bar that shows how far the user scrolled is not drawn yet.
            nsh_core::MountItem::ScrollConfig {
                horizontal: false,
                scroll_value: None,
                pull_value: None,
                mirrored: false,
                ..
            } => {}
            nsh_core::MountItem::ViewStyle { id, style } if is_supported(&style) => {
                let view = self.view(id)?;
                view.background = style.background_color;
                view.corner_radii = style.radii();
                view.is_hidden = style.hidden;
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
            nsh_core::MountItem::Image {
                id,
                source,
                resize_mode,
                options,
            } if are_supported_options(&options) => {
                self.view(id)?.image = source.map(|source| Image {
                    uri: source.uri,
                    resize_mode,
                    position: options.position,
                });
            }
            nsh_core::MountItem::Events { id, events } if are_supported(events) => {
                self.view(id)?.is_pressable = events.contains(nsh_core::EventKind::Press);
            }
            nsh_core::MountItem::ViewProps { id, props } if are_supported_props(&props) => {
                self.view(id)?.is_disabled = props.disabled;
            }
            // The states in which the view looks different, such as pressed. `focus` tells NSH
            // about them without being asked. Only hovering is left out, as the Vita has no mouse.
            nsh_core::MountItem::TrackStates { .. } => {}
            // That a child reaches out of a view. A finger finds it there without being told.
            nsh_core::MountItem::Overflow { .. } => {}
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

    /// Scrolls down, or up if `distance` is negative, but not past the end of the content.
    /// Returns whether the content moved.
    pub fn scroll_by(&mut self, id: nsh_core::NodeId, distance: f32) -> bool {
        self.scroll_to(id, self.find_offset(id) + distance)
    }

    /// Scrolls as far as it takes to see a view.
    pub fn scroll_into_view(&mut self, place: &Place) {
        let Some(scroll_view) = place.scroll_view else {
            return;
        };

        let hidden_above = place.clip.y - (place.y - SCROLL_MARGIN);
        let hidden_below = place.y + place.height + SCROLL_MARGIN - place.clip.bottom();
        if hidden_above > 0.0 {
            self.scroll_by(scroll_view, -hidden_above);
        } else if hidden_below > 0.0 {
            self.scroll_by(scroll_view, hidden_below);
        }
    }

    /// The views that can be pressed, from back to front.
    pub fn pressable_places(&self) -> Vec<Place> {
        let mut places = self.places();
        places.retain(|place| place.pressed_view == Some(place.id));

        places
    }

    /// The view in front at a place on the screen.
    pub fn find_front_place(&self, x: f32, y: f32) -> Option<Place> {
        self.places()
            .into_iter()
            .rfind(|place| place.contains(x, y))
    }

    /// What to draw, from back to front.
    pub fn shapes(&mut self) -> anyhow::Result<Vec<vitakit_gxm::Shape<'_>>> {
        let mut places = self.places();
        places.retain(Place::is_visible);

        self.glyph_pictures.start_screen();
        self.pictures.start_screen();
        for place in &places {
            let view = &self.views[&place.id];
            if let Some(text) = &view.text {
                self.glyph_pictures.prepare(text_block(&text.layout)?)?;
            }
            if let Some(image) = &view.image {
                self.pictures.prepare(&image.uri, place.width, place.height);
            }
        }

        let mut shapes = Vec::new();
        for place in &places {
            let view = &self.views[&place.id];
            shapes.push(vitakit_gxm::Shape::Clip(place.clip));
            shapes.push(vitakit_gxm::Shape::Rectangle(find_rectangle(view, place)));

            if let Some(image) = &view.image
                && let Some(picture) = self.pictures.find(&image.uri, place.width, place.height)
            {
                shapes.push(vitakit_gxm::Shape::Image(find_image(
                    view, place, image, picture,
                )));
            }

            if let Some(text) = &view.text {
                let block = text_block(&text.layout)?;
                let x = place.x + text.start.x.0;
                let y = place.y + text.start.y.0;
                shapes.extend(self.glyph_pictures.show(block, x, y));
            }
        }

        Ok(shapes)
    }

    /// Shows the pictures that were loaded since the last call.
    pub fn receive_pictures(&mut self, gpu: &vitakit_gxm::Gpu) -> anyhow::Result<()> {
        if self.pictures.receive(gpu)? {
            self.have_changed = true;
        }

        Ok(())
    }

    fn find_offset(&self, id: nsh_core::NodeId) -> f32 {
        let scroll = self.views.get(&id).and_then(|view| view.scroll.as_ref());

        scroll.map_or(0.0, |scroll| scroll.offset)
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
        self.have_changed = true;
        self.report_offset(id);

        true
    }

    /// NSH makes the rows of a long list only when the user comes near them.
    fn report_offset(&self, id: nsh_core::NodeId) {
        if let Some(scroll) = &self.views[&id].scroll {
            let offset =
                nsh_core::Point::new(nsh_core::Points(0.0), nsh_core::Points(scroll.offset));
            self.nsh.scroll(id, offset, scroll.requests);
        }
    }

    /// Scrolls because NSH wants it, and answers even if the content is there already.
    fn scroll_on_request(&mut self, id: nsh_core::NodeId, offset: f32) -> anyhow::Result<()> {
        if let Some(scroll) = &mut self.view(id)?.scroll {
            scroll.requests += 1;
        }

        let is_reported = self.scroll_to(id, offset);
        if !is_reported {
            self.report_offset(id);
        }

        Ok(())
    }

    /// Puts a view in a parent: behind its child `before`, or in front of all children. NSH also
    /// does this to move a view that is somewhere else already.
    fn insert(
        &mut self,
        parent: nsh_core::NodeId,
        child: nsh_core::NodeId,
        before: Option<nsh_core::NodeId>,
    ) -> anyhow::Result<()> {
        self.remove(child);

        let siblings = &mut self.view(parent)?.children;
        let index = siblings.iter().position(|sibling| Some(*sibling) == before);
        siblings.insert(index.unwrap_or(siblings.len()), child);

        self.view(child)?.parent = Some(parent);

        Ok(())
    }

    /// Takes a view out of its parent, if it has one.
    fn remove(&mut self, id: nsh_core::NodeId) {
        let old_parent = self.views.get_mut(&id).and_then(|view| view.parent.take());
        if let Some(parent) = old_parent.and_then(|parent| self.views.get_mut(&parent)) {
            parent.children.retain(|child| *child != id);
        }
    }

    fn view(&mut self, id: nsh_core::NodeId) -> anyhow::Result<&mut View> {
        self.views
            .get_mut(&id)
            .with_context(|| format!("NSH changed the view {id:?}, which does not exist"))
    }

    /// Where all views are, from back to front: a view, and then its children in front of it.
    fn places(&self) -> Vec<Place> {
        let root = Place {
            id: nsh_core::ROOT_ID,
            pressed_view: None,
            scroll_view: None,
            clip: vitakit_gxm::Area::SCREEN,
            x: 0.0,
            y: 0.0,
            width: vitakit_gxm::SCREEN_WIDTH as f32,
            height: vitakit_gxm::SCREEN_HEIGHT as f32,
        };

        let mut places = Vec::new();
        self.add_places(root, &mut places);

        places
    }

    /// Adds the place of a view and then those of its children.
    fn add_places(&self, place: Place, places: &mut Vec<Place>) {
        let children = &self.views[&place.id].children;
        let child_places: Vec<Place> = children
            .iter()
            .filter(|child| !self.views[child].is_hidden)
            .map(|child| self.find_place(*child, &place))
            .collect();

        places.push(place);
        for child_place in child_places {
            self.add_places(child_place, places);
        }
    }

    fn find_place(&self, id: nsh_core::NodeId, parent: &Place) -> Place {
        let view = &self.views[&id];
        let pressed_view = match view.is_pressable {
            // Nothing behind a disabled view can be pressed either.
            true if view.is_disabled => None,
            true => Some(id),
            false => parent.pressed_view,
        };
        let scroll_view = match view.max_offset() > 0.0 {
            true => Some(id),
            false => parent.scroll_view,
        };

        // The content of a parent that scrolls moves up, and is only shown inside of the parent.
        let (parent_offset, clip) = match &self.views[&parent.id].scroll {
            Some(scroll) => (scroll.offset, parent.clip.overlap(&parent.area())),
            None => (0.0, parent.clip),
        };

        Place {
            id,
            pressed_view,
            scroll_view,
            clip,
            x: parent.x + view.frame.origin.x.0,
            y: parent.y + view.frame.origin.y.0 - parent_offset,
            width: view.frame.size.width.0,
            height: view.frame.size.height.0,
        }
    }
}

impl View {
    /// How far the content can scroll. 0 for a view that does not scroll, or shows everything.
    fn max_offset(&self) -> f32 {
        match &self.scroll {
            Some(scroll) => (scroll.content_height - self.frame.size.height.0).max(0.0),
            None => 0.0,
        }
    }

    fn find_corner_radii(&self) -> [f32; 4] {
        // Makes radii smaller that are too large for the view, as in CSS.
        let corner_radii = self.corner_radii.fit(self.frame.size).to_array();

        corner_radii.map(|radius| radius.0)
    }
}

impl Place {
    /// Whether a place on the screen is on the visible part of the view.
    pub fn contains(&self, x: f32, y: f32) -> bool {
        let visible = self.clip.overlap(&self.area());
        let is_in_width = x >= visible.x && x < visible.right();
        let is_in_height = y >= visible.y && y < visible.bottom();

        is_in_width && is_in_height
    }

    pub fn is_visible(&self) -> bool {
        let visible = self.clip.overlap(&self.area());

        visible.width > 0.0 && visible.height > 0.0
    }

    fn area(&self) -> vitakit_gxm::Area {
        vitakit_gxm::Area {
            x: self.x,
            y: self.y,
            width: self.width,
            height: self.height,
        }
    }

    pub fn center_x(&self) -> f32 {
        self.x + self.width / 2.0
    }

    pub fn center_y(&self) -> f32 {
        self.y + self.height / 2.0
    }
}

/// The background of a view.
fn find_rectangle(view: &View, place: &Place) -> vitakit_gxm::Rectangle {
    vitakit_gxm::Rectangle {
        x: place.x,
        y: place.y,
        width: place.width,
        height: place.height,
        color: view.background.0.to_be_bytes(),
        corner_radii: view.find_corner_radii(),
    }
}

/// The picture of a view. It can be smaller than the view, or be cut off at its edges.
fn find_image<'a>(
    view: &View,
    place: &Place,
    image: &Image,
    picture: &'a ReadyPicture,
) -> vitakit_gxm::Image<'a> {
    let fitted = image
        .resize_mode
        .fit(picture.natural_size, view.frame.size, image.position);
    let whole = vitakit_gxm::Area {
        // Pictures are only sharp at whole pixels.
        x: (place.x + fitted.origin.x.0).round(),
        y: (place.y + fitted.origin.y.0).round(),
        width: fitted.size.width.0,
        height: fitted.size.height.0,
    };
    let shown = whole.overlap(&place.area());

    // How many pixels of the texture there are for each pixel of the screen.
    let scale_x = picture.texture.width as f32 / whole.width;
    let scale_y = picture.texture.height as f32 / whole.height;

    vitakit_gxm::Image {
        x: shown.x,
        y: shown.y,
        width: shown.width,
        height: shown.height,
        texture: &picture.texture,
        part: vitakit_gxm::TexturePart {
            x: ((shown.x - whole.x) * scale_x) as u32,
            y: ((shown.y - whole.y) * scale_y) as u32,
            width: (shown.width * scale_x) as u32,
            height: (shown.height * scale_y) as u32,
        },
        color: [255; 4],
        corner_radii: view.find_corner_radii(),
    }
}

/// What our text engine put into a layout.
fn text_block(layout: &nsh_core::TextLayout) -> anyhow::Result<&TextBlock> {
    layout
        .downcast()
        .context("the text does not come from the text engine of nsh-platform-vita")
}

/// Whether a style has nothing but a background and round corners, or hides the view.
fn is_supported(style: &nsh_core::ViewStyle) -> bool {
    let supported_part = nsh_core::ViewStyle {
        background_color: style.background_color,
        border_radius: style.border_radius,
        corner_radius: style.corner_radius,
        hidden: style.hidden,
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

fn are_supported_props(props: &nsh_core::ViewProps) -> bool {
    let supported_part = nsh_core::ViewProps {
        disabled: props.disabled,
        // For screen readers, which the Vita does not have.
        accessibility: props.accessibility.clone(),
        ..nsh_core::ViewProps::default()
    };

    *props == supported_part
}

fn are_supported_options(options: &nsh_core::ImageOptions) -> bool {
    let supported_part = nsh_core::ImageOptions {
        position: options.position,
        // A picture appears at once, and does not fade in.
        fade_ms: options.fade_ms,
        ..nsh_core::ImageOptions::default()
    };

    *options == supported_part
}
