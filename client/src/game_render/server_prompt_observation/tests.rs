use super::{model::Report, report};
use crate::ui::ServerPromptView;

#[test]
fn team_invitation_uses_source_kind_and_leader_identity() {
    // Arrange
    let prompt = ServerPromptView::TeamInvitation {
        leader: "青云".into(),
    };

    // Act
    let report = report(&prompt);

    // Assert
    assert_eq!(report, Report::TeamInvitation { actor: "青云" });
}

#[test]
fn guild_invitation_keeps_guild_and_inviter_separate() {
    // Arrange
    let prompt = ServerPromptView::GuildInvitation {
        guild_name: "仙侣盟".into(),
        inviter: "凌波仙子".into(),
    };

    // Act
    let report = report(&prompt);

    // Assert
    assert_eq!(
        report,
        Report::GuildInvitation {
            guild_name: "仙侣盟",
            actor: "凌波仙子",
        }
    );
}
