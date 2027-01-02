//! Lets an app draw a view itself, such as with a three-dimensional scene.
//!
//! NSH has the view `gpu_view` for that, but the crate `nsh-gpu`, which draws it on other platforms,
//! does not support the GPU of the Vita. So this has the same names, but draws with `vitakit-gxm`.

use nsh_core::{element, gpu};

/// Creates what draws a view. NSH passes it on without knowing what it is.
type Create = Box<dyn Fn() -> anyhow::Result<Box<dyn GpuRenderer>> + Send + Sync>;

/// Draws one view. The children of the view are in front of that.
///
/// While the view is shown, the screen is drawn for each of its refreshes, which needs more battery.
/// On a page that is covered by another one, the view is not drawn, and the renderer waits.
///
/// The functions run outside of NSH, so they cannot use signals. What the app and the renderer share
/// can be in an atomic number or a `Mutex`.
pub trait GpuRenderer: 'static {
    /// Called before each picture, up to 60 times a second. Things can move here, and textures and
    /// models can be added and given back.
    fn update(&mut self, gpu: &vitakit_gxm::Gpu) -> anyhow::Result<()>;

    /// Returns what to draw, from back to front. `area` is where the view is on the screen. Shapes
    /// are cut off there, but a [`Scene`](vitakit_gxm::Scene) always fills the whole screen, and
    /// there can only be one on the screen at a time. What is drawn does not fade with the opacity
    /// of the view.
    fn draw(&self, area: vitakit_gxm::Area) -> Vec<vitakit_gxm::Shape<'_>>;

    /// Called when the view is gone. Gives back the memory of all textures and models.
    fn free(self: Box<Self>, gpu: &vitakit_gxm::Gpu) -> anyhow::Result<()>;
}

/// Gives a view its renderer.
pub trait GpuViewExt {
    /// Lets the renderer draw the view that `create` returns. It is called each time the view
    /// appears. An error ends the app.
    ///
    /// ```ignore
    /// gpu_view().absolute().inset(px(0.0)).renderer(Field::create)
    /// ```
    fn renderer<Renderer: GpuRenderer>(
        self,
        create: impl Fn() -> anyhow::Result<Renderer> + Send + Sync + 'static,
    ) -> Self;
}

impl GpuViewExt for element::GpuView {
    fn renderer<Renderer: GpuRenderer>(
        self,
        create: impl Fn() -> anyhow::Result<Renderer> + Send + Sync + 'static,
    ) -> Self {
        let create: Create = Box::new(move || Ok(Box::new(create()?)));

        self.source(gpu::GpuSource::new(create))
    }
}

/// Returns `None` if the source does not come from [`GpuViewExt::renderer`].
pub fn create_renderer(source: &gpu::GpuSource) -> Option<anyhow::Result<Box<dyn GpuRenderer>>> {
    let create = source.downcast_ref::<Create>()?;

    Some(create())
}
