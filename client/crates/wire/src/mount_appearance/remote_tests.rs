//! A nearby player who mounts or dismounts while observed (source
//! NM_SPC_CHANGE) switches sprite through the incremental NpcView path.
use crate::{apply_s2c_to_world, decode_s2c, proto::wrapper::xlqy3::proto as p};
use xlqy_core::WorldSnapshot;

const STAND_LABELS: [i32; 8] = [-92, -92, -91, -91, -90, -91, -91, -92];
const RUN_LABELS: [i32; 8] = [-95, -94, -93, -92, -92, -93, -94, -95];

enum Composite {
    Absent,
    Valid,
    PartialLabels,
}

fn npc_changed(mounted: bool, composite: Composite) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let mount_appearance = match composite {
        Composite::Absent => None,
        Composite::Valid | Composite::PartialLabels => {
            let base = b.create_string("mount/道士-8-女");
            let stand_labels = match composite {
                Composite::PartialLabels => &STAND_LABELS[..7],
                _ => &STAND_LABELS[..],
            };
            let stand = b.create_vector(stand_labels);
            let run = b.create_vector(&RUN_LABELS);
            Some(p::MountAppearance::create(
                &mut b,
                &p::MountAppearanceArgs {
                    frame_base: Some(base),
                    frame_width: 640,
                    frame_height: 540,
                    directions: 8,
                    frames_per_direction: 10,
                    center_x: 320,
                    center_y: 292,
                    cloth_appearance: 3,
                    weapon_appearance: 9,
                    stand_frame_ms: 160,
                    run_frame_ms: 80,
                    stand_first_frame_offset_y_by_direction: Some(stand),
                    run_first_frame_offset_y_by_direction: Some(run),
                },
            ))
        }
    };
    let id = b.create_string("entity/player/骑手");
    let name = b.create_string("骑手");
    let guild = b.create_string("青龙帮");
    let npc = p::NpcView::create(
        &mut b,
        &p::NpcViewArgs {
            id: Some(id),
            name: Some(name),
            guild_name: Some(guild),
            x: 400,
            y: 300,
            entity_kind: p::EntityKind::Player,
            state: if mounted {
                p::EntityState::MountedStand
            } else {
                p::EntityState::Stand
            },
            profession: 2,
            gender: 1,
            mounted,
            mount_id: 8,
            cloth_appearance: 3,
            weapon_appearance: 9,
            cloth_class: 2,
            weapon_class: 4,
            mount_appearance,
            ..Default::default()
        },
    );
    let changed = p::S2cNpcChanged::create(&mut b, &p::S2cNpcChangedArgs { npc: Some(npc) });
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cNpcChanged,
            msg: Some(changed.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

fn observed_walking() -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    apply_s2c_to_world(&mut world, &decode_s2c(&npc_changed(false, Composite::Absent)));
    world
}

#[test]
fn an_observed_player_who_mounts_switches_to_the_mounted_composite() {
    // Arrange
    let mut world = observed_walking();
    let event = decode_s2c(&npc_changed(true, Composite::Valid));

    // Act
    apply_s2c_to_world(&mut world, &event);

    // Assert
    let rider = &world.entities[0];
    let sprite = rider.sprite.as_ref().expect("mounted composite");
    assert_eq!(sprite.frame_base, "mount/道士-8-女");
    assert_eq!((sprite.fw, sprite.fh, sprite.cx, sprite.cy), (640.0, 540.0, 320.0, 292.0));
    assert_eq!(sprite.extra, "cloth=3&weapon=9&cloth_class=2&weapon_class=4");
    let labels = |name: &str| {
        sprite
            .actions
            .iter()
            .find(|action| action.name == name)
            .map(|action| action.first_frame_offset_y_by_direction.clone())
    };
    assert_eq!(labels("骑站"), Some(STAND_LABELS.map(|v| v as f32).to_vec()));
    assert_eq!(labels("骑行"), Some(RUN_LABELS.map(|v| v as f32).to_vec()));
    assert_eq!(rider.guild_name, "青龙帮");
}

#[test]
fn an_observed_player_who_dismounts_switches_back_to_the_walking_paper_doll() {
    // Arrange
    let mut world = observed_walking();
    apply_s2c_to_world(&mut world, &decode_s2c(&npc_changed(true, Composite::Valid)));
    let event = decode_s2c(&npc_changed(false, Composite::Absent));

    // Act
    apply_s2c_to_world(&mut world, &event);

    // Assert
    let sprite = world.entities[0].sprite.as_ref().expect("walking paper doll");
    assert_eq!(sprite.frame_base, "player/taoist-female");
    assert!(sprite.actions.iter().any(|action| action.name == "站立"));
}

#[test]
fn a_mounted_view_without_its_composite_fails_closed() {
    // Arrange
    let frame = npc_changed(true, Composite::Absent);

    // Act
    let event = decode_s2c(&frame);

    // Assert
    match event {
        crate::S2cKind::NpcChanged(entity) => assert!(entity.sprite.is_none()),
        _ => panic!("NpcChanged must decode as an entity upsert"),
    }
}

#[test]
fn a_mounted_view_with_a_partial_label_table_fails_closed() {
    // Arrange
    let frame = npc_changed(true, Composite::PartialLabels);

    // Act
    let event = decode_s2c(&frame);

    // Assert
    match event {
        crate::S2cKind::NpcChanged(entity) => assert!(entity.sprite.is_none()),
        _ => panic!("NpcChanged must decode as an entity upsert"),
    }
}
