//! The `build` command: Rust source -> ELF -> VELF -> eboot.bin -> .vpk.

mod app;
mod eboot;
mod elf;
mod sdk;
mod sfo;
mod velf;
mod vpk;

use std::{fs, path};

use cargo_metadata::camino;

/// Returns the path of the `.vpk`.
pub fn build_app(directory: &path::Path) -> anyhow::Result<camino::Utf8PathBuf> {
    let app = app::read_app(directory)?;

    let elf_path = elf::compile_elf(&app)?;
    let elf_bytes = fs::read(elf_path)?;

    // The Vita does not run ELF files. It wants its own variant of them, inside a container.
    let velf = velf::create_velf(&elf_bytes, &app.program_name)?;
    let eboot_bytes = eboot::create_eboot(velf)?;

    let sfo_bytes = sfo::create_sfo(&app)?;

    let vpk_path = vpk::create_vpk(&app, &eboot_bytes, &sfo_bytes)?;
    println!("Built {vpk_path}");

    Ok(vpk_path)
}
