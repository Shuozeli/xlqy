//! HUD 活动 shortcuts: the typed client command reaches the wire as a
//! `C2sWelfareRequest { OpenAmbassador, key: page }`.

use xlqy_app::ClientCommand;
use xlqy_core::activity_shortcuts::ActivityShortcut;
use xlqy_wire::{encode_client_command, proto::wrapper::xlqy3::proto as p};

#[test]
fn a_shortcut_command_encodes_the_open_ambassador_request_with_its_page() {
    // Arrange
    let command = ClientCommand::Welfare(ActivityShortcut::Dungeon.request());

    // Act
    let frame = encode_client_command(&command);

    // Assert
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frame).unwrap();
    let request = wrapper
        .msg_as_c2s_welfare_request()
        .expect("welfare request");
    assert_eq!(request.action(), p::WelfareAction::OpenAmbassador);
    assert_eq!(request.key(), Some("tower"));
    assert_eq!(request.tier(), 0);
}
