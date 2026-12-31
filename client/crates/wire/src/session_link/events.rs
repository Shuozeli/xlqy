use xlqy_app::SessionEvent;

use super::app_lobby_character;
use crate::S2cKind;

/// The session-flow event carried by a decoded frame, if any. World frames
/// (the login baseline and incremental updates) are handled by the world
/// store; `EnteredGame` follows from the first baseline there.
pub fn session_event(kind: &S2cKind) -> Option<SessionEvent> {
    match kind {
        S2cKind::LoginOk(characters) => Some(SessionEvent::LoginSucceeded(
            characters
                .iter()
                .cloned()
                .map(app_lobby_character)
                .collect(),
        )),
        S2cKind::LoginFail(reason) => Some(SessionEvent::LoginFailed(reason.clone())),
        // Source RecvPlayerGetFail keeps the character-select screen.
        S2cKind::SelectCharFail(reason) => {
            Some(SessionEvent::CharacterSelectFailed(reason.clone()))
        }
        S2cKind::CreateCharResult {
            ok: true,
            character,
            ..
        } => character.clone().map(|character| {
            SessionEvent::CharacterCreateSucceeded(app_lobby_character(character))
        }),
        S2cKind::CreateCharResult {
            ok: false, reason, ..
        } => Some(SessionEvent::CharacterCreateFailed(reason.clone())),
        S2cKind::DeleteCharResult { ok: true, name, .. } => {
            Some(SessionEvent::CharacterDeleteSucceeded(name.clone()))
        }
        S2cKind::DeleteCharResult {
            ok: false, reason, ..
        } => Some(SessionEvent::CharacterDeleteFailed(reason.clone())),
        S2cKind::Kick(reason) => Some(SessionEvent::Kicked(reason.clone())),
        _ => None,
    }
}
