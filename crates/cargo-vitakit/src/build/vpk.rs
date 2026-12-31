//! Writes the `.vpk`, a zip file with fixed names for the program and its description.

use std::{fs, io::Write as _};

use cargo_metadata::camino;
use zip::write;

use crate::build::app::App;

/// Returns the path of the new file.
pub fn create_vpk(
    app: &App,
    eboot_bytes: &[u8],
    sfo_bytes: &[u8],
) -> anyhow::Result<camino::Utf8PathBuf> {
    let vpk_directory = app.target_directory.join("vpk");
    fs::create_dir_all(&vpk_directory)?;
    let vpk_path = vpk_directory.join(format!("{}.vpk", app.title_id));

    let mut vpk = zip::ZipWriter::new(fs::File::create(&vpk_path)?);
    vpk.start_file("eboot.bin", write::SimpleFileOptions::default())?;
    vpk.write_all(eboot_bytes)?;
    vpk.start_file("sce_sys/param.sfo", write::SimpleFileOptions::default())?;
    vpk.write_all(sfo_bytes)?;
    vpk.finish()?;

    Ok(vpk_path)
}
