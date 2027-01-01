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

pub use app::read_app;
pub use elf::REPLACED_PACKAGES;

pub struct BuiltApp {
    pub title_id: String,
    pub vpk_path: camino::Utf8PathBuf,
}

/// What is left of an app on the computer after it was built.
pub struct CompiledApp {
    pub program_name: String,
    pub elf_path: camino::Utf8PathBuf,
}

pub fn build_app(directory: &path::Path) -> anyhow::Result<BuiltApp> {
    let app = app::read_app(directory)?;

    let elf_path = elf::compile_elf(&app)?;
    let elf_bytes = fs::read(elf_path)?;

    // The Vita does not run ELF files. It wants its own variant of them, inside a container.
    let velf = velf::create_velf(&elf_bytes, &app.program_name)?;
    let eboot_bytes = eboot::create_eboot(velf)?;

    let sfo_bytes = sfo::create_sfo(&app)?;

    let vpk_path = vpk::create_vpk(&app, &eboot_bytes, &sfo_bytes)?;
    println!("Built {vpk_path}");

    Ok(BuiltApp {
        title_id: app.title_id,
        vpk_path,
    })
}

/// Finds what the last build has left, without building again.
pub fn find_compiled_app(directory: &path::Path) -> anyhow::Result<CompiledApp> {
    let app = app::read_app(directory)?;

    Ok(CompiledApp {
        elf_path: elf::find_last_elf(&app),
        program_name: app.program_name,
    })
}
