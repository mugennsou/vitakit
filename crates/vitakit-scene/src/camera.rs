//! Looks at a scene from one place.

use std::f32::consts;

use glam::{Mat4, Vec2, Vec3, camera::rh};
use vitakit_gxm::{Model, Paint, PlacedModel, SCREEN_HEIGHT, SCREEN_WIDTH, Vertex};

/// Nothing nearer to the camera than this is visible.
const NEAREST: f32 = 0.1;
/// Nothing farther away from the camera than this is visible.
const FARTHEST: f32 = 100.0;

/// How far a direction between two sides reaches to each of them.
const DIAGONAL: f32 = consts::FRAC_1_SQRT_2;

/// The directions from the middle of a light to its edge, which has eight corners. The first one is
/// there again at the end, to close the circle.
const LIGHT_EDGE: [[f32; 2]; 9] = [
    [1.0, 0.0],
    [DIAGONAL, DIAGONAL],
    [0.0, 1.0],
    [-DIAGONAL, DIAGONAL],
    [-1.0, 0.0],
    [-DIAGONAL, -DIAGONAL],
    [0.0, -1.0],
    [DIAGONAL, -DIAGONAL],
    [1.0, 0.0],
];

/// What an app decides about a camera.
pub struct CameraOptions {
    pub position: Vec3,
    /// The place in the scene that the camera looks at.
    pub target: Vec3,
    /// Where the target is on the screen, in pixels from the top left corner.
    pub target_on_screen: Vec2,
    /// How much fits between the top and the bottom of the screen, as an angle in degrees. Things
    /// look larger with a smaller angle.
    pub view_angle: f32,
}

/// A camera that stays where it is.
pub struct Camera {
    /// Turns places in the scene into places on the screen, as the GPU counts them.
    matrix: Mat4,
    /// The direction in the scene that is to the right on the screen.
    right: Vec3,
    /// The direction in the scene that is up on the screen.
    up: Vec3,
}

impl Camera {
    pub fn new(options: &CameraOptions) -> Self {
        let view = rh::view::look_at_mat4(options.position, options.target, Vec3::Y);
        let perspective = rh::proj::opengl::perspective(
            options.view_angle.to_radians(),
            SCREEN_WIDTH as f32 / SCREEN_HEIGHT as f32,
            NEAREST,
            FARTHEST,
        );
        // Without this, the target is in the middle of the screen.
        let target = pixels_to_gpu(options.target_on_screen);
        let shift = Mat4::from_translation(target.extend(0.0));

        Self {
            matrix: shift * perspective * view,
            right: view.row(0).truncate(),
            up: view.row(1).truncate(),
        }
    }

    /// For [`vitakit_gxm::Scene::lights_matrix`].
    pub fn matrix(&self) -> vitakit_gxm::Matrix {
        self.matrix.to_cols_array()
    }

    /// Puts a model in the scene. `place` makes it larger, turns it and moves it.
    pub fn place<'a>(&self, model: &'a Model, paint: Paint<'a>, place: Mat4) -> PlacedModel<'a> {
        PlacedModel {
            model,
            paint,
            matrix: (self.matrix * place).to_cols_array(),
        }
    }

    /// A round light, which gets weaker towards its edge. It looks the same from all sides. The
    /// corners are for [`vitakit_gxm::Scene::lights`].
    pub fn create_light(&self, position: Vec3, radius: f32, color: [u8; 4]) -> [Vertex; 16] {
        let [red, green, blue, _] = color;
        let create_corner = |position: Vec3, color| Vertex {
            position: position.to_array(),
            color,
            texture_place: [0.0; 2],
        };
        let middle = create_corner(position, color);
        let edge = LIGHT_EDGE.map(|[right, up]| {
            let direction = self.right * right + self.up * up;

            create_corner(position + direction * radius, [red, green, blue, 0])
        });

        // Each piece with four corners is a quarter of the circle.
        let mut corners = [middle; 16];
        for (quarter, piece) in corners.chunks_mut(4).enumerate() {
            piece[1..].copy_from_slice(&edge[2 * quarter..2 * quarter + 3]);
        }

        corners
    }

    /// Finds where a place in the scene is on the screen, in pixels from the top left corner.
    pub fn find_on_screen(&self, place: Vec3) -> Vec2 {
        gpu_to_pixels(self.matrix.project_point3(place).truncate())
    }
}

/// The GPU counts from -1 to 1 and upwards, in both directions from the center of the screen.
fn pixels_to_gpu(place: Vec2) -> Vec2 {
    Vec2::new(
        2.0 * place.x / SCREEN_WIDTH as f32 - 1.0,
        1.0 - 2.0 * place.y / SCREEN_HEIGHT as f32,
    )
}

fn gpu_to_pixels(place: Vec2) -> Vec2 {
    Vec2::new(
        (place.x + 1.0) / 2.0 * SCREEN_WIDTH as f32,
        (1.0 - place.y) / 2.0 * SCREEN_HEIGHT as f32,
    )
}
