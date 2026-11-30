use std::path::PathBuf;
use std::sync::Arc;

use super::*;
use crate::net::local_assets::PackageAssets;

fn source_package() -> PackageAssets {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../assets");
    PackageAssets::from_entries(&root, &[]).expect("checkout assets/ package")
}

/// What the wasm reader does: resolve the files a request needs, load each
/// one by its relative path (there over HTTP, here from disk), then render.
fn render_through_memory(uri: &str, package: &PackageAssets) -> (Vec<String>, Vec<u8>) {
    let request = PackageRequest::parse(uri).unwrap();
    let mut memory = MemoryPackage::default();
    let mut fetched = Vec::new();
    for reference in request.required().unwrap() {
        let relative = relative_path(reference).unwrap();
        assert!(!memory.contains(&relative), "required() deduplicates");
        let bytes = package.read(reference).unwrap();
        memory.insert(relative.clone(), Arc::new(bytes)).unwrap();
        fetched.push(relative);
    }
    (fetched, request.render(&memory).unwrap())
}

#[test]
fn relative_paths_cover_registry_static_and_sheet_references() {
    // Arrange
    let references = [
        AssetReference::RegistryId("00WxFt"),
        AssetReference::Static("/png/source/tile/杭州城/0001.png"),
        AssetReference::Static("/static/mounts/sheets/a.png"),
        AssetReference::ActorSheet(ActorCategory::Pet, "abc123"),
    ];

    // Act
    let paths: Vec<_> = references.map(relative_path).into();

    // Assert
    assert_eq!(
        paths,
        [
            Ok("ui/items/icon-gold_f001.png".to_owned()),
            Ok("tiles/杭州城/0001.png".to_owned()),
            Ok("mounts/sheets/a.png".to_owned()),
            Ok("pets/sheets/abc123.png".to_owned()),
        ]
    );
}

#[test]
fn unknown_registry_id_and_traversal_fail_closed() {
    // Arrange
    let unknown = AssetReference::RegistryId("not-a-registry-id");
    let traversal = AssetReference::Static("assets/../server/secret.png");

    // Act
    let results = [relative_path(unknown), relative_path(traversal)];

    // Assert
    assert_eq!(
        results,
        [
            Err(AssetError::UnknownId),
            Err(AssetError::InvalidReference)
        ]
    );
}

#[test]
fn sprite_request_needs_exactly_its_category_qualified_sheet() {
    // Arrange
    let uri = "xlqy://generated/sprite/npcs/abc123/1/2/64/96/4/8.png";

    // Act
    let request = PackageRequest::parse(uri).unwrap();
    let required = request.required().unwrap();

    // Assert
    assert_eq!(
        required,
        [AssetReference::ActorSheet(ActorCategory::Npc, "abc123")]
    );
}

#[test]
fn player_request_resolves_declared_layer_sheets_without_reading_files() {
    // Arrange
    let uri = generated_sprite_uri(
        "player/warrior-male",
        None,
        "cloth=1&weapon=1",
        0,
        0,
        320,
        240,
        10,
        8,
    )
    .unwrap();

    // Act
    let request = PackageRequest::parse(&uri).unwrap();
    let required = request.required().unwrap();

    // Assert
    assert!(!required.is_empty());
    assert!(required.len() <= 3);
    for reference in required {
        let relative = relative_path(reference).unwrap();
        assert!(relative.starts_with("player/warrior-male/"), "{relative}");
        assert!(relative.ends_with(".png"));
    }
}

#[test]
fn zero_weapon_player_frame_does_not_fetch_a_weapon_sheet() {
    // Arrange
    let armed = generated_sprite_uri(
        "player/warrior-male",
        None,
        "cloth=1&weapon=1",
        0,
        0,
        320,
        240,
        10,
        8,
    )
    .unwrap();
    let unarmed = armed.replace("/1/1.png", "/1/0.png");

    // Act
    let armed = PackageRequest::parse(&armed)
        .unwrap()
        .required()
        .unwrap()
        .len();
    let unarmed = PackageRequest::parse(&unarmed)
        .unwrap()
        .required()
        .unwrap()
        .len();

    // Assert
    assert_eq!(unarmed + 1, armed);
}

#[test]
fn mount_request_resolves_rider_and_mount_sheets() {
    // Arrange
    let uri = generated_sprite_uri(
        "mount/武士-1-男",
        Some("骑行"),
        "cloth=1&weapon=1",
        2,
        3,
        640,
        480,
        10,
        8,
    )
    .unwrap();

    // Act
    let request = PackageRequest::parse(&uri).unwrap();
    let required: Vec<_> = request
        .required()
        .unwrap()
        .into_iter()
        .map(|reference| relative_path(reference).unwrap())
        .collect();

    // Assert
    assert_eq!(required.len(), 3);
    assert!(required
        .iter()
        .any(|path| path.starts_with("mounts/sheets/mount_武士_001_骑行_")));
}

#[test]
fn undeclared_frame_identities_are_not_found_not_server_fallbacks() {
    // Arrange
    let uris = [
        "xlqy://generated/player/warrior-male/0/99/99/1/1.png",
        "xlqy://generated/sprite/bosses/abc/0/0/1/1/1/1.png",
        "xlqy://player/warrior-male?d=0",
    ];

    // Act
    let results: Vec<_> = uris
        .iter()
        .map(|uri| PackageRequest::parse(uri).and_then(|request| request.required().map(|_| ())))
        .collect();

    // Assert
    assert_eq!(results[0], Err(RequestError::NotFound));
    assert_eq!(results[1], Err(RequestError::NotFound));
    assert!(matches!(results[2], Err(RequestError::Invalid(_))));
}

#[test]
fn fetched_player_frame_matches_the_native_package_bytes() {
    // Arrange
    let package = source_package();
    let uri = generated_sprite_uri(
        "player/warrior-male",
        Some("跑步"),
        "cloth=1&weapon=1",
        3,
        2,
        320,
        240,
        10,
        8,
    )
    .unwrap();
    let native = PackageRequest::parse(&uri)
        .unwrap()
        .render(&package)
        .unwrap();

    // Act
    let (fetched, remote) = render_through_memory(&uri, &package);

    // Assert
    assert!(!fetched.is_empty());
    assert_eq!(remote, native);
}

#[test]
fn fetched_mount_frame_matches_the_native_package_bytes() {
    // Arrange
    let package = source_package();
    let uri = generated_sprite_uri(
        "mount/武士-1-男",
        Some("骑站"),
        "cloth=1&weapon=1",
        5,
        4,
        640,
        480,
        10,
        8,
    )
    .unwrap();
    let native = PackageRequest::parse(&uri)
        .unwrap()
        .render(&package)
        .unwrap();

    // Act
    let (fetched, remote) = render_through_memory(&uri, &package);

    // Assert
    assert_eq!(fetched.len(), 3);
    assert_eq!(remote, native);
}

#[test]
fn memory_package_without_a_required_file_reports_not_found() {
    // Arrange
    let request = PackageRequest::parse("xlqy://sheet/enemies/abc123.png").unwrap();
    let empty = MemoryPackage::default();

    // Act
    let result = request.render(&empty);

    // Assert
    assert_eq!(result, Err(RequestError::NotFound));
}

#[test]
fn file_url_encodes_cjk_segments_under_the_assets_mount() {
    // Arrange
    let base = "http://xlqy.local/";

    // Act
    let url = file_url(base, "mounts/sheets/mount_武士_001.png");

    // Assert
    assert_eq!(
        url,
        "http://xlqy.local/assets/mounts/sheets/mount_%E6%AD%A6%E5%A3%AB_001.png"
    );
}

#[test]
fn every_indexed_map_file_is_the_typed_frame_for_its_name() {
    // Arrange
    let package = source_package();

    // Act
    let decoded: Vec<_> = maps::PACKAGE_MAP_FILES
        .iter()
        .map(|(name, file)| {
            let bytes = package.read(AssetReference::Static(file)).unwrap();
            (name, xlqy_wire::decode_s2c(&bytes))
        })
        .collect();

    // Assert
    assert!(map_file("杭州城").is_some());
    for (name, kind) in decoded {
        let xlqy_wire::S2cKind::MapResource(resource) = kind else {
            panic!("{name} is not a typed map frame");
        };
        assert_eq!(&resource.map, name);
    }
}
