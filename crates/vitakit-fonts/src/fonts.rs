//! Reads the fonts of the Vita and of the app, and finds one that has a character.

use std::{collections, fs, ops, sync::Arc};

use anyhow::Context as _;
use cosmic_text::fontdb;

/// Where the system keeps its fonts. They are ordinary OpenType files.
const FONT_FOLDER: &str = "sa0:data/font/pvf";

const REGULAR: fontdb::Weight = fontdb::Weight::NORMAL;
const BOLD: fontdb::Weight = fontdb::Weight::BOLD;

/// How OpenType files call the weight of a variable font.
const WEIGHT_TAG: u32 = u32::from_be_bytes(*b"wght");

/// Fonts that belong together.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Family {
    /// Fonts that the app brings along, with the name that is in their files.
    App(Arc<str>),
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
    pub fn name(&self) -> &str {
        match self {
            Self::App(name) => name,
            Self::Latin => "Vita Latin",
            Self::Chinese => "Vita Chinese",
            Self::Japanese => "Vita Japanese",
        }
    }

    /// The files of the system. The regular font comes first. Only the Latin family has others.
    fn files(&self) -> &'static [FontFile] {
        match self {
            Self::App(_) => &[],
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

/// The fonts that have been read. The Chinese one alone takes 8 MB, so a family of the system is
/// only read when a text needs it.
pub struct Fonts {
    /// The fonts in the form that `cosmic-text` needs.
    pub system: cosmic_text::FontSystem,
    /// The regular font of each family that has been read.
    regular_fonts: collections::HashMap<Family, Arc<cosmic_text::Font>>,
    /// In the order in which the app added them.
    app_fonts: Vec<AppFont>,
}

struct AppFont {
    family: Family,
    font: Arc<cosmic_text::Font>,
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
            app_fonts: Vec::new(),
        }
    }

    /// Adds the content of a TrueType or OpenType file. The app may add several files of a family,
    /// such as a bold one.
    pub fn add_app_font(&mut self, data: &[u8]) -> anyhow::Result<()> {
        let is_known = self.app_fonts.iter().any(|known| known.font.data() == data);
        if is_known {
            return Ok(());
        }

        let source = fontdb::Source::Binary(Arc::new(data.to_vec()));
        let ids = self.system.db_mut().load_font_source(source);
        anyhow::ensure!(
            !ids.is_empty(),
            "the data is not a TrueType or OpenType font, or the font has no name"
        );

        for id in ids {
            let info = self.system.db().face(id).context("the font is gone")?;
            let (name, _) = info.families.first().context("the font has no name")?;
            let family = Family::App(name.as_str().into());
            let weight = info.weight;

            let font = self
                .system
                .get_font(id, weight)
                .with_context(|| format!("could not use the font {}", family.name()))?;
            self.app_fonts.push(AppFont { family, font });
        }

        Ok(())
    }

    /// The family that the app has added under this name. Capital and small letters are the same.
    pub fn find_app_family(&self, name: &str) -> Option<Family> {
        let app_font = self
            .app_fonts
            .iter()
            .find(|app_font| app_font.family.name().eq_ignore_ascii_case(name))?;

        Some(app_font.family.clone())
    }

    /// Describes the font of a family that comes closest to a weight, from 100 to 900, and a slant.
    pub fn find_closest<'a>(
        &mut self,
        family: &'a Family,
        weight: u16,
        is_italic: bool,
    ) -> cosmic_text::Attrs<'a> {
        let name = cosmic_text::Family::Name(family.name());
        let attributes = cosmic_text::Attrs::new().family(name);

        let wanted_font = fontdb::Query {
            families: &[name],
            weight: fontdb::Weight(weight),
            stretch: fontdb::Stretch::Normal,
            style: match is_italic {
                true => fontdb::Style::Italic,
                false => fontdb::Style::Normal,
            },
        };
        let fonts = self.system.db();
        let Some(info) = fonts.query(&wanted_font).and_then(|id| fonts.face(id)) else {
            return attributes;
        };
        let (id, closest_weight, style) = (info.id, info.weight, info.style);

        // One variable font has many weights.
        let weight = self
            .system
            .get_font(id, closest_weight)
            .and_then(|font| find_weights(&font))
            .map_or(closest_weight, |weights| {
                fontdb::Weight(weight.clamp(*weights.start(), *weights.end()))
            });

        attributes.weight(weight).style(style)
    }

    /// Splits a text wherever another family is needed. The families of the app that the text asks
    /// for come first, and the system has the characters that they lack. Many characters look
    /// different in Chinese and in Japanese, so the language of the text decides which of these two
    /// is asked first.
    pub fn split<'a>(
        &mut self,
        text: &'a str,
        app_families: &[Family],
        is_japanese: bool,
    ) -> anyhow::Result<Vec<Run<'a>>> {
        // The text library needs at least one font, even for a text that shows nothing.
        self.regular_font(&Family::Latin)?;

        let mut runs = Vec::new();
        let mut run_start = 0;
        let mut run_family = None;
        for (position, character) in text.char_indices() {
            // Without a family, the character stays with the one before it. At the start of the
            // text, it goes with the one after it.
            let Some(family) = self.find_family(character, app_families, is_japanese)? else {
                continue;
            };

            if let Some(previous_family) = run_family.replace(family.clone())
                && previous_family != family
            {
                runs.push(Run {
                    family: previous_family,
                    text: &text[run_start..position],
                });
                run_start = position;
            }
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
        app_families: &[Family],
        is_japanese: bool,
    ) -> anyhow::Result<Option<Family>> {
        if character.is_control() || changes_previous(character) {
            return Ok(None);
        }

        for family in app_families {
            // The fonts of a family nearly always have the same characters.
            let app_font = self.app_fonts.iter().find(|known| known.family == *family);
            if app_font.is_some_and(|app_font| has_character(&app_font.font, character)) {
                return Ok(Some(family.clone()));
            }
        }

        // The Japanese family has the most symbols, and is much smaller than the Chinese one.
        let order = match is_japanese || is_symbol(character) {
            true => [Family::Latin, Family::Japanese, Family::Chinese],
            false => [Family::Latin, Family::Chinese, Family::Japanese],
        };
        for family in order {
            let font = self.regular_font(&family)?;
            if has_character(&font, character) {
                return Ok(Some(family));
            }
        }

        Ok(None)
    }

    /// Reads the family of the system if no text has needed it yet.
    fn regular_font(&mut self, family: &Family) -> anyhow::Result<Arc<cosmic_text::Font>> {
        if let Some(font) = self.regular_fonts.get(family) {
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
        self.regular_fonts.insert(family.clone(), font.clone());

        Ok(font)
    }
}

/// Adds a font of the system under our own name, weight and style, as those in the file are not
/// reliable.
fn add_font(
    fonts: &mut fontdb::Database,
    data: Vec<u8>,
    family: &Family,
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

fn has_character(font: &cosmic_text::Font, character: char) -> bool {
    // Fonts give this number to characters that they do not have.
    font.as_swash().charmap().map(character) != 0
}

/// The weights that a variable font has. None for other fonts.
fn find_weights(font: &cosmic_text::Font) -> Option<ops::RangeInclusive<u16>> {
    let weights = font
        .as_swash()
        .variations()
        .find(|variation| variation.tag() == WEIGHT_TAG)?;

    Some(weights.min_value() as u16..=weights.max_value() as u16)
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
