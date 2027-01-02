//! The `run` command: builds an app and opens it, in the emulator Vita3K or on a real PS Vita.

mod usb;
mod vita3k;

use std::path;

use crate::{build, explain};

pub fn run_app(directory: &path::Path, is_on_usb: bool) -> anyhow::Result<()> {
    let app = build::build_app(directory)?;

    if is_on_usb {
        let crash_path = usb::run_until_crash(&app.vpk_path, &app.title_id)?;
        println!("\nThe app has crashed. What the PS Vita has saved about it is in {crash_path}\n");

        explain::explain_crash(app.elf_path.as_std_path(), crash_path.as_std_path())
    } else {
        vita3k::open_vpk(&app.vpk_path)
    }
}
