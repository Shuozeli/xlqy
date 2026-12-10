//! Observers receive the mounted composite through incremental `NpcView`s
//! (source NM_SPC_CHANGE), identical to what a full snapshot carries.
use std::path::Path;
use xlqy3_shared::encode::{decode_s2c, encode_s2c};
use xlqy3_shared::models::{Gender, ItemSlot, NpcView, PlayerState, Profession, S2cMsg};
use xlqy3_shared::proto::wrapper::xlqy3::proto::S2cWrapper;

fn data_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

fn rider(mounted: bool) -> PlayerState {
    let mut player = PlayerState {
        name: "骑手".into(),
        mount_active: mounted,
        profile: xlqy3_shared::models::PlayerProfile {
            profession: Profession::Taoist,
            gender: Gender::Female,
            cloth_appearance: 1,
            ..Default::default()
        },
        derived: xlqy3_shared::models::DerivedStats {
            mount_id: 8,
            ..Default::default()
        },
        ..PlayerState::default()
    };
    player.inventory.equip.resize(9, None);
    player.inventory.equip[8] = Some(ItemSlot::default());
    player
}

fn broadcast_round_trip(view: NpcView) -> NpcView {
    match decode_s2c(&encode_s2c(&S2cMsg::NpcChanged { npc: view })).expect("decode") {
        S2cMsg::NpcChanged { npc } => npc,
        other => panic!("expected NpcChanged, got {other:?}"),
    }
}

#[test]
fn a_mounting_players_broadcast_carries_the_snapshot_composite() {
    // Arrange
    let player = rider(true);
    let view = crate::world::player_view_with(
        &player,
        &crate::skills::SkillCatalogue::default(),
        Some(super::test_renderer()),
    );
    let items = crate::items::ItemCatalogue::load(&data_dir()).expect("item catalogue");
    let snapshot = crate::snapshot::encode_world_snapshot(
        &PlayerState::default(),
        std::slice::from_ref(&view),
        None,
        &crate::world::test_data_with_items(items),
        &[],
    );

    // Act
    let observed = broadcast_round_trip(view);

    // Assert
    let composite = observed.mount_appearance.expect("mounted composite");
    assert_eq!(composite.frame_base, "mount/道士-8-女");
    assert_eq!(composite.stand_first_frame_offset_y_by_direction.len(), 8);
    assert_eq!(composite.run_first_frame_offset_y_by_direction.len(), 8);
    let wrapper = flatbuffers::size_prefixed_root::<S2cWrapper>(&snapshot).expect("wrapper");
    let entity = wrapper
        .msg_as_s2c_world_snapshot()
        .and_then(|snapshot| snapshot.entities())
        .expect("entities")
        .get(0);
    let sprite = entity.sprite().expect("snapshot mounted sprite");
    assert_eq!(sprite.frame_base(), Some(composite.frame_base.as_str()));
    assert_eq!(
        (sprite.fw(), sprite.fh(), sprite.cx(), sprite.cy()),
        (
            composite.frame_width as f32,
            composite.frame_height as f32,
            composite.center_x as f32,
            composite.center_y as f32,
        )
    );
    let actions = sprite.actions().expect("mounted actions");
    let offsets = |index: usize| -> Vec<i32> {
        actions
            .get(index)
            .first_frame_offset_y_by_direction()
            .expect("label offsets")
            .iter()
            .collect()
    };
    assert_eq!(
        offsets(0),
        composite.stand_first_frame_offset_y_by_direction
    );
    assert_eq!(offsets(1), composite.run_first_frame_offset_y_by_direction);
}

#[test]
fn a_dismounting_players_broadcast_clears_the_composite() {
    // Arrange
    let player = rider(false);
    let view = crate::world::player_view_with(
        &player,
        &crate::skills::SkillCatalogue::default(),
        Some(super::test_renderer()),
    );

    // Act
    let observed = broadcast_round_trip(view);

    // Assert
    assert!(!observed.mounted);
    assert!(observed.mount_appearance.is_none());
}
