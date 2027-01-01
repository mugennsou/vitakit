//! Tells NSH how large text is, and where its glyphs go.

use std::{cell::RefCell, collections, rc::Rc, sync::Arc};

use nsh_core::TextEngine;
use vitakit_fonts::{Family, Fonts, Run};

use crate::text::TextBlock;

/// The usual distance between two lines, for a font size of 1.
const LINE_HEIGHT: f32 = 1.2;

/// Styles of this weight and above ask for a bold font. Regular is 400, and bold 700.
const BOLD_FROM: u16 = 600;

pub struct VitaTextEngine {
    fonts: Rc<RefCell<Fonts>>,
    /// NSH prepares the same text again and again, but each warning is only printed once.
    printed_warnings: RefCell<collections::HashSet<String>>,
}

/// A text whose glyphs are known. Its lines depend on the width, which changes.
pub struct PreparedText {
    text: RefCell<cosmic_text::Buffer>,
    /// The ellipsis already limits the lines of each paragraph. This also counts for texts with
    /// several paragraphs.
    max_lines: usize,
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
        buffer.set_ellipsize(find_ellipsis(text));

        let mut fonts = self.fonts.borrow_mut();
        let app_families = self.find_app_families(&style, &fonts);
        let runs = fonts
            .split(&text.text, &app_families, is_japanese(text))
            .unwrap_or_else(|error| panic!("{error:#}"));
        self.warn_about_missing_fonts(&style, &runs);

        let mut find_font = |family| fonts.find_closest(family, style.font_weight, style.italic);
        let font_of_empty_text = find_font(&Family::Latin);
        let parts: Vec<_> = runs
            .iter()
            .map(|run| (run.text, find_font(&run.family)))
            .collect();
        buffer.set_rich_text(
            parts,
            &font_of_empty_text,
            cosmic_text::Shaping::Advanced,
            find_alignment(text.align),
        );
        buffer.shape_until_scroll(&mut fonts.system, false);
        self.warn_about_missing_characters(&buffer);

        PreparedText {
            text: RefCell::new(buffer),
            max_lines: match text.max_lines {
                0 => usize::MAX,
                max_lines => max_lines as usize,
            },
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
        for line in text.layout_runs().take(prepared.max_lines) {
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

        nsh_core::TextLayout(Arc::new(TextBlock::new(
            &text,
            prepared.max_lines,
            prepared.color,
        )))
    }

    /// Takes a font from the app, which can then name it in styles.
    fn register_font(&self, data: &[u8]) -> Result<(), String> {
        self.fonts
            .borrow_mut()
            .add_app_font(data)
            .map_err(|error| format!("{error:#}"))
    }
}

impl VitaTextEngine {
    pub fn new(fonts: Rc<RefCell<Fonts>>) -> Self {
        Self {
            fonts,
            printed_warnings: RefCell::new(collections::HashSet::new()),
        }
    }

    fn break_into_lines(&self, text: &mut cosmic_text::Buffer, width: Option<nsh_core::Points>) {
        text.set_size(width.map(|width| width.0), None);
        text.shape_until_scroll(&mut self.fonts.borrow_mut().system, false);
    }

    /// The families that a style names, as far as the app has added them. The best comes first.
    fn find_app_families(&self, style: &nsh_core::ResolvedTextStyle, fonts: &Fonts) -> Vec<Family> {
        let Some(names) = style.font_family.map(|families| families.name()) else {
            return Vec::new();
        };

        let mut app_families = Vec::new();
        for name in nsh_core::font_families(&names) {
            // Names such as `sans-serif` stand for the fonts of the system.
            let nsh_core::FamilyName::Named(name) = name else {
                break;
            };
            match fonts.find_app_family(name) {
                Some(family) => app_families.push(family),
                None => self.warn(format!("The app has not added a font named {name:?}")),
            }
        }

        app_families
    }

    /// Of the system's families, only the Latin one has bold and italic fonts. The others show the
    /// regular one.
    fn warn_about_missing_fonts(&self, style: &nsh_core::ResolvedTextStyle, runs: &[Run]) {
        let is_regular = style.font_weight < BOLD_FROM && !style.italic;
        let needs_regular = runs
            .iter()
            .any(|run| matches!(run.family, Family::Chinese | Family::Japanese));
        if !is_regular && needs_regular {
            self.warn("The Vita has no bold or italic font for Chinese and Japanese".to_string());
        }
    }

    /// Fonts show an empty box for characters that they lack.
    fn warn_about_missing_characters(&self, text: &cosmic_text::Buffer) {
        for line in text.layout_runs() {
            for glyph in line.glyphs {
                // Fonts keep the empty box under this number.
                if glyph.glyph_id == 0 {
                    let character = &line.text[glyph.start..glyph.end];
                    self.warn(format!(
                        "The fonts of the Vita do not have the character {character:?}"
                    ));
                }
            }
        }
    }

    fn warn(&self, message: String) {
        let mut printed_warnings = self.printed_warnings.borrow_mut();
        if !printed_warnings.contains(&message) {
            log::warn!("{message}");
            printed_warnings.insert(message);
        }
    }
}

/// Whether a text has nothing but what this file reads from it.
fn is_supported(text: &nsh_core::AttributedText, style: &nsh_core::ResolvedTextStyle) -> bool {
    let supported_text = nsh_core::AttributedText {
        text: text.text.clone(),
        spans: text.spans.clone(),
        align: text.align,
        no_wrap: text.no_wrap,
        max_lines: text.max_lines,
        ellipsize: text.ellipsize,
        paragraph_strut: text.paragraph_strut,
        locale: text.locale,
        ..nsh_core::AttributedText::default()
    };
    let supported_style = nsh_core::ResolvedTextStyle {
        color: style.color,
        font_size: style.font_size,
        font_family: style.font_family,
        font_weight: style.font_weight,
        italic: style.italic,
        line_height: style.line_height,
        line_height_multiple: style.line_height_multiple,
        ..nsh_core::ResolvedTextStyle::default()
    };

    let is_cut_without_ellipsis =
        text.max_lines > 0 && text.ellipsize == nsh_core::EllipsizeMode::Clip;

    *text == supported_text && *style == supported_style && !is_cut_without_ellipsis
}

/// Where "…" stands in a text with more lines than it can have.
fn find_ellipsis(text: &nsh_core::AttributedText) -> cosmic_text::Ellipsize {
    // An app that sets no limit gets 0.
    if text.max_lines == 0 {
        return cosmic_text::Ellipsize::None;
    }

    let limit = cosmic_text::EllipsizeHeightLimit::Lines(text.max_lines as usize);
    match text.ellipsize {
        nsh_core::EllipsizeMode::Head => cosmic_text::Ellipsize::Start(limit),
        nsh_core::EllipsizeMode::Middle => cosmic_text::Ellipsize::Middle(limit),
        _ => cosmic_text::Ellipsize::End(limit),
    }
}

/// Whether characters should have their Japanese forms. Only Japanese text has kana.
fn is_japanese(text: &nsh_core::AttributedText) -> bool {
    let has_japanese_locale = text
        .locale
        .is_some_and(|locale| locale.as_str().starts_with("ja"));
    let has_kana = text
        .text
        .chars()
        .any(|character| matches!(character, '\u{3041}'..='\u{30FA}' | '\u{FF66}'..='\u{FF9D}'));

    has_japanese_locale || has_kana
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

fn find_alignment(align: nsh_core::TextAlign) -> Option<cosmic_text::Align> {
    match align {
        nsh_core::TextAlign::Auto => None,
        nsh_core::TextAlign::Left => Some(cosmic_text::Align::Left),
        nsh_core::TextAlign::Center => Some(cosmic_text::Align::Center),
        nsh_core::TextAlign::Right => Some(cosmic_text::Align::Right),
        nsh_core::TextAlign::Justify => Some(cosmic_text::Align::Justified),
    }
}
