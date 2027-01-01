//! Reads the settings that the user chose for the whole system.

use std::{ffi::CStr, mem, sync::OnceLock};

use anyhow::Context as _;
use vitasdk_sys::*;

/// The name that the user has on this Vita.
pub fn read_user_name() -> anyhow::Result<String> {
    start()?;

    let mut name = [0u8; SCE_SYSTEM_PARAM_USERNAME_MAXSIZE as usize];
    let result = unsafe {
        sceAppUtilSystemParamGetString(
            SCE_SYSTEM_PARAM_ID_USERNAME,
            name.as_mut_ptr().cast(),
            SCE_SYSTEM_PARAM_USERNAME_MAXSIZE,
        )
    };
    anyhow::ensure!(
        result >= 0,
        "sceAppUtilSystemParamGetString failed: {result:#010x}"
    );

    let name = CStr::from_bytes_until_nul(&name).context("the user name has no end")?;

    Ok(name.to_string_lossy().into_owned())
}

/// `id` is one of `SCE_SYSTEM_PARAM_ID_…`.
pub fn read(id: SceSystemParamId) -> anyhow::Result<u32> {
    start()?;

    let mut setting = 0;
    let result = unsafe { sceAppUtilSystemParamGetInt(id, &mut setting) };
    anyhow::ensure!(
        result >= 0,
        "sceAppUtilSystemParamGetInt failed: {result:#010x}"
    );

    u32::try_from(setting).context("the setting is negative")
}

/// Starts the part of the system that knows the settings. An app can only do that once.
fn start() -> anyhow::Result<()> {
    static RESULT: OnceLock<i32> = OnceLock::new();

    let result = *RESULT.get_or_init(|| {
        let mut init: SceAppUtilInitParam = unsafe { mem::zeroed() };
        let mut boot: SceAppUtilBootParam = unsafe { mem::zeroed() };

        unsafe { sceAppUtilInit(&mut init, &mut boot) }
    });
    anyhow::ensure!(result >= 0, "sceAppUtilInit failed: {result:#010x}");

    Ok(())
}
