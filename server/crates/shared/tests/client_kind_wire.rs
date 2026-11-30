//! `ClientKind` (客户端在线 / 网页端在线) is an appended wire field: new
//! clients send it on login, presence projections carry it, and frames from
//! older peers (field absent) decode as `Unspecified`.

use xlqy3_shared::encode::{decode_c2s, decode_s2c, encode_c2s, encode_s2c};
use xlqy3_shared::models::{C2sMsg, ClientKind, FriendEntry, S2cMsg};
use xlqy3_shared::proto::wrapper::xlqy3::proto as gen;

fn legacy_login_frame() -> Vec<u8> {
    // A pre-web client never sets `client_kind`.
    let mut builder = flatbuffers::FlatBufferBuilder::new();
    let account = builder.create_string("legacy");
    let password = builder.create_string("secret");
    let login = gen::C2sLogin::create(
        &mut builder,
        &gen::C2sLoginArgs {
            account: Some(account),
            password: Some(password),
            version: xlqy3_shared::LOGIN_VERSION,
            ..Default::default()
        },
    );
    let wrapper = gen::C2sWrapper::create(
        &mut builder,
        &gen::C2sWrapperArgs {
            msg_type: gen::AnyC2s::C2sLogin,
            msg: Some(login.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);
    builder.finished_data().to_vec()
}

#[test]
fn web_login_round_trips_its_client_kind() {
    // Arrange
    let login = C2sMsg::Login {
        account: "web".into(),
        password: "secret".into(),
        version: xlqy3_shared::LOGIN_VERSION,
        client_kind: ClientKind::Web,
        locale: Default::default(),
    };

    // Act
    let decoded = decode_c2s(&encode_c2s(&login)).expect("decode");

    // Assert
    assert!(matches!(
        decoded,
        C2sMsg::Login {
            client_kind: ClientKind::Web,
            ..
        }
    ));
}

#[test]
fn login_from_an_older_client_decodes_as_unspecified() {
    // Arrange
    let frame = legacy_login_frame();

    // Act
    let decoded = decode_c2s(&frame).expect("decode");

    // Assert
    assert!(matches!(
        decoded,
        C2sMsg::Login {
            client_kind: ClientKind::Unspecified,
            ..
        }
    ));
}

#[test]
fn friend_list_carries_the_friends_client_kind() {
    // Arrange
    let list = S2cMsg::FriendList {
        friends: vec![FriendEntry {
            name: "网页好友".into(),
            online: true,
            map: "杭州城".into(),
            favor: 0,
            other_favor: 0,
            online_client: ClientKind::Web,
        }],
    };

    // Act
    let decoded = decode_s2c(&encode_s2c(&list)).expect("decode");

    // Assert
    let S2cMsg::FriendList { friends } = decoded else {
        panic!("friend list expected");
    };
    assert_eq!(friends[0].online_client, ClientKind::Web);
}

#[test]
fn client_kind_values_are_append_only_wire_abi() {
    // Arrange
    let values = [
        gen::ClientKind::Unspecified.0,
        gen::ClientKind::Desktop.0,
        gen::ClientKind::Web.0,
    ];

    // Act
    let unknown = ClientKind::from_u8(200);

    // Assert
    assert_eq!(values, [0, 1, 2]);
    assert_eq!(unknown, ClientKind::Unspecified);
}

#[test]
fn presence_labels_match_the_indicator_text() {
    // Arrange
    let kinds = [
        ClientKind::Desktop,
        ClientKind::Web,
        ClientKind::Unspecified,
    ];

    // Act
    let labels = kinds.map(|kind| kind.presented().presence_label());

    // Assert
    assert_eq!(labels, ["客户端在线", "网页端在线", "客户端在线"]);
}

#[test]
fn web_registration_round_trips_its_client_kind() {
    // Arrange
    let register = C2sMsg::Register {
        account: "newweb".into(),
        password: "secret".into(),
        version: xlqy3_shared::LOGIN_VERSION,
        client_kind: ClientKind::Web,
        locale: Default::default(),
    };

    // Act
    let decoded = decode_c2s(&encode_c2s(&register)).expect("decode");

    // Assert
    assert!(matches!(
        decoded,
        C2sMsg::Register {
            client_kind: ClientKind::Web,
            ..
        }
    ));
}
