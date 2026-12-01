use super::*;

/// A server-shaped status frame built with the generated builders.
fn status_frame() -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let name = b.create_string("坐骑灵羽");
    let reward = p::MailReward::create(&mut b, &p::MailRewardArgs { kind: p::MailRewardKind(0), name: Some(name), count: 4 });
    let rewards = b.create_vector(&[reward]);
    let title = b.create_string("御风台通关奖励");
    let body = b.create_string("评分S");
    let sender = b.create_string("活动大使");
    let row = p::MailRow::create(
        &mut b,
        &p::MailRowArgs { id: 3, title: Some(title), body: Some(body), sender: Some(sender), sent_ms: 99, read: false, claimed: false, rewards: Some(rewards) },
    );
    let mails = b.create_vector(&[row]);
    let message = b.create_string("");
    let status = p::S2cMailboxStatus::create(
        &mut b,
        &p::S2cMailboxStatusArgs { result: p::MailboxResult(0), message: Some(message), unclaimed: 1, unread: 1, mails: Some(mails) },
    );
    let wrapper = p::S2cWrapper::create(&mut b, &p::S2cWrapperArgs { msg_type: p::AnyS2c::S2cMailboxStatus, msg: Some(status.as_union_value()) });
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

#[test]
fn a_status_frame_decodes_into_the_client_model() {
    // Arrange
    let frame = status_frame();

    // Act
    let status = decode_mailbox_frame(&frame).expect("status");

    // Assert
    assert!(status.attention());
    assert_eq!(status.mails.len(), 1);
    assert_eq!(status.mails[0].title, "御风台通关奖励");
    assert!(status.mails[0].claimable());
    assert_eq!(status.mails[0].rewards[0].label(), "坐骑灵羽×4");
}

#[test]
fn a_claim_request_names_the_mail() {
    // Arrange
    let action = MailboxAction::Claim(3);

    // Act
    let frame = encode_mailbox_request(&action);

    // Assert
    let w = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frame).expect("wrapper");
    let request = w.msg_as_c2s_mailbox_request().expect("request");
    assert_eq!((request.action().0, request.mail_id()), (2, 3));
}

#[test]
fn other_frames_are_not_mailbox_frames() {
    // Arrange
    let frame = status_frame();
    let kind = flatbuffers::size_prefixed_root::<p::S2cWrapper>(&frame).unwrap().msg_type().0;

    // Act
    let truncated = decode_mailbox_frame(&frame[..frame.len() / 2]);

    // Assert
    assert!(is_mailbox_kind(kind));
    assert!(!is_mailbox_kind(p::AnyS2c::S2cWelfareStatus.0));
    assert!(truncated.is_none());
}
