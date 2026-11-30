#[cfg(any(target_arch = "wasm32", test))]
use super::model::History;
use serde::Serialize;
use xlqy_wire::ActionOutcome;

#[cfg(any(target_arch = "wasm32", test))]
#[derive(Serialize)]
pub(super) struct HistoryView<'a> {
    schema_version: u8,
    epoch: u32,
    after: u32,
    latest: u32,
    gap: bool,
    events: Vec<ObservedAction<'a>>,
}

#[cfg(any(target_arch = "wasm32", test))]
#[derive(Serialize)]
struct ObservedAction<'a> {
    seq: u32,
    #[serde(flatten)]
    action: ActionView<'a>,
}

#[derive(Serialize)]
pub(crate) struct ActionView<'a> {
    kind: &'static str,
    kind_code: u8,
    result: &'static str,
    result_code: u8,
    actor_id: &'a str,
    target_id: &'a str,
    ability: &'a str,
    skill_id: &'a str,
    item_name: &'a str,
    quantity: u32,
    target_life: i32,
    target_life_max: i32,
    direction: u8,
    reason: &'a str,
}

// Shared by local-player last_action and all-actor evidence, with the same shape.
pub(crate) fn action_view(action: &ActionOutcome) -> ActionView<'_> {
    ActionView {
        kind: action_kind_name(action.kind),
        kind_code: action.kind,
        result: action_result_name(action.result),
        result_code: action.result,
        actor_id: &action.actor_id,
        target_id: &action.target_id,
        ability: &action.ability,
        skill_id: &action.skill_id,
        item_name: &action.item_name,
        quantity: action.quantity,
        target_life: action.target_life,
        target_life_max: action.target_life_max,
        direction: action.direction,
        reason: &action.reason,
    }
}

#[cfg(any(target_arch = "wasm32", test))]
pub(super) fn report(history: &History, after: u32) -> HistoryView<'_> {
    HistoryView {
        schema_version: 1,
        epoch: history.epoch,
        after,
        latest: history.latest,
        gap: history.gap_after(after),
        events: history
            .events
            .iter()
            .filter(|(seq, _)| *seq > after)
            .map(|(seq, action)| ObservedAction {
                seq: *seq,
                action: action_view(action),
            })
            .collect(),
    }
}

fn action_kind_name(kind: u8) -> &'static str {
    match kind {
        1 => "basic_attack",
        2 => "skill",
        3 => "interact",
        4 => "pickup",
        5 => "death",
        6 => "teleport",
        7 => "revive",
        8 => "item_move",
        9 => "item_split",
        10 => "item_use",
        11 => "item_discard",
        12 => "equip",
        13 => "unequip",
        14 => "identify",
        15 => "repair",
        16 => "item_bind",
        17 => "pet_rename",
        18 => "item_lock",
        19 => "vending",
        20 => "pet_release",
        _ => "unspecified",
    }
}

fn action_result_name(result: u8) -> &'static str {
    match result {
        1 => "accepted",
        2 => "rejected",
        3 => "hit",
        4 => "miss",
        5 => "killed",
        _ => "unspecified",
    }
}
