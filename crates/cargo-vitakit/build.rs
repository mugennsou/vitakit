//! Packs `sdk` into a zip file, which `src/build/sdk.rs` puts into the program.

use std::{env, fs, io::Write as _, path};

use zip::write;

const SDK_DIRECTORY: &str = "sdk";

fn main() -> anyhow::Result<()> {
    println!("cargo::rerun-if-changed={SDK_DIRECTORY}");

    let zip_path = path::Path::new(&env::var("OUT_DIR")?).join("sdk.zip");
    let mut sdk = zip::ZipWriter::new(fs::File::create(zip_path)?);

    // Sorted, so that the same files always make the same zip file.
    for entry in walkdir::WalkDir::new(SDK_DIRECTORY).sort_by_file_name() {
        let entry = entry?;
        if entry.file_type().is_file() {
            let name = entry.path().strip_prefix(SDK_DIRECTORY)?;
            sdk.start_file_from_path(name, write::SimpleFileOptions::default())?;
            sdk.write_all(&fs::read(entry.path())?)?;
        }
    }

    sdk.finish()?;

    Ok(())
}
