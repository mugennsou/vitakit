//! The views of the app, as NSH last described them.

use std::collections;

use anyhow::Context as _;

const BLACK: [u8; 3] = [0, 0, 0];

pub struct Views {
    views: collections::HashMap<nsh_core::NodeId, View>,
}

#[derive(Default)]
struct View {
    background: nsh_core::Color,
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
            nsh_core::MountItem::Frame { frame, .. } if fills_screen(frame) => {}
            nsh_core::MountItem::ViewStyle { id, style } if is_plain_background(&style) => {
                self.view(id)?.background = style.background_color;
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

    /// The color of the frontmost view that has one, as every view fills the screen.
    pub fn screen_color(&self) -> [u8; 3] {
        self.color_over(BLACK, nsh_core::ROOT_ID)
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

    /// The color after a view and its children are drawn over `color_behind`.
    fn color_over(&self, color_behind: [u8; 3], id: nsh_core::NodeId) -> [u8; 3] {
        let view = &self.views[&id];
        let own_color = match view.background.0.to_be_bytes() {
            [_, _, _, 0] => color_behind,
            [red, green, blue, _] => [red, green, blue],
        };

        view.children
            .iter()
            .fold(own_color, |color, child| self.color_over(color, *child))
    }
}

fn fills_screen(frame: nsh_core::Bounds<nsh_core::Points>) -> bool {
    let width = vitakit_gxm::SCREEN_WIDTH as f32;
    let height = vitakit_gxm::SCREEN_HEIGHT as f32;

    frame.origin == nsh_core::Point::new(nsh_core::Points(0.0), nsh_core::Points(0.0))
        && frame.size == nsh_core::Size::new(nsh_core::Points(width), nsh_core::Points(height))
}

/// Whether a style has nothing but a background, which is opaque or not there at all.
fn is_plain_background(style: &nsh_core::ViewStyle) -> bool {
    let plain_background = nsh_core::ViewStyle {
        background_color: style.background_color,
        ..nsh_core::ViewStyle::default()
    };
    let [_, _, _, alpha] = style.background_color.0.to_be_bytes();

    *style == plain_background && matches!(alpha, 0 | 255)
}
