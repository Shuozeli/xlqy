use std::sync::{LazyLock, Mutex};

use bevy::prelude::*;

use super::model::{ItemPreparationFeedback, ITEM_PREPARATION_CAST_ID, SOURCE_ITEM_PREPARATION_MS};

static INBOX: LazyLock<Mutex<Vec<ItemPreparationFeedback>>> =
    LazyLock::new(|| Mutex::new(Vec::new()));

pub fn enqueue(feedback: ItemPreparationFeedback) {
    INBOX.lock().unwrap().push(feedback);
}

fn is_item_bar(preparation: &crate::preparation_lifecycle::CastPreparation) -> bool {
    preparation
        .active
        .as_ref()
        .is_some_and(|active| active.cast_id == ITEM_PREPARATION_CAST_ID)
}

/// Apply queued feedback and retire the bar when its source `m_Delay` ends.
pub(super) fn apply(
    preparation: &mut crate::preparation_lifecycle::CastPreparation,
    feedback: impl IntoIterator<Item = ItemPreparationFeedback>,
    now_ms: u64,
) {
    for feedback in feedback {
        match feedback {
            ItemPreparationFeedback::Preparing { item_name } => {
                // The source character stays in NPC_STAND: no actor action.
                preparation.active = Some(crate::preparation_lifecycle::ActiveCastPreparation {
                    cast_id: ITEM_PREPARATION_CAST_ID.into(),
                    skill_id: String::new(),
                    skill_name: item_name,
                    actor_action: String::new(),
                    started_at_ms: now_ms,
                    duration_ms: SOURCE_ITEM_PREPARATION_MS,
                });
            }
            ItemPreparationFeedback::Rejected => {
                if is_item_bar(preparation) {
                    preparation.active = None;
                }
            }
        }
    }
    let expired = preparation.active.as_ref().is_some_and(|active| {
        active.cast_id == ITEM_PREPARATION_CAST_ID
            && now_ms.saturating_sub(active.started_at_ms) >= u64::from(active.duration_ms)
    });
    if expired {
        preparation.active = None;
    }
}

pub fn advance_item_preparation(
    timeline: Res<crate::clock::RenderTimeline>,
    mut preparation: ResMut<crate::preparation_lifecycle::CastPreparation>,
) {
    let now_ms = (timeline.now_seconds() * 1_000.0).round().max(0.0) as u64;
    let feedback = INBOX.lock().unwrap().drain(..).collect::<Vec<_>>();
    for started in &feedback {
        if let ItemPreparationFeedback::Preparing { item_name } = started {
            // A teleport item: load its destination map during the wait.
            crate::game_render::map::prefetch_warm_teleport(item_name);
        }
    }
    if feedback.is_empty() && !is_item_bar(&preparation) {
        return;
    }
    apply(&mut preparation, feedback, now_ms);
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
