//! The views in front of the scene, and the buttons that stop and close it.

use std::{sync::atomic, time};

use nsh_core::{element, prelude::*};
use nsh_platform_vita::GpuViewExt as _;

use crate::{turning_blocks, turning_blocks::TurningBlocks};

#[component]
pub fn Interface() -> impl IntoElement {
    let is_open = signal(true);
    let frames_per_second = signal(0);
    element::set_interval(time::Duration::from_secs(1), move || {
        let count = turning_blocks::FRAME_COUNT.swap(0, atomic::Ordering::Relaxed);
        frames_per_second.set(count);
    });

    let scene = element::when(is_open, move || {
        gpu_view()
            .absolute()
            .inset(px(0.0))
            .renderer(TurningBlocks::create)
    });

    // The first child is behind the others.
    view()
        .flex_1()
        .text_color(rgb(0xffffff))
        .child(scene)
        .child(
            view()
                .p(px(24.0))
                .gap(px(12.0))
                .items_start()
                .child(text("Scene Demo").text_size(px(32.0)))
                .child(
                    text(move || format!("{} frames a second", frames_per_second.get()))
                        .text_size(px(20.0)),
                )
                .child(button("Turn or stop", || {
                    turning_blocks::IS_TURNING.fetch_not(atomic::Ordering::Relaxed);
                }))
                .child(button("Open or close", move || {
                    is_open.update(|value| *value = !*value)
                })),
        )
}

fn button(label: &'static str, on_press: impl Fn() + 'static) -> View {
    view()
        .p(px(12.0))
        .rounded(px(8.0))
        .bg(rgba(0x1e66f5c0))
        .border(px(3.0))
        .border_color(rgba(0x00000000))
        .focus_visible(|style| style.border_color(rgb(0xffffff)))
        .on_press(on_press)
        .child(text(label).text_size(px(20.0)))
}
