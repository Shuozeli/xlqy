use super::super::*;
use xlqy3_shared::assistant_escape::Config;

fn config() -> Config {
    Config {
        enabled: true,
        green: true,
        blue: true,
        purple: true,
        gold: true,
    }
}

fn actor() -> Observation {
    Observation {
        running: true,
        within_700: [true; 4],
        within_800: [true; 4],
        ..Default::default()
    }
}

#[test]
fn checkbox_order_selects_threshold_and_entry_does_not_move_even_on_modulo_boundary() {
    for index in 0..4 {
        // Arrange
        let mut observed = actor();
        observed.within_700[..index].fill(false);
        // Act
        let outcome = step(State::Normal, &config(), &observed, 4);
        // Assert
        assert_eq!(
            outcome.state,
            State::Escaping {
                minimum_class: index as u8 + 1
            }
        );
        assert_eq!(outcome.commands, [Command::ResetNpcName]);
    }
}

#[test]
fn master_checkbox_and_busy_gate_prevent_entry() {
    for (enabled, rows, busy) in [
        (false, true, false),
        (true, false, false),
        (true, true, true),
    ] {
        // Arrange
        let config = Config {
            enabled,
            green: rows,
            blue: rows,
            purple: rows,
            gold: rows,
        };
        let mut actor = actor();
        actor.casting_or_gathering = busy;
        // Act
        let outcome = step(State::Normal, &config, &actor, 1);
        // Assert
        assert_eq!(outcome.state, State::Normal);
        assert!(outcome.commands.is_empty());
    }
}

#[test]
fn entry_requires_700_not_800() {
    // Arrange
    let mut actor = actor();
    actor.within_700 = [false; 4];
    // Act
    let outcome = step(State::Normal, &config(), &actor, 1);
    // Assert
    assert_eq!(outcome.state, State::Normal);
    assert!(outcome.commands.is_empty());
}

#[test]
fn escape_continues_using_saved_threshold_despite_config_change_and_busy_pose() {
    for moving in [false, true] {
        // Arrange
        let mut actor = actor();
        actor.within_700 = [false; 4];
        actor.within_800 = [true, true, false, false];
        actor.moving = moving;
        actor.casting_or_gathering = true;
        let state = State::Escaping { minimum_class: 2 };
        // Act
        let outcome = step(state, &Config::default(), &actor, 4);
        // Assert
        assert_eq!(outcome.state, state);
        assert_eq!(
            outcome.commands,
            [Command::RandomMove {
                reuse_destination: moving
            }]
        );
    }
}

#[test]
fn no_danger_exits_only_on_global_modulo_not_elapsed_escape_duration() {
    for counter in [1, 2, 3, 4, 5, 8, 1001, 1004] {
        // Arrange: lower-class NPC is present but no longer satisfies saved blue threshold.
        let mut actor = actor();
        actor.within_800 = [true, false, false, false];
        let state = State::Escaping { minimum_class: 2 };
        // Act
        let outcome = step(state, &config(), &actor, counter);
        // Assert
        assert_eq!(
            outcome.state,
            if counter % 4 == 0 {
                State::Normal
            } else {
                state
            }
        );
        assert!(outcome.commands.is_empty());
    }
}

#[test]
fn death_preserves_escape_and_stop_clears_it_without_movement() {
    for (running, expected) in [
        (true, State::Escaping { minimum_class: 3 }),
        (false, State::Normal),
    ] {
        // Arrange
        let mut actor = actor();
        actor.dead = true;
        actor.running = running;
        // Act
        let outcome = step(State::Escaping { minimum_class: 3 }, &config(), &actor, 4);
        // Assert
        assert_eq!(outcome.state, expected);
        assert!(outcome.commands.is_empty());
    }
}
