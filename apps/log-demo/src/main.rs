//! Logs something itself, lets another package log something, and ends with a panic on purpose.

fn main() {
    vitakit_log::start();

    log::info!("得分 {}", 10);
    log::warn!("存档不存在，用默认值");

    // This package from crates.io reads style sheets. It warns about what it does not support.
    simplecss::StyleSheet::parse("@import 'other.css';");

    panic!("故意的 panic");
}
