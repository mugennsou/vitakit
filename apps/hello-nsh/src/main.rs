//! Fills the screen with a color, using NSH.

use nsh_core::{element, prelude::*};

fn main() -> anyhow::Result<()> {
    nsh_platform_vita::run_app(element::Root::of::<HelloNsh>())
}

#[component]
fn HelloNsh() -> impl IntoElement {
    view().flex_1().bg(rgb(0x1e1e2e))
}
