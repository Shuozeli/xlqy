use super::{decode_registry, validate_package};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_FIXTURE: AtomicUsize = AtomicUsize::new(0);

struct PackageFixture {
    root: PathBuf,
}

impl PackageFixture {
    fn with_png(bytes: &[u8]) -> Self {
        let serial = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("xlqy-build-png-{}-{serial}", std::process::id()));
        std::fs::create_dir_all(root.join("icons")).unwrap();
        std::fs::write(root.join("icons/item.png"), bytes).unwrap();
        Self { root }
    }

    fn validate(&self) -> Result<(), String> {
        let entries = BTreeMap::from([("item".to_owned(), "icons/item.png".to_owned())]);
        validate_package(&self.root, &entries)
    }
}

impl Drop for PackageFixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.root).unwrap();
    }
}

fn valid_png_header() -> [u8; 33] {
    [
        137, 80, 78, 71, 13, 10, 26, 10, // PNG signature
        0, 0, 0, 13, 73, 72, 68, 82, // IHDR length and name
        0, 0, 0, 1, 0, 0, 0, 1, // 1x1 dimensions
        8, 6, 0, 0, 0, // RGBA8 methods
        0x1f, 0x15, 0xc4, 0x89, // IHDR CRC
    ]
}

#[test]
fn version_one_registry_decodes_escaped_ids_deterministically() {
    // Arrange
    let source = br#"{"entries":{"z":"items/z.png","\u0061":"items/a.png"},"schema_version":1,"format":"xlqy-asset-registry"}"#;

    // Act
    let entries = decode_registry(source).unwrap();

    // Assert
    assert_eq!(entries.len(), 2);
    assert_eq!(entries["a"], "items/a.png");
    assert_eq!(entries.keys().next().unwrap(), "a");
}

#[test]
fn declaration_rejects_duplicates_unknown_fields_and_invalid_versions() {
    // Arrange
    let invalid = [
        r#"{"format":"xlqy-asset-registry","schema_version":1,"entries":{"a":"a.png","a":"b.png"}}"#,
        r#"{"format":"xlqy-asset-registry","schema_version":1,"entries":{"a":"a.png","\u0061":"b.png"}}"#,
        r#"{"format":"xlqy-asset-registry","format":"xlqy-asset-registry","schema_version":1,"entries":{"a":"a.png"}}"#,
        r#"{"format":"xlqy-asset-registry","schema_version":2,"entries":{"a":"a.png"}}"#,
        r#"{"format":"xlqy-asset-registry","schema_version":1.0,"entries":{"a":"a.png"}}"#,
        r#"{"format":"xlqy-asset-registry","schema_version":true,"entries":{"a":"a.png"}}"#,
        r#"{"format":"xlqy-asset-registry","schema_version":1,"entries":{"a":"a.png"},"extra":0}"#,
        r#"{"format":"xlqy-asset-registry","schema_version":1,"entries":{}}"#,
        r#"{"format":"xlqy-asset-registry","schema_version":1,"entries":{"a":12}}"#,
        r#"{"format":"xlqy-asset-registry","schema_version":1,"entries":{"a":"a.png"},}"#,
        r#"{"format":"xlqy-asset-registry","schema_version":1,"entries":{"a":"a.png"}} trailing"#,
    ];

    // Act
    let results = invalid.map(|source| decode_registry(source.as_bytes()));

    // Assert
    assert!(results.iter().all(Result::is_err));
}

#[test]
fn package_accepts_well_formed_png_signature_and_ihdr() {
    // Arrange
    let fixture = PackageFixture::with_png(&valid_png_header());

    // Act
    let result = fixture.validate();

    // Assert
    assert!(result.is_ok(), "{result:?}");
}

#[test]
fn package_rejects_png_path_containing_git_lfs_pointer() {
    // Arrange
    let pointer =
        b"version https://git-lfs.github.com/spec/v1\noid sha256:0123456789abcdef\nsize 123\n";
    let fixture = PackageFixture::with_png(pointer);

    // Act
    let result = fixture.validate();

    // Assert
    assert!(result.unwrap_err().contains("invalid PNG signature/IHDR"));
}

#[test]
fn package_rejects_png_with_corrupted_ihdr_crc() {
    // Arrange
    let mut header = valid_png_header();
    header[32] ^= 1;
    let fixture = PackageFixture::with_png(&header);

    // Act
    let result = fixture.validate();

    // Assert
    assert!(result.unwrap_err().contains("invalid PNG signature/IHDR"));
}
