//! The two places that the log goes to: the terminal and a file on the memory card.

use std::{ffi, fs, io, io::Write as _, path};

use vitasdk_sys::*;

const LOG_DIRECTORY: &str = "ux0:data/vitakit";

/// The system's output for developers. The emulator shows it in the terminal, and a real Vita
/// shows it nowhere.
const TERMINAL: &str = "tty0:";

/// Either is missing if it could not be opened. An app must also run without its log.
pub struct Destinations {
    terminal: Option<fs::File>,
    file: Option<fs::File>,
}

impl Destinations {
    pub fn open() -> Self {
        Self {
            terminal: fs::OpenOptions::new().write(true).open(TERMINAL).ok(),
            file: create_log_file().ok(),
        }
    }

    /// Hands the text to the system at once, so it is not lost if the app crashes afterwards.
    pub fn write(&mut self, text: &str) {
        for destination in [&mut self.terminal, &mut self.file].into_iter().flatten() {
            // There is no other place to report that the log cannot be written.
            let _ = destination.write_all(text.as_bytes());
        }
    }
}

/// Keeps the log of the run before, as people often start an app again after it crashed.
fn create_log_file() -> io::Result<fs::File> {
    let directory = path::Path::new(LOG_DIRECTORY);
    let title_id = read_title_id();
    let log_path = directory.join(format!("{title_id}.log"));
    let previous_log_path = directory.join(format!("{title_id}.previous.log"));

    fs::create_dir_all(directory)?;

    if log_path.exists() {
        // The Vita does not rename a file to a name that is taken.
        if previous_log_path.exists() {
            fs::remove_file(&previous_log_path)?;
        }
        fs::rename(&log_path, &previous_log_path)?;
    }

    fs::File::create(log_path)
}

/// The system knows the id of the running app from its `param.sfo`.
fn read_title_id() -> String {
    const RUNNING_APP: i32 = 0;
    const TITLE_ID: i32 = 12;

    let mut title_id = [0; 16];
    unsafe {
        sceAppMgrAppParamGetString(
            RUNNING_APP,
            TITLE_ID,
            title_id.as_mut_ptr(),
            title_id.len() as u32,
        );

        ffi::CStr::from_ptr(title_id.as_ptr())
            .to_string_lossy()
            .into_owned()
    }
}
