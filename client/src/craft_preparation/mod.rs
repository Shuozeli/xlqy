//! Source life-skill & enhancement progress bar (`KmStatus::SetSpeed(3, ...)`
//! from `Combined.cpp:523` for all 21 life skills including `销毁`, and
//! `Combined.cpp:1325` for `强化`).
//!
//! `S2cCraftResult` drives the same shared `CastPreparation` HUD bar that
//! skills, gathering, and delayed items already render in `screen_ui/hud/cast.rs`.

use std::sync::{LazyLock, Mutex};

use bevy::prelude::*;
use xlqy_core::{CraftPhase, CraftResult};

pub const CRAFT_PREPARATION_CAST_ID: &str = "craft";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CraftPreparationFeedback {
    Preparing { operation: String, duration_ms: u32 },
    Completed,
}

static INBOX: LazyLock<Mutex<Vec<CraftPreparationFeedback>>> =
    LazyLock::new(|| Mutex::new(Vec::new()));

pub fn feedback_from_result(result: &CraftResult) -> Option<CraftPreparationFeedback> {
    match result.phase {
        CraftPhase::Pending if result.ok && result.delay_seconds > 0 => {
            let operation = if result.operation.is_empty() {
                xlqy_core::tr!("合成").to_string()
            } else {
                result.operation.clone()
            };
            Some(CraftPreparationFeedback::Preparing {
                operation,
                duration_ms: u32::from(result.delay_seconds) * 1_000,
            })
        }
        CraftPhase::Completed => Some(CraftPreparationFeedback::Completed),
        CraftPhase::Pending | CraftPhase::Confirm | CraftPhase::Unspecified => None,
    }
}

pub fn enqueue_from_s2c(event: &xlqy_wire::S2cKind) {
    if let xlqy_wire::S2cKind::CraftResult(result) = event {
        if let Some(feedback) = feedback_from_result(result) {
            INBOX.lock().unwrap().push(feedback);
        }
    }
}

fn is_craft_bar(preparation: &crate::preparation_lifecycle::CastPreparation) -> bool {
    preparation
        .active
        .as_ref()
        .is_some_and(|active| active.cast_id == CRAFT_PREPARATION_CAST_ID)
}

pub(crate) fn apply(
    preparation: &mut crate::preparation_lifecycle::CastPreparation,
    feedback: impl IntoIterator<Item = CraftPreparationFeedback>,
    now_ms: u64,
) {
    for feedback in feedback {
        match feedback {
            CraftPreparationFeedback::Preparing {
                operation,
                duration_ms,
            } => {
                preparation.active = Some(crate::preparation_lifecycle::ActiveCastPreparation {
                    cast_id: CRAFT_PREPARATION_CAST_ID.into(),
                    skill_id: String::new(),
                    skill_name: operation,
                    actor_action: String::new(),
                    started_at_ms: now_ms,
                    duration_ms,
                });
            }
            CraftPreparationFeedback::Completed => {
                if is_craft_bar(preparation) {
                    preparation.active = None;
                }
            }
        }
    }
    let expired = preparation.active.as_ref().is_some_and(|active| {
        active.cast_id == CRAFT_PREPARATION_CAST_ID
            && now_ms.saturating_sub(active.started_at_ms) >= u64::from(active.duration_ms)
    });
    if expired {
        preparation.active = None;
    }
}

pub fn advance_craft_preparation(
    timeline: Res<crate::clock::RenderTimeline>,
    mut preparation: ResMut<crate::preparation_lifecycle::CastPreparation>,
) {
    let now_ms = (timeline.now_seconds() * 1_000.0).round().max(0.0) as u64;
    let feedback = INBOX.lock().unwrap().drain(..).collect::<Vec<_>>();
    if feedback.is_empty() && !is_craft_bar(&preparation) {
        return;
    }
    apply(&mut preparation, feedback, now_ms);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn destroy_and_enhance_pending_results_drive_the_three_second_cast_bar() {
        // Arrange
        let destroy = CraftResult {
            phase: CraftPhase::Pending,
            ok: true,
            action: 20,
            operation: "销毁".into(),
            delay_seconds: 3,
            ..CraftResult::default()
        };
        let enhance = CraftResult {
            phase: CraftPhase::Pending,
            ok: true,
            action: xlqy_core::craft_start::ENHANCE_ACTION,
            operation: "强化".into(),
            delay_seconds: 3,
            ..CraftResult::default()
        };
        let confirm = CraftResult {
            phase: CraftPhase::Confirm,
            ok: true,
            action: xlqy_core::craft_start::ENHANCE_ACTION,
            operation: "强化".into(),
            reason: "确定开始强化吗？".into(),
            ..CraftResult::default()
        };
        let done = CraftResult {
            phase: CraftPhase::Completed,
            ok: true,
            action: 20,
            operation: "销毁".into(),
            ..CraftResult::default()
        };

        // Act
        let mut preparation = crate::preparation_lifecycle::CastPreparation::default();
        apply(&mut preparation, feedback_from_result(&confirm), 100);
        assert!(preparation.active.is_none(), "Confirm must not start a bar");

        apply(&mut preparation, feedback_from_result(&destroy), 1_000);
        let active_destroy = preparation.active.clone().expect("destroy bar active");
        apply(&mut preparation, feedback_from_result(&done), 2_500);
        let after_done = preparation.active.clone();

        apply(&mut preparation, feedback_from_result(&enhance), 5_000);
        let active_enhance = preparation.active.clone().expect("enhance bar active");
        apply(&mut preparation, std::iter::empty(), 8_000);

        // Assert
        assert_eq!(active_destroy.cast_id, CRAFT_PREPARATION_CAST_ID);
        assert_eq!(active_destroy.skill_name, "销毁");
        assert_eq!(active_destroy.duration_ms, 3_000);
        assert!(after_done.is_none());
        assert_eq!(active_enhance.skill_name, "强化");
        assert_eq!(active_enhance.duration_ms, 3_000);
        assert!(preparation.active.is_none(), "bar expires after 3000ms");
    }

    #[test]
    fn completed_craft_does_not_clear_an_unrelated_skill_bar() {
        // Arrange
        let mut preparation = crate::preparation_lifecycle::CastPreparation {
            active: Some(crate::preparation_lifecycle::ActiveCastPreparation {
                cast_id: "skill-7".into(),
                skill_id: "fire".into(),
                skill_name: "三昧真火".into(),
                actor_action: "法术".into(),
                started_at_ms: 1_000,
                duration_ms: 2_000,
            }),
            ..Default::default()
        };

        // Act
        apply(
            &mut preparation,
            [CraftPreparationFeedback::Completed],
            1_500,
        );

        // Assert
        assert_eq!(
            preparation.active.as_ref().map(|a| a.cast_id.as_str()),
            Some("skill-7")
        );
    }
}
