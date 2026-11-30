use super::*;
use xlqy_core::Entity;

fn s2c_jump() -> Vec<u8> {
    let mut builder = FlatBufferBuilder::new();
    let id = builder.create_string("entity/player/远方");
    let jump = p::S2cPlayerJump::create(
        &mut builder,
        &p::S2cPlayerJumpArgs {
            entity_id: Some(id),
            from_x: 100,
            from_y: 100,
            to_x: 500,
            to_y: 100,
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cPlayerJump,
            msg: Some(jump.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);
    builder.finished_data().to_vec()
}

#[test]
fn jump_request_encodes_the_source_fields() {
    // Arrange
    let (x, y, dest_x, dest_y) = (320, 160, 520, 200);

    // Act
    let bytes = encode_jump(x, y, dest_x, dest_y);

    // Assert
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes).unwrap();
    let jump = wrapper.msg_as_c2s_jump().unwrap();
    assert_eq!(
        (jump.x(), jump.y(), jump.dest_x(), jump.dest_y()),
        (320, 160, 520, 200)
    );
}

#[test]
fn player_jump_decodes_into_the_typed_broadcast() {
    // Arrange
    let bytes = s2c_jump();

    // Act
    let decoded = crate::decode_s2c(&bytes);

    // Assert
    assert!(matches!(
        decoded,
        S2cKind::PlayerJump(PlayerJump { ref entity_id, from: (100, 100), to: (500, 100) })
            if entity_id == "entity/player/远方"
    ));
}

#[test]
fn applying_a_jump_moves_the_world_copy_to_the_source_landing_point() {
    // Arrange
    let mut world = WorldSnapshot::default();
    world.entities.push(Entity {
        id: "entity/player/远方".into(),
        kind: "player".into(),
        x: 100,
        y: 100,
        appearance_action: 20,
        ..Default::default()
    });
    let jump = PlayerJump {
        entity_id: "entity/player/远方".into(),
        from: (100, 100),
        to: (500, 100),
    };

    // Act
    let changed = apply(&mut world, &jump);

    // Assert: seven eighths of the 400-unit jump.
    assert!(changed);
    assert_eq!((world.entities[0].x, world.entities[0].y), (450, 100));
    assert_eq!(world.entities[0].appearance_action, 0);
}

#[test]
fn applying_a_jump_for_an_unseen_or_motionless_actor_changes_nothing() {
    // Arrange
    let mut world = WorldSnapshot::default();
    let unseen = PlayerJump {
        entity_id: "entity/player/无人".into(),
        from: (100, 100),
        to: (500, 100),
    };
    let motionless = PlayerJump {
        to: (100, 100),
        ..unseen.clone()
    };

    // Act
    let changed = [apply(&mut world, &unseen), apply(&mut world, &motionless)];

    // Assert
    assert_eq!(changed, [false, false]);
}
