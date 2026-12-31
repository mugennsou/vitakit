//! Where the lines of the log go: to the terminal, to a file on the memory card, and to memory.

use std::{collections, fs, io, io::Write as _, path};

use crate::system;

/// The system's output for developers. The emulator shows it in the terminal, and a real Vita
/// shows it nowhere.
const TERMINAL: &str = "tty0:";

const LOG_DIRECTORY: &str = "ux0:data/vitakit";

/// About as many as fit on the screen. The file has the whole log.
const LATEST_LINE_COUNT: usize = 20;

pub struct Output {
    /// This and the file are missing if they could not be opened. An app must also run without
    /// its log.
    terminal: Option<fs::File>,
    file: Option<fs::File>,
    /// For apps that show their log on the screen.
    pub latest_lines: collections::VecDeque<String>,
}

impl Output {
    pub fn open() -> Self {
        Self {
            terminal: fs::OpenOptions::new().write(true).open(TERMINAL).ok(),
            file: create_log_file().ok(),
            latest_lines: collections::VecDeque::new(),
        }
    }

    /// Hands the lines to the system at once, so they are not lost if the app crashes afterwards.
    pub fn write(&mut self, lines: Vec<String>) {
        let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
        for destination in [&mut self.terminal, &mut self.file].into_iter().flatten() {
            // There is no other place to report that the log cannot be written.
            let _ = destination.write_all(text.as_bytes());
        }

        self.latest_lines.extend(lines);
        let too_many = self.latest_lines.len().saturating_sub(LATEST_LINE_COUNT);
        self.latest_lines.drain(..too_many);
    }
}

/// Keeps the log of the run before, as people often start an app again after it crashed.
fn create_log_file() -> io::Result<fs::File> {
    let directory = path::Path::new(LOG_DIRECTORY);
    let title_id = system::read_title_id();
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
