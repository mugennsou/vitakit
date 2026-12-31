//! Tells NSH how large text is, and where its glyphs go.

use std::{cell::RefCell, rc::Rc, sync::Arc};

use nsh_core::TextEngine;

use crate::text::{TextBlock, fonts};

/// The usual distance between two lines, for a font size of 1.
const LINE_HEIGHT: f32 = 1.2;

pub struct VitaTextEngine {
    pub fonts: Rc<RefCell<cosmic_text::FontSystem>>,
}

/// A text whose glyphs are known. Its lines depend on the width, which changes.
pub struct PreparedText {
    text: RefCell<cosmic_text::Buffer>,
    /// Red, green, blue and alpha.
    color: [u8; 4],
}

impl TextEngine for VitaTextEngine {
    type Prepared = PreparedText;

    /// Finds the glyphs of a text.
    fn prepare(&self, text: &nsh_core::AttributedText) -> PreparedText {
        let style = match text.spans.as_slice() {
            // Empty text still has the height of a line, in the style of the text around it.
            [] => text.paragraph_strut.unwrap_or_default(),
            [span] => span.style,
            _ => unimplemented!("text with several styles is not supported yet"),
        };
        assert!(
            is_supported(text, &style),
            "nsh-platform-vita does not support this text yet: {text:?}"
        );

        let mut buffer = cosmic_text::Buffer::new_empty(find_metrics(text, &style));
        buffer.set_wrap(match text.no_wrap {
            true => cosmic_text::Wrap::None,
            false => cosmic_text::Wrap::WordOrGlyph,
        });
        buffer.set_text(
            &text.text,
            &find_font(&style),
            cosmic_text::Shaping::Advanced,
            find_alignment(text.align),
        );
        buffer.shape_until_scroll(&mut self.fonts.borrow_mut(), false);
        check_glyphs(&buffer);

        PreparedText {
            text: RefCell::new(buffer),
            color: style.color.0.to_be_bytes(),
        }
    }

    /// The same, with options that not all platforms have.
    fn prepare_with(
        &self,
        text: &nsh_core::AttributedText,
        _: &nsh_core::AttachmentAlignments,
        options: &nsh_core::TextOptions,
    ) -> PreparedText {
        assert!(
            options.indent.is_none(),
            "nsh-platform-vita does not support indented text yet"
        );

        self.prepare(text)
    }

    /// The size of the text if it can be this wide. NSH may ask for several widths.
    fn measure(
        &self,
        prepared: &PreparedText,
        max_width: Option<nsh_core::Points>,
    ) -> nsh_core::Size<nsh_core::Points> {
        let mut text = prepared.text.borrow_mut();
        self.break_into_lines(&mut text, max_width);

        let mut width: f32 = 0.0;
        let mut height: f32 = 0.0;
        for line in text.layout_runs() {
            width = width.max(line.line_w);
            height += line.line_height;
        }

        // Rounded up, so that the same words fit into a line when the text gets this width.
        nsh_core::Size::new(
            nsh_core::Points(width.ceil()),
            nsh_core::Points(height.ceil()),
        )
    }

    /// Where the first line stands, from the top of the text. NSH needs it to put texts of
    /// different sizes on the same line.
    fn first_baseline(
        &self,
        prepared: &PreparedText,
        width: nsh_core::Points,
    ) -> Option<nsh_core::Points> {
        let mut text = prepared.text.borrow_mut();
        self.break_into_lines(&mut text, Some(width));
        let first_line = text.layout_runs().next()?;

        Some(nsh_core::Points(first_line.line_y.round()))
    }

    /// The final places of the glyphs, once NSH has decided about the size.
    fn layout(
        &self,
        prepared: &PreparedText,
        size: nsh_core::Size<nsh_core::Points>,
    ) -> nsh_core::TextLayout {
        let mut text = prepared.text.borrow_mut();
        self.break_into_lines(&mut text, Some(size.width));

        nsh_core::TextLayout(Arc::new(TextBlock::new(&text, prepared.color)))
    }
}

impl VitaTextEngine {
    fn break_into_lines(&self, text: &mut cosmic_text::Buffer, width: Option<nsh_core::Points>) {
        text.set_size(width.map(|width| width.0), None);
        text.shape_until_scroll(&mut self.fonts.borrow_mut(), false);
    }
}

/// Whether a text has nothing but what this file reads from it.
fn is_supported(text: &nsh_core::AttributedText, style: &nsh_core::ResolvedTextStyle) -> bool {
    let supported_text = nsh_core::AttributedText {
        text: text.text.clone(),
        spans: text.spans.clone(),
        align: text.align,
        no_wrap: text.no_wrap,
        paragraph_strut: text.paragraph_strut,
        // The language makes no difference for the fonts that we have.
        locale: text.locale,
        ..nsh_core::AttributedText::default()
    };
    let supported_style = nsh_core::ResolvedTextStyle {
        color: style.color,
        font_size: style.font_size,
        font_weight: style.font_weight,
        italic: style.italic,
        line_height: style.line_height,
        line_height_multiple: style.line_height_multiple,
        ..nsh_core::ResolvedTextStyle::default()
    };

    *text == supported_text && *style == supported_style
}

fn find_metrics(
    text: &nsh_core::AttributedText,
    style: &nsh_core::ResolvedTextStyle,
) -> cosmic_text::Metrics {
    // Text inside of another text cannot make the lines lower than the outer one has them.
    let outer_line_height = match &text.paragraph_strut {
        Some(outer_style) => find_line_height(outer_style),
        None => 0.0,
    };
    let line_height = find_line_height(style).max(outer_line_height);

    cosmic_text::Metrics::new(style.font_size.0, line_height)
}

fn find_line_height(style: &nsh_core::ResolvedTextStyle) -> f32 {
    // NSH has already multiplied it if the app gave a multiple. 0 means that there is none.
    match style.line_height.0 {
        0.0 => style.font_size.0 * LINE_HEIGHT,
        line_height => line_height,
    }
}

/// The font that is closest to the style. The Vita only has a regular and a bold one, each
/// upright and italic.
fn find_font(style: &nsh_core::ResolvedTextStyle) -> cosmic_text::Attrs<'static> {
    let weight = match style.font_weight {
        ..600 => cosmic_text::Weight::NORMAL,
        600.. => cosmic_text::Weight::BOLD,
    };
    let slant = match style.italic {
        true => cosmic_text::Style::Italic,
        false => cosmic_text::Style::Normal,
    };

    cosmic_text::Attrs::new()
        .family(cosmic_text::Family::Name(fonts::LATIN_FAMILY))
        .weight(weight)
        .style(slant)
}

fn find_alignment(align: nsh_core::TextAlign) -> Option<cosmic_text::Align> {
    match align {
        nsh_core::TextAlign::Auto => None,
        nsh_core::TextAlign::Left => Some(cosmic_text::Align::Left),
        nsh_core::TextAlign::Center => Some(cosmic_text::Align::Center),
        nsh_core::TextAlign::Right => Some(cosmic_text::Align::Right),
        nsh_core::TextAlign::Justify => Some(cosmic_text::Align::Justified),
    }
}

/// Ends the app if the fonts lack a character, instead of showing an empty box for it.
fn check_glyphs(text: &cosmic_text::Buffer) {
    for line in text.layout_runs() {
        for glyph in line.glyphs {
            // Fonts keep the empty box under this number.
            let is_missing = glyph.glyph_id == 0;
            assert!(
                !is_missing,
                "nsh-platform-vita cannot show {:?} yet",
                &line.text[glyph.start..glyph.end]
            );
        }
    }
}
