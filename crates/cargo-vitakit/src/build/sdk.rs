//! Unpacks the files that every app is linked with. They are part of this program, so that it
//! works without its source code.

use std::{fs, io};

use anyhow::Context as _;
use cargo_metadata::camino;
use sha2::Digest as _;

/// The directory `sdk`, packed by `build.rs`.
const SDK_ZIP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sdk.zip"));

type SdkArchive = zip::ZipArchive<io::Cursor<&'static [u8]>>;

/// Returns the directory with the files, `target/sdk-<version>`. It is filled again whenever
/// something in it is missing.
pub fn prepare_sdk(target_directory: &camino::Utf8Path) -> anyhow::Result<camino::Utf8PathBuf> {
    // Another version of the files gets a directory of its own.
    let version = u32::from_be_bytes(*sha2::Sha256::digest(SDK_ZIP).first_chunk().unwrap());
    let sdk_directory = target_directory.join(format!("sdk-{version:08x}"));

    let mut sdk = SdkArchive::new(io::Cursor::new(SDK_ZIP))?;
    if !is_complete(&mut sdk, &sdk_directory)? {
        sdk.extract(&sdk_directory)
            .with_context(|| format!("cannot unpack the SDK to {sdk_directory}"))?;
    }

    Ok(sdk_directory)
}

/// Compares the sizes too, as an interrupted run may have written only a part of a file.
fn is_complete(sdk: &mut SdkArchive, sdk_directory: &camino::Utf8Path) -> anyhow::Result<bool> {
    for index in 0..sdk.len() {
        let packed_file = sdk.by_index(index)?;
        let unpacked_path = sdk_directory.join(&*packed_file.name()?);

        let is_unpacked =
            fs::metadata(unpacked_path).is_ok_and(|file| file.len() == packed_file.size());
        if !is_unpacked {
            return Ok(false);
        }
    }

    Ok(true)
}
