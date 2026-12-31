use super::{AssetError, AssetReference, PackageAssets};
use crate::package_assets::ActorCategory;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_ROOT: AtomicUsize = AtomicUsize::new(0);

struct TestRoot(PathBuf);

impl TestRoot {
    fn new() -> Self {
        let sequence = NEXT_ROOT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "xlqy-native-assets-{}-{sequence}",
            std::process::id()
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn file(&self, relative: &str, content: &[u8]) {
        let path = self.0.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
}

impl Drop for TestRoot {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn registry_static_aliases_and_actor_sheet_read_real_files() {
    // Arrange
    let root = TestRoot::new();
    root.file("items/icon.png", b"item");
    root.file("tiles/杭州城/0001.png", b"tile");
    root.file("img/花草/莲花.png", b"flower");
    root.file("enemies/sheets/00baff85d5a8acab5b70.png", b"sheet");
    let package =
        PackageAssets::from_entries(&root.0, &[("item-visual/lotus", "items/icon.png")]).unwrap();

    // Act
    let icon = package.read(AssetReference::RegistryId("item-visual/lotus"));
    let tile = package.read(AssetReference::Static("/png/source/tile/杭州城/0001.png"));
    let flower = package.read(AssetReference::Static("/png/source/image/花草/莲花.png"));
    let sheet = package.read(AssetReference::ActorSheet(
        ActorCategory::Enemy,
        "00baff85d5a8acab5b70",
    ));

    // Assert
    assert_eq!(icon.unwrap(), b"item");
    assert_eq!(tile.unwrap(), b"tile");
    assert_eq!(flower.unwrap(), b"flower");
    assert_eq!(sheet.unwrap(), b"sheet");
}

#[test]
fn duplicate_and_traversing_registry_entries_fail_at_startup() {
    // Arrange
    let root = TestRoot::new();
    root.file("items/icon.png", b"item");

    // Act
    let duplicate = PackageAssets::from_entries(
        &root.0,
        &[("same", "items/icon.png"), ("same", "items/icon.png")],
    );
    let traversal = PackageAssets::from_entries(&root.0, &[("escape", "../outside.png")]);

    // Assert
    assert!(matches!(duplicate, Err(AssetError::DuplicateId)));
    assert!(matches!(traversal, Err(AssetError::InvalidReference)));
}

#[test]
fn a_missing_file_fails_when_it_is_read() {
    // Arrange
    let root = TestRoot::new();
    let package =
        PackageAssets::from_entries(&root.0, &[("missing", "items/absent.png")]).unwrap();

    // Act
    let missing = package.read(AssetReference::RegistryId("missing"));

    // Assert
    assert!(matches!(missing, Err(AssetError::MissingFile)));
}

#[test]
fn static_paths_reject_network_absolute_encoded_and_parent_references() {
    // Arrange
    let root = TestRoot::new();
    let package = PackageAssets::from_entries(&root.0, &[]).unwrap();

    // Act
    let failures = [
        "https://host/assets/a.png",
        "//host/assets/a.png",
        "/etc/passwd",
        "assets/../outside.png",
        "assets/%2e%2e/outside.png",
        "assets/ui\\outside.png",
        "assets/ui//outside.png",
        "assets/ui?file=outside.png",
    ]
    .map(|path| package.resolve(AssetReference::Static(path)));

    // Assert
    assert!(failures
        .iter()
        .all(|result| matches!(result, Err(AssetError::InvalidReference))));
}

#[cfg(unix)]
#[test]
fn symlink_escape_is_rejected_before_and_after_file_replacement() {
    use std::os::unix::fs::symlink;

    // Arrange
    let root = TestRoot::new();
    let outside = TestRoot::new();
    outside.file("secret.png", b"secret");
    root.file("items/icon.png", b"item");
    symlink(&outside.0, root.0.join("external")).unwrap();
    let entries = [("bad", "external/secret.png"), ("good", "items/icon.png")];
    let package = PackageAssets::from_entries(&root.0, &entries).unwrap();
    let registered = package.read(AssetReference::RegistryId("bad"));
    std::fs::remove_file(root.0.join("items/icon.png")).unwrap();
    symlink(outside.0.join("secret.png"), root.0.join("items/icon.png")).unwrap();

    // Act
    let changed = package.read(AssetReference::RegistryId("good"));
    let direct = package.read(AssetReference::Static("external/secret.png"));

    // Assert
    assert!(matches!(registered, Err(AssetError::Symlink)));
    assert!(matches!(changed, Err(AssetError::Symlink)));
    assert!(matches!(direct, Err(AssetError::Symlink)));
}

#[test]
fn unknown_id_and_invalid_sheet_name_fail_closed() {
    // Arrange
    let root = TestRoot::new();
    let package = PackageAssets::from_entries(&root.0, &[]).unwrap();

    // Act
    let unknown = package.resolve(AssetReference::RegistryId("item-visual/absent"));
    let bad_sheet = package.resolve(AssetReference::ActorSheet(ActorCategory::Pet, "../secret"));

    // Assert
    assert!(matches!(unknown, Err(AssetError::UnknownId)));
    assert!(matches!(bad_sheet, Err(AssetError::InvalidReference)));
}

#[test]
fn oversized_asset_is_rejected_without_reading_its_contents() {
    // Arrange
    let root = TestRoot::new();
    let path = root.0.join("huge.png");
    std::fs::File::create(&path)
        .unwrap()
        .set_len(super::MAX_ASSET_BYTES as u64 + 1)
        .unwrap();
    let package = PackageAssets::from_entries(&root.0, &[("huge", "huge.png")]).unwrap();

    // Act
    let result = package.read(AssetReference::RegistryId("huge"));

    // Assert
    assert!(matches!(result, Err(AssetError::TooLarge)));
}

#[test]
fn package_uri_accepts_only_typed_local_asset_routes() {
    // Arrange
    let root = TestRoot::new();
    root.file("ui/icon.png", b"ui");
    let package = PackageAssets::from_entries(&root.0, &[("item/icon", "ui/icon.png")]).unwrap();

    // Act
    let registered = package.read_uri("xlqy://asset/item/icon");
    let static_file = package.read_uri("xlqy://static/assets/ui/icon.png");
    let remote = package.read_uri("https://host/asset/item/icon");
    let dynamic = package.read_uri("xlqy://player/mage-female?f=0");
    let query = package.read_uri("xlqy://static/assets/ui/icon.png?x=1");

    // Assert
    assert_eq!(registered.unwrap(), b"ui");
    assert_eq!(static_file.unwrap(), b"ui");
    assert!(matches!(remote, Err(AssetError::InvalidReference)));
    assert!(matches!(dynamic, Err(AssetError::InvalidReference)));
    assert!(matches!(query, Err(AssetError::InvalidReference)));
}
