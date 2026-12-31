//! Reads the buttons of the Vita.

use std::mem;

use anyhow::Context as _;
use vitasdk_sys::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadButton {
    Up,
    Down,
    Left,
    Right,
    /// Circle or cross. The user chooses in the settings of the Vita, or the region does.
    Confirm,
}

/// What the user did with a button.
#[derive(Clone, Copy, Debug)]
pub enum PadEvent {
    Pressed(PadButton),
    Released(PadButton),
}

pub struct Pad {
    /// The bit of each button in [`SceCtrlData::buttons`].
    bits: [(SceCtrlButtons, PadButton); 5],
    /// The bits of the buttons that were held when we looked last.
    held: SceCtrlButtons,
}

impl Pad {
    /// Asks the system once which button confirms, so an app only needs one.
    pub fn new() -> anyhow::Result<Self> {
        Ok(Self {
            bits: [
                (SCE_CTRL_UP, PadButton::Up),
                (SCE_CTRL_DOWN, PadButton::Down),
                (SCE_CTRL_LEFT, PadButton::Left),
                (SCE_CTRL_RIGHT, PadButton::Right),
                (find_confirm_button()?, PadButton::Confirm),
            ],
            // The button that started the app can still be held. It must not press anything.
            held: read_held_buttons()?,
        })
    }

    /// The buttons that changed since the last call.
    pub fn read(&mut self) -> anyhow::Result<Vec<PadEvent>> {
        let held_before = mem::replace(&mut self.held, read_held_buttons()?);

        let mut events = Vec::new();
        for (bit, button) in self.bits {
            let was_held = held_before & bit != 0;
            let is_held = self.held & bit != 0;
            match (was_held, is_held) {
                (false, true) => events.push(PadEvent::Pressed(button)),
                (true, false) => events.push(PadEvent::Released(button)),
                _ => {}
            }
        }

        Ok(events)
    }
}

fn read_held_buttons() -> anyhow::Result<SceCtrlButtons> {
    let mut data: SceCtrlData = unsafe { mem::zeroed() };
    let result = unsafe { sceCtrlPeekBufferPositive(0, &mut data, 1) };
    anyhow::ensure!(
        result >= 0,
        "sceCtrlPeekBufferPositive failed: {result:#010x}"
    );

    Ok(data.buttons)
}

/// Asks the system which button confirms.
fn find_confirm_button() -> anyhow::Result<SceCtrlButtons> {
    let mut init: SceAppUtilInitParam = unsafe { mem::zeroed() };
    let mut boot: SceAppUtilBootParam = unsafe { mem::zeroed() };
    let result = unsafe { sceAppUtilInit(&mut init, &mut boot) };
    anyhow::ensure!(result >= 0, "sceAppUtilInit failed: {result:#010x}");

    let mut setting = 0;
    let result =
        unsafe { sceAppUtilSystemParamGetInt(SCE_SYSTEM_PARAM_ID_ENTER_BUTTON, &mut setting) };
    anyhow::ensure!(
        result >= 0,
        "sceAppUtilSystemParamGetInt failed: {result:#010x}"
    );

    let setting = u32::try_from(setting).context("the setting is negative")?;
    match setting {
        SCE_SYSTEM_PARAM_ENTER_BUTTON_CIRCLE => Ok(SCE_CTRL_CIRCLE),
        SCE_SYSTEM_PARAM_ENTER_BUTTON_CROSS => Ok(SCE_CTRL_CROSS),
        _ => anyhow::bail!("the system has an unknown confirm button: {setting}"),
    }
}
