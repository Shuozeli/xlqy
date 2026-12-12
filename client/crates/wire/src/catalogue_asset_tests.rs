use super::*;
use flatbuffers::FlatBufferBuilder;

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

fn pong_frame() -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let pong = p::S2cPong::create(&mut b, &p::S2cPongArgs { nonce: 7 });
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cPong,
            msg: Some(pong.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

/// The server's `encode_asset`, rebuilt from the schema.
fn asset(locale: Locale, frame: &[u8], hash: u64) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let bytes = b.create_vector(frame);
    let root = p::CatalogueAsset::create(
        &mut b,
        &p::CatalogueAssetArgs {
            format_version: FORMAT_VERSION,
            locale: p::Locale(locale.wire_value()),
            content_hash: hash,
            frame: Some(bytes),
        },
    );
    b.finish_minimal(root);
    b.finished_data().to_vec()
}

#[test]
fn content_hash_matches_the_server_fnv1a_64() {
    // Arrange
    let inputs: [&[u8]; 2] = [b"", b"a"];

    // Act
    let hashes = inputs.map(content_hash);

    // Assert
    assert_eq!(hashes, [0xcbf2_9ce4_8422_2325, 0xaf63_dc4c_8601_ec8c]);
}

#[test]
fn verified_asset_yields_the_catalogue_frame() {
    // Arrange
    let frame = catalogue_frame();
    let file = asset(Locale::ZhCn, &frame, content_hash(&frame));

    // Act
    let (hash, decoded) = decode_asset(&file, Locale::ZhCn).unwrap();

    // Assert
    assert_eq!(hash, content_hash(&frame));
    assert!(matches!(
        crate::decode_s2c(decoded),
        crate::S2cKind::Catalogue(items, ..) if items.len() == 1
    ));
}

#[test]
fn asset_with_a_wrong_hash_fails_closed() {
    // Arrange
    let frame = catalogue_frame();
    let file = asset(Locale::ZhCn, &frame, content_hash(&frame) ^ 1);

    // Act
    let result = decode_asset(&file, Locale::ZhCn);

    // Assert
    assert_eq!(result, Err(AssetRejection::HashMismatch));
}

#[test]
fn asset_of_another_locale_fails_closed() {
    // Arrange
    let frame = catalogue_frame();
    let file = asset(Locale::En, &frame, content_hash(&frame));

    // Act
    let result = decode_asset(&file, Locale::ZhCn);

    // Assert
    assert_eq!(result, Err(AssetRejection::Locale(2)));
}

#[test]
fn garbage_fails_closed() {
    // Arrange
    let file = b"not a flatbuffer at all".to_vec();

    // Act
    let result = decode_asset(&file, Locale::ZhCn);

    // Assert
    assert!(result.is_err());
}

#[test]
fn frame_that_is_not_a_catalogue_fails_closed() {
    // Arrange
    let frame = crate::encode_ping(7);
    let file = asset(Locale::ZhCn, &frame, content_hash(&frame));

    // Act
    let result = decode_asset(&file, Locale::ZhCn);

    // Assert
    assert_eq!(result, Err(AssetRejection::NotACatalogue));
}

#[test]
fn login_names_the_installed_catalogue_hash() {
    // Arrange
    let hash = 0x0123_4567_89ab_cdef;

    // Act
    let frame = crate::i18n_link::encode_login_with_catalogue(
        "a",
        "b",
        crate::LOGIN_VERSION,
        xlqy_core::OnlineClient::Web,
        Locale::En,
        hash,
    );

    // Assert
    let login = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frame)
        .unwrap()
        .msg_as_c2s_login()
        .unwrap();
    assert_eq!(login.catalogue_hash(), hash);
    assert_eq!(login.locale().0, Locale::En.wire_value());
}

#[test]
fn plain_login_requests_the_in_band_catalogue() {
    // Arrange / Act
    let frame = crate::encode_login_localized(
        "a",
        "b",
        crate::LOGIN_VERSION,
        xlqy_core::OnlineClient::Web,
        Locale::ZhCn,
    );

    // Assert
    let login = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frame)
        .unwrap()
        .msg_as_c2s_login()
        .unwrap();
    assert_eq!(login.catalogue_hash(), 0);
}

#[test]
fn resume_and_set_locale_name_the_installed_catalogue_hash() {
    // Arrange
    let hash = 42;

    // Act
    let resume = crate::resume_link::encode_resume_with_catalogue(
        "token",
        crate::LOGIN_VERSION,
        xlqy_core::OnlineClient::Web,
        Locale::ZhCn,
        hash,
    );
    let set_locale = crate::i18n_link::encode_set_locale_with_catalogue(Locale::En, hash);

    // Assert
    let resume = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&resume).unwrap();
    let set_locale = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&set_locale).unwrap();
    assert_eq!(resume.msg_as_c2s_resume().unwrap().catalogue_hash(), hash);
    assert_eq!(
        set_locale.msg_as_c2s_set_locale().unwrap().catalogue_hash(),
        hash
    );
}

#[test]
fn locales_have_distinct_asset_paths() {
    // Arrange / Act
    let paths = [asset_path(Locale::ZhCn), asset_path(Locale::En)];

    // Assert
    assert_eq!(paths, ["catalogue/zh-cn.fbs", "catalogue/en.fbs"]);
}

#[test]
fn catalogue_frame_is_recognised_by_its_union_type() {
    // Arrange
    let frame = catalogue_frame();

    // Act
    let recognised = is_catalogue_frame(&frame);

    // Assert
    assert!(recognised);
}

#[test]
fn other_frames_and_garbage_are_not_catalogues() {
    // Arrange
    let pong = pong_frame();
    let garbage: [&[u8]; 3] = [b"", &[1, 2, 3], &[255; 16]];

    // Act
    let pong_recognised = is_catalogue_frame(&pong);
    let garbage_recognised = garbage.map(is_catalogue_frame);

    // Assert
    assert!(!pong_recognised);
    assert_eq!(garbage_recognised, [false; 3]);
}

#[test]
fn in_band_record_round_trips_against_the_same_asset() {
    // Arrange
    let frame = catalogue_frame();
    let record = encode_in_band_record(Locale::ZhCn, 0x1234, &frame);

    // Act
    let decoded = decode_in_band_record(&record, Locale::ZhCn, 0x1234);

    // Assert
    assert_eq!(decoded, Some((content_hash(&frame), frame.as_slice())));
}

#[test]
fn in_band_record_is_ignored_after_the_asset_changes() {
    // Arrange
    let record = encode_in_band_record(Locale::ZhCn, 0x1234, &catalogue_frame());

    // Act
    let decoded = decode_in_band_record(&record, Locale::ZhCn, 0x5678);

    // Assert
    assert_eq!(decoded, None);
}

#[test]
fn in_band_record_of_another_locale_is_ignored() {
    // Arrange
    let record = encode_in_band_record(Locale::En, 0x1234, &catalogue_frame());

    // Act
    let decoded = decode_in_band_record(&record, Locale::ZhCn, 0x1234);

    // Assert
    assert_eq!(decoded, None);
}

#[test]
fn corrupted_in_band_record_is_ignored() {
    // Arrange
    let mut record = encode_in_band_record(Locale::ZhCn, 0x1234, &catalogue_frame());
    let last = record.len() - 8;
    record[last] ^= 0xff;

    // Act
    let decoded = decode_in_band_record(&record, Locale::ZhCn, 0x1234);

    // Assert
    assert_eq!(decoded, None);
}
