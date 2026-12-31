//! The client's phase gate on sends: an in-world command goes out only
//! while this connection is in the world (`xlqy_wire::command_phase`). The
//! server takes a command only in its own phase, so an in-world command sent
//! from the character list, the login screen, or a reconnecting socket that
//! has not entered the world yet is at best dropped by the server (and closes
//! the connection once the server is strict). Login, lobby, ping and
//! remembered-login commands always pass.

use std::sync::atomic::{AtomicBool, Ordering};

use xlqy_wire::command_phase::{command_phase, CommandPhase};

static IN_WORLD: AtomicBool = AtomicBool::new(false);

/// Whether this connection is in the world. It opens the moment the server
/// sends this connection its world (the platform's snapshot handler), and
/// `session_state_system` keeps it current every frame ([`follow`]).
pub(crate) fn set_in_world(in_world: bool) {
    IN_WORLD.store(in_world, Ordering::Relaxed);
}

pub(crate) fn in_world() -> bool {
    IN_WORLD.load(Ordering::Relaxed)
}

/// Follow the session every frame: this connection is in the world while the
/// game is on screen and no reconnect is under way.
pub(crate) fn follow(session: &xlqy_app::SessionState) {
    set_in_world(session.screen == xlqy_app::SessionScreen::Game && !session.reconnecting());
}

/// A new connection starts outside the world; so does a connection that
/// was lost or left the game.
pub(crate) fn close() {
    set_in_world(false);
}

/// Whether `frame` may go out now.
pub(crate) fn admits(frame: &[u8]) -> bool {
    match command_phase(frame) {
        Some(CommandPhase::InWorld) => in_world(),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_world_commands_wait_for_the_world_and_lobby_commands_do_not() {
        // Arrange
        let step = xlqy_wire::encode_move(10, 20);
        let pick = xlqy_wire::encode_select_char("甲");
        close();

        // Act
        let outside = (admits(&step), admits(&pick));
        set_in_world(true);
        let inside = (admits(&step), admits(&pick));
        close();

        // Assert
        assert_eq!(outside, (false, true));
        assert_eq!(inside, (true, true));
    }
}
