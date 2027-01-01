//! Shows a number, and a button that changes it.

use nsh_core::{element, prelude::*};

fn main() -> anyhow::Result<()> {
    // Shows what the app logs in the terminal, keeps it in a file, and also logs why it crashed.
    vitakit_log::start();

    nsh_platform_vita::run_app(element::Root::of::<App>())
}

#[component]
fn App() -> impl IntoElement {
    let number = signal(0);
    let add_one = move || {
        number.set(number.get() + 1);
        log::info!("the number is {}", number.get());
    };

    view()
        .flex_1()
        .items_center()
        .justify_center()
        .gap(px(24.0))
        .bg(rgb(0x1e1e2e))
        .child(
            text(move || format!("hello vitakit {}", number.get()))
                .text_size(px(40.0))
                .text_color(rgb(0xcdd6f4)),
        )
        .child(
            view()
                .px(px(32.0))
                .py(px(16.0))
                .rounded(px(16.0))
                .bg(rgb(0x45475a))
                .focus_visible(|style| style.bg(rgb(0x1e66f5)))
                .active(|style| style.bg(rgb(0xfe640b)))
                .on_press(add_one)
                .child(
                    text("add one")
                        .text_size(px(28.0))
                        .text_color(rgb(0xcdd6f4)),
                ),
        )
}
