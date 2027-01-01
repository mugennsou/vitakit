//! Shows what NSH can do on the Vita: a picture, a text that the user can change, a number
//! with buttons that change it, and a long list whose rows open a page with a dialog. At the bottom
//! of the screen, it shows what the buttons of the Vita do at the moment.

use nsh_core::{element, prelude::*, storage::Storage};
use nsh_platform_vita::{ButtonListener, FocusWhenShown, PadButton};

const TEXT_COLOR: u32 = 0xcdd6f4;
const BUTTON_COLOR: u32 = 0x45475a;

fn main() -> anyhow::Result<()> {
    // Shows what the app logs in the terminal, keeps it in a file, and also logs why it crashed.
    vitakit_log::start();

    nsh_platform_vita::run_app(element::Root::of::<HelloNsh>())
}

#[component]
fn HelloNsh() -> impl IntoElement {
    let number = signal(0);
    let opened_row = signal(None);
    log::info!("数字从 {} 开始", number.get());

    // The button that cancels goes back to the page below.
    let pages = nsh_base::nav_stack()
        .flex_1()
        .child(
            nsh_base::nav_page()
                .on_button(PadButton::Triangle, "归零", move || number.set(0))
                .on_button_long_press(PadButton::Triangle, "改成 100", move || number.set(100))
                .child(home(number, opened_row)),
        )
        .child(element::dynamic(move || {
            opened_row.get().map(|row| {
                nsh_base::nav_page()
                    .on_dismiss(move || opened_row.set(None))
                    .child(details(row, number))
            })
        }));

    view().flex_1().child(pages).child(button_hints())
}

/// A line that shows what the buttons of the Vita do at the moment. It also works with a finger.
fn button_hints() -> impl IntoElement {
    let buttons = nsh_platform_vita::active_buttons();
    let confirm_button = nsh_platform_vita::confirm_button();
    let cancel_button = match confirm_button {
        PadButton::Circle => PadButton::Cross,
        _ => PadButton::Circle,
    };

    view()
        .h(px(44.0))
        .px(px(24.0))
        .gap(px(32.0))
        .flex_row()
        .bg(rgb(0x181825))
        .child(button_hint(confirm_button, "确定".into(), false))
        .child(button_hint(cancel_button, "返回".into(), false))
        .child(element::dynamic(move || {
            let hints: Vec<View> = buttons
                .get()
                .into_iter()
                .map(|hint| button_hint(hint.button, hint.label, hint.is_long_press))
                .collect();

            hints
        }))
}

/// A finger can only do what a short press of the button does.
fn button_hint(button: PadButton, label: element::SharedString, is_long_press: bool) -> View {
    let name = match button {
        PadButton::Circle => "○".into(),
        PadButton::Cross => "×".into(),
        PadButton::Triangle => "△".into(),
        PadButton::Square => "□".into(),
        PadButton::Left => "←".into(),
        PadButton::Right => "→".into(),
        button => format!("{button:?}"),
    };

    let (hint, prefix) = match is_long_press {
        true => (view(), "长按 "),
        false => {
            let hint = view()
                .active(|style| style.opacity(0.5))
                .focusable(false)
                .on_press(move || nsh_platform_vita::press_button(button));

            (hint, "")
        }
    };

    hint.justify_center().child(
        text(format!("{prefix}{name} {label}"))
            .text_size(px(22.0))
            .text_color(rgb(TEXT_COLOR)),
    )
}

fn home(number: Signal<i32>, opened_row: Signal<Option<i32>>) -> impl IntoElement {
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
                let open = move || opened_row.set(Some(row.index() as i32));

                // The space below the button separates the rows.
                view()
                    .pb(px(12.0))
                    .child(button(move || format!("第 {} 行", row.index()), open))
            })
            .flex_1(),
        )
}

/// The page of a row.
fn details(row: i32, number: Signal<i32>) -> impl IntoElement {
    let is_asking = signal(false);
    // Another page of the website for each row, which is there or not.
    let answer = resource(
        move || Some(row),
        |row, _| fetch(format!("https://example.com/{row}")),
    );

    view()
        .flex_1()
        .p(px(40.0))
        .gap(px(24.0))
        .bg(rgb(0x1e1e2e))
        .child(
            text(format!("这是第 {row} 行的页面"))
                .text_size(px(40.0))
                .text_color(rgb(TEXT_COLOR)),
        )
        .child(
            text(move || format!("数字现在是 {}，按取消键返回", number.get()))
                .text_size(px(24.0))
                .text_color(rgb(TEXT_COLOR)),
        )
        .child(
            text(move || match (answer.get(), answer.error()) {
                (Some(answer), _) => format!("网站的回答：{}", answer.status()),
                (None, Some(error)) => format!("连不上网站：{error}"),
                (None, None) => "正在连接网站……".into(),
            })
            .text_size(px(24.0))
            .text_color(rgb(TEXT_COLOR)),
        )
        .child(
            // This website has a photo for most numbers.
            image(format!("https://picsum.photos/id/{row}/400/200"))
                .w(px(300.0))
                .h(px(150.0))
                .rounded(px(12.0)),
        )
        .child(
            // Left and right only change the number while this button has the focus.
            button(
                move || format!("把数字改成 {row}"),
                move || is_asking.set(true),
            )
            .on_button(PadButton::Left, "减一", move || {
                number.set(number.get() - 1)
            })
            .on_button(PadButton::Right, "加一", move || {
                number.set(number.get() + 1)
            }),
        )
        .child(element::dynamic(move || {
            is_asking.get().then(|| {
                let close = move || is_asking.set(false);
                let change = move || {
                    number.set(row);
                    close();
                };

                question(format!("真的要改成 {row} 吗？"), change, close)
            })
        }))
}

/// A dialog in the middle of the screen. What is behind it gets darker.
fn question(
    question: String,
    on_yes: impl Fn() + 'static,
    close: impl Fn() + Copy + 'static,
) -> impl IntoElement {
    nsh_base::dialog().on_close(close).child(
        view()
            .flex_1()
            .items_center()
            .justify_center()
            .bg(rgba(0x000000a0))
            .child(
                view()
                    .w(px(480.0))
                    .p(px(24.0))
                    .gap(px(16.0))
                    .rounded(px(16.0))
                    .bg(rgb(0x313244))
                    .shadow_lg()
                    .child(
                        text(question)
                            .text_size(px(28.0))
                            .text_color(rgb(TEXT_COLOR)),
                    )
                    .child(button(|| "改".into(), on_yes))
                    // Nothing changes if the user presses the confirm button too often.
                    .child(button(|| "不改".into(), close).focus_when_shown()),
            ),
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
        .child(
            button(
                || "加一，长按加十".into(),
                move || number.set(number.get() + 1),
            )
            .on_long_press(move || number.set(number.get() + 10)),
        )
}

/// Greets the user by the name that they write. It is still there when the app starts again.
fn greeting() -> impl IntoElement {
    let name = signal(Storage::get_item("name").unwrap_or_default());
    let name_on_vita = vitakit_system::read_user_name().unwrap_or_else(|_| "你的名字".into());
    let change_name = move |new_name: &str| {
        name.set(new_name.into());
        if let Err(error) = Storage::set_item("name", new_name) {
            log::error!("The name was not saved: {error}");
        }
    };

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
                .on_change(change_name)
                .placeholder(name_on_vita)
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
fn button(label: impl Fn() -> String + 'static, on_press: impl Fn() + 'static) -> View {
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
