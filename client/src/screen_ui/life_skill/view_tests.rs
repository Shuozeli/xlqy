use super::effect_key;
use xlqy_core::{craft_start::ENHANCE_ACTION, CraftPhase, CraftResult};

fn pending(action: u8, gold: u64) -> CraftResult {
    CraftResult {
        phase: CraftPhase::Pending,
        action,
        gold,
        ..CraftResult::default()
    }
}

#[test]
fn ordinary_operations_keep_their_begin_item_animation() {
    // Arrange
    let combine = pending(9, 0);

    // Act / Assert
    assert_eq!(effect_key(0, None), "effect-make");
    assert_eq!(effect_key(7, None), "effect-medicine");
    assert_eq!(effect_key(9, Some(&combine)), "effect-combine");
    assert_eq!(effect_key(12, None), "effect-enchase");
}

#[test]
fn enhancement_picks_one_of_the_six_real_enhance_animations_per_attempt() {
    // Arrange
    let allowed = [
        "effect-combine",
        "effect-decompose",
        "effect-refine",
        "effect-enchase",
        "effect-make",
        "effect-medicine",
    ];

    // Act
    let picks: Vec<_> = (0..6)
        .map(|gold| effect_key(9, Some(&pending(ENHANCE_ACTION, gold))))
        .collect();

    // Assert: independent of the selected operation, stable per attempt,
    // and every RealEnhanceItem image is reachable.
    assert!(picks.iter().all(|pick| allowed.contains(pick)));
    assert_eq!(
        effect_key(0, Some(&pending(ENHANCE_ACTION, 3))),
        effect_key(12, Some(&pending(ENHANCE_ACTION, 3)))
    );
    let mut unique = picks.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), 6);
}

#[test]
fn an_instant_enhance_still_plays_its_effect_once_then_hides() {
    // Arrange: 强化 has no 读条 now, so the result is Completed at once.
    let frame_count = 10;

    // Act
    let first = super::effect_frame(false, 0.0, frame_count);
    let middle = super::effect_frame(false, 0.6, frame_count);
    let after = super::effect_frame(false, 1.3, frame_count);

    // Assert: m_Speed 3 at 25 ticks/s -> 0.12 s per frame, m_Once.
    assert_eq!((first, middle, after), (Some(0), Some(5), None));
}

#[test]
fn a_pending_craft_holds_the_last_effect_frame() {
    // Arrange / Act
    let held = super::effect_frame(true, 5.0, 10);

    // Assert
    assert_eq!(held, Some(9));
}
