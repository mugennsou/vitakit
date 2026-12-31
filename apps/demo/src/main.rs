//! Shows a line of text for 10 seconds.

use std::{convert, ptr, slice, thread, time};

use embedded_graphics::{mono_font, mono_font::ascii, pixelcolor, prelude::*, text};
use vitasdk_sys::*;

const SCREEN_WIDTH: usize = 960;
const SCREEN_HEIGHT: usize = 544;

fn main() {
    vitakit_log::start();
    log::info!("hello log");

    let mut screen = Screen::open();

    let white_text = mono_font::MonoTextStyle::new(&ascii::FONT_10X20, pixelcolor::Rgb888::WHITE);
    text::Text::new("hello vitakit", Point::new(40, 60), white_text)
        .draw(&mut screen)
        .unwrap();

    thread::sleep(time::Duration::from_secs(10));
}

/// The pixels on the screen, row by row.
struct Screen {
    pixels: &'static mut [u32],
}

impl Screen {
    /// Asks the system for graphics memory and shows it on the screen.
    fn open() -> Self {
        let mut memory = ptr::null_mut();
        unsafe {
            let block = sceKernelAllocMemBlock(
                c"screen".as_ptr(),
                SCE_KERNEL_MEMBLOCK_TYPE_USER_CDRAM_RW,
                2 * 1024 * 1024,
                ptr::null_mut(),
            );
            sceKernelGetMemBlockBase(block, &mut memory);

            let frame = SceDisplayFrameBuf {
                size: size_of::<SceDisplayFrameBuf>() as u32,
                base: memory,
                pitch: SCREEN_WIDTH as u32,
                pixelformat: SCE_DISPLAY_PIXELFORMAT_A8B8G8R8,
                width: SCREEN_WIDTH as u32,
                height: SCREEN_HEIGHT as u32,
            };
            sceDisplaySetFrameBuf(&frame, SCE_DISPLAY_SETBUF_NEXTFRAME);

            Self {
                pixels: slice::from_raw_parts_mut(memory.cast(), SCREEN_WIDTH * SCREEN_HEIGHT),
            }
        }
    }
}

/// Lets embedded-graphics draw on the screen.
impl DrawTarget for Screen {
    type Color = pixelcolor::Rgb888;
    type Error = convert::Infallible;

    fn draw_iter<Pixels>(&mut self, pixels: Pixels) -> Result<(), convert::Infallible>
    where
        Pixels: IntoIterator<Item = Pixel<pixelcolor::Rgb888>>,
    {
        for Pixel(point, color) in pixels {
            let index = point.y as usize * SCREEN_WIDTH + point.x as usize;
            self.pixels[index] = u32::from_le_bytes([color.r(), color.g(), color.b(), 255]);
        }

        Ok(())
    }
}

impl OriginDimensions for Screen {
    fn size(&self) -> Size {
        Size::new(SCREEN_WIDTH as u32, SCREEN_HEIGHT as u32)
    }
}
