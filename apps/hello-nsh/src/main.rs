//! Shows a card with text in Chinese, English and Japanese, using NSH.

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
                    text("你好，PS Vita！")
                        .text_size(px(48.0))
                        .text_color(rgb(0x89b4fa)),
                )
                .child(
                    text(
                        "这段文字比卡片宽，所以会自动换行。中文和 English 可以写在同一行，\
                         标点符号（比如逗号，句号。）不会出现在一行的开头。",
                    )
                    .text_size(px(24.0))
                    .text_color(rgb(0xcdd6f4)),
                )
                // The same characters, in their Chinese and in their Japanese forms.
                .child(
                    text("中文：直 骨 海 角")
                        .text_size(px(24.0))
                        .text_color(rgb(0xa6e3a1)),
                )
                .child(
                    text("にほんご：直 骨 海 角")
                        .text_size(px(24.0))
                        .text_color(rgb(0xf38ba8)),
                )
                .child(
                    text("Bold English")
                        .text_size(px(24.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(0xcdd6f4)),
                ),
        )
}
