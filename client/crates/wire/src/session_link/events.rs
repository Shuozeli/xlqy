use xlqy_app::SessionEvent;

use super::app_lobby_character;
use crate::S2cKind;

/// Wire `ActionKind.TrustManage` (schema/protocol/common.fbs).
pub const ACTION_KIND_TRUST_MANAGE: u8 = 21;
/// Wire `ActionResultKind.Rejected`.
const ACTION_RESULT_REJECTED: u8 = 2;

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
        // The server refused 离线托管 and kept the link (typed rejection).
        S2cKind::ActionResult(outcome)
            if outcome.kind == ACTION_KIND_TRUST_MANAGE
                && outcome.result == ACTION_RESULT_REJECTED =>
        {
            Some(SessionEvent::LogoutRefused)
        }
        _ => None,
    }
}
