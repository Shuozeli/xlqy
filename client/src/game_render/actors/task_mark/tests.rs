use bevy::math::Vec2;
use xlqy_core::npc_task_marks::NpcTaskMarkKind;
use xlqy_core::EntityInteraction;

use super::{applies, placement};
use crate::ui;

/// A 100 x 120 body with its centre at (50, 110) whose direction-2 first
/// frame starts 14 px into the canvas, on an 8-tick 200 ms idle clip.
fn body() -> ui::Sprite {
    let mut offsets = vec![0.0; 8];
    offsets[2] = 14.0;
    ui::Sprite {
        fw: 100.0,
        fh: 120.0,
        cx: 50.0,
        cy: 110.0,
        dirs: 8,
        frame_ms: 200,
        first_frame_offset_y_by_direction: offsets,
        ..Default::default()
    }
}

fn npc(interaction: EntityInteraction, state: i64) -> ui::Entity {
    ui::Entity {
        id: "npc-1".into(),
        name: "新手指导员".into(),
        kind: "npc".into(),
        interaction,
        state,
        ..Default::default()
    }
}

#[test]
fn mark_centre_sits_twenty_five_pixels_above_the_first_frame_top() {
    // Arrange
    let sprite = body();

    // Act
    let mark = placement(
        NpcTaskMarkKind::Offer,
        Some(&sprite),
        2,
        None,
        Vec2::new(3_000.0, 2_000.0),
        0.0,
    );

    // Assert: 2000 - 110 + 14 - 25.
    assert_eq!(mark.world, Vec2::new(3_000.0, 1_879.0));
    assert_eq!(mark.url, "assets/ui/tasks/offer_marker_f000.png");
}

#[test]
fn mark_frame_advances_on_the_body_clock_and_wraps_at_ten() {
    // Arrange
    let sprite = body();

    // Act: 2.6 s / 200 ms = 13 body ticks -> frame 3.
    let mark = placement(
        NpcTaskMarkKind::VipQuestion,
        Some(&sprite),
        0,
        None,
        Vec2::ZERO,
        2.6,
    );

    // Assert
    assert_eq!(mark.url, "assets/ui/tasks/vip_question_marker_f003.png");
}

#[test]
fn every_kind_selects_its_own_source_image() {
    // Arrange
    let kinds = [
        NpcTaskMarkKind::Offer,
        NpcTaskMarkKind::NearOffer,
        NpcTaskMarkKind::Question,
        NpcTaskMarkKind::VipQuestion,
    ];

    // Act
    let urls: Vec<_> = kinds
        .iter()
        .map(|kind| placement(*kind, None, 0, None, Vec2::ZERO, 0.0).url)
        .collect();

    // Assert
    assert_eq!(
        urls,
        [
            "assets/ui/tasks/offer_marker_f000.png",
            "assets/ui/tasks/near_level_marker_f000.png",
            "assets/ui/tasks/question_marker_f000.png",
            "assets/ui/tasks/vip_question_marker_f000.png",
        ]
    );
}

#[test]
fn only_living_talk_npcs_carry_a_mark() {
    // Arrange
    let talk = npc(EntityInteraction::Talk, 0);
    let dead = npc(EntityInteraction::Talk, 8);
    let monster = npc(EntityInteraction::ActiveAttack, 0);
    let mut player = npc(EntityInteraction::Talk, 0);
    player.kind = "player".into();

    // Act
    let marked = [&talk, &dead, &monster, &player].map(applies);

    // Assert
    assert_eq!(marked, [true, false, false, false]);
}
