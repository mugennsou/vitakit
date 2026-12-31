//! Opens an app in the emulator Vita3K.

use std::{path, process};

use anyhow::Context as _;
use cargo_metadata::camino;

// TODO: This is the place on macOS only. Windows and Linux have no usual one, so look for
// Vita3K in PATH first, with the crate `which`.
const VITA3K_PROGRAM: &str = "/Applications/Vita3K.app/Contents/MacOS/Vita3K";

/// Installs the app in Vita3K, replacing an earlier version, and runs it until it ends.
pub fn open_vpk(vpk_path: &camino::Utf8Path) -> anyhow::Result<()> {
    anyhow::ensure!(
        path::Path::new(VITA3K_PROGRAM).exists(),
        "Vita3K is not in the Applications folder. Download it from https://vita3k.org"
    );

    let status = process::Command::new(VITA3K_PROGRAM)
        // Prints what the app prints, instead of Vita3K's own log.
        .arg("--console")
        // Shows only the window of the app, and quits together with it.
        .args(["--frontend", "sdl"])
        .arg(vpk_path)
        // The graphics library describes the computer here. What the app writes to its
        // standard error is not lost, as Vita3K prints that to the standard output.
        .stderr(process::Stdio::null())
        .status()
        .context("cannot start Vita3K")?;

    anyhow::ensure!(
        status.success(),
        "Vita3K could not run the app. Its log file, vita3k.log, says why"
    );

    Ok(())
}
