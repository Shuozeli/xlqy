use crate::{encode_client_command, proto::wrapper::xlqy3::proto as p};
use xlqy_app::{companions::CompanionCommand, ClientCommand};

#[test]
fn production_command_encoder_carries_companion_identity_and_map() {
    // Arrange
    let command = ClientCommand::Companion(CompanionCommand::Attack {
        map_id: "试炼幻境".into(),
        target_id: "entity/enemy/1".into(),
    });
    // Act
    let bytes = encode_client_command(&command);
    // Assert
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes).unwrap();
    assert_eq!(wrapper.msg_type(), p::AnyC2s::C2sCompanionAttack);
    let message = wrapper.msg_as_c2s_companion_attack().unwrap();
    assert_eq!(message.map_id(), Some("试炼幻境"));
    assert_eq!(message.target_id(), Some("entity/enemy/1"));
}

#[test]
fn production_command_encoder_uses_companion_not_owner_movement() {
    // Arrange
    let command = ClientCommand::Companion(CompanionCommand::Move {
        map_id: "试炼幻境".into(),
        x: 224,
        y: 80,
    });
    // Act
    let bytes = encode_client_command(&command);
    // Assert
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes).unwrap();
    assert_eq!(wrapper.msg_type(), p::AnyC2s::C2sCompanionMove);
    let message = wrapper.msg_as_c2s_companion_move().unwrap();
    assert_eq!(message.map_id(), Some("试炼幻境"));
    assert_eq!((message.x(), message.y()), (224, 80));
}

#[test]
fn production_command_encoder_carries_the_plain_click_combat_object() {
    // Arrange
    let command = ClientCommand::Companion(CompanionCommand::CombatObject {
        map_id: "试炼幻境".into(),
        target_id: "entity/enemy/1".into(),
    });
    // Act
    let bytes = encode_client_command(&command);
    // Assert
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes).unwrap();
    assert_eq!(wrapper.msg_type(), p::AnyC2s::C2sCombatObject);
    let message = wrapper.msg_as_c2s_combat_object().unwrap();
    assert_eq!(message.map_id(), Some("试炼幻境"));
    assert_eq!(message.target_id(), Some("entity/enemy/1"));
}
