//! Shows a three-dimensional scene with views in front of it. The renderer of the scene is in
//! `turning_blocks.rs`.

mod interface;
mod turning_blocks;

use nsh_core::element;

fn main() -> anyhow::Result<()> {
    vitakit_log::start();
    // Shows that nothing is drawn anymore while the scene is closed.
    nsh_platform_vita::log_frame_times();

    nsh_platform_vita::run_app(element::Root::of::<interface::Interface>())
}
