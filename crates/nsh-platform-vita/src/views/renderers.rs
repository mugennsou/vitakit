//! The views that the app draws itself. Each has a renderer as long as it exists.

use anyhow::Context as _;
use nsh_core::gpu;

use super::Views;
use crate::gpu_views;

impl Views {
    /// Has to be called before each picture. Returns whether a view that the app draws itself is
    /// shown, so that the screen has to be drawn.
    pub fn update_renderers(&mut self, gpu: &vitakit_gxm::Gpu) -> anyhow::Result<bool> {
        let shown_views: Vec<nsh_core::NodeId> = self
            .renderers
            .keys()
            .filter(|id| self.is_shown(**id))
            .copied()
            .collect();

        for view in &shown_views {
            if let Some(renderer) = self.renderers.get_mut(view) {
                renderer.update(gpu)?;
            }
        }

        Ok(!shown_views.is_empty())
    }

    /// Replaces the renderer that the view had before.
    pub(super) fn set_renderer(
        &mut self,
        view: nsh_core::NodeId,
        source: Option<&gpu::GpuSource>,
        gpu: &vitakit_gxm::Gpu,
    ) -> anyhow::Result<()> {
        self.free_renderer(view, gpu)?;

        if let Some(source) = source {
            let renderer = gpu_views::create_renderer(source)
                .context("nsh-platform-vita needs its own renderers, not those of nsh-gpu")?
                .context("the app could not create a renderer")?;
            self.renderers.insert(view, renderer);
        }

        Ok(())
    }

    pub(super) fn free_renderer(
        &mut self,
        view: nsh_core::NodeId,
        gpu: &vitakit_gxm::Gpu,
    ) -> anyhow::Result<()> {
        match self.renderers.remove(&view) {
            Some(renderer) => renderer.free(gpu),
            None => Ok(()),
        }
    }
}
