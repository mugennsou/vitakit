//! Shows three shapes in a row, using NSH.

use nsh_core::{element, prelude::*};

fn main() -> anyhow::Result<()> {
    nsh_platform_vita::run_app(element::Root::of::<HelloNsh>())
}

#[component]
fn HelloNsh() -> impl IntoElement {
    view()
        .flex_1()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(40.0))
        .bg(rgb(0x1e1e2e))
        .child(square(0xf38ba8).rounded(px(24.0)))
        .child(square(0xa6e3a1).rounded_full())
        .child(
            square(0x89b4fa)
                .rounded_tr(px(20.0))
                .rounded_br(px(60.0))
                .rounded_bl(px(100.0)),
        )
}

/// A square with a smaller, half transparent one in the middle.
fn square(color: u32) -> element::View {
    view()
        .w(px(200.0))
        .h(px(200.0))
        .items_center()
        .justify_center()
        .bg(rgb(color))
        .child(
            view()
                .w(px(100.0))
                .h(px(100.0))
                .rounded(px(12.0))
                .bg(rgba(0xffffff80)),
        )
}
