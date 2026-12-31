//! A rectangle in one color, turned into pieces with four corners.
//!
//! The GPU only draws straight lines, so many short ones stand in for the arc of a round corner.
//! A pixel is either filled or not, which makes slanted lines look like stairs. To hide that, a
//! band of one pixel around the shape fades out from the color to nothing.

use std::f32::consts;

use crate::triangles::Vertex;

/// In pixels, from the top left corner of the screen.
#[derive(Clone, Copy, Debug)]
pub struct Rectangle {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// Red, green, blue and alpha. An alpha of 255 hides what is behind.
    pub color: [u8; 4],
    /// How round the corners are, clockwise from the top left. 0 is a sharp corner. The radii of
    /// two corners on the same side must fit into it together.
    pub corner_radii: [f32; 4],
}

/// A point on the edge of the shape, and the two sides of the band there.
struct EdgePoint {
    /// Half a pixel inside of the edge, where the band has the full color.
    inner: [f32; 2],
    /// Half a pixel outside of the edge, where nothing is left of the color.
    outer: [f32; 2],
}

impl Rectangle {
    /// Lists the corners of the pieces, four for each.
    pub fn create_vertices(&self) -> Vec<Vertex> {
        if self.corner_radii != [0.0; 4] {
            return self.create_round_vertices();
        }

        let right = self.x + self.width;
        let bottom = self.y + self.height;

        // Clockwise from the top left.
        vec![
            colored([self.x, self.y], self.color),
            colored([right, self.y], self.color),
            colored([right, bottom], self.color),
            colored([self.x, bottom], self.color),
        ]
    }

    fn create_round_vertices(&self) -> Vec<Vertex> {
        let edge = self.find_edge();

        let mut vertices = self.fill_inside(&edge);
        vertices.extend(self.draw_band(&edge));

        vertices
    }

    /// Follows the edge clockwise, from the lower end of the top left corner.
    fn find_edge(&self) -> Vec<EdgePoint> {
        let left = self.x;
        let top = self.y;
        let right = left + self.width;
        let bottom = top + self.height;
        let [top_left, top_right, bottom_right, bottom_left] = self.corner_radii;

        // The angles are in quarters of a turn, clockwise from the direction to the right.
        let mut edge = Vec::new();
        edge.extend(find_corner([left, top], [-1.0, -1.0], top_left, 2.0));
        edge.extend(find_corner([right, top], [1.0, -1.0], top_right, 3.0));
        edge.extend(find_corner([right, bottom], [1.0, 1.0], bottom_right, 0.0));
        edge.extend(find_corner([left, bottom], [-1.0, 1.0], bottom_left, 1.0));

        edge
    }

    /// Cuts the shape into pieces that all start at the first point and spread out like a fan.
    fn fill_inside(&self, edge: &[EdgePoint]) -> Vec<Vertex> {
        let mut vertices = Vec::new();
        for index in (1..edge.len() - 1).step_by(2) {
            // If no point is left for the last piece, it ends at the first one and is a triangle.
            let last = (index + 2) % edge.len();

            vertices.extend([
                colored(edge[0].inner, self.color),
                colored(edge[index].inner, self.color),
                colored(edge[index + 1].inner, self.color),
                colored(edge[last].inner, self.color),
            ]);
        }

        vertices
    }

    /// One piece between each point of the edge and the next. The GPU mixes the colors in between.
    fn draw_band(&self, edge: &[EdgePoint]) -> Vec<Vertex> {
        let [red, green, blue, _] = self.color;
        let transparent = [red, green, blue, 0];

        let mut vertices = Vec::new();
        for (index, point) in edge.iter().enumerate() {
            let next = &edge[(index + 1) % edge.len()];

            vertices.extend([
                colored(point.outer, transparent),
                colored(next.outer, transparent),
                colored(next.inner, self.color),
                colored(point.inner, self.color),
            ]);
        }

        vertices
    }
}

/// The points of one corner. `outwards` is the direction away from the rectangle, and the arc
/// goes on for a quarter of a turn from `first_quarter`.
fn find_corner(
    corner: [f32; 2],
    outwards: [f32; 2],
    radius: f32,
    first_quarter: f32,
) -> Vec<EdgePoint> {
    if radius <= 0.0 {
        return vec![EdgePoint {
            inner: move_point(corner, outwards, -0.5),
            outer: move_point(corner, outwards, 0.5),
        }];
    }

    let center = move_point(corner, outwards, -radius);
    // With this many lines, they are less than a tenth of a pixel away from the arc.
    let line_count = (radius.sqrt() * 2.0).ceil().max(3.0) as usize;

    (0..=line_count)
        .map(|index| {
            let quarters = first_quarter + index as f32 / line_count as f32;
            let (y, x) = (quarters * consts::FRAC_PI_2).sin_cos();

            EdgePoint {
                inner: move_point(center, [x, y], (radius - 0.5).max(0.0)),
                outer: move_point(center, [x, y], radius + 0.5),
            }
        })
        .collect()
}

fn move_point([x, y]: [f32; 2], direction: [f32; 2], distance: f32) -> [f32; 2] {
    [x + direction[0] * distance, y + direction[1] * distance]
}

/// A corner that has a color and no texture.
fn colored(position: [f32; 2], color: [u8; 4]) -> Vertex {
    Vertex::new(position, color, [0.0; 2])
}
