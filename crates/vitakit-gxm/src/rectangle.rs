//! Rectangles, their borders and their shadows, turned into pieces with four corners.
//!
//! The GPU only draws straight lines, so many short ones stand in for the arc of a round corner.
//! A pixel is either filled or not, which makes slanted lines look like stairs. To hide that, a
//! band of one pixel around the shape fades out from the color to nothing.

use std::f32::consts;

use crate::{area, triangles::Vertex};

/// In pixels, from the top left corner of the screen.
#[derive(Clone, Copy, Debug, Default)]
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

/// A line along the edge of a rectangle, on its inside.
#[derive(Clone, Copy, Debug)]
pub struct Border {
    /// Has the color of the line.
    pub rectangle: Rectangle,
    /// In pixels.
    pub thickness: f32,
}

/// The shadow of a rectangle. It is strong inside and gets weaker across the edge.
#[derive(Clone, Copy, Debug)]
pub struct Shadow {
    /// Has the color of the shadow.
    pub rectangle: Rectangle,
    /// How far the shadow reaches out of the rectangle, in pixels.
    pub blur: f32,
}

/// How far the lines that make a round corner can be away from the real arc, in pixels.
const CORNER_TOLERANCE: f32 = 0.0625;

/// How many rings make the soft edge of a shadow at most.
const MAX_SHADOW_RINGS: f32 = 8.0;

/// A point on the edge of a rectangle. It can move outwards and inwards, see [`Self::move_by`].
struct EdgePoint {
    /// The center of the arc that the point is on. A sharp corner is an arc with a radius of 0.
    center: [f32; 2],
    radius: f32,
    /// From the center to the point, for a radius of 1.
    direction: [f32; 2],
    /// From the center to where the corner would be if it was sharp, for a radius of 1.
    corner_direction: [f32; 2],
}

/// How far from the edge one side of a ring is, and its color. Outside of the edge, the distance
/// is above 0.
#[derive(Clone, Copy)]
struct RingSide {
    distance: f32,
    color: [u8; 4],
}

impl Rectangle {
    /// Lists the corners of the pieces, four for each.
    pub fn create_vertices(&self) -> Vec<Vertex> {
        if self.corner_radii == [0.0; 4] {
            return self.create_sharp_vertices().to_vec();
        }

        let edge = self.find_edge(CORNER_TOLERANCE);
        let outside = RingSide::new(0.5, self.color, 0.0);
        let inside = RingSide::new(-0.5, self.color, 1.0);

        let mut vertices = fill(&edge, inside);
        vertices.extend(draw_ring(&edge, outside, inside));

        vertices
    }

    /// Ends exactly at the edge, without the band that fades out. Round corners look a bit like
    /// stairs then.
    pub fn create_vertices_without_band(&self) -> Vec<Vertex> {
        if self.corner_radii == [0.0; 4] {
            return self.create_sharp_vertices().to_vec();
        }

        fill(
            &self.find_edge(CORNER_TOLERANCE),
            RingSide::new(0.0, self.color, 1.0),
        )
    }

    fn create_sharp_vertices(&self) -> [Vertex; 4] {
        let right = self.x + self.width;
        let bottom = self.y + self.height;

        // Clockwise from the top left.
        [
            colored([self.x, self.y], self.color),
            colored([right, self.y], self.color),
            colored([right, bottom], self.color),
            colored([self.x, bottom], self.color),
        ]
    }

    /// Follows the edge clockwise, from the lower end of the top left corner.
    fn find_edge(&self, tolerance: f32) -> Vec<EdgePoint> {
        let left = self.x;
        let top = self.y;
        let right = left + self.width;
        let bottom = top + self.height;
        let [top_left, top_right, bottom_right, bottom_left] = self.corner_radii;

        // The angles are in quarters of a turn, clockwise from the direction to the right.
        let mut edge = Vec::new();
        edge.extend(find_corner(
            [left, top],
            [-1.0, -1.0],
            top_left,
            2.0,
            tolerance,
        ));
        edge.extend(find_corner(
            [right, top],
            [1.0, -1.0],
            top_right,
            3.0,
            tolerance,
        ));
        edge.extend(find_corner(
            [right, bottom],
            [1.0, 1.0],
            bottom_right,
            0.0,
            tolerance,
        ));
        edge.extend(find_corner(
            [left, bottom],
            [-1.0, 1.0],
            bottom_left,
            1.0,
            tolerance,
        ));

        edge
    }
}

impl Border {
    /// Lists the corners of the pieces, four for each.
    pub fn create_vertices(&self) -> Vec<Vertex> {
        let edge = self.rectangle.find_edge(CORNER_TOLERANCE);
        let color = self.rectangle.color;
        let max_thickness = self.rectangle.width.min(self.rectangle.height) / 2.0;
        let thickness = self.thickness.min(max_thickness);

        // The line itself, between two bands that fade out.
        let sides = [
            RingSide::new(0.5, color, 0.0),
            RingSide::new(-0.5, color, 1.0),
            RingSide::new(-thickness + 0.5, color, 1.0),
            RingSide::new(-thickness - 0.5, color, 0.0),
        ];

        draw_rings(&edge, &sides)
    }
}

impl Shadow {
    /// Lists the corners of the pieces, four for each.
    pub fn create_vertices(&self) -> Vec<Vertex> {
        if self.blur <= 0.0 {
            return self.rectangle.create_vertices();
        }

        // A shadow has no sharp corners, even if the rectangle does.
        let max_reach = self.rectangle.width.min(self.rectangle.height) / 2.0;
        let corner_radii = self
            .rectangle
            .corner_radii
            .map(|radius| radius.max(self.blur).min(max_reach));
        let soft_rectangle = Rectangle {
            corner_radii,
            ..self.rectangle
        };
        // The more the shadow is blurred, the fewer lines are needed for its corners.
        let edge = soft_rectangle.find_edge(CORNER_TOLERANCE.max(self.blur / 64.0));

        // From the outside to the inside. In the middle of a small rectangle, the shadow never gets
        // to its full strength.
        let inner_reach = self.blur.min(max_reach);
        // Few rings are enough for a small shadow, and a large one needs more to look smooth.
        let ring_count = (self.blur / 2.0).ceil().clamp(2.0, MAX_SHADOW_RINGS) as usize;
        let sides: Vec<RingSide> = (0..=ring_count)
            .map(|index| {
                let part = index as f32 / ring_count as f32;
                let distance = self.blur - part * (self.blur + inner_reach);
                let depth = (self.blur - distance) / (self.blur * 2.0);

                // Starts and ends slowly, so that no edge is seen.
                let strength = depth * depth * (3.0 - 2.0 * depth);

                RingSide::new(distance, self.rectangle.color, strength)
            })
            .collect();

        let mut vertices = draw_rings(&edge, &sides);
        vertices.extend(fill(&edge, sides[ring_count]));

        vertices
    }
}

impl EdgePoint {
    /// The place of the point after the whole edge has moved outwards by a distance, or inwards if
    /// it is below 0. Arcs get larger or smaller then, and keep their center.
    fn move_by(&self, distance: f32) -> [f32; 2] {
        let new_radius = self.radius + distance;

        // No arc is left inside of the center, only a sharp corner.
        let direction = match new_radius >= 0.0 {
            true => self.direction,
            false => self.corner_direction,
        };

        move_point(self.center, direction, new_radius)
    }
}

impl RingSide {
    /// `strength` is how much of the color there is, from 0 to 1.
    fn new(distance: f32, [red, green, blue, alpha]: [u8; 4], strength: f32) -> Self {
        let weaker_alpha = (f32::from(alpha) * strength).round() as u8;

        Self {
            distance,
            color: [red, green, blue, weaker_alpha],
        }
    }
}

/// Fills everything inside of the edge.
fn fill(edge: &[EdgePoint], side: RingSide) -> Vec<Vertex> {
    let corners: Vec<Vertex> = edge
        .iter()
        .map(|point| colored(point.move_by(side.distance), side.color))
        .collect();

    area::split_into_pieces(&corners)
}

/// Draws a ring between each side and the next.
fn draw_rings(edge: &[EdgePoint], sides: &[RingSide]) -> Vec<Vertex> {
    let rings = sides.windows(2);

    rings
        .flat_map(|ring| draw_ring(edge, ring[0], ring[1]))
        .collect()
}

/// One piece between each point of the edge and the next. The GPU mixes the colors in between.
fn draw_ring(edge: &[EdgePoint], outer: RingSide, inner: RingSide) -> Vec<Vertex> {
    let mut vertices = Vec::new();
    for (index, point) in edge.iter().enumerate() {
        let next = &edge[(index + 1) % edge.len()];

        vertices.extend([
            colored(point.move_by(outer.distance), outer.color),
            colored(next.move_by(outer.distance), outer.color),
            colored(next.move_by(inner.distance), inner.color),
            colored(point.move_by(inner.distance), inner.color),
        ]);
    }

    vertices
}

/// The points of one corner. `corner_direction` is the direction away from the rectangle, and the
/// arc goes on for a quarter of a turn from `first_quarter`.
fn find_corner(
    corner: [f32; 2],
    corner_direction: [f32; 2],
    radius: f32,
    first_quarter: f32,
    tolerance: f32,
) -> Vec<EdgePoint> {
    if radius <= 0.0 {
        return vec![EdgePoint {
            center: corner,
            radius: 0.0,
            direction: corner_direction,
            corner_direction,
        }];
    }

    let center = move_point(corner, corner_direction, -radius);
    let line_count = ((radius / tolerance).sqrt() / 2.0).ceil().max(3.0) as usize;

    (0..=line_count)
        .map(|index| {
            let quarters = first_quarter + index as f32 / line_count as f32;
            let (y, x) = (quarters * consts::FRAC_PI_2).sin_cos();

            EdgePoint {
                center,
                radius,
                direction: [x, y],
                corner_direction,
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
