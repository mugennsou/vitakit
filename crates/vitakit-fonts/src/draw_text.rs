//! Draws a text into pixels.

use crate::Fonts;

/// The height of a line, as a multiple of the font size.
const LINE_HEIGHT: f32 = 1.5;

impl Fonts {
    /// Draws a text from the top left corner of a picture. What does not fit is cut off. The
    /// sizes are in pixels. Characters that differ between Chinese and Japanese get their
    /// Chinese form.
    ///
    /// Returns how much the text covers each pixel, from 0 to 255, row by row.
    pub fn draw_text(
        &mut self,
        text: &str,
        font_size: f32,
        width: u32,
        height: u32,
    ) -> anyhow::Result<Vec<u8>> {
        let mut layout = self.lay_out(text, font_size)?;
        let mut pixels = vec![0; (width * height) as usize];

        layout.draw(
            &mut self.system,
            &mut cosmic_text::SwashCache::new(),
            cosmic_text::Color::rgb(255, 255, 255),
            |x, y, _, _, color| {
                let is_inside = (0..width as i32).contains(&x) && (0..height as i32).contains(&y);
                if is_inside {
                    let pixel = &mut pixels[(y as u32 * width + x as u32) as usize];
                    // Characters can overlap.
                    *pixel = color.a().max(*pixel);
                }
            },
        );

        Ok(pixels)
    }

    /// Finds a font for each part of the text, and prepares the lines.
    fn lay_out(&mut self, text: &str, font_size: f32) -> anyhow::Result<cosmic_text::Buffer> {
        let is_japanese = false;
        let runs = self.split(text, &[], is_japanese)?;
        let parts = runs.iter().map(|run| {
            let family = cosmic_text::Family::Name(run.family.name());
            (run.text, cosmic_text::Attrs::new().family(family))
        });

        let metrics = cosmic_text::Metrics::relative(font_size, LINE_HEIGHT);
        let mut layout = cosmic_text::Buffer::new_empty(metrics);
        layout.set_rich_text(
            parts,
            &cosmic_text::Attrs::new(),
            cosmic_text::Shaping::Advanced,
            None,
        );

        Ok(layout)
    }
}
