use std::sync::OnceLock;

use super::*;

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

fn repository_catalogues() -> &'static LoginCatalogues {
    static CATALOGUES: OnceLock<LoginCatalogues> = OnceLock::new();
    CATALOGUES.get_or_init(|| load(&data_dir()).expect("repository login catalogues"))
}

#[test]
fn catalogue_bytes_do_not_depend_on_hash_map_order() {
    // Arrange: a second, independent load has fresh HashMap seeds.
    let first = repository_catalogues();

    // Act
    let second = load(&data_dir()).unwrap();

    // Assert
    for locale in catalogue_asset::LOCALES {
        let (a, b) = (first.get(locale).unwrap(), second.get(locale).unwrap());
        assert_eq!(a.hash, b.hash, "locale {locale:?}");
        assert!(a.frame == b.frame, "locale {locale:?} frame bytes differ");
    }
}

#[test]
fn locales_have_distinct_catalogues() {
    // Arrange
    let catalogues = repository_catalogues();

    // Act
    let zh = catalogues.get(Locale::ZhCn).unwrap().hash;
    let en = catalogues.get(Locale::En).unwrap().hash;

    // Assert
    assert_ne!(zh, en);
}

#[test]
fn client_holding_the_current_asset_gets_no_in_band_catalogue() {
    // Arrange
    let catalogues = repository_catalogues();
    let hash = catalogues.get(Locale::ZhCn).unwrap().hash;

    // Act
    let frame = catalogues.frame_for(Locale::ZhCn, hash);

    // Assert
    assert!(frame.is_none());
}

#[test]
fn older_client_gets_the_full_in_band_catalogue() {
    // Arrange
    let catalogues = repository_catalogues();

    // Act
    let frame = catalogues.frame_for(Locale::ZhCn, 0).unwrap();

    // Assert
    assert!(frame.len() > 100_000, "{} bytes", frame.len());
    assert!(xlqy3_shared::encode::is_world_snapshot_frame(&frame));
}

#[test]
fn stale_or_other_locale_asset_gets_the_full_in_band_catalogue() {
    // Arrange
    let catalogues = repository_catalogues();
    let english = catalogues.get(Locale::En).unwrap().hash;

    // Act
    let stale = catalogues.frame_for(Locale::ZhCn, 0x0bad_c0de);
    let other_locale = catalogues.frame_for(Locale::ZhCn, english);

    // Assert
    assert!(stale.is_some());
    assert!(other_locale.is_some());
}

#[test]
fn exported_asset_is_the_exact_frame_a_session_receives() {
    // Arrange
    let catalogues = repository_catalogues();
    let dir = std::env::temp_dir().join(format!(
        "xlqy-catalogue-export-{}",
        uuid::Uuid::new_v4().simple()
    ));

    // Act
    let written = write_assets(catalogues, &dir).unwrap();

    // Assert
    assert_eq!(written.len(), catalogue_asset::LOCALES.len());
    for locale in catalogue_asset::LOCALES {
        let bytes = std::fs::read(dir.join(catalogue_asset::asset_path(locale))).unwrap();
        let (hash, frame) = catalogue_asset::decode_asset(&bytes, locale).unwrap();
        let session = catalogues.get(locale).unwrap();
        assert_eq!(hash, session.hash, "locale {locale:?}");
        assert!(frame == delivered_frame(locale, &session.frame).as_slice());
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
