//! Writes the `.vpk`, a zip file with fixed names for the program and its description. The files in
//! the `assets` directory of the app go into it too.

use std::{fs, io, io::Write as _};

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
    add_assets(&mut vpk, app)?;
    vpk.finish()?;

    Ok(vpk_path)
}

/// The app finds `assets/a.png` at `app0:/assets/a.png`.
fn add_assets(vpk: &mut zip::ZipWriter<fs::File>, app: &App) -> anyhow::Result<()> {
    let assets_directory = app.directory.join("assets");
    if !assets_directory.exists() {
        return Ok(());
    }

    let entries = walkdir::WalkDir::new(&assets_directory)
        .follow_links(true)
        .sort_by_file_name();
    for entry in entries {
        let entry = entry?;
        if !entry.file_type().is_file() {
            continue;
        }

        let path_in_app = entry.path().strip_prefix(&app.directory)?;
        vpk.start_file_from_path(path_in_app, write::SimpleFileOptions::default())?;
        io::copy(&mut fs::File::open(entry.path())?, vpk)?;
    }

    Ok(())
}
