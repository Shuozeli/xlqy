use super::shown_run_direction;

const EAST: u8 = 6;
const SOUTH_EAST: u8 = 7;
const MOUNT: u8 = 9;
const FOOT: u8 = 4;

/// Cell-centre points for `steps` (`e` = one cell east, `d` = one diagonal).
fn route(steps: &str) -> Vec<(f32, f32)> {
    let mut at = (0.0, 0.0);
    steps
        .chars()
        .map(|step| {
            at = match step {
                'e' => (at.0 + 64.0, at.1),
                'd' => (at.0 + 64.0, at.1 + 32.0),
                'n' => (at.0, at.1 - 32.0),
                _ => unreachable!(),
            };
            at
        })
        .collect()
}

/// The direction shown on each cell of the route.
fn shown_along(steps: &str, speed: u8) -> Vec<u8> {
    let points = route(steps);
    let mut from = (0.0, 0.0);
    let mut shown = None;
    let mut drawn = Vec::new();
    for (index, point) in points.iter().enumerate() {
        shown = shown_run_direction(shown, from, points[index..].iter().copied(), speed);
        drawn.push(shown.unwrap());
        from = *point;
    }
    drawn
}

fn changes(drawn: &[u8]) -> usize {
    drawn.windows(2).filter(|pair| pair[0] != pair[1]).count()
}

#[test]
fn a_mounted_staircase_never_turns_back_and_forth() {
    for steps in ["edededededed", "dededededede"] {
        // Act
        let drawn = shown_along(steps, MOUNT);

        // Assert: at most the one final turn onto the route's last cells.
        assert!(changes(&drawn) <= 1, "{steps}: {drawn:?}");
    }
}

#[test]
fn an_uneven_mounted_staircase_settles_on_the_main_direction() {
    // Act
    let drawn = shown_along("edddedddedddeddd", MOUNT);

    // Assert
    assert_eq!(drawn[0], EAST);
    assert_eq!(drawn[1..], [SOUTH_EAST; 15]);
}

#[test]
fn a_real_mounted_turn_is_drawn_at_its_first_cell() {
    // Act
    let drawn = shown_along("eeeedddd", MOUNT);

    // Assert
    assert_eq!(drawn, [6, 6, 6, 6, 7, 7, 7, 7]);
}

#[test]
fn a_sharp_turn_is_always_drawn() {
    // Act
    let drawn = shown_along("eenee", MOUNT);

    // Assert
    assert_eq!(drawn, [6, 6, 4, 6, 6]);
}

#[test]
fn a_one_cell_last_leg_waits_for_the_stand_to_turn() {
    // Act
    let drawn = shown_along("eeed", MOUNT);

    // Assert
    assert_eq!(drawn, [EAST; 4]);
}

#[test]
fn a_foot_staircase_turns_every_cell_like_the_source() {
    // Act
    let drawn = shown_along("ededed", FOOT);

    // Assert
    assert_eq!(drawn, [6, 7, 6, 7, 6, 7]);
}

#[test]
fn no_route_ahead_has_no_direction() {
    assert_eq!(
        shown_run_direction(Some(EAST), (5.0, 5.0), [(5.0, 5.0)], MOUNT),
        None
    );
}
