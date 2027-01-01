//! Finds out which app is running, and where its files are.

use std::{ffi::CStr, fs, path};

use anyhow::Context as _;
use vitasdk_sys::*;

/// The folder on the memory card where the running app keeps its files: `ux0:data/TITLE_ID`. It is
/// created if it does not exist yet, and stays when the app is replaced with a newer version.
pub fn app_folder() -> anyhow::Result<path::PathBuf> {
    let folder = path::Path::new("ux0:data").join(read_title_id()?);
    fs::create_dir_all(&folder)
        .with_context(|| format!("could not create the folder {}", folder.display()))?;

    Ok(folder)
}

/// The id of the running app, such as `ABCD00001`. The system knows it from the app's `param.sfo`.
pub fn read_title_id() -> anyhow::Result<String> {
    const RUNNING_APP: i32 = 0;
    const TITLE_ID: i32 = 12;

    let mut title_id = [0u8; 16];
    let result = unsafe {
        sceAppMgrAppParamGetString(
            RUNNING_APP,
            TITLE_ID,
            title_id.as_mut_ptr().cast(),
            title_id.len() as u32,
        )
    };
    anyhow::ensure!(
        result >= 0,
        "sceAppMgrAppParamGetString failed: {result:#010x}"
    );

    let title_id = CStr::from_bytes_until_nul(&title_id).context("the title id has no end")?;
    anyhow::ensure!(!title_id.is_empty(), "the app has no title id");

    Ok(title_id.to_string_lossy().into_owned())
}
