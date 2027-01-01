//! What the log asks the system of the Vita.

use std::{ffi, mem};

use vitasdk_sys::*;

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
