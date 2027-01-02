//! Draws the views and their scroll bars, from back to front.

use anyhow::Context as _;

use super::{Layer, Place, Views, scroll_bar, shapes};
use crate::text::TextBlock;

impl Views {
    /// What to draw, from back to front.
    pub fn shapes(&mut self) -> anyhow::Result<Vec<vitakit_gxm::Shape<'_>>> {
        let mut layers = self.layers();
        layers.retain(|layer| match layer {
            Layer::View(place) => place.is_near(self.views[&place.id].find_shadow_reach()),
            Layer::ScrollBar(place) => place.is_visible(),
        });

        self.prepare_pictures(&layers)?;
        self.report_pictures(&layers);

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

    /// Tells the app once for each view whether its picture is there.
    fn report_pictures(&mut self, layers: &[Layer]) {
        for layer in layers {
            let Layer::View(place) = layer else {
                continue;
            };
            let view = self.views.get_mut(&place.id);
            let Some(image) = view.and_then(|view| view.image.as_mut()) else {
                continue;
            };
            if image.is_reported {
                continue;
            }

            let event =
                self.pictures
                    .find_event(&image.uri, image.resize_mode, place.width, place.height);
            if let Some((kind, payload)) = event {
                self.nsh.dispatch_event(place.id, kind, payload);
                image.is_reported = true;
            }
        }
    }

    /// A view without its children.
    fn view_shapes(&self, place: &Place) -> anyhow::Result<Vec<vitakit_gxm::Shape<'_>>> {
        let view = &self.views[&place.id];

        let mut shapes = vec![vitakit_gxm::Shape::Clip(place.clip)];
        shapes.extend(shapes::find_shadows(view, place));
        shapes.push(shapes::find_background(view, place));

        if let Some(renderer) = self.renderers.get(&place.id) {
            shapes.push(vitakit_gxm::Shape::Clip(place.clip.overlap(&place.area())));
            shapes.extend(renderer.draw(place.area()));
            shapes.push(vitakit_gxm::Shape::Clip(place.clip));
        }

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
}

/// What our text engine put into a layout.
fn text_block(layout: &nsh_core::TextLayout) -> anyhow::Result<&TextBlock> {
    layout
        .downcast()
        .context("the text does not come from the text engine of nsh-platform-vita")
}
