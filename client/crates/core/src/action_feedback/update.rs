use crate::{ChatLine, SystemLineKind, WorldSnapshot};

pub fn record_rejection(world: &mut WorldSnapshot, actor_id: &str, reason: &str) -> bool {
    // A shared map can deliver actions from other actors. Their failures must
    // not become the local player's system messages, including during login.
    if world.char.name.is_empty() || actor_id != format!("entity/player/{}", world.char.name) {
        return false;
    }
    record_local_rejection(world, reason)
}

/// Show a reason that is addressed to the local player by construction
/// (ShopResult, TradeState, VendingResult): no actor check is needed.
pub fn record_local_rejection(world: &mut WorldSnapshot, reason: &str) -> bool {
    // The server already sends the Chinese explanation as a system chat line.
    if super::wording::paired_with_server_chat(reason) {
        return false;
    }
    let text = super::wording::message(reason);
    // Main.cpp:230-233: GM_SYS_MSG is dropped while the assistant runs.
    if world.assistant_running && super::local_system::is_source_sys_msg(&text) {
        return false;
    }
    // Consecutive automatic retries should not flood the source system log.
    // The line stays one, but it is news again (`ChatLine::serial`).
    if world.chat_log.last().is_some_and(|line| {
        line.channel == crate::chat_channel::SYSTEM && line.from.is_empty() && line.text == text
    }) {
        if let Some(line) = std::sync::Arc::make_mut(&mut world.chat_log).last_mut() {
            line.serial += 1;
        }
        return true;
    }
    push_line_of(world, SystemLineKind::Refusal, text);
    true
}

/// Status.cpp:569-664: every client notice is a `GpSystemLog->AddLog` line.
/// Move the reducer's pending notice into the scrollable system log (CHAT-08).
pub fn log_chat_notice(model: &mut crate::UiModel, world: &mut WorldSnapshot) {
    if let Some(text) = model.chat_notice.take() {
        push_system_line(world, text);
    }
}

/// `KmSystemLog::AddLog`: append one 【系】 line, keeping at most 1000 lines.
pub fn push_system_line(world: &mut WorldSnapshot, text: String) {
    push_line_of(world, SystemLineKind::Other, text);
}

/// The same, telling what the line is about.
pub fn push_line_of(world: &mut WorldSnapshot, system_kind: SystemLineKind, text: String) {
    crate::chat_route::push_capped_line(
        std::sync::Arc::make_mut(&mut world.chat_log),
        ChatLine {
            channel: crate::chat_channel::SYSTEM,
            text,
            system_kind,
            ..Default::default()
        },
    );
}
