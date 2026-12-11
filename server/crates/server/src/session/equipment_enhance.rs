//! 强化 confirm OK (KmCombined::RealEnhanceItem, GameClient Combined.cpp:
//! 1321-1335) over the authenticated session.
//!
//! The 欧冶子 dialogue's client `EnhanceItem()` only asks
//! `第N步强化需要消耗：…确定开始强化吗？` ([`confirm_prompt`]). OK sends
//! `C2sCraft { action: ENHANCE_ACTION }`; it then starts the random 生活技能
//! effect ([`pending`]) and runs `\Talk\主角\强化.txt`, whose
//! `RunTask("\task\活动\装备强化.txt")` enhances at once. The original's 3 s
//! `SetSpeed(3, "强化")` 读条 and the script's `Sleep(75)` are removed by
//! owner decision (2026-11-23, player bug #9). That server task performs every gate
//! and the enhancement itself. When it stops on a gate (`一次只能强化一件物品`,
//! …) it reports only a system message, so [`unfinished`] ends the pending
//! progress.
use crate::crafting::{ENHANCE_ACTION, ENHANCE_INTERACTION};
use xlqy3_shared::models::{CraftPhase, PlayerState, S2cMsg};

fn craft_result(
    player: &PlayerState,
    phase: CraftPhase,
    ok: bool,
    reason: String,
    delay_seconds: u8,
) -> S2cMsg {
    S2cMsg::CraftResult {
        phase,
        ok,
        action: ENHANCE_ACTION,
        operation: xlqy3_shared::tr!("强化").into(),
        recipe: String::new(),
        output: String::new(),
        quantity: 0,
        consumed: Vec::new(),
        reason,
        delay_seconds,
        gold: player.wallet.gold,
        numen: player.progress.numen,
        skill_name: String::new(),
        skill_level: 0,
        skill_exp: 0,
        remaining: 0,
    }
}

/// `if (!GpCombined->m_Visible) GpCombined->Show(); GpCombined->EnhanceItem();`
/// An empty `sentence` (no craft-slot item) only opens the window.
pub(super) fn confirm_prompt(player: &PlayerState, sentence: String) -> S2cMsg {
    craft_result(player, CraftPhase::Confirm, true, sentence, 0)
}

/// The 强化 start (RealEnhanceItem's effect), with no 读条: delay 0.
pub(super) fn pending(player: &PlayerState, reason: &str) -> S2cMsg {
    craft_result(player, CraftPhase::Pending, true, reason.into(), 0)
}

/// A 强化 OK refused before the script runs (`reason` is a wording code).
pub(super) fn refused(player: &PlayerState, reason: &str) -> S2cMsg {
    craft_result(player, CraftPhase::Completed, false, reason.into(), 0)
}

/// The enhancement script finished without an `EnhanceItem` result.
pub(super) fn unfinished(player: &PlayerState) -> S2cMsg {
    craft_result(
        player,
        CraftPhase::Completed,
        false,
        "enhancement-not-started".into(),
        0,
    )
}

/// `true` when a completed sleep resumption belongs to the 强化 script and
/// produced no craft result to end its pending progress.
pub(super) fn needs_unfinished(
    interaction_id: &str,
    complete: bool,
    effects: &crate::task_ir::TaskMutationEffects,
) -> bool {
    complete && interaction_id == ENHANCE_INTERACTION && effects.craft_results.is_empty()
}

/// What OK does for this player right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Start {
    /// Run `\Talk\主角\强化.txt`.
    Run,
    /// The previous 强化 is still sleeping: repeat its pending progress.
    StillPending,
    /// Another life-skill operation or dialogue owns the player.
    Busy,
}

pub(super) fn decide(player: &PlayerState, active_dialogue: Option<&str>) -> Start {
    match active_dialogue {
        Some(ENHANCE_INTERACTION) => Start::StillPending,
        Some(_) => Start::Busy,
        None if player.pending.pending_craft.is_some() => Start::Busy,
        None => Start::Run,
    }
}

pub(super) fn busy(player: &PlayerState) -> S2cMsg {
    craft_result(player, CraftPhase::Completed, false, "craft-busy".into(), 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confirm_prompt_carries_the_sentence_and_the_enhance_action() {
        // Arrange
        let player = PlayerState {
            wallet: xlqy3_shared::models::PlayerWallet {
                gold: 7,
                ..Default::default()
            },
            progress: xlqy3_shared::models::PlayerProgress {
                numen: 9,
                ..Default::default()
            },
            ..PlayerState::default()
        };

        // Act
        let message = confirm_prompt(&player, "确定开始强化吗？".into());

        // Assert
        let S2cMsg::CraftResult {
            phase,
            action,
            reason,
            gold,
            numen,
            delay_seconds,
            ..
        } = message
        else {
            panic!("craft result expected");
        };
        assert_eq!(phase, CraftPhase::Confirm);
        assert_eq!(action, ENHANCE_ACTION);
        assert_eq!(reason, "确定开始强化吗？");
        assert_eq!((gold, numen, delay_seconds), (7, 9, 0));
    }

    #[test]
    fn pending_starts_the_enhance_without_a_cast_bar() {
        // Arrange
        let player = PlayerState::default();

        // Act
        let message = pending(&player, "craft-pending");

        // Assert
        assert!(matches!(
            message,
            S2cMsg::CraftResult {
                phase: CraftPhase::Pending,
                action: ENHANCE_ACTION,
                delay_seconds: 0,
                ok: true,
                ..
            }
        ));
    }

    #[test]
    fn decide_runs_only_when_nothing_owns_the_player() {
        // Arrange
        let idle = PlayerState::default();
        let crafting = PlayerState {
            pending: xlqy3_shared::models::PendingActions {
                pending_craft: Some(xlqy3_shared::models::PendingCraft {
                    action: 9,
                    recipe: "x".into(),
                    ticks_remaining: 2,
                    quantity_remaining: 1,
                }),
                ..Default::default()
            },
            ..PlayerState::default()
        };

        // Act / Assert
        assert_eq!(decide(&idle, None), Start::Run);
        assert_eq!(
            decide(&idle, Some(ENHANCE_INTERACTION)),
            Start::StillPending
        );
        assert_eq!(decide(&idle, Some("entity/npc")), Start::Busy);
        assert_eq!(decide(&crafting, None), Start::Busy);
    }

    #[test]
    fn only_a_result_less_enhance_completion_needs_the_unfinished_reply() {
        // Arrange
        let empty = crate::task_ir::TaskMutationEffects::default();
        let mut finished = crate::task_ir::TaskMutationEffects::default();
        finished
            .craft_results
            .push(crate::task_ir::TaskCraftResultEffect {
                ok: true,
                operation: "装备强化".into(),
                output: "暗龙冠".into(),
                consumed: Vec::new(),
                reason: "enhanced".into(),
                gold: 0,
                numen: 0,
            });

        // Act / Assert
        assert!(needs_unfinished(ENHANCE_INTERACTION, true, &empty));
        assert!(!needs_unfinished(ENHANCE_INTERACTION, true, &finished));
        assert!(!needs_unfinished(ENHANCE_INTERACTION, false, &empty));
        assert!(!needs_unfinished("entity/npc", true, &empty));
        assert!(matches!(
            unfinished(&PlayerState::default()),
            S2cMsg::CraftResult {
                phase: CraftPhase::Completed,
                ok: false,
                action: ENHANCE_ACTION,
                ..
            }
        ));
    }
}
