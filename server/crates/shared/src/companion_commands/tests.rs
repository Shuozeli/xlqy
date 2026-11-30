use crate::{
    encode::{decode_c2s, encode_c2s},
    models::C2sMsg,
    proto::wrapper::xlqy3::proto as p,
};

#[test]
fn selected_character_companion_commands_roundtrip() {
    // Arrange
    let attack = C2sMsg::CompanionAttack {
        map_id: "map".into(),
        target_id: "enemy".into(),
    };
    let movement = C2sMsg::CompanionMove {
        map_id: "map".into(),
        x: 224,
        y: 80,
    };
    // Act
    let decoded_attack = decode_c2s(&encode_c2s(&attack)).unwrap();
    let decoded_move = decode_c2s(&encode_c2s(&movement)).unwrap();
    // Assert
    assert!(
        matches!(decoded_attack, C2sMsg::CompanionAttack { map_id, target_id }
        if map_id == "map" && target_id == "enemy")
    );
    assert!(
        matches!(decoded_move, C2sMsg::CompanionMove { map_id, x: 224, y: 80 } if map_id == "map")
    );
}

#[test]
fn missing_empty_and_oversized_identities_fail_closed() {
    for value in [None, Some("".to_owned()), Some("x".repeat(513))] {
        // Arrange
        let mut b = flatbuffers::FlatBufferBuilder::new();
        let value = value.as_ref().map(|value| b.create_string(value));
        let message = p::C2sCompanionAttack::create(
            &mut b,
            &p::C2sCompanionAttackArgs {
                map_id: value,
                target_id: value,
            },
        );
        let wrapper = p::C2sWrapper::create(
            &mut b,
            &p::C2sWrapperArgs {
                msg_type: p::AnyC2s::C2sCompanionAttack,
                msg: Some(message.as_union_value()),
            },
        );
        b.finish_size_prefixed(wrapper, None);
        // Act
        let result = decode_c2s(b.finished_data());
        // Assert
        assert!(result.is_err());
    }
}

#[test]
fn missing_companion_payload_and_truncated_frames_are_rejected() {
    // Arrange
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let wrapper = p::C2sWrapper::create(
        &mut b,
        &p::C2sWrapperArgs {
            msg_type: p::AnyC2s::C2sCompanionMove,
            msg: None,
        },
    );
    b.finish_size_prefixed(wrapper, None);
    let bytes = encode_c2s(&C2sMsg::CompanionMove {
        map_id: "map".into(),
        x: 32,
        y: 16,
    });
    // Act / Assert
    assert!(decode_c2s(b.finished_data()).is_err());
    for length in [0, 3, 8, bytes.len() / 2] {
        assert!(decode_c2s(&bytes[..length]).is_err());
    }
}

#[test]
fn combat_object_roundtrips_selection_and_clear() {
    for target in ["enemy", ""] {
        // Arrange
        let message = C2sMsg::CombatObject {
            map_id: "map".into(),
            target_id: target.into(),
        };
        // Act
        let decoded = decode_c2s(&encode_c2s(&message)).unwrap();
        // Assert
        assert!(matches!(decoded, C2sMsg::CombatObject { map_id, target_id }
            if map_id == "map" && target_id == target));
    }
}
