//! Shows a card with text in several sizes, weights and colors, using NSH.

use nsh_core::{element, prelude::*};

fn main() -> anyhow::Result<()> {
    nsh_platform_vita::run_app(element::Root::of::<HelloNsh>())
}

#[component]
fn HelloNsh() -> impl IntoElement {
    view()
        .flex_1()
        .items_center()
        .justify_center()
        .bg(rgb(0x1e1e2e))
        .child(
            view()
                .w(px(640.0))
                .p(px(40.0))
                .gap(px(20.0))
                .rounded(px(24.0))
                .bg(rgb(0x313244))
                .child(
                    text("Hello, PS Vita!")
                        .text_size(px(48.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(0x89b4fa)),
                )
                .child(
                    text(
                        "This text is wider than the card, so it is broken into several lines. \
                         The size of the card depends on it.",
                    )
                    .text_size(px(24.0))
                    .text_color(rgb(0xcdd6f4)),
                )
                .child(
                    text("Small, italic and centered")
                        .text_size(px(16.0))
                        .italic()
                        .text_center()
                        .text_color(rgb(0xa6adc8)),
                )
                .child(
                    view()
                        .items_center()
                        .p(px(16.0))
                        .rounded_full()
                        .bg(rgb(0xa6e3a1))
                        .child(
                            text("A label")
                                .text_size(px(20.0))
                                .text_color(rgb(0x1e1e2e)),
                        ),
                ),
        )
}
