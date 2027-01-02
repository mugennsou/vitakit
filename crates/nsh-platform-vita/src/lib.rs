//! Runs apps made with NSH on the PlayStation Vita.
//!
//! NSH turns the app into views, and tells the platform how they change. The platform keeps
//! the views and draws them. What it cannot draw yet ends the app with an error.

mod app_pictures;
mod buttons;
mod changes;
mod focus;
mod frame_times;
mod gpu_views;
mod network;
mod pictures;
mod screen;
mod scrolling;
mod take_focus;
mod text;
mod text_inputs;
mod views;

use std::{
    cell::RefCell,
    mem,
    rc::Rc,
    sync::{Arc, OnceLock, atomic, mpsc},
};

use anyhow::Context as _;
use nsh_core::{element, platform};
use vitakit_fonts::Fonts;
use vitakit_input::{Pad, PadEvent, TouchEvent, TouchScreen};

pub use app_pictures::provide_pictures;
pub use buttons::{ActiveButton, ButtonListener, active_buttons, press_button};
pub use frame_times::log_frame_times;
pub use gpu_views::{GpuRenderer, GpuViewExt};
pub use screen::keep_screen_on;
pub use take_focus::TakeFocus;
pub use vitakit_input::PadButton;

use crate::{
    buttons::Buttons,
    changes::ChangeSender,
    focus::Focus,
    frame_times::FrameTimes,
    network::Network,
    pictures::Pictures,
    scrolling::Scrolling,
    text::{GlyphPictures, VitaTextEngine},
    text_inputs::Typing,
    views::Views,
};

/// The system reads this to decide how much memory the main thread gets for function calls. The
/// usual amount is too small for NSH, which calls functions inside each other for nested views.
#[used]
#[unsafe(no_mangle)]
static sceUserMainThreadStackSize: u32 = 2 * 1024 * 1024;

/// How many times to draw after a change, which takes a second. The Vita needs only one, but
/// Vita3K leaves out shapes as long as it is still preparing the shaders for them.
const DRAWINGS_PER_CHANGE: u32 = 60;

/// Set when the app starts.
static CONFIRM_BUTTON: OnceLock<PadButton> = OnceLock::new();

/// Runs an app until the user closes it.
///
/// Problems are written with the crate `log`. To see them, and what the app itself logs, set up a
/// logger for that crate first in `main`.
pub fn run_app(root: element::Root) -> anyhow::Result<()> {
    run_main_loop(root).inspect_err(|error| log::error!("{error:#}"))
}

/// Circle or cross, as the user has chosen in the settings of the Vita. The other one cancels.
///
/// # Panics
///
/// Outside of an app that [`run_app`] runs.
pub fn confirm_button() -> PadButton {
    *CONFIRM_BUTTON
        .get()
        .expect("the confirm button is only known while an app runs")
}

fn run_main_loop(root: element::Root) -> anyhow::Result<()> {
    let mut gpu = vitakit_gxm::Gpu::start()?;
    let fonts = Rc::new(RefCell::new(Fonts::new()));

    // The app may ask for the confirm button as soon as it starts.
    let mut pad = Pad::new()?;
    CONFIRM_BUTTON.get_or_init(|| pad.confirm_button);

    let (sender, changes) = mpsc::channel();
    let wants_frame = Arc::new(atomic::AtomicBool::new(false));
    let change_sender = ChangeSender {
        changes: sender,
        wants_frame: wants_frame.clone(),
    };
    let text_engine = VitaTextEngine::new(fonts.clone());
    // NSH needs this for async code of the app, such as timers. Without it, NSH makes one that can
    // also wait for the network, which ends the app because the Vita lacks what that needs.
    let runtime = tokio::runtime::Builder::new_current_thread().build()?;
    let agent = vitakit_net::create_agent();
    let network = Network::new(&agent)?;
    let config = engine_config(root, runtime.handle(), network);
    let mut engine = nsh_engine::LocalEngine::start(config, text_engine, change_sender)
        .context("NSH could not start the app")?;

    let mut views = Views::new(
        GlyphPictures::new(fonts.clone()),
        VitaTextEngine::new(fonts),
        Pictures::new(&agent)?,
        engine.control(),
    );
    let mut touch_screen = TouchScreen::new()?;
    let mut buttons = Buttons::new(engine.control());
    let mut focus = Focus::new(engine.control(), pad.confirm_button);
    let mut scrolling = Scrolling::new();
    let mut typing = Typing::new(engine.control());
    let mut drawings_left = 0;
    let mut frame_times = FrameTimes::new();
    loop {
        frame_times.start_frame();

        // Runs the code of the app that is due, which may send changes.
        engine.pump();

        for change in changes.try_iter() {
            views.apply(change, &gpu)?;
        }
        if views.have_changed {
            views.update_pages();
        }
        focus.follow_app(&mut views, &mut scrolling);
        screen::update();

        views.receive_pictures(&gpu)?;

        // Tells NSH what the user did. The app answers when the engine runs next.
        typing.update(&mut views)?;
        let mut touch_event = touch_screen.read()?;
        let mut pad_events = pad.read()?;
        if typing.is_open() {
            // These are for the keyboard, which reads them itself.
            touch_event = None;
            pad_events.clear();
            buttons.forget_held_buttons();
        } else {
            scrolling.push(pad.read_sticks()?, &mut views);
        }

        let is_scrolling = scrolling.update(touch_event, &mut views);
        views.fade_scroll_bars();
        let pressing_event = touch_event.filter(|_| !is_scrolling);
        if is_scrolling {
            focus.cancel_touch();
        }
        if let Some(TouchEvent::Pressed { x, y }) = touch_event {
            focus.hide(views.find_front_place(x, y));
        }
        if !pad_events.is_empty() {
            scrolling.stop_sliding(&views);
        }

        let pad_events =
            let_app_use_buttons(pad_events, &mut buttons, &mut focus, &views, &mut scrolling);
        let pressed_view = focus.update(&pad_events, pressing_event, &mut views, &mut scrolling);
        if let Some(view) = pressed_view {
            typing.start(view, &mut views);
        }

        frame_times.finish_app();

        let has_renderers = views.update_renderers(&gpu)?;
        frame_times.finish_renderers();

        // The keyboard has to disappear again when it is closed.
        let have_views_changed = mem::take(&mut views.have_changed);
        if have_views_changed || has_renderers || typing.is_open() {
            drawings_left = DRAWINGS_PER_CHANGE;
        }

        // Both wait for the screen in the end, so the loop runs 60 times a second.
        if drawings_left > 0 {
            draw(&mut gpu, &mut views, typing.is_open(), &mut frame_times)?;
            drawings_left -= 1;
        } else {
            gpu.wait_for_refresh()?;
        }

        // Tells NSH that the screen was refreshed, if it waits for that, such as in an animation.
        if wants_frame.swap(false, atomic::Ordering::Relaxed) {
            engine.control().frame();
        }
    }
}

/// Shows the views, and the keyboard of the system in front of them.
fn draw(
    gpu: &mut vitakit_gxm::Gpu,
    views: &mut Views,
    is_keyboard_open: bool,
    frame_times: &mut FrameTimes,
) -> anyhow::Result<()> {
    let shapes = views.shapes()?;
    frame_times.finish_views();

    if is_keyboard_open {
        gpu.show_behind_dialog(&shapes)
    } else if frame_times.is_log_due() {
        let drawing_times = gpu.show_and_measure(&shapes)?;
        frame_times.log(&drawing_times);

        Ok(())
    } else {
        gpu.show(&shapes)
    }
}

/// Lets the views of the app use the buttons first. Returns the events that are left for the focus.
fn let_app_use_buttons(
    mut pad_events: Vec<PadEvent>,
    buttons: &mut Buttons,
    focus: &mut Focus,
    views: &Views,
    scrolling: &mut Scrolling,
) -> Vec<PadEvent> {
    let mut app_events = buttons::take_app_events();

    // The user has to see the focus before the buttons move it or press the view that has it.
    let was_away_for_app = focus.show_again_for_app(&mut app_events, views, scrolling);
    let was_away = focus.show_again(&mut pad_events, views, scrolling);

    pad_events.extend(app_events);

    buttons.update(pad_events, focus, was_away_for_app || was_away, views)
}

fn engine_config(
    root: element::Root,
    runtime: &tokio::runtime::Handle,
    network: Network,
) -> nsh_engine::EngineConfig {
    let screen_size = nsh_core::Size::new(
        nsh_core::Points(vitakit_gxm::SCREEN_WIDTH as f32),
        nsh_core::Points(vitakit_gxm::SCREEN_HEIGHT as f32),
    );

    nsh_engine::EngineConfig {
        viewport: screen_size,
        header_heights: nsh_core::NO_NATIVE_HEADER,
        // What the app saves with `Storage` is in the files `storage.json` and `storage.log` there.
        // Apps get the folder from `data_dir` of NSH.
        data_dir: vitakit_system::app_folder()
            .inspect_err(|error| log::error!("The app cannot save anything: {error:#}"))
            .ok(),
        environment: find_environment(screen_size),
        runtime: Some(runtime.clone()),
        network: Some(Arc::new(network)),
        ..nsh_engine::EngineConfig::new(nsh_engine::App::Rust(root))
    }
}

/// What apps can ask NSH about the Vita and its user.
fn find_environment(screen_size: nsh_core::Size<nsh_core::Points>) -> platform::Environment {
    let mut environment = platform::Environment {
        window: screen_size,
        // NSH has no name for the Vita's system, and takes iOS if none is given.
        os: platform::Os::Android,
        platform: Some("vita"),
        ..Default::default()
    };

    let language = vitakit_system::read_language()
        .inspect_err(|error| log::warn!("The app uses English: {error:#}"))
        .ok()
        .and_then(platform::Locale::parse);
    if let Some(language) = language {
        environment.locale = language;
        // English stays in the list, for apps that do not have the language of the user.
        let languages = &mut environment.locale_settings.languages;
        *languages = languages.preferring(language);
    }

    environment
}
