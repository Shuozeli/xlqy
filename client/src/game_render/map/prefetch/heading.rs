//! Which way the view moves, to load the map ahead of it.

use bevy::prelude::Vec2;

/// The point is dragged behind the camera at this distance.
const LEASH: f32 = 192.0;
/// A camera that is further away did not walk there.
const JUMP: f32 = 1_024.0;

#[derive(Default)]
pub(crate) struct Heading {
    map: String,
    behind: Vec2,
}

impl Heading {
    /// The direction of the last steps up to the length 1; it stays while the
    /// player stands and is zero after a change of place.
    pub(crate) fn follow(&mut self, map: &str, camera: Vec2) -> Vec2 {
        if self.map != map || self.behind.distance(camera) > JUMP {
            *self = Self {
                map: map.to_owned(),
                behind: camera,
            };
        }
        let way = (camera - self.behind).clamp_length_max(LEASH);
        self.behind = camera - way;
        way / LEASH
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The heading after each of `steps` of 96 pixels.
    fn walk(heading: &mut Heading, from: Vec2, step: Vec2, steps: usize) -> Vec2 {
        let places = (0..=steps).map(|count| from + step * 96.0 * count as f32);
        places
            .map(|camera| heading.follow("a", camera))
            .last()
            .unwrap()
    }

    #[test]
    fn a_walk_has_its_direction_and_keeps_it_when_the_player_stands() {
        // Arrange
        let mut heading = Heading::default();
        let diagonal = Vec2::new(1.0, 1.0).normalize();
        heading.follow("a", Vec2::splat(5_000.0));

        // Act
        let walked = walk(&mut heading, Vec2::splat(5_000.0), diagonal, 6);
        let standing = heading.follow("a", Vec2::splat(5_000.0) + diagonal * 576.0);

        // Assert
        assert!(walked.distance(diagonal) < 0.01, "{walked}");
        assert!(standing.distance(diagonal) < 0.01, "{standing}");
    }

    #[test]
    fn it_turns_round_within_a_few_steps() {
        // Arrange
        let mut heading = Heading::default();
        let east = walk(&mut heading, Vec2::ZERO, Vec2::X, 6);

        // Act
        let west = walk(&mut heading, Vec2::new(576.0, 0.0), Vec2::NEG_X, 4);

        // Assert
        assert_eq!((east.x, west.x), (1.0, -1.0));
    }

    #[test]
    fn a_new_map_or_a_teleport_has_no_direction_yet() {
        // Arrange
        let mut heading = Heading::default();
        walk(&mut heading, Vec2::ZERO, Vec2::X, 6);

        // Act
        let teleported = heading.follow("a", Vec2::splat(9_000.0));
        walk(&mut heading, Vec2::splat(9_000.0), Vec2::X, 6);
        let entered = heading.follow("b", Vec2::splat(9_600.0));

        // Assert
        assert_eq!((teleported, entered), (Vec2::ZERO, Vec2::ZERO));
    }
}
