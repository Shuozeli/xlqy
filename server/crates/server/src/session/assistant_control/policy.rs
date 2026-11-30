use crate::assistant::Runtime;
use xlqy3_shared::{encode::decode_s2c, models::*};

pub(super) fn request_id(msg: &C2sMsg) -> Option<u64> {
    match msg {
        C2sMsg::AssistantStart {
            client_request_id, ..
        }
        | C2sMsg::AssistantStop {
            client_request_id, ..
        } => Some(*client_request_id),
        _ => None,
    }
}

pub(in crate::session) fn is_toggle(msg: &C2sMsg) -> bool {
    request_id(msg).is_some()
}

/// Assistant.cpp Run() returns before changing Running if the actor has died.
/// Reply explicitly on the binary protocol so the browser does not wait forever.
pub(in crate::session) fn dead_reply(
    msg: &C2sMsg,
    player: &PlayerState,
    runtime: &Runtime,
) -> Option<Vec<S2cMsg>> {
    let client_request_id = request_id(msg)?;
    if !player.dead && player.entity_state != EntityState::Dead {
        return None;
    }
    Some(vec![S2cMsg::AssistantControlResult {
        client_request_id,
        run_id: runtime.run_id,
        runtime_revision: runtime.revision,
        config_revision: player.assistant_profile.config_revision,
        kind: AssistantControlResultKind::CapabilityDenied,
        reason: "actor-dead".into(),
    }])
}

/// Consume only the accepted receipt for this request; malformed framing,
/// duplicate receipts, mismatched requests and denials cannot drive pose actions.
pub(super) fn accepted(bytes: &[u8], request_id: u64) -> bool {
    let mut cursor = 0;
    let mut result = None;
    while cursor < bytes.len() {
        let Some(prefix) = bytes.get(cursor..cursor + 4) else {
            return false;
        };
        let size = u32::from_le_bytes(prefix.try_into().unwrap()) as usize;
        let Some(end) = cursor.checked_add(4).and_then(|n| n.checked_add(size)) else {
            return false;
        };
        let Some(frame) = bytes.get(cursor..end) else {
            return false;
        };
        let Ok(message) = decode_s2c(frame) else {
            return false;
        };
        if let S2cMsg::AssistantControlResult {
            client_request_id,
            kind,
            ..
        } = message
        {
            if client_request_id != request_id || result.is_some() {
                return false;
            }
            result = Some(kind == AssistantControlResultKind::Accepted);
        }
        cursor = end;
    }
    result == Some(true)
}
