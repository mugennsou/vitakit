//! The views of the app, as NSH last described them.

use std::collections;

use anyhow::Context as _;

pub struct Views {
    views: collections::HashMap<nsh_core::NodeId, View>,
}

#[derive(Default)]
struct View {
    /// The place in the parent and the size.
    frame: nsh_core::Bounds<nsh_core::Points>,
    background: nsh_core::Color,
    corner_radii: nsh_core::CornerRadii,
    /// From back to front.
    children: Vec<nsh_core::NodeId>,
}

impl Views {
    /// Holds only the root, which NSH expects to exist.
    pub fn new() -> Self {
        Self {
            views: collections::HashMap::from([(nsh_core::ROOT_ID, View::default())]),
        }
    }

    pub fn apply(&mut self, change: nsh_core::MountItem) -> anyhow::Result<()> {
        match change {
            nsh_core::MountItem::Create {
                id,
                kind: nsh_core::ViewKind::View,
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
            nsh_core::MountItem::LayoutDirection { rtl: false } => {}
            // The language of the text. Text itself is not supported yet, see `text.rs`.
            nsh_core::MountItem::Command {
                command: nsh_core::Command::TextLocale(_),
                ..
            } => {}
            _ => anyhow::bail!("nsh-platform-vita does not support this yet: {change:?}"),
        }

        Ok(())
    }

    /// What to draw, from back to front.
    pub fn rectangles(&self) -> Vec<vitakit_gxm::Rectangle> {
        let mut rectangles = Vec::new();
        self.add_rectangles(nsh_core::ROOT_ID, 0.0, 0.0, &mut rectangles);

        rectangles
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

    /// Adds a view and then its children, which are in front of it. `parent_x` and `parent_y`
    /// are the place of its parent on the screen.
    fn add_rectangles(
        &self,
        id: nsh_core::NodeId,
        parent_x: f32,
        parent_y: f32,
        rectangles: &mut Vec<vitakit_gxm::Rectangle>,
    ) {
        let view = &self.views[&id];
        let x = parent_x + view.frame.origin.x.0;
        let y = parent_y + view.frame.origin.y.0;
        // Makes radii smaller that are too large for the view, as in CSS.
        let corner_radii = view.corner_radii.fit(view.frame.size).to_array();

        rectangles.push(vitakit_gxm::Rectangle {
            x,
            y,
            width: view.frame.size.width.0,
            height: view.frame.size.height.0,
            color: view.background.0.to_be_bytes(),
            corner_radii: corner_radii.map(|radius| radius.0),
        });

        for child in &view.children {
            self.add_rectangles(*child, x, y, rectangles);
        }
    }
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
