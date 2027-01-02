//! The scene: blocks that turn on the ground, a pane of glass in front of them, and lights that rise.

use std::{f32::consts, sync::atomic, time};

use vitakit_gxm::{
    Area, Gpu, Model, Paint, PixelKind, PlacedModel, Scene, Shape, Texture, TexturePart,
};
use vitakit_scene::{
    Camera, CameraOptions,
    glam::{Mat4, Vec2, Vec3},
};

const GROUND_COLOR: [u8; 4] = [60, 80, 110, 255];
const BLOCK_COLOR: [u8; 3] = [255, 160, 60];
const BLOCK_TOP_COLOR: [u8; 4] = [255, 200, 120, 255];
const GLASS_COLOR: [u8; 4] = [120, 200, 255, 90];
const LIGHT_COLOR: [u8; 3] = [255, 240, 180];

/// The places of the blocks on the ground. The nearest one covers a part of those behind it.
const BLOCK_PLACES: [Vec3; 3] = [
    Vec3::new(-0.8, 0.0, -1.2),
    Vec3::new(0.9, 0.0, -0.8),
    Vec3::new(0.0, 0.0, 0.4),
];

const LIGHT_COUNT: usize = 20;

/// Renderers run outside of NSH and cannot use its signals, so the interface changes this.
pub static IS_TURNING: atomic::AtomicBool = atomic::AtomicBool::new(true);

/// Counts the frames since the interface has last set it to 0.
pub static FRAME_COUNT: atomic::AtomicU32 = atomic::AtomicU32::new(0);

pub struct TurningBlocks {
    camera: Camera,
    /// A flat rectangle. It is the ground, the top of each block, and the glass.
    plate: Model,
    block_sides: Model,
    /// One white pixel, which lets a plate have any color.
    white: Texture,

    /// How long the blocks have turned, in seconds.
    turning_time: f32,
    last_update: time::Instant,
}

impl TurningBlocks {
    pub fn create() -> anyhow::Result<Self> {
        Ok(Self {
            camera: Camera::new(&CameraOptions {
                position: Vec3::new(0.0, 3.0, 6.0),
                target: Vec3::new(0.0, 0.5, 0.0),
                target_on_screen: Vec2::new(560.0, 290.0),
                view_angle: 40.0,
            }),
            plate: vitakit_scene::create_plate()?,
            block_sides: vitakit_scene::create_block_sides(BLOCK_COLOR)?,
            white: create_white_texture()?,

            turning_time: 0.0,
            last_update: time::Instant::now(),
        })
    }

    fn place_plate(&self, color: [u8; 4], place: Mat4) -> PlacedModel<'_> {
        let paint = Paint::Texture(&self.white, color);

        self.camera.place(&self.plate, paint, place)
    }

    /// A block is its four sides and a plate on top.
    fn place_block(&self, position: Vec3) -> [PlacedModel<'_>; 2] {
        let place = Mat4::from_translation(position) * Mat4::from_rotation_y(self.turning_time);
        let top = place * Mat4::from_translation(Vec3::Y);

        [
            self.camera
                .place(&self.block_sides, Paint::VertexColors, place),
            self.place_plate(BLOCK_TOP_COLOR, top),
        ]
    }

    /// A plate that stands upright between the camera and the blocks.
    fn place_glass(&self) -> PlacedModel<'_> {
        let position = Mat4::from_translation(Vec3::new(0.9, 0.75, 1.5));
        let upright = Mat4::from_rotation_x(consts::FRAC_PI_2);
        let size = Mat4::from_scale(Vec3::new(1.5, 1.0, 1.5));

        // Read from the right: the size comes first.
        self.place_plate(GLASS_COLOR, position * upright * size)
    }

    /// Each light rises in a spiral. It gets weaker on the way, so that it does not disappear
    /// suddenly before it starts again at the bottom.
    fn create_lights(&self) -> Vec<vitakit_gxm::Vertex> {
        let mut corners = Vec::new();
        for number in 0..LIGHT_COUNT {
            let first_progress = number as f32 / LIGHT_COUNT as f32;
            let progress = (first_progress + self.turning_time / 8.0).fract();

            let turn = Mat4::from_rotation_y(number as f32 + progress * 2.0);
            let position = turn.transform_point3(Vec3::new(2.2, progress * 2.5, 0.0));

            let [red, green, blue] = LIGHT_COLOR;
            let strength = ((1.0 - progress) * 255.0) as u8;
            let color = [red, green, blue, strength];

            corners.extend(self.camera.create_light(position, 0.08, color));
        }

        corners
    }
}

impl nsh_platform_vita::GpuRenderer for TurningBlocks {
    fn update(&mut self, _gpu: &Gpu) -> anyhow::Result<()> {
        let now = time::Instant::now();
        if IS_TURNING.load(atomic::Ordering::Relaxed) {
            self.turning_time += now.duration_since(self.last_update).as_secs_f32();
        }
        self.last_update = now;

        FRAME_COUNT.fetch_add(1, atomic::Ordering::Relaxed);

        Ok(())
    }

    fn draw(&self, _area: Area) -> Vec<Shape<'_>> {
        let ground_size = Mat4::from_scale(Vec3::new(5.0, 1.0, 5.0));

        let mut models = vec![self.place_plate(GROUND_COLOR, ground_size)];
        models.extend(
            BLOCK_PLACES
                .into_iter()
                .flat_map(|place| self.place_block(place)),
        );
        // It is half transparent, so it has to come after everything behind it.
        models.push(self.place_glass());

        vec![Shape::Scene(Scene {
            models,
            lights: self.create_lights(),
            lights_matrix: self.camera.matrix(),
        })]
    }

    fn free(self: Box<Self>, gpu: &Gpu) -> anyhow::Result<()> {
        gpu.free_model(self.plate)?;
        gpu.free_model(self.block_sides)?;

        gpu.free_texture(self.white)
    }
}

fn create_white_texture() -> anyhow::Result<Texture> {
    let whole = TexturePart {
        x: 0,
        y: 0,
        width: 1,
        height: 1,
    };

    let mut texture = Texture::new(PixelKind::Color, 1, 1)?;
    texture.write(whole, &[255; 4]);

    Ok(texture)
}
