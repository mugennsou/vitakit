//! The `run` command: builds an app and opens it in the emulator Vita3K.

mod vita3k;

use std::path;

use crate::build;

pub fn run_app(directory: &path::Path) -> anyhow::Result<()> {
    let vpk_path = build::build_app(directory)?;

    vita3k::open_vpk(&vpk_path)
}
