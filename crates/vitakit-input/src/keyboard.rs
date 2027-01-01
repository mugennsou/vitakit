//! The keyboard of the system. It covers the app, and lets the user change one text in any language
//! that the Vita can write, such as Chinese.

use std::mem;

use vitasdk_sys::*;

/// The longest text that the keyboard takes, in UTF-16 units. Most characters are one unit.
const MAX_LENGTH: usize = SCE_IME_DIALOG_MAX_TEXT_LENGTH as usize;

const MAX_TITLE_LENGTH: usize = SCE_IME_DIALOG_MAX_TITLE_LENGTH as usize;

/// One bit for each of the 20 languages.
const ALL_LANGUAGES: u64 = (1 << 20) - 1;

#[derive(Clone, Copy, Debug)]
pub struct KeyboardOptions<'a> {
    /// Is shown above the text.
    pub title: &'a str,
    /// The text to change.
    pub text: &'a str,
    pub kind: KeyboardKind,
    /// Whether the text can have several lines.
    pub is_multiline: bool,
    /// Whether the characters are hidden.
    pub is_password: bool,
    /// How long the text can get, in UTF-16 units. The system allows 2048 at most.
    pub max_length: usize,
}

/// Which keys the keyboard has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyboardKind {
    All,
    Digits,
    DigitsAndSigns,
    Url,
    Mail,
}

#[derive(Clone, Debug)]
pub enum KeyboardState {
    /// The user is still writing.
    Open,
    Cancelled,
    /// With the new text.
    Done(String),
}

/// The open keyboard. It has to stay until [`Self::read`] says that it is not open anymore.
pub struct Keyboard {
    /// The system writes the new text here, in UTF-16 and with a 0 at the end.
    new_text: Vec<u16>,
    /// Nobody knows how long the system reads these two, so they stay as well.
    _title: Vec<u16>,
    _old_text: Vec<u16>,
    is_multiline: bool,
}

impl Keyboard {
    /// The app has to draw with `Gpu::show_behind_dialog` while the keyboard is open. Otherwise it
    /// does not appear. Fails if another dialog of the system is open.
    pub fn open(options: &KeyboardOptions) -> anyhow::Result<Self> {
        let old_length = options.text.encode_utf16().count();
        anyhow::ensure!(
            old_length <= MAX_LENGTH,
            "the text is too long for the keyboard: {old_length}"
        );
        configure_dialogs()?;

        let title = encode(options.title, MAX_TITLE_LENGTH);
        let mut old_text = encode(options.text, MAX_LENGTH);
        let mut new_text = vec![0; MAX_LENGTH + 1];

        let mut settings: SceImeDialogParam = unsafe { mem::zeroed() };
        settings.sdkVersion = PSP2_SDK_VERSION;
        settings.supportedLanguages = ALL_LANGUAGES;
        settings.languagesForced = 1;
        settings.type_ = options.kind.id();
        settings.option = match options.is_multiline {
            true => SCE_IME_OPTION_MULTILINE,
            false => 0,
        };
        settings.dialogMode = SCE_IME_DIALOG_DIALOG_MODE_WITH_CANCEL;
        settings.textBoxMode = match options.is_password {
            true => SCE_IME_DIALOG_TEXTBOX_MODE_PASSWORD,
            false => SCE_IME_DIALOG_TEXTBOX_MODE_WITH_CLEAR,
        };
        settings.title = title.as_ptr();
        settings.maxTextLength = options.max_length.clamp(old_length.max(1), MAX_LENGTH) as u32;
        settings.initialText = old_text.as_mut_ptr();
        settings.inputTextBuffer = new_text.as_mut_ptr();

        // The system checks this number, which depends on where the settings are in memory.
        let address = &raw const settings.commonParam as u32;
        settings.commonParam.magic = SCE_COMMON_DIALOG_MAGIC_NUMBER.wrapping_add(address);

        let result = unsafe { sceImeDialogInit(&settings) };
        anyhow::ensure!(result >= 0, "sceImeDialogInit failed: {result:#010x}");

        Ok(Self {
            new_text,
            _title: title,
            _old_text: old_text,
            is_multiline: options.is_multiline,
        })
    }

    /// Asks the keyboard to close, which takes some screens. The user loses what they wrote.
    pub fn cancel(&self) {
        // Fails if the keyboard is closed already, which is fine.
        unsafe { sceImeDialogAbort() };
    }

    /// Has to be called for each screen. Drop the keyboard as soon as it is not open anymore.
    pub fn read(&self) -> anyhow::Result<KeyboardState> {
        let status = unsafe { sceImeDialogGetStatus() };
        if status != SCE_COMMON_DIALOG_STATUS_FINISHED {
            return Ok(KeyboardState::Open);
        }

        let mut answer: SceImeDialogResult = unsafe { mem::zeroed() };
        let result = unsafe { sceImeDialogGetResult(&mut answer) };
        anyhow::ensure!(result >= 0, "sceImeDialogGetResult failed: {result:#010x}");

        // With several lines, the enter button starts a new line, and the user closes the keyboard
        // to finish.
        let button = answer.button as u32;
        let is_done = button == SCE_IME_DIALOG_BUTTON_ENTER
            || (self.is_multiline && button == SCE_IME_DIALOG_BUTTON_CLOSE);
        if !is_done {
            return Ok(KeyboardState::Cancelled);
        }

        let end = self.new_text.iter().position(|unit| *unit == 0);
        let units = &self.new_text[..end.unwrap_or(self.new_text.len())];

        Ok(KeyboardState::Done(String::from_utf16_lossy(units)))
    }
}

impl Drop for Keyboard {
    fn drop(&mut self) {
        let result = unsafe { sceImeDialogTerm() };
        if result < 0 {
            // The system may still write the new text, so its memory must never be used again.
            mem::forget(mem::take(&mut self.new_text));
        }
    }
}

impl KeyboardKind {
    fn id(self) -> SceImeType {
        match self {
            Self::All => SCE_IME_TYPE_DEFAULT,
            Self::Digits => SCE_IME_TYPE_NUMBER,
            Self::DigitsAndSigns => SCE_IME_TYPE_EXTENDED_NUMBER,
            Self::Url => SCE_IME_TYPE_URL,
            Self::Mail => SCE_IME_TYPE_MAIL,
        }
    }
}

/// Lets dialogs use the language and the confirm button that the user chose for the system.
fn configure_dialogs() -> anyhow::Result<()> {
    let mut config: SceCommonDialogConfigParam = unsafe { mem::zeroed() };
    config.sdkVersion = PSP2_SDK_VERSION;
    config.language = vitakit_system::read_setting(SCE_SYSTEM_PARAM_ID_LANG)?;
    config.enterButtonAssign = vitakit_system::read_setting(SCE_SYSTEM_PARAM_ID_ENTER_BUTTON)?;

    let result = unsafe { sceCommonDialogSetConfigParam(&config) };
    anyhow::ensure!(
        result >= 0,
        "sceCommonDialogSetConfigParam failed: {result:#010x}"
    );

    Ok(())
}

/// The text in UTF-16 with a 0 at the end, as the system wants it. Cuts off what is too long.
fn encode(text: &str, max_length: usize) -> Vec<u16> {
    let mut units = Vec::new();
    for character in text.chars() {
        if units.len() + character.len_utf16() > max_length {
            break;
        }
        units.extend_from_slice(character.encode_utf16(&mut [0; 2]));
    }
    units.push(0);

    units
}
