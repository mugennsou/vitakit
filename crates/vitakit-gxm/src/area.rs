//! An area of the screen that shapes are shown in. What is outside of it is cut off.

use crate::{SCREEN_HEIGHT, SCREEN_WIDTH, triangles::CORNERS_PER_PIECE, triangles::Vertex};

/// In pixels, from the top left corner of the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Area {
    pub const SCREEN: Self = Self {
        x: 0.0,
        y: 0.0,
        width: SCREEN_WIDTH as f32,
        height: SCREEN_HEIGHT as f32,
    };

    pub fn right(&self) -> f32 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.height
    }

    /// What two areas have in common. Its size is 0 if that is nothing.
    pub fn overlap(&self, other: &Self) -> Self {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);

        Self {
            x,
            y,
            width: (self.right().min(other.right()) - x).max(0.0),
            height: (self.bottom().min(other.bottom()) - y).max(0.0),
        }
    }

    fn contains(&self, [x, y, _]: [f32; 3]) -> bool {
        x >= self.x && x <= self.right() && y >= self.y && y <= self.bottom()
    }

    /// Cuts off what is outside of the area. Takes the corners of pieces, four for each, and
    /// returns them in the same way.
    pub fn cut(&self, vertices: &[Vertex]) -> Vec<Vertex> {
        let mut pieces = Vec::new();
        for piece in vertices.chunks(CORNERS_PER_PIECE) {
            // That is so for nearly all pieces, and cutting takes the Vita much longer.
            if piece.iter().all(|corner| self.contains(corner.position)) {
                pieces.extend(piece);
                continue;
            }

            let mut corners = piece.to_vec();
            corners = cut_side(corners, |[x, _, _]| x - self.x);
            corners = cut_side(corners, |[x, _, _]| self.right() - x);
            corners = cut_side(corners, |[_, y, _]| y - self.y);
            corners = cut_side(corners, |[_, y, _]| self.bottom() - y);

            pieces.extend(split_into_pieces(&corners));
        }

        pieces
    }
}

/// Cuts a shape along a line. `find_distance` says how far a position is from the line, and is
/// negative on the side that is cut off.
fn cut_side(corners: Vec<Vertex>, find_distance: impl Fn([f32; 3]) -> f32) -> Vec<Vertex> {
    let mut kept = Vec::new();
    for (index, corner) in corners.iter().enumerate() {
        let next = &corners[(index + 1) % corners.len()];
        let distance = find_distance(corner.position);
        let next_distance = find_distance(next.position);

        if distance >= 0.0 {
            kept.push(*corner);
        }

        // The line crosses the side between the two corners, so there is a new corner.
        if (distance >= 0.0) != (next_distance >= 0.0) {
            kept.push(corner.mix(next, distance / (distance - next_distance)));
        }
    }

    kept
}

/// Cuts a shape with any number of corners into pieces with four. They all start at the first
/// corner and spread out like a fan.
pub fn split_into_pieces(corners: &[Vertex]) -> Vec<Vertex> {
    let mut pieces = Vec::new();
    for index in (1..corners.len().saturating_sub(1)).step_by(2) {
        // If no corner is left for the last piece, it ends at the first one and is a triangle.
        let last = (index + 2) % corners.len();

        pieces.extend([
            corners[0],
            corners[index],
            corners[index + 1],
            corners[last],
        ]);
    }

    pieces
}
