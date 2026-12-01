//! 过关特效: an `S2cStageCleared` frame (routed like the 邮箱 status, as an
//! "other" frame) reaches the play view's `celebration`, and every frame
//! moves its sequence number by one.

use flatbuffers::FlatBufferBuilder;
use xlqy_core::stage_clear::{BEAST_VALLEY, FINALE_MS, STAGE_MS, WIND_TERRACE};

use super::*;
use crate::projection::{project_celebration, project_play};
use crate::testing::finish;

/// A server-shaped size-prefixed `S2cStageCleared` frame.
fn stage_clear_frame(
    activity: u8,
    stage: u16,
    stages: u16,
    finished: bool,
    title: &str,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let title = b.create_string(title);
    let body = p::S2cStageCleared::create(
        &mut b,
        &p::S2cStageClearedArgs {
            activity: p::StageActivity(activity),
            stage,
            stages,
            finished,
            title: Some(title),
        },
    );
    finish(b, p::AnyS2c::S2cStageCleared, body.as_union_value())
}

#[test]
fn a_stage_clear_reaches_the_play_view() {
    // Arrange
    let mut client = in_world(&[], &[]);
    let frame = stage_clear_frame(WIND_TERRACE, 2, 4, false, "通过第2个检查点（2/4）");

    // Act
    client.on_message(&frame);

    // Assert
    let world = client.world().expect("in world");
    let view = project_play(&client, world).celebration;
    assert_eq!(view.seq, 1);
    assert_eq!(view.activity, WIND_TERRACE);
    assert_eq!((view.stage, view.stages, view.finished), (2, 4, false));
    assert_eq!(view.title, "通过第2个检查点（2/4）");
    assert_eq!(view.duration_ms, STAGE_MS);
    assert!(drain(&mut client).is_empty());
}

#[test]
fn each_stage_clear_moves_the_sequence_by_one() {
    // Arrange
    let mut client = in_world(&[], &[]);
    let wave = stage_clear_frame(BEAST_VALLEY, 3, 10, false, "第3波已清除（3/10）");
    client.on_message(&wave);
    let before = project_celebration(client.game().celebration()).seq;

    // Act
    client.on_message(&wave);

    // Assert
    let after = project_celebration(client.game().celebration());
    assert_eq!((before, after.seq), (1, 2));
    assert_eq!(after.title, "第3波已清除（3/10）");
}

#[test]
fn the_finale_replaces_the_last_stage_and_plays_longer() {
    // Arrange
    let mut client = in_world(&[], &[]);
    client.on_message(&stage_clear_frame(
        WIND_TERRACE,
        4,
        4,
        false,
        "通过第4个检查点（4/4）",
    ));

    // Act
    client.on_message(&stage_clear_frame(
        WIND_TERRACE,
        4,
        4,
        true,
        "御风台通关！评分S",
    ));

    // Assert
    let view = project_celebration(client.game().celebration());
    assert_eq!(view.seq, 2);
    assert!(view.finished);
    assert_eq!(view.title, "御风台通关！评分S");
    assert_eq!(view.duration_ms, FINALE_MS);
}

#[test]
fn a_stage_clear_moves_the_facade_revision() {
    // Arrange
    let mut client = in_world(&[], &[]);
    let before = client.revision();

    // Act
    client.on_message(&stage_clear_frame(
        WIND_TERRACE,
        1,
        4,
        false,
        "通过第1个检查点（1/4）",
    ));

    // Assert
    assert_ne!(client.revision(), before);
}
