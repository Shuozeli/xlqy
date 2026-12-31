use super::fixture::Fixture;
use xlqy3_shared::{
    assistant_chat::Config,
    models::{S2cMsg, SystemLineKind},
};

async fn ready(dead: bool, channel: u8) -> Fixture {
    let mut f = Fixture::new().await;
    f.player.level = 80;
    f.player.dead = dead;
    f.player.assistant_profile.config.medicine.enabled = false;
    f.player.assistant_profile.config.chat = Config {
        enabled: true,
        channel,
        interval_seconds: 10,
        lines: vec!["循环测试".into()],
    };
    f.step(0).await;
    for _ in 0..10 {
        assert!(f.step(1_000).await.is_empty());
    }
    f
}

#[tokio::test]
async fn idle_or_dead_session_sends_through_real_chat_router_once() {
    for dead in [false, true] {
        // Arrange
        let mut f = ready(dead, 0).await;
        let (sender, mut receiver) = tokio::sync::mpsc::channel(crate::world::mailboxes::LANE_CAPACITY);
        f.world
            .lease()
            .await
            .mailboxes
            .messages
            .attach("测试听众".into(), sender);
        // Act
        let messages = f.step(1_000).await;
        let late = f.step(100).await;
        // Assert
        assert!(messages
            .iter()
            .any(|m| matches!(m,S2cMsg::Chat {channel:0,text,..} if text=="循环测试")));
        assert!(
            matches!(receiver.try_recv(),Ok(S2cMsg::Chat {channel:0,text,..}) if text=="循环测试")
        );
        assert!(receiver.try_recv().is_err());
        assert!(late.is_empty());
        assert_eq!(
            f.world.lease().await.assistant_runtimes[&f.player.name].phase,
            crate::assistant::Phase::Idle
        );
    }
}

#[tokio::test]
async fn mute_flag_is_not_bypassed_by_automatic_sender() {
    // Arrange
    let mut f = ready(false, 0).await;
    f.player.source_flags[crate::source_flags::FORBID_CHAT] = 60;
    // Act
    let messages = f.step(1_000).await;
    // Assert
    assert!(messages.is_empty());
}

#[tokio::test]
async fn missing_party_or_guild_returns_normal_feedback_not_public_broadcast() {
    for (channel, expected) in [(3, "您还没有组队"), (4, "您还没有帮派")] {
        // Arrange
        let mut f = ready(false, channel).await;
        let (sender, mut receiver) = tokio::sync::mpsc::channel(crate::world::mailboxes::LANE_CAPACITY);
        f.world
            .lease()
            .await
            .mailboxes
            .messages
            .attach("无关听众".into(), sender);
        // Act
        let messages = f.step(1_000).await;
        // Assert
        assert!(messages.iter().any(
            |m| matches!(m,S2cMsg::SystemLine {kind:SystemLineKind::Refusal,text} if text==expected)
        ));
        assert!(receiver.try_recv().is_err());
    }
}
