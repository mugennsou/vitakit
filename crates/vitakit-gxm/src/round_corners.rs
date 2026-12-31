//! Turns a rectangle with round corners into pieces with four corners.
//!
//! The GPU only draws straight lines, so many short ones stand in for each arc. A pixel is
//! either filled or not, which makes slanted lines look like stairs. To hide that, a band of
//! one pixel around the shape fades out from the color to nothing.

use std::f32::consts;

use crate::{Rectangle, picture::Vertex, rectangle};

/// A point on the edge of the shape, and the two sides of the band there.
struct EdgePoint {
    /// Half a pixel inside of the edge, where the band has the full color.
    inner: [f32; 2],
    /// Half a pixel outside of the edge, where nothing is left of the color.
    outer: [f32; 2],
}

/// Lists the corners of the pieces, four for each.
pub fn create_vertices(rectangle: &Rectangle) -> Vec<Vertex> {
    let edge = find_edge(rectangle);

    let mut vertices = fill_inside(&edge, rectangle.color);
    vertices.extend(draw_band(&edge, rectangle.color));

    vertices
}

/// Follows the edge clockwise, from the lower end of the top left corner.
fn find_edge(rectangle: &Rectangle) -> Vec<EdgePoint> {
    let left = rectangle.x;
    let top = rectangle.y;
    let right = left + rectangle.width;
    let bottom = top + rectangle.height;
    let [top_left, top_right, bottom_right, bottom_left] = rectangle.corner_radii;

    // The angles are in quarters of a turn, clockwise from the direction to the right.
    let mut edge = Vec::new();
    edge.extend(find_corner([left, top], [-1.0, -1.0], top_left, 2.0));
    edge.extend(find_corner([right, top], [1.0, -1.0], top_right, 3.0));
    edge.extend(find_corner([right, bottom], [1.0, 1.0], bottom_right, 0.0));
    edge.extend(find_corner([left, bottom], [-1.0, 1.0], bottom_left, 1.0));

    edge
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

/// Cuts the shape into pieces that all start at the first point and spread out like a fan.
fn fill_inside(edge: &[EdgePoint], color: [u8; 4]) -> Vec<Vertex> {
    let mut vertices = Vec::new();
    for index in (1..edge.len() - 1).step_by(2) {
        // If no point is left for the last piece, it ends at the first one and is a triangle.
        let last = (index + 2) % edge.len();

        vertices.extend([
            rectangle::colored(edge[0].inner, color),
            rectangle::colored(edge[index].inner, color),
            rectangle::colored(edge[index + 1].inner, color),
            rectangle::colored(edge[last].inner, color),
        ]);
    }

    vertices
}

/// One piece between each point of the edge and the next. The GPU mixes the colors in between.
fn draw_band(edge: &[EdgePoint], color: [u8; 4]) -> Vec<Vertex> {
    let [red, green, blue, _] = color;
    let transparent = [red, green, blue, 0];

    let mut vertices = Vec::new();
    for (index, point) in edge.iter().enumerate() {
        let next = &edge[(index + 1) % edge.len()];

        vertices.extend([
            rectangle::colored(point.outer, transparent),
            rectangle::colored(next.outer, transparent),
            rectangle::colored(next.inner, color),
            rectangle::colored(point.inner, color),
        ]);
    }

    vertices
}
