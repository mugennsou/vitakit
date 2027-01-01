//! A text whose glyphs have their places.

pub struct TextBlock {
    /// Red, green, blue and alpha.
    pub color: [u8; 4],
    pub glyphs: Vec<PlacedGlyph>,
}

/// A glyph on the baseline, the line that letters stand on.
pub struct PlacedGlyph {
    /// Names the picture of the glyph: its font, its size and which glyph it is.
    pub picture: cosmic_text::CacheKey,
    /// In pixels, from the left of the text.
    pub x: i32,
    /// The baseline, in pixels from the top of the text.
    pub y: i32,
}

impl TextBlock {
    /// Takes the places from a text that is broken into lines.
    pub fn new(text: &cosmic_text::Buffer, max_lines: usize, color: [u8; 4]) -> Self {
        let mut glyphs = Vec::new();
        for line in text.layout_runs().take(max_lines) {
            // Glyphs are only sharp if the baseline is at a whole pixel.
            let baseline = line.line_y.round();
            for glyph in line.glyphs {
                let place = glyph.physical((0.0, baseline), 1.0);
                glyphs.push(PlacedGlyph {
                    picture: place.cache_key,
                    x: place.x,
                    y: place.y,
                });
            }
        }

        Self { color, glyphs }
    }
}
