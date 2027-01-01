//! Texts that the user can change. Pressing one opens the keyboard of the system, which covers the
//! app until the user has finished.

use nsh_core::{TextEngine as _, text_edit};
use vitakit_input::{Keyboard, KeyboardKind, KeyboardOptions, KeyboardState};

use crate::{text::VitaTextEngine, views::Views};

/// Is shown instead of each character of a password.
const PASSWORD_CHARACTER: &str = "•";

/// How strong the color of a placeholder is, if the app does not choose one.
const PLACEHOLDER_STRENGTH: f32 = 0.65;

/// The text input of a view.
#[derive(Default)]
pub struct TextInput {
    pub config: nsh_core::InputConfig,
    text: String,
    /// How many times the user has changed the text.
    edit_count: u32,
    /// Where the text is in the view, which can have a padding.
    pub content: nsh_core::Bounds<nsh_core::Points>,
}

impl TextInput {
    /// Sets the text that the app wants. `edit_count` is the last change of the user that the app
    /// knew about. If there was another one since, it must not get lost.
    pub fn set_text(&mut self, text: String, edit_count: u32) {
        if edit_count >= self.edit_count {
            self.text = text;
        }
    }

    /// Finds the glyphs of what the user sees: the text, or the placeholder if there is none.
    /// Returns them with the place in the view where they start.
    pub fn lay_out(
        &self,
        text_engine: &VitaTextEngine,
    ) -> (nsh_core::TextLayout, nsh_core::Point<nsh_core::Points>) {
        let text = self.find_shown_text();
        let prepared = text_engine.prepare(&text);

        let content = self.content;
        let text_size = text_engine.measure(&prepared, Some(content.size.width));
        let layout = text_engine.layout(&prepared, content.size);

        let mut start = content.origin;
        if !self.config.multiline {
            // A single line is in the middle.
            start.y.0 += (content.size.height.0 - text_size.height.0) / 2.0;
        }

        (layout, start)
    }

    fn find_shown_text(&self) -> nsh_core::AttributedText {
        let config = &self.config;
        let mut style = config.style;
        let text = if self.text.is_empty() {
            style.color = config
                .placeholder_color
                .unwrap_or_else(|| make_weaker(style.color));

            config.placeholder.clone()
        } else if config.secure {
            PASSWORD_CHARACTER.repeat(self.text.chars().count())
        } else {
            self.text.clone()
        };

        nsh_core::AttributedText {
            spans: vec![nsh_core::TextSpan {
                start: 0,
                end: text.encode_utf16().count() as u32,
                style,
            }],
            text,
            align: config.align,
            no_wrap: !config.multiline,
            locale: config.locale,
            ..nsh_core::AttributedText::default()
        }
    }

    fn open_keyboard(&self) -> anyhow::Result<Keyboard> {
        Keyboard::open(&KeyboardOptions {
            title: &self.config.placeholder,
            text: &self.text,
            kind: match self.config.keyboard {
                nsh_core::KeyboardType::Default => KeyboardKind::All,
                nsh_core::KeyboardType::Number => KeyboardKind::Digits,
                nsh_core::KeyboardType::Email => KeyboardKind::Mail,
                nsh_core::KeyboardType::Url => KeyboardKind::Url,
                _ => KeyboardKind::DigitsAndSigns,
            },
            is_multiline: self.config.multiline,
            is_password: self.config.secure,
            max_length: self.config.max_length.unwrap_or(u32::MAX) as usize,
        })
    }

    /// Returns whether the user has changed anything.
    fn take_new_text(&mut self, new_text: String) -> bool {
        let new_text = match self.config.max_length {
            Some(length) => text_edit::clip_chars(&new_text, length as usize).to_string(),
            None => new_text,
        };
        if new_text == self.text {
            return false;
        }

        self.text = new_text;
        self.edit_count += 1;

        true
    }

    fn payload(&self) -> nsh_core::EventPayload {
        nsh_core::EventPayload::Text {
            text: self.text.clone(),
            count: self.edit_count,
        }
    }
}

/// The view that the user writes into, while the keyboard is open.
pub struct Typing {
    nsh: nsh_engine::EngineControl,
    open: Option<(nsh_core::NodeId, Keyboard)>,
}

impl Typing {
    pub fn new(nsh: nsh_engine::EngineControl) -> Self {
        Self { nsh, open: None }
    }

    /// The user must not do anything else in the app then.
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Opens the keyboard if the view that was pressed is a text input.
    pub fn start(&mut self, view: nsh_core::NodeId, views: &mut Views) {
        let Some(input) = views.find_input(view) else {
            return;
        };
        if !input.config.editable {
            return;
        }

        match input.open_keyboard() {
            Ok(keyboard) => self.open = Some((view, keyboard)),
            Err(error) => log::error!("the keyboard does not open: {error:#}"),
        }
    }

    /// Has to be called for each screen. Tells the app what the user wrote.
    pub fn update(&mut self, views: &mut Views) -> anyhow::Result<()> {
        let Some((view, keyboard)) = &self.open else {
            return Ok(());
        };
        let view = *view;
        let input = views.find_input(view);
        if input.is_none() {
            // The app has removed the view while the user writes.
            keyboard.cancel();
        }

        match (keyboard.read()?, input) {
            (KeyboardState::Open, _) => return Ok(()),
            (KeyboardState::Done(new_text), Some(input)) => {
                if input.take_new_text(new_text) {
                    self.nsh
                        .dispatch_event(view, nsh_core::EventKind::ChangeText, input.payload());
                }
                if input.config.submit() != nsh_core::SubmitBehavior::Newline {
                    self.nsh.dispatch_event(
                        view,
                        nsh_core::EventKind::SubmitEditing,
                        input.payload(),
                    );
                }
                views.show_input(view);
            }
            // The text stays as it was.
            (KeyboardState::Cancelled | KeyboardState::Done(_), _) => {}
        }
        self.open = None;

        Ok(())
    }
}

fn make_weaker(color: nsh_core::Color) -> nsh_core::Color {
    let [red, green, blue, alpha] = color.0.to_be_bytes();
    let weaker_alpha = (f32::from(alpha) * PLACEHOLDER_STRENGTH) as u8;

    nsh_core::Color(u32::from_be_bytes([red, green, blue, weaker_alpha]))
}
