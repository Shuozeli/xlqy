//! marriage.rs — Marriage system (结婚系统).
//!
//! The selected Windows server has no direct marry/divorce packet. Every
//! partner and marriage transition is a server task script:
//! `Task/结婚/结为情侣.txt` (`MakePartner`), `Task/结婚/结婚.txt`
//! (`MakeMarry`, GameMain.cpp:11351), `Task/结婚/离婚.txt` and
//! `解除婚姻关系.txt` (`FreeMarry`, GameMain.cpp:11396), `Task/物品/休书.txt`
//! and `解除情侣.txt` (`FreePartner`, GameMain.cpp:11317). Those hosts are
//! implemented by the task IR runtime. This module only owns the login-time
//! relationship repair and the rejection of the legacy demo commands.

use xlqy3_shared::models::PlayerState;

/// Feedback for the legacy `C2sMarry` / `C2sMarryAccept` / `C2sDivorce`
/// commands. The selected client never sends them; accepting them would
/// bypass the 情侣, two-member team, opposite-sex, 同心锁/同心结 and
/// 忘情水/绝情丹 gates of the source scripts.
pub const LEGACY_COMMAND_REJECTION: &str = "结婚和离婚必须通过月老的任务脚本完成";

/// Source `LoadPlayerData` 离线离婚 (GameMain.cpp:17248-17253): a character
/// that no longer has a partner name loses its marriage flag and couple favor.
/// Returns whether anything changed.
pub fn restore_login_relationship(player: &mut PlayerState) -> bool {
    if !player.relations.partner.is_empty()
        || (!player.relations.married && player.relations.favor == 0)
    {
        return false;
    }
    player.relations.married = false;
    player.relations.favor = 0;
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_without_partner_clears_marriage_and_favor() {
        // Arrange
        let mut player = PlayerState {
            name: "单方离婚".into(),
            relations: xlqy3_shared::models::PlayerRelations {
                married: true,
                favor: 30_000,
                ..Default::default()
            },
            ..PlayerState::default()
        };

        // Act
        let changed = restore_login_relationship(&mut player);

        // Assert
        assert!(changed);
        assert!(!player.relations.married);
        assert_eq!(player.relations.favor, 0);
    }

    #[test]
    fn login_with_partner_keeps_marriage_and_favor() {
        // Arrange
        let mut player = PlayerState {
            name: "夫".into(),
            relations: xlqy3_shared::models::PlayerRelations {
                partner: "妻".into(),
                married: true,
                favor: 30_000,
                ..Default::default()
            },
            ..PlayerState::default()
        };

        // Act
        let changed = restore_login_relationship(&mut player);

        // Assert
        assert!(!changed);
        assert!(player.relations.married);
        assert_eq!(player.relations.favor, 30_000);
    }
}
