//! Reads the touch screen on the front of the Vita.

use std::mem;

use vitasdk_sys::*;

/// The touch screen counts in half pixels.
const UNITS_PER_PIXEL: f32 = 2.0;

/// What the user did with a finger. Places are in pixels of the screen.
#[derive(Clone, Copy, Debug)]
pub enum TouchEvent {
    Pressed { x: f32, y: f32 },
    Moved { x: f32, y: f32 },
    Released,
}

/// Only follows one finger: the first, until it is lifted.
pub struct TouchScreen {
    /// The number that the system gave to the finger that we follow.
    finger: Option<SceUInt8>,
    /// Whether any finger was on the screen when we looked last.
    was_touched: bool,
}

impl TouchScreen {
    pub fn new() -> anyhow::Result<Self> {
        let result = unsafe {
            sceTouchSetSamplingState(SCE_TOUCH_PORT_FRONT, SCE_TOUCH_SAMPLING_STATE_START)
        };
        anyhow::ensure!(
            result >= 0,
            "sceTouchSetSamplingState failed: {result:#010x}"
        );

        Ok(Self {
            finger: None,
            // The finger that started the app can still be there. It must not press anything.
            was_touched: true,
        })
    }

    /// What the finger did since the last call.
    pub fn read(&mut self) -> anyhow::Result<Option<TouchEvent>> {
        let mut data: SceTouchData = unsafe { mem::zeroed() };
        let result = unsafe { sceTouchPeek(SCE_TOUCH_PORT_FRONT, &mut data, 1) };
        anyhow::ensure!(result >= 0, "sceTouchPeek failed: {result:#010x}");

        let touches = &data.report[..data.reportNum as usize];
        let was_touched = mem::replace(&mut self.was_touched, !touches.is_empty());

        if let Some(finger) = self.finger {
            return match touches.iter().find(|touch| touch.id == finger) {
                Some(touch) => {
                    let (x, y) = find_pixel(touch);

                    Ok(Some(TouchEvent::Moved { x, y }))
                }
                None => {
                    self.finger = None;

                    Ok(Some(TouchEvent::Released))
                }
            };
        }

        // A finger that is left over from a touch with several does not press.
        match touches.first() {
            Some(touch) if !was_touched => {
                self.finger = Some(touch.id);
                let (x, y) = find_pixel(touch);

                Ok(Some(TouchEvent::Pressed { x, y }))
            }
            _ => Ok(None),
        }
    }
}

fn find_pixel(touch: &SceTouchReport) -> (f32, f32) {
    (
        f32::from(touch.x) / UNITS_PER_PIXEL,
        f32::from(touch.y) / UNITS_PER_PIXEL,
    )
}
