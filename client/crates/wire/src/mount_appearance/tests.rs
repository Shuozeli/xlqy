use crate::{apply_s2c_to_world, decode_s2c, proto::wrapper::xlqy3::proto as p, S2cKind};
use xlqy_core::{Sprite, WorldSnapshot};

fn frame(present: bool, width: u32) -> Vec<u8> {
    frame_with_offsets(present, width, &[137, 137, 138, 138, 138, 138, 138, 137])
}

fn frame_with_offsets(present: bool, width: u32, stand_offsets: &[i32]) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let base = b.create_string("mount/法师-9-女");
    let stand = b.create_vector(stand_offsets);
    let run = b.create_vector(&[142, 141, 139, 138, 137, 139, 141, 142]);
    let sprite = p::MountAppearance::create(
        &mut b,
        &p::MountAppearanceArgs {
            frame_base: Some(base),
            frame_width: width,
            frame_height: 490,
            center_x: 258,
            center_y: 361,
            directions: 8,
            frames_per_direction: 10,
            cloth_appearance: 2,
            weapon_appearance: 7,
            stand_frame_ms: 160,
            run_frame_ms: 90,
            stand_first_frame_offset_y_by_direction: Some(stand),
            run_first_frame_offset_y_by_direction: Some(run),
        },
    );
    let message = p::S2cMountAppearance::create(
        &mut b,
        &p::S2cMountAppearanceArgs {
            sprite: present.then_some(sprite),
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cMountAppearance,
            msg: Some(message.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

#[test]
fn newly_equipped_mount_refreshes_without_replacing_world_or_active_state() {
    // Arrange
    let mut world = WorldSnapshot::default();
    world.char.x = 120;
    world.char.mount = true;
    let event = decode_s2c(&frame(true, 515));
    // Act
    let changed = apply_s2c_to_world(&mut world, &event);
    // Assert
    assert!(changed);
    let sprite = world.char.mount_sprite.as_ref().unwrap();
    assert_eq!(sprite.frame_base, "mount/法师-9-女");
    assert_eq!(
        (sprite.fw, sprite.fh, sprite.cx, sprite.cy),
        (515.0, 490.0, 258.0, 361.0)
    );
    assert_eq!(sprite.extra, "cloth=2&weapon=7");
    assert_eq!(sprite.actions[1].frame_ms, 90);
    assert_eq!(world.char.x, 120);
    assert!(world.char.mount);
}

#[test]
fn unequipping_explicitly_clears_old_mount_descriptor() {
    // Arrange
    let mut world = WorldSnapshot::default();
    world.char.mount_sprite = Some(Sprite::default());
    let event = decode_s2c(&frame(false, 515));
    // Act
    apply_s2c_to_world(&mut world, &event);
    // Assert
    assert!(world.char.mount_sprite.is_none());
}

#[test]
fn malformed_mount_geometry_fails_closed() {
    // Arrange
    let bytes = frame(true, 0);
    // Act
    let event = decode_s2c(&bytes);
    // Assert
    assert!(matches!(event, S2cKind::Invalid(_)));
}

#[test]
fn mounted_actions_carry_the_rider_clothes_label_offsets() {
    // Arrange
    let mut world = WorldSnapshot::default();
    let event = decode_s2c(&frame(true, 515));

    // Act
    apply_s2c_to_world(&mut world, &event);

    // Assert: KmObj::DrawName anchors to the rider 衣服 frame per direction.
    let sprite = world.char.mount_sprite.as_ref().unwrap();
    let offsets = sprite
        .actions
        .iter()
        .map(|action| (action.name.as_str(), action.first_frame_offset_y_by_direction.clone()))
        .collect::<Vec<_>>();
    assert_eq!(
        offsets,
        [
            ("骑站", vec![137.0, 137.0, 138.0, 138.0, 138.0, 138.0, 138.0, 137.0]),
            ("骑行", vec![142.0, 141.0, 139.0, 138.0, 137.0, 139.0, 141.0, 142.0]),
        ]
    );
}

#[test]
fn a_partial_label_offset_table_fails_closed() {
    // Arrange
    let bytes = frame_with_offsets(true, 515, &[137, 137, 138]);

    // Act
    let event = decode_s2c(&bytes);

    // Assert
    assert!(matches!(event, S2cKind::Invalid(_)));
}
