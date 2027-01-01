//! Finds the view that an arrow button leads to. A direction is 1 or -1 along one axis, and 0 along
//! the other.

use crate::views::Place;

/// A view that is not straight ahead counts as farther away, by this many times the distance
/// to the side.
const SIDEWAYS_FACTOR: f32 = 3.0;

/// Small, so that it only decides between views that are equally far otherwise.
const CENTER_FACTOR: f32 = 0.01;

/// Views next to each other may share their edge, or overlap a little because of rounding. That does
/// not put one straight ahead of the other. In pixels.
const SHARED_EDGE: f32 = 1.0;

/// How far it is to a view. Any view that is straight ahead counts as closer than one that is not.
/// Of those straight ahead, the ones in the same list come first, even if the user has to scroll
/// there. So the focus does not leave a list before its end.
#[derive(Clone, Copy, PartialEq, PartialOrd)]
struct Distance {
    is_to_the_side: bool,
    leaves_list: bool,
    length: f32,
}

/// The view that is closest to another one in a direction.
pub fn find_closest<'a>(
    from: &Place,
    places: &'a [Place],
    direction_x: f32,
    direction_y: f32,
) -> Option<&'a Place> {
    let mut closest = None;
    let mut closest_distance = None;
    for place in places {
        // What is hidden in another view that scrolls may seem close, but the user cannot see it.
        let can_scroll_there = place.scroll_view.is_some() && place.scroll_view == from.scroll_view;
        if !place.is_visible() && !can_scroll_there {
            continue;
        }

        // In the same view that scrolls, the rest of a view that is cut off appears on the way there.
        // From elsewhere, only what the user sees of it counts.
        let target = match can_scroll_there {
            true => place.clone(),
            false => place.visible_part(),
        };
        if let Some(distance) = find_distance(from, &target, direction_x, direction_y)
            && closest_distance.is_none_or(|closest| distance < closest)
        {
            closest = Some(place);
            closest_distance = Some(distance);
        }
    }

    closest
}

/// How far it is from one view to another in a direction. None if the other view is not in that
/// direction, or so far away that the user would miss what is in between.
fn find_distance(from: &Place, to: &Place, direction_x: f32, direction_y: f32) -> Option<Distance> {
    let x = to.center_x() - from.center_x();
    let y = to.center_y() - from.center_y();

    // The center of the other view has to be past the edge of this one.
    let ahead = x * direction_x + y * direction_y;
    let edge = (from.width * direction_x + from.height * direction_y).abs() / 2.0;
    let screen = match direction_x == 0.0 {
        true => vitakit_gxm::SCREEN_HEIGHT as f32,
        false => vitakit_gxm::SCREEN_WIDTH as f32,
    };
    if ahead <= edge || ahead > screen {
        return None;
    }

    // The free space between the views to the side. There is none if one is straight ahead of
    // the other, even if one is much wider.
    let space_x = x.abs() - (from.width + to.width) / 2.0;
    let space_y = y.abs() - (from.height + to.height) / 2.0;
    let space = match direction_x == 0.0 {
        true => space_x,
        false => space_y,
    };

    // Of two views that are equally far, the one whose center is closer wins.
    let center_offset = (x * direction_y).abs() + (y * direction_x).abs();

    let is_to_the_side = space > -SHARED_EDGE;

    Some(Distance {
        is_to_the_side,
        leaves_list: !is_to_the_side && from.is_in_list_without(to),
        length: ahead + space.max(0.0) * SIDEWAYS_FACTOR + center_offset * CENTER_FACTOR,
    })
}
