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

/// The language that the user chose for this Vita, as a tag such as `en-US` or `zh-Hans`.
pub fn read_language() -> anyhow::Result<&'static str> {
    let tag = match read_setting(SCE_SYSTEM_PARAM_ID_LANG)? {
        SCE_SYSTEM_PARAM_LANG_JAPANESE => "ja-JP",
        SCE_SYSTEM_PARAM_LANG_ENGLISH_US => "en-US",
        SCE_SYSTEM_PARAM_LANG_FRENCH => "fr-FR",
        SCE_SYSTEM_PARAM_LANG_SPANISH => "es-ES",
        SCE_SYSTEM_PARAM_LANG_GERMAN => "de-DE",
        SCE_SYSTEM_PARAM_LANG_ITALIAN => "it-IT",
        SCE_SYSTEM_PARAM_LANG_DUTCH => "nl-NL",
        SCE_SYSTEM_PARAM_LANG_PORTUGUESE_PT => "pt-PT",
        SCE_SYSTEM_PARAM_LANG_RUSSIAN => "ru-RU",
        SCE_SYSTEM_PARAM_LANG_KOREAN => "ko-KR",
        SCE_SYSTEM_PARAM_LANG_CHINESE_T => "zh-Hant",
        SCE_SYSTEM_PARAM_LANG_CHINESE_S => "zh-Hans",
        SCE_SYSTEM_PARAM_LANG_FINNISH => "fi-FI",
        SCE_SYSTEM_PARAM_LANG_SWEDISH => "sv-SE",
        SCE_SYSTEM_PARAM_LANG_DANISH => "da-DK",
        SCE_SYSTEM_PARAM_LANG_NORWEGIAN => "nb-NO",
        SCE_SYSTEM_PARAM_LANG_POLISH => "pl-PL",
        SCE_SYSTEM_PARAM_LANG_PORTUGUESE_BR => "pt-BR",
        SCE_SYSTEM_PARAM_LANG_ENGLISH_GB => "en-GB",
        SCE_SYSTEM_PARAM_LANG_TURKISH => "tr-TR",
        number => anyhow::bail!("the system has an unknown language: {number}"),
    };

    Ok(tag)
}

/// Whether circle confirms and cross cancels. On many Vitas, it is the other way around.
pub fn circle_confirms() -> anyhow::Result<bool> {
    match read_setting(SCE_SYSTEM_PARAM_ID_ENTER_BUTTON)? {
        SCE_SYSTEM_PARAM_ENTER_BUTTON_CIRCLE => Ok(true),
        SCE_SYSTEM_PARAM_ENTER_BUTTON_CROSS => Ok(false),
        number => anyhow::bail!("the system has an unknown confirm button: {number}"),
    }
}

/// Whether the user wants to see 15:00 instead of 3:00 PM.
pub fn uses_24_hour_clock() -> anyhow::Result<bool> {
    match read_setting(SCE_SYSTEM_PARAM_ID_TIME_FORMAT)? {
        SCE_SYSTEM_PARAM_TIME_FORMAT_24HR => Ok(true),
        SCE_SYSTEM_PARAM_TIME_FORMAT_12HR => Ok(false),
        number => anyhow::bail!("the system has an unknown time format: {number}"),
    }
}

/// Reads any setting that is a number. `id` is one of `SCE_SYSTEM_PARAM_ID_…`.
pub fn read_setting(id: SceSystemParamId) -> anyhow::Result<u32> {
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
