//! Which session phase a client command belongs to: the client's copy of the
//! server's command table (`server/crates/server/src/commands.rs`). A
//! connection is first logging in, then on the character list, then in the
//! world; the server takes a command only in its own phase (today it drops
//! the others; strict, it closes the connection). So a client sends an
//! in-world command only while its connection is in the world.

use crate::proto::wrapper::xlqy3::proto as p;

/// The phases a command is accepted in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandPhase {
    /// Every phase (`Ping`, `RevokeResume`).
    Any,
    /// Logging in (`Login`, `Register`, `Resume`).
    Login,
    /// On the character list (`SelectChar`, `CreateChar`, `DeleteChar`).
    CharacterSelect,
    /// In the world: every other command.
    InWorld,
}

/// The phase of the size-prefixed client frame `frame`, or `None` when it
/// is not one.
pub fn command_phase(frame: &[u8]) -> Option<CommandPhase> {
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(frame).ok()?;
    Some(match wrapper.msg_type() {
        p::AnyC2s::NONE => return None,
        p::AnyC2s::C2sPing | p::AnyC2s::C2sRevokeResume => CommandPhase::Any,
        p::AnyC2s::C2sLogin | p::AnyC2s::C2sRegister | p::AnyC2s::C2sResume => CommandPhase::Login,
        p::AnyC2s::C2sSelectChar | p::AnyC2s::C2sCreateChar | p::AnyC2s::C2sDeleteChar => {
            CommandPhase::CharacterSelect
        }
        _ => CommandPhase::InWorld,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lobby_and_login_commands_keep_their_phases() {
        // Arrange
        let frames = [
            crate::encode_ping(7),
            crate::encode_select_char("甲"),
            crate::encode_delete_char("甲"),
        ];

        // Act
        let phases: Vec<_> = frames.iter().map(|frame| command_phase(frame)).collect();

        // Assert
        assert_eq!(
            phases,
            [
                Some(CommandPhase::Any),
                Some(CommandPhase::CharacterSelect),
                Some(CommandPhase::CharacterSelect),
            ]
        );
    }

    #[test]
    fn gameplay_commands_need_the_world() {
        // Arrange
        let frames = [
            crate::encode_move(10, 20),
            crate::encode_stand(1, 2, 3, 0, ""),
        ];

        // Act
        let phases: Vec<_> = frames.iter().map(|frame| command_phase(frame)).collect();

        // Assert
        assert_eq!(
            phases,
            [Some(CommandPhase::InWorld), Some(CommandPhase::InWorld)]
        );
    }

    #[test]
    fn bytes_that_are_not_a_command_have_no_phase() {
        // Arrange / Act / Assert
        assert_eq!(command_phase(&[1, 2, 3]), None);
    }
}
