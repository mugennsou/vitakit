//! Runs apps made with NSH on the PlayStation Vita.
//!
//! NSH turns the app into views, and tells the platform how they change. The platform keeps
//! the views and draws them. What it cannot draw yet ends the app with an error.

mod changes;
mod text;
mod views;

use std::sync::mpsc;

use anyhow::Context as _;
use nsh_core::{element, platform};
use nsh_engine::logging;
use vitasdk_sys::*;

use crate::{changes::ChangeSender, text::NoText, views::Views};

/// Runs an app until the user closes it.
pub fn run_app(root: element::Root) -> anyhow::Result<()> {
    print_warnings();

    let mut gpu = vitakit_gxm::Gpu::start()?;

    let (sender, changes) = mpsc::channel();
    let mut engine =
        nsh_engine::LocalEngine::start(engine_config(root), NoText, ChangeSender(sender))
            .context("NSH could not start the app")?;

    let mut views = Views::new();
    loop {
        // Runs the code of the app that is due, which may send changes.
        engine.pump();

        let mut has_changed = false;
        for change in changes.try_iter() {
            views.apply(change)?;
            has_changed = true;
        }

        if has_changed {
            gpu.show_color(views.screen_color())?;
        } else {
            unsafe { sceDisplayWaitVblankStart() };
        }
    }
}

/// Prints what NSH has to say about mistakes in the app.
fn print_warnings() {
    let mut options = logging::LogOptions::default();
    options.output = Some(Box::new(|record| eprintln!("{}", record.args())));

    logging::install(options);
}

fn engine_config(root: element::Root) -> nsh_engine::EngineConfig {
    let screen_size = nsh_core::Size::new(
        nsh_core::Points(vitakit_gxm::SCREEN_WIDTH as f32),
        nsh_core::Points(vitakit_gxm::SCREEN_HEIGHT as f32),
    );

    nsh_engine::EngineConfig {
        viewport: screen_size,
        environment: platform::Environment {
            window: screen_size,
            // NSH has no name for the Vita's system, and takes iOS if none is given.
            os: platform::Os::Android,
            platform: Some("vita"),
            ..Default::default()
        },
        ..nsh_engine::EngineConfig::new(nsh_engine::App::Rust(root))
    }
}
