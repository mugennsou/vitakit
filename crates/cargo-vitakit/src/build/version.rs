//! Says which build of an app this is, such as `DEMO00001 0.1.0+1a2b3c4`.
//!
//! This is written into the compiled program, in space that `vita.ld` leaves free for it. If it was
//! part of the source code, each commit would compile the app again. The crate `vitakit-log` writes
//! it to the log when the app starts.

use std::process;

use anyhow::Context as _;
use object::{Object as _, ObjectSection as _};

use crate::build::app::App;

const VERSION_SECTION: &str = ".vitakit_version";

/// The version in `Cargo.toml`, and the commit if the app is in a git repository. `dev` stands for
/// changes that are not committed yet.
pub fn find_version(app: &App) -> String {
    let name_and_version = format!("{} {}", app.title_id, app.version);
    let Some(commit) = run_git(app, &["rev-parse", "--short", "HEAD"]) else {
        return name_and_version;
    };

    match run_git(app, &["status", "--porcelain"]).as_deref() {
        Some("") => format!("{name_and_version}+{commit}"),
        _ => format!("{name_and_version}+dev"),
    }
}

/// Returns `None` if there is no git, or no repository with a commit.
fn run_git(app: &App, arguments: &[&str]) -> Option<String> {
    let git = process::Command::new("git")
        .current_dir(&app.directory)
        .args(arguments)
        .output()
        .ok()?;
    let output = String::from_utf8(git.stdout).ok()?;

    git.status.success().then(|| output.trim().to_string())
}

pub fn write_version(elf_bytes: &mut [u8], version: &str) -> anyhow::Result<()> {
    let elf = object::File::parse(&*elf_bytes)?;
    let (start, length) = elf
        .section_by_name(VERSION_SECTION)
        .and_then(|section| section.file_range())
        .context("the linker script left no space for the version")?;

    // The rest of the space is filled with zeros, and at least one of them has to stay.
    anyhow::ensure!(
        (version.len() as u64) < length,
        "the version {version} is too long"
    );
    let start = start as usize;
    elf_bytes[start..start + version.len()].copy_from_slice(version.as_bytes());

    Ok(())
}

/// Returns `None` if the program was not built by this command.
pub fn read_version(elf: &object::File) -> Option<String> {
    let section = elf.section_by_name(VERSION_SECTION)?;
    let text = section.data().ok()?.split(|byte| *byte == 0).next()?;

    Some(String::from_utf8_lossy(text).into_owned())
}
