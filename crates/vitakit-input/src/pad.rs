//! Reads the buttons of the Vita.

use std::{mem, time};

use vitasdk_sys::*;

use crate::settings;

/// How long an arrow button has to be held until it repeats.
const TIME_BEFORE_REPEATS: time::Duration = time::Duration::from_millis(400);
const TIME_BETWEEN_REPEATS: time::Duration = time::Duration::from_millis(90);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadButton {
    Up,
    Down,
    Left,
    Right,
    Triangle,
    Circle,
    Cross,
    Square,
    /// The left shoulder button.
    L,
    /// The right shoulder button.
    R,
    Start,
    Select,
}

impl PadButton {
    pub fn is_arrow(self) -> bool {
        matches!(self, Self::Up | Self::Down | Self::Left | Self::Right)
    }
}

/// What the user did with a button.
#[derive(Clone, Copy, Debug)]
pub enum PadEvent {
    Pressed(PadButton),
    /// An arrow button is still held. This comes again and again until the user lets go.
    Repeated(PadButton),
    Released(PadButton),
}

/// The bit of each button in [`SceCtrlData::buttons`].
const BITS: [(SceCtrlButtons, PadButton); 12] = [
    (SCE_CTRL_UP, PadButton::Up),
    (SCE_CTRL_DOWN, PadButton::Down),
    (SCE_CTRL_LEFT, PadButton::Left),
    (SCE_CTRL_RIGHT, PadButton::Right),
    (SCE_CTRL_TRIANGLE, PadButton::Triangle),
    (SCE_CTRL_CIRCLE, PadButton::Circle),
    (SCE_CTRL_CROSS, PadButton::Cross),
    (SCE_CTRL_SQUARE, PadButton::Square),
    (SCE_CTRL_LTRIGGER, PadButton::L),
    (SCE_CTRL_RTRIGGER, PadButton::R),
    (SCE_CTRL_START, PadButton::Start),
    (SCE_CTRL_SELECT, PadButton::Select),
];

pub struct Pad {
    /// Circle or cross. The user chooses in the settings of the Vita, or the region does.
    pub confirm_button: PadButton,
    /// The bits of the buttons that were held when we looked last.
    held: SceCtrlButtons,
    /// The arrow button that was pressed last, while it is held.
    held_arrow: Option<HeldArrow>,
}

struct HeldArrow {
    button: PadButton,
    next_repeat: time::Instant,
}

impl Pad {
    /// Asks the system once which button confirms, so an app only needs one.
    pub fn new() -> anyhow::Result<Self> {
        Ok(Self {
            confirm_button: find_confirm_button()?,
            // The button that started the app can still be held. It must not press anything.
            held: read_held_buttons()?,
            held_arrow: None,
        })
    }

    /// What happened since the last call.
    pub fn read(&mut self) -> anyhow::Result<Vec<PadEvent>> {
        let held_before = mem::replace(&mut self.held, read_held_buttons()?);

        let mut events = Vec::new();
        for (bit, button) in BITS {
            let was_held = held_before & bit != 0;
            let is_held = self.held & bit != 0;
            match (was_held, is_held) {
                (false, true) => {
                    self.hold_arrow(button);
                    events.push(PadEvent::Pressed(button));
                }
                (true, false) => {
                    self.held_arrow.take_if(|arrow| arrow.button == button);
                    events.push(PadEvent::Released(button));
                }
                _ => {}
            }
        }
        events.extend(self.repeat_arrow());

        Ok(events)
    }

    fn hold_arrow(&mut self, button: PadButton) {
        if button.is_arrow() {
            self.held_arrow = Some(HeldArrow {
                button,
                next_repeat: time::Instant::now() + TIME_BEFORE_REPEATS,
            });
        }
    }

    /// None if no arrow button is held, or if it is not time yet.
    fn repeat_arrow(&mut self) -> Option<PadEvent> {
        let now = time::Instant::now();
        let arrow = self.held_arrow.as_mut()?;
        if now < arrow.next_repeat {
            return None;
        }
        arrow.next_repeat = now + TIME_BETWEEN_REPEATS;

        Some(PadEvent::Repeated(arrow.button))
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
fn find_confirm_button() -> anyhow::Result<PadButton> {
    let setting = settings::read(SCE_SYSTEM_PARAM_ID_ENTER_BUTTON)?;

    match setting {
        SCE_SYSTEM_PARAM_ENTER_BUTTON_CIRCLE => Ok(PadButton::Circle),
        SCE_SYSTEM_PARAM_ENTER_BUTTON_CROSS => Ok(PadButton::Cross),
        _ => anyhow::bail!("the system has an unknown confirm button: {setting}"),
    }
}
