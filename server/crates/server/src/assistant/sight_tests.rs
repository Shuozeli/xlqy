use xlqy3_shared::models::PlayerState;

use super::Sight;
use crate::live_file::LiveRules;

const SHIPPED: &[u8] = include_bytes!("../../../../../data/operations/assistant.json");

fn standing_at(x: u16, y: u16) -> PlayerState {
    PlayerState {
        x,
        y,
        ..Default::default()
    }
}

#[test]
fn the_shipped_file_says_the_default_picture() {
    assert_eq!(Sight::parse(SHIPPED).unwrap(), Sight::default());
}

#[test]
fn a_sight_that_makes_no_sense_is_refused() {
    // Arrange
    let shipped = std::str::from_utf8(SHIPPED).unwrap();
    let files = [("571", "0"), ("571", "5000"), ("429", "100"), ("sight_x", "range")]
        .map(|(is, becomes)| shipped.replace(is, becomes));

    // Act
    let read = files.map(|file| Sight::parse(file.as_bytes()).is_ok());

    // Assert
    assert_eq!(read, [false; 4]);
}

#[test]
fn only_what_it_is_after_may_go_a_tenth_beyond_the_edge() {
    // Arrange
    let sight = Sight::default();
    let player = standing_at(2_000, 2_000);
    let places = [(2_571, 1_571), (2_572, 2_000), (1_372, 2_471), (2_629, 2_000), (2_000, 1_528)];

    // Act
    let seen = places.map(|(x, y)| (sight.sees(&player, x, y), sight.holds(&player, x, y)));

    // Assert
    assert_eq!(
        seen,
        [(true, true), (false, true), (false, true), (false, false), (false, false)]
    );
}
