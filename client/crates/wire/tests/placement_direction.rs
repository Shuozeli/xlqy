use xlqy_core::WorldSnapshot;
use xlqy_wire::{apply_s2c_to_world, decode_s2c, proto::wrapper::xlqy3::proto as p, S2cKind};

fn frame(direction: Option<u8>, snapshot: bool) -> Vec<u8> {
    let mut builder = flatbuffers::FlatBufferBuilder::new();
    let map = builder.create_string("试炼幻境");
    let (kind, value) = if snapshot {
        let character = p::SnapChar::create(
            &mut builder,
            &p::SnapCharArgs {
                x: 6090,
                y: 7145,
                map: Some(map),
                direction,
                ..Default::default()
            },
        );
        let value = p::S2cWorldSnapshot::create(
            &mut builder,
            &p::S2cWorldSnapshotArgs {
                char: Some(character),
                ..Default::default()
            },
        );
        (p::AnyS2c::S2cWorldSnapshot, value.as_union_value())
    } else {
        let value = p::S2cEnterMap::create(
            &mut builder,
            &p::S2cEnterMapArgs {
                x: 6090,
                y: 7145,
                map_id: Some(map),
                direction,
                ..Default::default()
            },
        );
        (p::AnyS2c::S2cEnterMap, value.as_union_value())
    };
    let wrapper = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: kind,
            msg: Some(value),
            ..Default::default()
        },
    );
    builder.finish_size_prefixed(wrapper, None);
    builder.finished_data().to_vec()
}

#[test]
fn all_source_facings_survive_both_placement_message_types() {
    for snapshot in [false, true] {
        for direction in 0..8 {
            // Arrange
            let bytes = frame(Some(direction), snapshot);
            let mut world = WorldSnapshot::default();
            // Act
            let event = decode_s2c(&bytes);
            let changed = apply_s2c_to_world(&mut world, &event);
            // Assert
            assert!(changed);
            assert_eq!(world.char.direction, Some(direction));
            assert_eq!(
                (world.char.map.as_str(), world.char.x, world.char.y),
                ("试炼幻境", 6090, 7145)
            );
        }
    }
}

#[test]
fn absent_legacy_direction_is_not_fabricated_as_zero() {
    for snapshot in [false, true] {
        // Arrange
        let bytes = frame(None, snapshot);
        let mut world = WorldSnapshot::default();
        world.char.direction = Some(5);
        // Act
        let event = decode_s2c(&bytes);
        apply_s2c_to_world(&mut world, &event);
        // Assert
        assert_eq!(world.char.direction, None);
    }
}

#[test]
fn malformed_direction_is_rejected_without_mutating_the_world() {
    for snapshot in [false, true] {
        for direction in [8, 255] {
            // Arrange
            let bytes = frame(Some(direction), snapshot);
            let mut world = WorldSnapshot::default();
            world.char.direction = Some(5);
            // Act
            let event = decode_s2c(&bytes);
            let changed = apply_s2c_to_world(&mut world, &event);
            // Assert
            assert!(
                matches!(event, S2cKind::Invalid(ref reason) if reason == "invalid placement direction")
            );
            assert!(!changed);
            assert_eq!(world.char.direction, Some(5));
        }
    }
}
