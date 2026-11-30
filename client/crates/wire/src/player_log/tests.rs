use super::*;
use crate::proto::wrapper::xlqy3::proto as p;
use xlqy_core::player_log::{LogCategory, LogRequest};

fn entry<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    seq: u64,
) -> flatbuffers::WIPOffset<p::PlayerLogEntry<'a>> {
    let text = b.create_string("拾取了金创药×2");
    let subject = b.create_string("金创药");
    p::PlayerLogEntry::create(
        b,
        &p::PlayerLogEntryArgs {
            seq,
            at_unix_ms: 1_000,
            category: p::PlayerLogCategory::Drop,
            kind: p::PlayerLogKind::Pickup,
            text: Some(text),
            subject: Some(subject),
            quantity: 2,
            ..Default::default()
        },
    )
}

fn frame(append: bool) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let rows = [entry(&mut b, 9)];
    let rows = b.create_vector(&rows);
    let (msg_type, msg) = if append {
        let body = p::S2cPlayerLogAppend::create(
            &mut b,
            &p::S2cPlayerLogAppendArgs {
                entries: Some(rows),
            },
        );
        (p::AnyS2c::S2cPlayerLogAppend, body.as_union_value())
    } else {
        let body = p::S2cPlayerLogPage::create(
            &mut b,
            &p::S2cPlayerLogPageArgs {
                entries: Some(rows),
                request_before_seq: 12,
                category: p::PlayerLogCategory::Drop,
                next_before_seq: 9,
                ..Default::default()
            },
        );
        (p::AnyS2c::S2cPlayerLogPage, body.as_union_value())
    };
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type,
            msg: Some(msg),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

#[test]
fn request_encodes_cursor_limit_and_category() {
    // Arrange
    let request = LogRequest {
        before_seq: 40,
        limit: 30,
        category: LogCategory::Upgrade,
    };

    // Act
    let bytes = encode_player_log_request(request);

    // Assert
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes).expect("verify");
    let body = wrapper.msg_as_c2s_player_log_request().expect("request");
    assert_eq!(
        (body.before_seq(), body.limit(), body.category()),
        (40, 30, p::PlayerLogCategory::Upgrade)
    );
}

#[test]
fn page_decodes_entries_and_cursor() {
    // Arrange
    let bytes = frame(false);

    // Act
    let frame = decode_player_log_frame(&bytes);

    // Assert
    let Some(LogFrame::Page(page)) = frame else {
        panic!("expected a page");
    };
    assert_eq!(page.request_before_seq, 12);
    assert_eq!(page.next_before_seq, 9);
    assert_eq!(page.category, LogCategory::Drop);
    assert_eq!(page.entries[0].text, "拾取了金创药×2");
    assert_eq!(page.entries[0].subject, "金创药");
    assert_eq!(page.entries[0].quantity, 2);
}

#[test]
fn append_decodes_live_entries() {
    // Arrange
    let bytes = frame(true);

    // Act
    let frame = decode_player_log_frame(&bytes);

    // Assert
    let Some(LogFrame::Append(entries)) = frame else {
        panic!("expected an append");
    };
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].seq, 9);
    assert_eq!(entries[0].category, LogCategory::Drop);
}

#[test]
fn log_frames_are_other_kinds_for_clients_without_a_log_view() {
    // Arrange
    let bytes = frame(true);

    // Act
    let kind = crate::decode_s2c(&bytes);

    // Assert
    let crate::S2cKind::Other(value) = kind else {
        panic!("expected Other");
    };
    assert!(is_player_log_kind(value));
    assert!(!is_player_log_kind(p::AnyS2c::S2cPong.0));
    assert_eq!(decode_player_log_frame(&[3, 0, 0, 0, 1, 2, 3]), None);
}

#[test]
fn desktop_log_action_encodes_through_the_shared_client_command() {
    // Arrange
    let request = LogRequest {
        before_seq: 7,
        limit: 30,
        category: LogCategory::Death,
    };
    let action = xlqy_core::ServerAction::RequestPlayerLog(request);

    // Act
    let command = xlqy_app::ClientCommand::try_from(action).expect("typed command");
    let bytes = crate::encode_client_command(&command);

    // Assert
    assert_eq!(bytes, encode_player_log_request(request));
}
