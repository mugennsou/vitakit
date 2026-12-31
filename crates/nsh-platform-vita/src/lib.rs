//! Runs apps made with NSH on the PlayStation Vita.
//!
//! NSH turns the app into views, and tells the platform how they change. The platform keeps
//! the views and draws them. What it cannot draw yet ends the app with an error.

mod changes;
mod focus;
mod pad;
mod text;
mod touch_screen;
mod views;

use std::{
    cell::RefCell,
    rc::Rc,
    sync::{Arc, atomic, mpsc},
};

use anyhow::Context as _;
use nsh_core::{element, platform};
use nsh_engine::logging;

use crate::{
    changes::ChangeSender,
    focus::Focus,
    pad::Pad,
    text::{Fonts, GlyphPictures, VitaTextEngine},
    touch_screen::TouchScreen,
    views::Views,
};

/// The system reads this to decide how much memory the main thread gets for function calls. The
/// usual amount is too small for NSH, which calls functions inside each other for nested views.
#[used]
#[unsafe(no_mangle)]
static sceUserMainThreadStackSize: u32 = 2 * 1024 * 1024;

/// Runs an app until the user closes it.
pub fn run_app(root: element::Root) -> anyhow::Result<()> {
    print_warnings();

    let mut gpu = vitakit_gxm::Gpu::start()?;
    let fonts = Rc::new(RefCell::new(Fonts::new()));

    let (sender, changes) = mpsc::channel();
    let wants_frame = Arc::new(atomic::AtomicBool::new(false));
    let change_sender = ChangeSender {
        changes: sender,
        wants_frame: wants_frame.clone(),
    };
    let text_engine = VitaTextEngine {
        fonts: fonts.clone(),
    };
    let mut engine =
        nsh_engine::LocalEngine::start(engine_config(root), text_engine, change_sender)
            .context("NSH could not start the app")?;

    let mut views = Views::new(GlyphPictures::new(fonts));
    let mut pad = Pad::new()?;
    let mut touch_screen = TouchScreen::new()?;
    let mut focus = Focus::new(engine.control());
    loop {
        // Runs the code of the app that is due, which may send changes.
        engine.pump();

        for change in changes.try_iter() {
            views.apply(change)?;
        }

        // Tells NSH what the user did. The app answers when the engine runs next.
        focus.update(&pad.read()?, touch_screen.read()?, &views);

        // Waits for the screen, so the loop runs 60 times a second.
        gpu.show(&views.shapes()?)?;

        // Tells NSH that a picture was shown, if it waits for that, such as in an animation.
        if wants_frame.swap(false, atomic::Ordering::Relaxed) {
            engine.control().frame();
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
