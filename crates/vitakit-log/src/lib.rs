//! Shows what an app and its packages log, and keeps it in a file on the memory card.
//!
//! Call [`start`] first in `main`. Then all that is written with the crate `log`, such as
//! `log::info!("10 points")`, becomes a line like this one:
//!
//! ```text
//! 15:58:48.123 INFO  app  10 points
//! ```

mod output;
mod system;

use std::{
    panic, process,
    sync::{Mutex, OnceLock},
};

use crate::output::Output;

pub struct Log {
    /// The name of the app's program, as Rust writes it in code.
    app_crate: String,
    output: Mutex<Output>,
}

/// Starts the log. Calling it again only returns the same log.
///
/// The first line says which build of the app it is, such as `DEMO00001 0.1.0+1a2b3c4`, with the
/// version and the commit.
///
/// The terminal shows the log while the app runs in the emulator. The file is
/// `ux0:data/TITLE_ID/app.log`, and that of the run before is `previous.log` in the same folder.
pub fn start() -> &'static Log {
    static LOG: OnceLock<Log> = OnceLock::new();

    let log = LOG.get_or_init(|| Log {
        app_crate: system::read_program_name().replace('-', "_"),
        output: Mutex::new(Output::open()),
    });

    // Packages use the levels debug and trace for details that only their own authors need, so
    // these are left out.
    log::set_max_level(log::LevelFilter::Info);

    // Fails if the log has started before, or if the app has chosen another one, which then stays.
    if log::set_logger(log).is_ok() {
        log::info!("{}", system::read_app_version());
    }

    // Rust would only print the reason, which nobody sees on a real Vita, and then crash the app,
    // which leaves a black screen there. This ends the app normally instead.
    panic::set_hook(Box::new(|panic| {
        log::error!(target: "panic", "{panic}");
        process::exit(1);
    }));

    log
}

impl Log {
    /// The last lines, at most 20, the newest at the end. They are the same as in the terminal
    /// and in the file.
    pub fn latest_lines(&self, count: usize) -> Vec<String> {
        let output = self.output.lock().unwrap();
        let older_count = output.latest_lines.len().saturating_sub(count);

        output
            .latest_lines
            .iter()
            .skip(older_count)
            .cloned()
            .collect()
    }

    /// Each line of a longer message gets the same start, so every line of the log looks alike.
    fn format(&self, record: &log::Record) -> Vec<String> {
        let time = system::read_local_time();
        let level = record.level();
        let source = self.find_source(record.target());

        record
            .args()
            .to_string()
            .lines()
            .map(|line| format!("{time} {level:<5} {source}  {line}"))
            .collect()
    }

    /// The package that wrote a message. `target` is the module, such as `cosmic_text::shape`.
    /// The crate `log` finds it out by itself.
    fn find_source<'target>(&self, target: &'target str) -> &'target str {
        let crate_name = target.split("::").next().unwrap_or(target);

        // The system only knows the first 26 bytes of the app's name.
        let short_name = crate_name.get(..26).unwrap_or(crate_name);
        match short_name == self.app_crate {
            true => "app",
            false => crate_name,
        }
    }
}

/// The crate `log` calls this for each message of the app and its packages.
impl log::Log for Log {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }

    fn log(&self, record: &log::Record) {
        let lines = self.format(record);

        self.output.lock().unwrap().write(lines);
    }

    fn flush(&self) {}
}
