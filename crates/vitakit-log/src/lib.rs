//! Shows what an app and its packages log, and keeps it in a file on the memory card.
//!
//! Call [`start`] first in `main`. Then all that is written with the crate `log`, such as
//! `log::info!("10 points")`, becomes a line like this one:
//!
//! ```text
//! 15:58:48.123 INFO  app  10 points
//! ```

mod destinations;
mod latest_lines;
mod line;
mod source;

use std::{
    panic,
    sync::{Mutex, Once},
};

use crate::{destinations::Destinations, source::SourceNames};

pub use latest_lines::latest_lines;

/// Starts the log. Calling it again does nothing.
///
/// The terminal shows the log while the app runs in the emulator. The file is
/// `ux0:data/vitakit/TITLE_ID.log`, and that of the run before is `TITLE_ID.previous.log`.
pub fn start() {
    static STARTED: Once = Once::new();

    STARTED.call_once(|| {
        // Fails only if the app has chosen another log, which then stays.
        let _ = log::set_boxed_logger(Box::new(Log::open()));

        // Packages use the levels debug and trace for details that only their own authors need,
        // so these are left out.
        log::set_max_level(log::LevelFilter::Info);

        // Rust would only print the reason, which nobody sees on a real Vita.
        panic::set_hook(Box::new(|panic| log::error!(target: "panic", "{panic}")));
    });
}

struct Log {
    source_names: SourceNames,
    destinations: Mutex<Destinations>,
}

impl Log {
    fn open() -> Self {
        Self {
            source_names: SourceNames::read(),
            destinations: Mutex::new(Destinations::open()),
        }
    }
}

/// The crate `log` calls this for each message of the app and its packages.
impl log::Log for Log {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }

    fn log(&self, record: &log::Record) {
        let source = self.source_names.find(record.target());
        let lines = line::format_lines(record.level(), source, &record.args().to_string());

        self.destinations.lock().unwrap().write(&lines);
        latest_lines::keep(&lines);
    }

    fn flush(&self) {}
}
