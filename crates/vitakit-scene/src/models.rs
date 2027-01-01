//! Creates simple models. Each is 1 wide, 1 high and 1 deep, so that the numbers by which an app
//! makes one larger are its size.

use vitakit_gxm::{Model, Vertex};

const WHITE: [u8; 4] = [255; 4];

/// The sides of a block in the order back, right, front, left. Each goes from one corner on the
/// ground to the next.
const BLOCK_CORNERS: [[f32; 2]; 5] = [
    [-0.5, -0.5],
    [0.5, -0.5],
    [0.5, 0.5],
    [-0.5, 0.5],
    [-0.5, -0.5],
];

/// How bright the sides of a block are, in the same order. As nothing else shines on them, this
/// shows where one ends.
const BLOCK_BRIGHTNESS: [f32; 4] = [0.5, 0.7, 1.0, 0.7];

/// Creates a flat rectangle that lies on the ground, with its middle at 0. The upper side of its
/// texture is at the back.
pub fn create_plate() -> anyhow::Result<Model> {
    let create_corner = |x: f32, z: f32| Vertex {
        position: [x - 0.5, 0.0, z - 0.5],
        color: WHITE,
        texture_place: [x, z],
    };
    let corners = [
        create_corner(0.0, 0.0),
        create_corner(0.0, 1.0),
        create_corner(1.0, 1.0),
        create_corner(1.0, 0.0),
    ];

    Model::new(&corners, &[0, 1, 2, 0, 2, 3])
}

/// Creates the four sides of a block that stands on the ground. A plate fits on top of it.
pub fn create_block_sides(color: [u8; 3]) -> anyhow::Result<Model> {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for (side, brightness) in BLOCK_BRIGHTNESS.into_iter().enumerate() {
        let [red, green, blue] = color.map(|part| (f32::from(part) * brightness) as u8);
        let first_corner = vertices.len() as u16;

        for [x, z] in [BLOCK_CORNERS[side], BLOCK_CORNERS[side + 1]] {
            for y in [0.0, 1.0] {
                vertices.push(Vertex {
                    position: [x, y, z],
                    color: [red, green, blue, 255],
                    texture_place: [0.0; 2],
                });
            }
        }
        indices.extend([0, 1, 2, 1, 2, 3].map(|corner| first_corner + corner));
    }

    Model::new(&vertices, &indices)
}
