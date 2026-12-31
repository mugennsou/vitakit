//! Reads the fonts of the Vita, and finds one that has a character.

use std::{collections, fs, sync::Arc};

use anyhow::Context as _;
use cosmic_text::fontdb;

/// Where the system keeps its fonts. They are ordinary OpenType files.
const FONT_FOLDER: &str = "sa0:data/font/pvf";

const REGULAR: fontdb::Weight = fontdb::Weight::NORMAL;
const BOLD: fontdb::Weight = fontdb::Weight::BOLD;

/// Fonts that belong together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Family {
    /// The letters of English and other European languages.
    Latin,
    /// Chinese characters in the forms of mainland China. It also has the Japanese kana.
    Chinese,
    /// Chinese characters in the forms of Japan, kana and many symbols.
    Japanese,
}

struct FontFile {
    name: &'static str,
    weight: fontdb::Weight,
    style: fontdb::Style,
}

impl Family {
    /// The name by which the text library knows the family.
    pub fn name(self) -> &'static str {
        match self {
            Self::Latin => "Vita Latin",
            Self::Chinese => "Vita Chinese",
            Self::Japanese => "Vita Japanese",
        }
    }

    /// The regular font comes first. Only the Latin family has others.
    fn files(self) -> &'static [FontFile] {
        match self {
            Self::Latin => &[
                FontFile {
                    name: "ltn0.pvf",
                    weight: REGULAR,
                    style: fontdb::Style::Normal,
                },
                FontFile {
                    name: "ltn2.pvf",
                    weight: REGULAR,
                    style: fontdb::Style::Italic,
                },
                FontFile {
                    name: "ltn4.pvf",
                    weight: BOLD,
                    style: fontdb::Style::Normal,
                },
                FontFile {
                    name: "ltn6.pvf",
                    weight: BOLD,
                    style: fontdb::Style::Italic,
                },
            ],
            Self::Chinese => &[FontFile {
                name: "cn0.pvf",
                weight: REGULAR,
                style: fontdb::Style::Normal,
            }],
            Self::Japanese => &[FontFile {
                name: "jpn0.pvf",
                weight: REGULAR,
                style: fontdb::Style::Normal,
            }],
        }
    }
}

/// The fonts that have been read. The Chinese one alone takes 8 MB, so a family is only read
/// when a text needs it.
pub struct Fonts {
    /// The fonts in the form that `cosmic-text` needs.
    pub system: cosmic_text::FontSystem,
    /// The regular font of each family that has been read.
    regular_fonts: collections::HashMap<Family, Arc<cosmic_text::Font>>,
}

/// A part of a text that one family can show.
pub struct Run<'a> {
    pub family: Family,
    pub text: &'a str,
}

impl Default for Fonts {
    fn default() -> Self {
        Self::new()
    }
}

impl Fonts {
    /// Reads nothing yet.
    pub fn new() -> Self {
        Self {
            system: cosmic_text::FontSystem::new_with_locale_and_db(
                "en-US".to_string(),
                fontdb::Database::new(),
            ),
            regular_fonts: collections::HashMap::new(),
        }
    }

    /// Splits a text wherever another family is needed. Many characters look different in
    /// Chinese and in Japanese, so the language of the text decides which family is asked first.
    pub fn split<'a>(&mut self, text: &'a str, is_japanese: bool) -> anyhow::Result<Vec<Run<'a>>> {
        // The text library needs at least one font, even for a text that shows nothing.
        self.regular_font(Family::Latin)?;

        let mut runs = Vec::new();
        let mut run_start = 0;
        let mut run_family = None;
        for (position, character) in text.char_indices() {
            // Without a family, the character stays with the one before it. At the start of the
            // text, it goes with the one after it.
            let Some(family) = self.find_family(character, is_japanese)? else {
                continue;
            };

            if let Some(run_family) = run_family
                && run_family != family
            {
                runs.push(Run {
                    family: run_family,
                    text: &text[run_start..position],
                });
                run_start = position;
            }
            run_family = Some(family);
        }
        runs.push(Run {
            family: run_family.unwrap_or(Family::Latin),
            text: &text[run_start..],
        });

        Ok(runs)
    }

    /// The first family that has the character. None if there is no such family, or if the
    /// character has to be shown with the font of the one before it.
    fn find_family(
        &mut self,
        character: char,
        is_japanese: bool,
    ) -> anyhow::Result<Option<Family>> {
        if character.is_control() || changes_previous(character) {
            return Ok(None);
        }

        // The Japanese family has the most symbols, and is much smaller than the Chinese one.
        let order = match is_japanese || is_symbol(character) {
            true => [Family::Latin, Family::Japanese, Family::Chinese],
            false => [Family::Latin, Family::Chinese, Family::Japanese],
        };
        for family in order {
            let font = self.regular_font(family)?;
            // Fonts give this number to characters that they do not have.
            if font.as_swash().charmap().map(character) != 0 {
                return Ok(Some(family));
            }
        }

        Ok(None)
    }

    /// Reads the family if no text has needed it yet.
    fn regular_font(&mut self, family: Family) -> anyhow::Result<Arc<cosmic_text::Font>> {
        if let Some(font) = self.regular_fonts.get(&family) {
            return Ok(font.clone());
        }

        let mut ids = Vec::new();
        for file in family.files() {
            let path = format!("{FONT_FOLDER}/{}", file.name);
            let data = fs::read(&path).with_context(|| {
                format!("could not read the font {path}. Vita3K needs the font package of Sony")
            })?;
            let id = add_font(self.system.db_mut(), data, family, file)
                .with_context(|| format!("{path} is not a font"))?;
            ids.push(id);
        }

        let font = self
            .system
            .get_font(ids[0], REGULAR)
            .with_context(|| format!("could not use the font {}", family.name()))?;
        self.regular_fonts.insert(family, font.clone());

        Ok(font)
    }
}

/// Adds a font under our own name, weight and style, as those in the file are not reliable.
fn add_font(
    fonts: &mut fontdb::Database,
    data: Vec<u8>,
    family: Family,
    file: &FontFile,
) -> anyhow::Result<fontdb::ID> {
    let source = fontdb::Source::Binary(Arc::new(data));
    let id = *fonts
        .load_font_source(source)
        .first()
        .context("the file has no font")?;

    let mut font = fonts.face(id).context("the font is gone")?.clone();
    font.families = vec![(
        family.name().to_string(),
        fontdb::Language::English_UnitedStates,
    )];
    font.weight = file.weight;
    font.style = file.style;

    fonts.remove_face(id);

    Ok(fonts.push_face_info(font))
}

/// Accents, joiners and the like, which are drawn together with the character before them.
fn changes_previous(character: char) -> bool {
    matches!(
        character,
        '\u{0300}'..='\u{036F}'
            | '\u{200B}'..='\u{200D}'
            | '\u{3099}'
            | '\u{309A}'
            | '\u{FE00}'..='\u{FE0F}'
    )
}

/// Punctuation, arrows, mathematical signs and shapes.
fn is_symbol(character: char) -> bool {
    matches!(character, '\u{2010}'..='\u{2E7F}')
}
