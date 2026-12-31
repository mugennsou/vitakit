//! Shows a number with two buttons that change it, using NSH.

use nsh_core::{element, prelude::*};

fn main() -> anyhow::Result<()> {
    nsh_platform_vita::run_app(element::Root::of::<HelloNsh>())
}

#[component]
fn HelloNsh() -> impl IntoElement {
    let number = signal(0);
    log::info!("数字从 {} 开始", number.get());

    view()
        .flex_1()
        .items_center()
        .justify_center()
        .gap(px(40.0))
        .bg(rgb(0x1e1e2e))
        .child(
            text("用手指点，或者用方向键选择、用确认键按下")
                .text_size(px(24.0))
                .text_color(rgb(0xa6adc8)),
        )
        .child(
            text(move || number.get().to_string())
                .text_size(px(96.0))
                .text_color(rgb(0xcdd6f4)),
        )
        .child(
            view()
                .flex_row()
                .gap(px(40.0))
                .child(button("减一", move || number.set(number.get() - 1)))
                .child(button("加一", move || number.set(number.get() + 1))),
        )
}

/// Gray, blue when it is selected with the arrow buttons, and orange while it is pressed.
fn button(label: &'static str, on_press: impl Fn() + 'static) -> impl IntoElement {
    view()
        .w(px(200.0))
        .py(px(20.0))
        .items_center()
        .rounded(px(16.0))
        .bg(rgb(0x45475a))
        .focus_visible(|style| style.bg(rgb(0x1e66f5)))
        .active(|style| style.bg(rgb(0xfe640b)))
        .on_press(on_press)
        .child(text(label).text_size(px(32.0)).text_color(rgb(0xffffff)))
}
