use super::*;
use crate::encode::{encode_c2s, encode_c2s_with_catalogue_hash};
use crate::i18n::RequestedLocale;
use crate::models::{C2sMsg, ClientKind};

fn catalogue_frame() -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let name = b.create_string("红升散");
    let item = p::SnapItemDef::create(
        &mut b,
        &p::SnapItemDefArgs {
            name: Some(name),
            ..Default::default()
        },
    );
    let items = b.create_vector(&[item]);
    let catalogue = p::S2cCatalogue::create(
        &mut b,
        &p::S2cCatalogueArgs {
            item_defs: Some(items),
            ..Default::default()
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cCatalogue,
            msg: Some(catalogue.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

fn login(locale: Locale) -> C2sMsg {
    C2sMsg::Login {
        account: "a".into(),
        password: "b".into(),
        version: crate::LOGIN_VERSION,
        client_kind: ClientKind::Web,
        locale: RequestedLocale::of(locale),
    }
}

#[test]
fn content_hash_is_fnv1a_64() {
    // Arrange
    let inputs: [&[u8]; 2] = [b"", b"a"];

    // Act
    let hashes = inputs.map(content_hash);

    // Assert
    assert_eq!(hashes, [0xcbf2_9ce4_8422_2325, 0xaf63_dc4c_8601_ec8c]);
}

#[test]
fn asset_round_trips_the_exact_frame_and_its_hash() {
    // Arrange
    let frame = catalogue_frame();
    let file = encode_asset(Locale::En, &frame);

    // Act
    let (hash, decoded) = decode_asset(&file, Locale::En).unwrap();

    // Assert
    assert_eq!(decoded, frame.as_slice());
    assert_eq!(hash, content_hash(&frame));
}

#[test]
fn asset_with_a_changed_byte_fails_closed() {
    // Arrange
    let frame = catalogue_frame();
    let mut file = encode_asset(Locale::ZhCn, &frame);
    let name_at = file
        .windows("红升散".len())
        .position(|window| window == "红升散".as_bytes())
        .unwrap();
    file[name_at] ^= 0x01;

    // Act
    let error = decode_asset(&file, Locale::ZhCn).unwrap_err();

    // Assert
    assert!(error.to_string().contains("hash mismatch"), "{error:#}");
}

#[test]
fn asset_of_another_locale_fails_closed() {
    // Arrange
    let file = encode_asset(Locale::ZhCn, &catalogue_frame());

    // Act
    let error = decode_asset(&file, Locale::En).unwrap_err();

    // Assert
    assert!(error.to_string().contains("locale"), "{error:#}");
}

#[test]
fn truncated_asset_fails_closed() {
    // Arrange
    let file = encode_asset(Locale::ZhCn, &catalogue_frame());

    // Act
    let result = decode_asset(&file[..file.len() / 2], Locale::ZhCn);

    // Assert
    assert!(result.is_err());
}

#[test]
fn asset_whose_frame_is_not_a_catalogue_fails_closed() {
    // Arrange
    let frame = crate::encode::encode_s2c(&crate::models::S2cMsg::LoginFail { reason: "x".into() });
    let file = encode_asset(Locale::ZhCn, &frame);

    // Act
    let error = decode_asset(&file, Locale::ZhCn).unwrap_err();

    // Assert
    assert!(
        error.to_string().contains("not an S2cCatalogue"),
        "{error:#}"
    );
}

#[test]
fn login_register_resume_and_set_locale_carry_the_requested_hash() {
    // Arrange
    let messages = [
        login(Locale::ZhCn),
        C2sMsg::Register {
            account: "a".into(),
            password: "b".into(),
            version: crate::LOGIN_VERSION,
            client_kind: ClientKind::Web,
            locale: RequestedLocale::of(Locale::En),
        },
        C2sMsg::Resume {
            token: "t".into(),
            version: crate::LOGIN_VERSION,
            client_kind: ClientKind::Web,
            locale: RequestedLocale::of(Locale::ZhCn),
        },
        C2sMsg::SetLocale {
            locale: RequestedLocale::of(Locale::En),
        },
    ];

    // Act
    let hashes: Vec<u64> = messages
        .iter()
        .map(|message| requested_hash(&encode_c2s_with_catalogue_hash(message, 0x1234_5678_9abc)))
        .collect();

    // Assert
    assert_eq!(hashes, vec![0x1234_5678_9abc; 4]);
}

#[test]
fn older_client_frames_request_no_asset() {
    // Arrange
    let frame = encode_c2s(&login(Locale::ZhCn));

    // Act
    let hash = requested_hash(&frame);

    // Assert
    assert_eq!(hash, 0);
}

#[test]
fn hash_field_does_not_change_the_decoded_login() {
    // Arrange
    let message = login(Locale::En);

    // Act
    let decoded = crate::encode::decode_c2s(&encode_c2s_with_catalogue_hash(&message, 77)).unwrap();

    // Assert
    assert_eq!(format!("{decoded:?}"), format!("{message:?}"));
}

#[test]
fn every_exported_locale_has_its_own_asset_path() {
    // Arrange / Act
    let paths: Vec<&str> = LOCALES.iter().map(|locale| asset_path(*locale)).collect();

    // Assert
    assert_eq!(paths, vec!["catalogue/zh-cn.fbs", "catalogue/en.fbs"]);
}
