//! Parity review C3: GameMain.cpp:1914 zeroes the cooldown timer for
//! 下个技能无冷却, but the same cast then restores `m_Interval`, so the effect
//! never skips a cooldown in the selected source.

use super::*;

#[tokio::test]
async fn next_skill_no_cooldown_effect_still_applies_the_full_source_cooldown() {
    // Arrange
    let mut f = fixture();
    f.player.effects.timers[crate::effects::TIMER_NEXT_COOL] = 600;

    // Act
    let _ = release(&mut f).await;

    // Assert
    assert_eq!(f.player.skills[0].cooldown_ticks, 150);
}
