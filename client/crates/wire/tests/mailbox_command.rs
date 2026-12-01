//! HUD 邮箱 window: the typed client command reaches the wire as a
//! `C2sMailboxRequest { action, mail_id }`.

use xlqy_app::ClientCommand;
use xlqy_core::mailbox::MailboxAction;
use xlqy_wire::{encode_client_command, proto::wrapper::xlqy3::proto as p};

#[test]
fn a_claim_command_encodes_the_mailbox_request_with_its_mail_id() {
    // Arrange
    let command = ClientCommand::Mailbox(MailboxAction::Claim(42));

    // Act
    let frame = encode_client_command(&command);

    // Assert
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frame).unwrap();
    let request = wrapper
        .msg_as_c2s_mailbox_request()
        .expect("mailbox request");
    assert_eq!(request.action(), p::MailboxAction::Claim);
    assert_eq!(request.mail_id(), 42);
}

#[test]
fn a_claim_all_command_encodes_the_same_frame_as_the_mailbox_encoder() {
    // Arrange
    let command = ClientCommand::Mailbox(MailboxAction::ClaimAll);

    // Act
    let frame = encode_client_command(&command);

    // Assert
    assert_eq!(frame, xlqy_wire::encode_mailbox_request(&MailboxAction::ClaimAll));
}
