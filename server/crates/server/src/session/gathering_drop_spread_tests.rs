//! Floor scatter of gathered rewards (GameServer GameMain.cpp).
//!
//! `SendSpcExploreItem` (GameMain.cpp:15920-15921) scatters around the
//! player with `GmRandom(-64, 64)` / `GmRandom(-32, 32)`, while
//! `SendSpcPeelItem` (GameMain.cpp:16046-16047) scatters around the corpse
//! with the tighter `GmRandom(-32, 32)` / `GmRandom(-16, 16)`.

use super::{source_gathering_drop_position_with_rng, SourceGatheringDropKind};
use rand::{rngs::StdRng, SeedableRng};

fn spread(kind: SourceGatheringDropKind) -> (i32, i32, i32, i32) {
    let mut rng = StdRng::seed_from_u64(0x5eed_0089);
    let (mut min_x, mut max_x, mut min_y, mut max_y) = (i32::MAX, i32::MIN, i32::MAX, i32::MIN);
    for _ in 0..4000 {
        let (x, y) = source_gathering_drop_position_with_rng(kind, 1000, 1000, &mut rng);
        let (dx, dy) = (i32::from(x) - 1000, i32::from(y) - 1000);
        min_x = min_x.min(dx);
        max_x = max_x.max(dx);
        min_y = min_y.min(dy);
        max_y = max_y.max(dy);
    }
    (min_x, max_x, min_y, max_y)
}

#[test]
fn peel_drop_scatters_within_source_corpse_window() {
    // Arrange
    let kind = SourceGatheringDropKind::Peel;

    // Act
    let observed = spread(kind);

    // Assert
    assert_eq!(observed, (-32, 32, -16, 16));
}

#[test]
fn explore_drop_keeps_wide_source_player_window() {
    // Arrange
    let kind = SourceGatheringDropKind::Explore;

    // Act
    let observed = spread(kind);

    // Assert
    assert_eq!(observed, (-64, 64, -32, 32));
}
