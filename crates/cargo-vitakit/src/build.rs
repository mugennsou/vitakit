//! The `build` command: Rust source -> ELF -> VELF -> eboot.bin -> .vpk.

mod app;
mod eboot;
mod elf;
mod sdk;
mod sfo;
mod velf;
mod version;
mod vpk;

use std::{fs, path};

use cargo_metadata::camino;

pub use app::read_app;
pub use elf::REPLACED_PACKAGES;
pub use velf::find_module_id;
pub use version::read_version;

pub struct BuiltApp {
    pub title_id: String,
    pub vpk_path: camino::Utf8PathBuf,
    /// The same program with the names of its functions, which the Vita does not need. The command
    /// `explain` does.
    pub elf_path: camino::Utf8PathBuf,
}

pub fn build_app(directory: &path::Path) -> anyhow::Result<BuiltApp> {
    let app = app::read_app(directory)?;

    let compiled_path = elf::compile_elf(&app)?;
    let mut elf_bytes = fs::read(compiled_path)?;
    version::write_version(&mut elf_bytes, &version::find_version(&app))?;

    // The Vita does not run ELF files. It wants its own variant of them, inside a container.
    let velf = velf::create_velf(&elf_bytes, &app.program_name)?;
    let eboot_bytes = eboot::create_eboot(velf)?;

    let sfo_bytes = sfo::create_sfo(&app)?;

    let vpk_path = vpk::create_vpk(&app, &eboot_bytes, &sfo_bytes)?;
    let elf_path = vpk_path.with_extension("elf");
    fs::write(&elf_path, &elf_bytes)?;
    println!("Built {vpk_path}");

    Ok(BuiltApp {
        title_id: app.title_id,
        vpk_path,
        elf_path,
    })
}
