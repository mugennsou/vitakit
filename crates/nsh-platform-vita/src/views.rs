//! The views of the app, as NSH last described them.

mod pages;
mod scroll_bar;
mod shapes;

use std::{collections, sync::Arc, time};

use anyhow::Context as _;
use nsh_core::{input, navigation};

use crate::{
    buttons,
    pictures::Pictures,
    text::{GlyphPictures, TextBlock, VitaTextEngine},
    text_inputs::TextInput,
    views::scroll_bar::ScrollBar,
};

/// How much is shown above or below a view that is scrolled to, in pixels. It tells the user that
/// there is more.
const SCROLL_MARGIN: f32 = 40.0;

pub struct Views {
    views: collections::HashMap<nsh_core::NodeId, View>,
    /// All dialogs, the newest last. Some may not be open.
    dialogs: Vec<nsh_core::NodeId>,
    glyph_pictures: GlyphPictures,
    pictures: Pictures,
    /// For the texts of inputs. NSH has its own for all other texts.
    text_engine: VitaTextEngine,
    /// Tells NSH where the user scrolled to.
    nsh: nsh_engine::EngineControl,
    /// The view that the app wants to have the focus. Whoever moves the focus there takes this.
    pub requested_focus: Option<nsh_core::NodeId>,
    /// Whether the screen looks different now. Whoever draws it sets this back.
    pub have_changed: bool,
}

struct View {
    kind: nsh_core::ViewKind,
    /// The place in the parent and the size.
    frame: nsh_core::Bounds<nsh_core::Points>,
    background: nsh_core::Color,
    corner_radii: nsh_core::CornerRadii,
    borders: nsh_core::Borders,
    /// From front to back.
    shadows: Vec<nsh_core::BoxShadow>,
    /// From 0 for invisible to 1. Also counts for the children.
    opacity: f32,
    /// Children are cut off at the edge.
    cuts_children: bool,
    text: Option<Text>,
    image: Option<Image>,
    /// Only for views with a text that the user can change. What it shows is in `text`.
    input: Option<Box<TextInput>>,
    /// Whether the app wants to know when the user presses the view.
    is_pressable: bool,
    hears_long_press: bool,
    /// How long a press has to be to count as a long one, in milliseconds.
    long_press_delay: Option<f32>,
    /// Whether the app has code for buttons of the Vita that are pressed on the view or inside it.
    listens_to_buttons: bool,
    /// The app does not let the user press the view at the moment.
    is_disabled: bool,
    /// The app lets a finger press the view, but the view never gets the focus.
    never_gets_focus: bool,
    /// Neither the view nor its children are shown.
    is_hidden: bool,
    /// This is a page below another one, or a page or a dialog that the user has left.
    is_away: bool,
    /// Only for stacks: the pages in it.
    stack: navigation::Stack,
    /// Only for pages and dialogs: the user cannot leave it with a button.
    keeps_user: bool,
    /// Only for pages: the view to show at the top.
    header: Option<nsh_core::NodeId>,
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
    bar: ScrollBar,
}

/// What is drawn on the screen, each in front of the one before.
enum Layer {
    View(Place),
    /// The bar of a view that scrolls. The place is that of the view.
    ScrollBar(Place),
}

/// Where a view is on the screen.
#[derive(Clone)]
pub struct Place {
    pub id: nsh_core::NodeId,
    /// What a finger on this view presses: the view itself, or else the closest one around it
    /// that can be pressed. None if there is none, even if there is something behind this view.
    pub pressed_view: Option<nsh_core::NodeId>,
    /// That view never gets the focus, so a finger on it leaves the focus where it is.
    pub keeps_focus: bool,
    /// What a finger on this view scrolls: the view itself or the closest one around it, if it
    /// can scroll.
    pub scroll_view: Option<nsh_core::NodeId>,
    /// The view is only shown in this area, because a view around it scrolls or cuts it off.
    clip: vitakit_gxm::Area,
    /// The opacity of the view together with those around it.
    opacity: f32,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Views {
    /// Holds only the root, which NSH expects to exist.
    pub fn new(
        glyph_pictures: GlyphPictures,
        text_engine: VitaTextEngine,
        pictures: Pictures,
        nsh: nsh_engine::EngineControl,
    ) -> Self {
        Self {
            views: collections::HashMap::from([(nsh_core::ROOT_ID, View::default())]),
            dialogs: Vec::new(),
            glyph_pictures,
            text_engine,
            pictures,
            nsh,
            requested_focus: None,
            have_changed: false,
        }
    }

    pub fn apply(&mut self, change: nsh_core::MountItem) -> anyhow::Result<()> {
        self.have_changed = true;

        match change {
            nsh_core::MountItem::Create { id, kind } if is_supported_kind(kind) => {
                let view = View {
                    kind,
                    scroll: (kind == nsh_core::ViewKind::Scroll).then(Scroll::default),
                    input: (kind == nsh_core::ViewKind::Input).then(Box::default),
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
                self.dialogs.retain(|dialog| *dialog != id);
            }
            nsh_core::MountItem::Frame { id, frame } => {
                self.view(id)?.frame = frame;
                self.update_scroll(id);
            }
            nsh_core::MountItem::ScrollContent { id, size } => {
                if let Some(scroll) = &mut self.view(id)?.scroll {
                    scroll.content_height = size.height.0;
                }
                self.update_scroll(id);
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
            nsh_core::MountItem::ScrollConfig {
                id,
                horizontal: false,
                scrollbar_visible,
                scroll_value: None,
                pull_value: None,
                mirrored: false,
                ..
            } => {
                if let Some(scroll) = &mut self.view(id)?.scroll {
                    scroll.bar.is_turned_off = !scrollbar_visible;
                }
            }
            nsh_core::MountItem::ViewStyle { id, style } if is_supported(&style) => {
                let view = self.view(id)?;
                view.background = style.background_color;
                view.corner_radii = style.radii();
                view.borders = style.borders;
                view.shadows = style
                    .effects
                    .as_ref()
                    .map_or(Vec::new(), |effects| effects.box_shadows.clone());
                view.opacity = style.opacity;
                view.cuts_children = style.overflow_hidden;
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
            nsh_core::MountItem::ScreenConfig { id, config } => {
                let view = self.view(id)?;
                view.keeps_user = config.prevent_back;
                view.header = config.header_view;
            }
            nsh_core::MountItem::ModalConfig { id, config } => {
                self.view(id)?.keeps_user = !config.close_on_escape;
            }
            nsh_core::MountItem::Input { id, config } => {
                if let Some(input) = self.find_input(id) {
                    input.config = *config;
                }
                self.show_input(id);
            }
            nsh_core::MountItem::InputValue { id, text, count } => {
                if let Some(input) = self.find_input(id) {
                    input.set_text(text, count);
                }
                self.show_input(id);
            }
            nsh_core::MountItem::InputContent { id, content } => {
                if let Some(input) = self.find_input(id) {
                    input.content = content;
                }
                self.show_input(id);
            }
            nsh_core::MountItem::Events { id, events }
                if are_supported(events, self.view(id)?.kind) =>
            {
                let view = self.view(id)?;
                view.is_pressable = events.contains(nsh_core::EventKind::Press);
                view.hears_long_press = events.contains(nsh_core::EventKind::LongPress);
                view.listens_to_buttons = events.contains(buttons::QUESTION);
            }
            nsh_core::MountItem::ViewProps { id, props } if are_supported_props(&props) => {
                let view = self.view(id)?;
                view.is_disabled = props.disabled;
                view.long_press_delay = props.long_press_delay;
                view.never_gets_focus = props.focusable == Some(false);
            }
            // The view may be new, and still without a place on the screen.
            nsh_core::MountItem::Command {
                id,
                command: nsh_core::Command::Focus,
            } => self.requested_focus = Some(id),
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

    /// How far to scroll until a view is fully visible. Below 0, it is further up.
    pub fn find_hidden_distance(&self, place: &Place) -> f32 {
        let hidden_above = place.clip.y - (place.y - SCROLL_MARGIN);
        let hidden_below = place.y + place.height + SCROLL_MARGIN - place.clip.bottom();

        match hidden_above > 0.0 {
            true => -hidden_above,
            false => hidden_below.max(0.0),
        }
    }

    /// How long a press of a view has to be to count as a long one. None if the app has no code for
    /// that.
    pub fn find_long_press_delay(&self, id: nsh_core::NodeId) -> Option<time::Duration> {
        let view = self.views.get(&id).filter(|view| view.hears_long_press)?;
        let milliseconds = view.long_press_delay.unwrap_or(input::LONG_PRESS);

        Some(time::Duration::from_millis(milliseconds as u64))
    }

    /// The views that can be pressed, from back to front.
    pub fn pressable_places(&self) -> Vec<Place> {
        let mut places = self.front_places();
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
        let mut layers = self.layers();
        layers.retain(|layer| match layer {
            Layer::View(place) => place.is_near(self.views[&place.id].find_shadow_reach()),
            Layer::ScrollBar(place) => place.is_visible(),
        });

        self.prepare_pictures(&layers)?;

        let mut shapes = Vec::new();
        for layer in &layers {
            match layer {
                Layer::View(place) => shapes.extend(self.view_shapes(place)?),
                Layer::ScrollBar(place) => shapes.extend(self.scroll_bar_shapes(place)),
            }
        }

        Ok(shapes)
    }

    /// Gets the textures ready for all texts and pictures that are drawn now.
    fn prepare_pictures(&mut self, layers: &[Layer]) -> anyhow::Result<()> {
        self.glyph_pictures.start_screen();
        self.pictures.start_screen();

        for layer in layers {
            let Layer::View(place) = layer else {
                continue;
            };

            let view = &self.views[&place.id];
            if let Some(text) = &view.text {
                self.glyph_pictures.prepare(text_block(&text.layout)?)?;
            }
            if let Some(image) = &view.image {
                self.pictures
                    .prepare(&image.uri, image.resize_mode, place.width, place.height);
            }
        }

        Ok(())
    }

    /// A view without its children.
    fn view_shapes(&self, place: &Place) -> anyhow::Result<Vec<vitakit_gxm::Shape<'_>>> {
        let view = &self.views[&place.id];

        let mut shapes = vec![vitakit_gxm::Shape::Clip(place.clip)];
        shapes.extend(shapes::find_shadows(view, place));
        shapes.push(shapes::find_background(view, place));

        if let Some(image) = &view.image
            && let Some(picture) =
                self.pictures
                    .find(&image.uri, image.resize_mode, place.width, place.height)
        {
            shapes.push(shapes::find_image(view, place, image, picture));
        }

        shapes.extend(shapes::find_borders(view, place));

        if let Some(text) = &view.text {
            let block = text_block(&text.layout)?;
            let x = place.x + text.start.x.0;
            let y = place.y + text.start.y.0;
            if view.input.is_some() {
                // What the user wrote can be longer than the view.
                shapes.push(vitakit_gxm::Shape::Clip(place.clip.overlap(&place.area())));
            }
            shapes.extend(self.glyph_pictures.show(block, x, y));
        }

        for shape in &mut shapes {
            shapes::fade(shape, place.opacity);
        }

        Ok(shapes)
    }

    /// The bar of the view that scrolls at this place.
    fn scroll_bar_shapes(&self, place: &Place) -> Vec<vitakit_gxm::Shape<'static>> {
        let Some(scroll) = &self.views[&place.id].scroll else {
            return Vec::new();
        };

        vec![
            vitakit_gxm::Shape::Clip(place.clip),
            scroll_bar::find_shape(scroll, place),
        ]
    }

    pub fn find_input(&mut self, id: nsh_core::NodeId) -> Option<&mut TextInput> {
        self.views.get_mut(&id)?.input.as_deref_mut()
    }

    /// Has to be called after a change of a text input.
    pub fn show_input(&mut self, id: nsh_core::NodeId) {
        if let Some(view) = self.views.get_mut(&id)
            && let Some(input) = &view.input
        {
            let (layout, start) = input.lay_out(&self.text_engine);
            view.text = Some(Text { layout, start });
            self.have_changed = true;
        }
    }

    /// Shows the pictures that were loaded since the last call.
    pub fn receive_pictures(&mut self, gpu: &vitakit_gxm::Gpu) -> anyhow::Result<()> {
        if self.pictures.receive(gpu)? {
            self.have_changed = true;
        }

        Ok(())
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

    /// Has to be called when a view that may scroll, or its content, has a new size.
    fn update_scroll(&mut self, id: nsh_core::NodeId) {
        // A view that gets larger can have less to scroll.
        self.scroll_by(id, 0.0);

        if let Some(view) = self.views.get_mut(&id) {
            let is_bar_needed = view.max_offset() > 0.0;
            if let Some(scroll) = &mut view.scroll {
                scroll.bar.set_needed(is_bar_needed);
            }
        }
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
        scroll.bar.show();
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
        let view = self.view(child)?;
        if view.kind == nsh_core::ViewKind::Modal && view.parent.is_none() {
            self.open_dialog(child);
        }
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

    /// Where all views are, from back to front.
    fn places(&self) -> Vec<Place> {
        let places = self.layers().into_iter().filter_map(|layer| match layer {
            Layer::View(place) => Some(place),
            Layer::ScrollBar(_) => None,
        });

        places.collect()
    }

    /// From back to front: a view, then its children in front of it, and then its scroll bar.
    /// Dialogs are in front of everything else.
    fn layers(&self) -> Vec<Layer> {
        let root = Place {
            id: nsh_core::ROOT_ID,
            pressed_view: None,
            keeps_focus: false,
            scroll_view: None,
            clip: vitakit_gxm::Area::SCREEN,
            opacity: 1.0,
            x: 0.0,
            y: 0.0,
            width: vitakit_gxm::SCREEN_WIDTH as f32,
            height: vitakit_gxm::SCREEN_HEIGHT as f32,
        };

        let mut layers = Vec::new();
        self.add_layers(root.clone(), &mut layers);
        for dialog in &self.dialogs {
            if self.is_dialog_open(*dialog) {
                let place = Place {
                    id: *dialog,
                    ..root.clone()
                };
                self.add_layers(place, &mut layers);
            }
        }

        layers
    }

    fn add_layers(&self, place: Place, layers: &mut Vec<Layer>) {
        let view = &self.views[&place.id];
        let child_places: Vec<Place> = view
            .children
            .iter()
            .filter(|child| self.views[child].is_shown_in_parent())
            .map(|child| self.find_place(*child, &place))
            .collect();

        let has_scroll_bar = view
            .scroll
            .as_ref()
            .is_some_and(|scroll| scroll.bar.is_visible());
        let scroll_bar = has_scroll_bar.then(|| Layer::ScrollBar(place.clone()));

        layers.push(Layer::View(place));
        for child_place in child_places {
            self.add_layers(child_place, layers);
        }
        layers.extend(scroll_bar);
    }

    fn find_place(&self, id: nsh_core::NodeId, parent: &Place) -> Place {
        let view = &self.views[&id];
        let can_write = view
            .input
            .as_ref()
            .is_some_and(|input| input.config.editable);
        let (pressed_view, keeps_focus) = match view.is_pressable || can_write {
            // Nothing behind a disabled view can be pressed either.
            true if view.is_disabled => (None, false),
            true => (Some(id), view.never_gets_focus),
            false => (parent.pressed_view, parent.keeps_focus),
        };
        let scroll_view = match view.max_offset() > 0.0 {
            true => Some(id),
            false => parent.scroll_view,
        };

        // The content of a parent that scrolls moves up, and is only shown inside of the parent.
        let parent_view = &self.views[&parent.id];
        let parent_offset = parent_view
            .scroll
            .as_ref()
            .map_or(0.0, |scroll| scroll.offset);
        let clip = match parent_view.scroll.is_some() || parent_view.cuts_children {
            // Round corners of the parent do not cut anything off.
            true => parent.clip.overlap(&parent.area()),
            false => parent.clip,
        };

        Place {
            id,
            pressed_view,
            keeps_focus,
            scroll_view,
            clip,
            opacity: parent.opacity * view.opacity,
            x: parent.x + view.frame.origin.x.0,
            y: parent.y + view.frame.origin.y.0 - parent_offset,
            width: view.frame.size.width.0,
            height: view.frame.size.height.0,
        }
    }
}

impl Default for View {
    /// A view that NSH has just created.
    fn default() -> Self {
        let style = nsh_core::ViewStyle::default();

        Self {
            kind: nsh_core::ViewKind::View,
            frame: nsh_core::Bounds::default(),
            background: style.background_color,
            corner_radii: style.radii(),
            borders: style.borders,
            shadows: Vec::new(),
            opacity: style.opacity,
            cuts_children: style.overflow_hidden,
            text: None,
            image: None,
            input: None,
            is_pressable: false,
            hears_long_press: false,
            long_press_delay: None,
            listens_to_buttons: false,
            is_disabled: false,
            never_gets_focus: false,
            is_hidden: style.hidden,
            is_away: false,
            stack: navigation::Stack::default(),
            keeps_user: false,
            header: None,
            scroll: None,
            parent: None,
            children: Vec::new(),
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

    fn is_shown_in_parent(&self) -> bool {
        !self.is_hidden && !self.is_away && self.kind != nsh_core::ViewKind::Modal
    }

    /// How far the shadows reach out of the view at most.
    fn find_shadow_reach(&self) -> f32 {
        let reaches = self.shadows.iter().map(|shadow| {
            let offset = shadow.offset_x.0.abs().max(shadow.offset_y.0.abs());

            offset + shadow.spread.0 + shadow.blur.0
        });

        reaches.fold(0.0, f32::max)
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
        self.is_near(0.0)
    }

    /// Whether the user sees the middle of the view, and not only an edge.
    pub fn is_mostly_visible(&self) -> bool {
        self.contains(self.center_x(), self.center_y())
    }

    /// Whether the visible part of the screen is less than this far away.
    fn is_near(&self, distance: f32) -> bool {
        let wider_area = vitakit_gxm::Area {
            x: self.x - distance,
            y: self.y - distance,
            width: self.width + distance * 2.0,
            height: self.height + distance * 2.0,
        };
        let visible = self.clip.overlap(&wider_area);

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

/// What our text engine put into a layout.
fn text_block(layout: &nsh_core::TextLayout) -> anyhow::Result<&TextBlock> {
    layout
        .downcast()
        .context("the text does not come from the text engine of nsh-platform-vita")
}

fn is_supported_kind(kind: nsh_core::ViewKind) -> bool {
    matches!(
        kind,
        nsh_core::ViewKind::View
            | nsh_core::ViewKind::Text
            | nsh_core::ViewKind::Image
            | nsh_core::ViewKind::Scroll
            | nsh_core::ViewKind::Input
            | nsh_core::ViewKind::Stack
            | nsh_core::ViewKind::Screen
            | nsh_core::ViewKind::HeaderItem
            | nsh_core::ViewKind::Modal
    )
}

/// Whether a style only has what `views/shapes.rs` can draw.
fn is_supported(style: &nsh_core::ViewStyle) -> bool {
    let has_supported_effects = style.effects.as_ref().is_none_or(|effects| {
        let supported_part = nsh_core::Effects {
            box_shadows: effects.box_shadows.clone(),
            ..nsh_core::Effects::default()
        };
        let has_inner_shadow = effects.box_shadows.iter().any(|shadow| shadow.inset);

        **effects == supported_part && !has_inner_shadow
    });
    let supported_part = nsh_core::ViewStyle {
        background_color: style.background_color,
        border_radius: style.border_radius,
        corner_radius: style.corner_radius,
        borders: style.borders,
        opacity: style.opacity,
        overflow_hidden: style.overflow_hidden,
        effects: style.effects.clone(),
        hidden: style.hidden,
        // The Vita has no mouse.
        cursor: style.cursor,
        ..nsh_core::ViewStyle::default()
    };

    let has_solid_borders = style.borders.style == nsh_core::BorderStyle::Solid;

    *style == supported_part && has_supported_effects && has_solid_borders
}

/// Whether an app only wants to know about events that `buttons` and `focus` send. `focus` sends
/// them to views that can be pressed.
fn are_supported(events: nsh_core::EventMask, kind: nsh_core::ViewKind) -> bool {
    let mut other_events = events;
    other_events.set(buttons::QUESTION, false);
    if other_events.is_empty() {
        return true;
    }

    match kind {
        nsh_core::ViewKind::Input => {
            other_events.set(nsh_core::EventKind::ChangeText, false);
            other_events.set(nsh_core::EventKind::SubmitEditing, false);
        }
        // `views/pages.rs` sends the events of these. Those about animations never come, as pages
        // and dialogs appear at once.
        nsh_core::ViewKind::Screen | nsh_core::ViewKind::Modal => return true,
        _ => {}
    }
    for event in [
        nsh_core::EventKind::Press,
        nsh_core::EventKind::LongPress,
        nsh_core::EventKind::PressDown,
        nsh_core::EventKind::PressUp,
        nsh_core::EventKind::Focus,
        nsh_core::EventKind::Blur,
    ] {
        other_events.set(event, false);
    }

    let is_pressable = events.contains(nsh_core::EventKind::Press);

    let can_get_focus = is_pressable || kind == nsh_core::ViewKind::Input;

    can_get_focus && other_events.is_empty()
}

fn are_supported_props(props: &nsh_core::ViewProps) -> bool {
    let supported_part = nsh_core::ViewProps {
        disabled: props.disabled,
        long_press_delay: props.long_press_delay,
        // A view that gets the focus without being pressable is not supported yet.
        focusable: props.focusable.filter(|is_focusable| !is_focusable),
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
