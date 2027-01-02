//! What the log asks the system of the Vita.

use std::{ffi, mem};

use vitasdk_sys::*;

unsafe extern "C" {
    /// The space for the version in the program, a text that ends with a zero. `vita.ld` of
    /// `cargo-vitakit` names it.
    static vitakit_app_version: ffi::c_char;
}

/// The time that the Vita shows to its user.
pub fn read_local_time() -> String {
    let mut now: SceDateTime = unsafe { mem::zeroed() };
    unsafe { sceRtcGetCurrentClockLocalTime(&mut now) };

    format!(
        "{:02}:{:02}:{:02}.{:03}",
        now.hour,
        now.minute,
        now.second,
        now.microsecond / 1000
    )
}

/// Which build of the app this is, such as `DEMO00001 0.1.0+1a2b3c4`. `cargo vitakit build` writes it
/// into the program.
pub fn read_app_version() -> String {
    unsafe { ffi::CStr::from_ptr(&raw const vitakit_app_version) }
        .to_string_lossy()
        .into_owned()
}

/// `cargo vitakit build` writes the name into the program, where the system can read it.
pub fn read_program_name() -> String {
    let address_in_program = read_program_name as *mut ffi::c_void;

    unsafe {
        let mut program: SceKernelModuleInfo = mem::zeroed();
        program.size = size_of::<SceKernelModuleInfo>() as u32;
        sceKernelGetModuleInfo(sceKernelGetModuleIdByAddr(address_in_program), &mut program);

        ffi::CStr::from_ptr(program.module_name.as_ptr())
            .to_string_lossy()
            .into_owned()
    }
}
