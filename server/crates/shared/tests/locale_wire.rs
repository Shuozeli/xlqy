//! `Locale` (i18n Phase 0) is an appended field of `C2sLogin`/`C2sRegister`:
//! new clients send it, frames from older clients (field absent) decode as
//! Chinese, and an unknown value survives decoding so login can refuse it.

use xlqy3_shared::encode::{decode_c2s, encode_c2s};
use xlqy3_shared::i18n::{Locale, RequestedLocale};
use xlqy3_shared::models::{C2sMsg, ClientKind};
use xlqy3_shared::proto::wrapper::xlqy3::proto as gen;

fn legacy_register_frame() -> Vec<u8> {
    let mut builder = flatbuffers::FlatBufferBuilder::new();
    let account = builder.create_string("legacy");
    let password = builder.create_string("secret");
    let register = gen::C2sRegister::create(
        &mut builder,
        &gen::C2sRegisterArgs {
            account: Some(account),
            password: Some(password),
            version: xlqy3_shared::LOGIN_VERSION,
            client_kind: gen::ClientKind::Desktop,
            ..Default::default()
        },
    );
    let wrapper = gen::C2sWrapper::create(
        &mut builder,
        &gen::C2sWrapperArgs {
            msg_type: gen::AnyC2s::C2sRegister,
            msg: Some(register.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);
    builder.finished_data().to_vec()
}

fn login(locale: RequestedLocale) -> C2sMsg {
    C2sMsg::Login {
        account: "player".into(),
        password: "secret".into(),
        version: xlqy3_shared::LOGIN_VERSION,
        client_kind: ClientKind::Web,
        locale,
    }
}

#[test]
fn english_login_round_trips_its_locale() {
    // Arrange
    let message = login(RequestedLocale::of(Locale::En));

    // Act
    let decoded = decode_c2s(&encode_c2s(&message)).expect("decode");

    // Assert
    let C2sMsg::Login { locale, .. } = decoded else {
        panic!("expected login");
    };
    assert_eq!(locale.resolve(), Some(Locale::En));
}

#[test]
fn registration_from_an_older_client_is_chinese() {
    // Arrange
    let frame = legacy_register_frame();

    // Act
    let decoded = decode_c2s(&frame).expect("decode");

    // Assert
    let C2sMsg::Register { locale, .. } = decoded else {
        panic!("expected register");
    };
    assert_eq!(locale, RequestedLocale(0));
    assert_eq!(locale.resolve(), Some(Locale::ZhCn));
}

#[test]
fn unknown_locale_value_reaches_login_unresolved() {
    // Arrange
    let message = login(RequestedLocale(7));

    // Act
    let decoded = decode_c2s(&encode_c2s(&message)).expect("decode");

    // Assert
    let C2sMsg::Login { locale, .. } = decoded else {
        panic!("expected login");
    };
    assert_eq!(locale, RequestedLocale(7));
    assert_eq!(locale.resolve(), None);
}
