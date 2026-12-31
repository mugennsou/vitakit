//! Reads the fonts of the Vita.

use std::{fs, sync::Arc};

use anyhow::Context as _;
use cosmic_text::fontdb;

/// Where the system keeps its fonts. They are ordinary OpenType files.
const FONT_FOLDER: &str = "sa0:data/font/pvf";

/// The name by which the text engine asks for the fonts.
pub const LATIN_FAMILY: &str = "Vita Latin";

const REGULAR: fontdb::Weight = fontdb::Weight::NORMAL;
const BOLD: fontdb::Weight = fontdb::Weight::BOLD;

/// The fonts with the letters of English and other European languages.
const LATIN_FONTS: [(&str, fontdb::Weight, fontdb::Style); 4] = [
    ("ltn0.pvf", REGULAR, fontdb::Style::Normal),
    ("ltn2.pvf", REGULAR, fontdb::Style::Italic),
    ("ltn4.pvf", BOLD, fontdb::Style::Normal),
    ("ltn6.pvf", BOLD, fontdb::Style::Italic),
];

pub fn read_fonts() -> anyhow::Result<cosmic_text::FontSystem> {
    let mut fonts = fontdb::Database::new();
    for (file_name, weight, style) in LATIN_FONTS {
        let path = format!("{FONT_FOLDER}/{file_name}");
        let data = fs::read(&path).with_context(|| {
            format!("could not read the font {path}. Vita3K needs the font package of Sony")
        })?;

        add_font(&mut fonts, data, weight, style)
            .with_context(|| format!("{path} is not a font"))?;
    }

    Ok(cosmic_text::FontSystem::new_with_locale_and_db(
        "en-US".to_string(),
        fonts,
    ))
}

/// Adds a font under our own name, weight and style, as those in the file are not reliable.
fn add_font(
    fonts: &mut fontdb::Database,
    data: Vec<u8>,
    weight: fontdb::Weight,
    style: fontdb::Style,
) -> anyhow::Result<()> {
    let source = fontdb::Source::Binary(Arc::new(data));
    let id = *fonts
        .load_font_source(source)
        .first()
        .context("the file has no font")?;

    let mut font = fonts.face(id).context("the font is gone")?.clone();
    font.families = vec![(
        LATIN_FAMILY.to_string(),
        fontdb::Language::English_UnitedStates,
    )];
    font.weight = weight;
    font.style = style;

    fonts.remove_face(id);
    fonts.push_face_info(font);

    Ok(())
}
