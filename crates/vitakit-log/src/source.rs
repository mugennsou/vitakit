//! Finds the name that the log shows for the package that wrote a message.

use std::{ffi, mem};

use vitasdk_sys::*;

pub struct SourceNames {
    /// The name of the app's program, as Rust writes it in code.
    app_crate: String,
}

impl SourceNames {
    pub fn read() -> Self {
        Self {
            app_crate: read_program_name().replace('-', "_"),
        }
    }

    /// `target` is the module that wrote the message, such as `nsh_engine::layout`. The crate
    /// `log` finds it out by itself.
    pub fn find<'target>(&self, target: &'target str) -> &'target str {
        let crate_name = target.split("::").next().unwrap_or(target);

        if self.is_app(crate_name) {
            "app"
        } else if crate_name == "nsh" || crate_name.starts_with("nsh_") {
            "nsh"
        } else {
            crate_name
        }
    }

    /// The program in the `.vpk` only has the first 26 bytes of a long name.
    fn is_app(&self, crate_name: &str) -> bool {
        let short_name = crate_name.get(..26).unwrap_or(crate_name);

        short_name == self.app_crate
    }
}

/// `cargo vitakit build` writes the name into the program, where the system can read it.
fn read_program_name() -> String {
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
