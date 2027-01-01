//! Shows what NSH can do on the Vita: a picture, a text that the user can change, a number
//! with buttons that change it, and a long list.

use nsh_core::{element, prelude::*};

const TEXT_COLOR: u32 = 0xcdd6f4;
const BUTTON_COLOR: u32 = 0x45475a;

fn main() -> anyhow::Result<()> {
    nsh_platform_vita::run_app(element::Root::of::<HelloNsh>())
}

#[component]
fn HelloNsh() -> impl IntoElement {
    let number = signal(0);
    log::info!("数字从 {} 开始", number.get());

    view()
        .flex_1()
        .flex_row()
        .gap(px(40.0))
        .p(px(24.0))
        .bg(rgb(0x1e1e2e))
        .child(counter(number))
        .child(
            // Only the rows near the screen exist, so a list can be as long as it wants.
            list(1000, move |row| {
                let set_number = move || number.set(row.index() as i32);

                // The space below the button separates the rows.
                view()
                    .pb(px(12.0))
                    .child(button(move || format!("第 {} 行", row.index()), set_number))
            })
            .flex_1(),
        )
}

fn counter(number: Signal<i32>) -> impl IntoElement {
    view()
        .w(px(440.0))
        .justify_center()
        .gap(px(20.0))
        .child(
            // The file assets/picture.jpg.
            image(asset!("picture.jpg"))
                .w(px(60.0))
                .h(px(84.0))
                .rounded(px(12.0))
                .border(px(2.0))
                .border_color(rgb(0xcdd6f4))
                .shadow_lg(),
        )
        .child(greeting())
        .child(
            text(move || number.get().to_string())
                .text_size(px(72.0))
                .text_color(rgb(TEXT_COLOR)),
        )
        .child(button(
            || "减一".into(),
            move || number.set(number.get() - 1),
        ))
        .child(button(
            || "加一".into(),
            move || number.set(number.get() + 1),
        ))
}

/// Greets the user by the name that they write.
fn greeting() -> impl IntoElement {
    let name = signal(String::new());

    view()
        .gap(px(12.0))
        .child(
            text(move || match name.get().as_str() {
                "" => "你好！".into(),
                name => format!("你好，{name}！"),
            })
            .text_size(px(24.0))
            .text_color(rgb(TEXT_COLOR)),
        )
        .child(
            element::input()
                .value(name)
                .on_change(move |new_name: &str| name.set(new_name.into()))
                .placeholder("你的名字")
                .p(px(12.0))
                .rounded(px(12.0))
                .border(px(2.0))
                .border_color(rgb(BUTTON_COLOR))
                .focus_visible(|style| style.border_color(rgb(0x1e66f5)))
                .text_size(px(24.0))
                .text_color(rgb(TEXT_COLOR)),
        )
}

/// Gray, blue when it is selected with the arrow buttons, and orange while it is pressed.
fn button(label: impl Fn() -> String + 'static, on_press: impl Fn() + 'static) -> impl IntoElement {
    view()
        .py(px(16.0))
        .items_center()
        .rounded(px(16.0))
        .bg(rgb(BUTTON_COLOR))
        .focus_visible(|style| style.bg(rgb(0x1e66f5)))
        .active(|style| style.bg(rgb(0xfe640b)))
        .on_press(on_press)
        .child(text(label).text_size(px(28.0)).text_color(rgb(TEXT_COLOR)))
}
