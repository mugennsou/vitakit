//! Keeps the end of the log in memory, for apps that show it on their screen.

use std::{collections, sync::Mutex};

/// About as many as fit on the screen. The file has the whole log.
const KEPT_LINE_COUNT: usize = 20;

static KEPT_LINES: Mutex<collections::VecDeque<String>> = Mutex::new(collections::VecDeque::new());

/// The last lines of the log, at most 20, the newest at the end. They are the same as in the
/// terminal and in the file.
pub fn latest_lines(count: usize) -> Vec<String> {
    let lines = KEPT_LINES.lock().unwrap();
    let older_count = lines.len().saturating_sub(count);

    lines.iter().skip(older_count).cloned().collect()
}

pub fn keep(new_lines: &str) {
    let mut lines = KEPT_LINES.lock().unwrap();
    lines.extend(new_lines.lines().map(str::to_string));

    let too_many = lines.len().saturating_sub(KEPT_LINE_COUNT);
    lines.drain(..too_many);
}
