use crate::assistant::Runtime;
use crate::session::Out;
use xlqy3_shared::models::*;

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
    if matches!(msg, C2sMsg::AssistantStart { .. })
        && crate::v3_rules::can_use_afk_on_map(&player.map).is_err()
    {
        return Some(vec![
            S2cMsg::AssistantControlResult {
                client_request_id,
                run_id: runtime.run_id,
                runtime_revision: runtime.revision,
                config_revision: player.assistant_profile.config_revision,
                kind: AssistantControlResultKind::CapabilityDenied,
                reason: "map-forbids-afk".into(),
            },
            S2cMsg::Chat {
                channel: xlqy3_shared::chat_channel::SYSTEM,
                from: String::new(),
                to: String::new(),
                text: format!("【华中手动区】「{}」禁止开启挂机助手，请手动打怪！", player.map),
            },
        ]);
    }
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
pub(super) fn accepted(response: &Out, request_id: u64) -> bool {
    let Some(messages) = crate::session::outgoing::strict_game_messages(response) else {
        return false;
    };
    let mut result = None;
    for message in messages {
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
    }
    result == Some(true)
}
