//! The `run` command: builds an app and opens it, in the emulator Vita3K or on a real PS Vita.

mod usb;
mod vita3k;

use std::path;

use crate::build;

pub fn run_app(directory: &path::Path, is_on_usb: bool) -> anyhow::Result<()> {
    let app = build::build_app(directory)?;

    if is_on_usb {
        usb::open_vpk(&app.vpk_path, &app.title_id)
    } else {
        vita3k::open_vpk(&app.vpk_path)
    }
}
