//! The pack file format (docs/file-packs.md): what is written is read back,
//! and a file that is no whole pack is told apart.

use std::fs;
use std::path::Path;

use sha2::{Digest, Sha256};
use xlqy_dist_core::filepack::{plain_name, write_pack, FilePack, PackError, PackInfo, PackKind, Source};
use xlqy_dist_core::model::Platform;
use xlqy_dist_core::store::blob_rel_path;
use xlqy_dist_core::Hash;

fn info() -> PackInfo {
    PackInfo { kind: PackKind::Update, platform: Platform::WindowsX64, version: "3.0.6".into() }
}

fn blob(dir: &Path, bytes: &[u8]) -> (Hash, (String, Source)) {
    let sha256: Hash = Sha256::digest(bytes).into();
    let path = dir.join("blob");
    fs::write(&path, bytes).unwrap();
    (sha256, (blob_rel_path(&sha256), Source::Blob { path, length: bytes.len() as u64, sha256 }))
}

fn raw(index: &str, data: &[u8]) -> Vec<u8> {
    let mut bytes = format!("xlqy-pack 1 {:010}\n{index}", index.len()).into_bytes();
    bytes.extend_from_slice(data);
    bytes
}

fn open(dir: &Path, bytes: &[u8]) -> Result<FilePack, PackError> {
    let path = dir.join("test.xlqy");
    fs::write(&path, bytes).unwrap();
    FilePack::open(&path)
}

#[test]
fn a_written_pack_is_read_back() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let (sha256, file) = blob(dir.path(), b"blob bytes");
    let files = [("v1/keys.xsg".to_owned(), Source::Bytes(b"keys".to_vec())), file];

    // Act
    let pack = write_pack(&dir.path().join("a.xlqy"), &info(), &files).unwrap();

    // Assert
    assert_eq!(pack.info, info());
    assert_eq!(pack.read_small("v1/keys.xsg").unwrap(), b"keys");
    assert_eq!(pack.read_small(&blob_rel_path(&sha256)).unwrap(), b"blob bytes");
    assert_eq!(pack.blob(&sha256).unwrap().length, 10);
    assert!(pack.blob(&[0; 32]).is_none());
}

#[test]
fn a_wrong_blob_leaves_no_file() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let (_, file) = blob(dir.path(), b"blob bytes");
    fs::write(dir.path().join("blob"), b"other bytes").unwrap();
    let out = dir.path().join("a.xlqy");

    // Act
    let result = write_pack(&out, &info(), &[file]);

    // Assert
    assert!(result.is_err());
    assert!(!out.exists() && !out.with_extension("partial").exists());
}

#[test]
fn a_pack_is_never_written_over_another() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("a.xlqy");
    fs::write(&out, "old").unwrap();

    // Act
    let result = write_pack(&out, &info(), &[("v1/keys.xsg".into(), Source::Bytes(vec![1]))]);

    // Assert
    assert!(result.is_err());
    assert_eq!(fs::read(&out).unwrap(), b"old");
}

#[test]
fn a_file_cut_off_anywhere_is_never_opened() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let files = [("v1/keys.xsg".to_owned(), Source::Bytes(vec![7; 50]))];
    let pack = write_pack(&dir.path().join("a.xlqy"), &info(), &files).unwrap();
    let bytes = fs::read(&pack.path).unwrap();

    for length in 23..bytes.len() {
        // Act
        let result = open(dir.path(), &bytes[..length]);

        // Assert
        assert!(matches!(result, Err(PackError::CutOff { .. })), "{length}: {result:?}");
    }
}

#[test]
fn other_files_and_later_formats_are_foreign() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let cases: [&[u8]; 5] = [b"", b"PK\x03\x04 a zip file, long enough", b"xlqy-pack 2 0000000000\n", b"xlqy-pack 1 99999999", b"xlqy-pack 1 9999999999\n"];

    for bytes in cases {
        // Act
        let result = open(dir.path(), bytes);

        // Assert
        assert!(matches!(result, Err(PackError::Foreign)), "{result:?}");
    }
}

#[test]
fn a_bad_index_is_damaged() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let head = "kind=update\nplatform=windows-x64\nversion=3\n";
    let cases = [
        "file 1 v1/keys.xsg\n".to_owned(),
        head.to_owned(),
        format!("{head}file 1 v1/../keys.xsg\n"),
        format!("{head}file 1 v1/keys.xsg\nfile 0 v1/keys.xsg\n"),
        format!("{head}file x v1/keys.xsg\n"),
        format!("{head}run v1/keys.xsg\n"),
        format!("{head}file 1 v1/keys.xsg"),
        format!("{head}file {} v1/keys.xsg\n", u64::MAX),
        format!("{head}file 0 v1/keys.xsg\n"),
    ];

    for index in cases {
        // Act
        let result = open(dir.path(), &raw(&index, b"x"));

        // Assert
        assert!(matches!(result, Err(PackError::Damaged(_))), "{index}: {result:?}");
    }
}

#[test]
fn only_names_of_a_site_are_plain() {
    // Arrange
    let good = ["v1/keys.xsg", "v1/channels/stable.xsg", "v1/blobs/ab/ab12.xblob"];
    let bad = ["keys.xsg", "/v1/a", "v1/../a", "v1//a", "v1/", "v1/a\\b", "v1/c:", "v1/名字", "V1/a"];

    // Act + Assert
    assert!(good.iter().all(|name| plain_name(name)));
    assert!(!bad.iter().any(|name| plain_name(name)));
}
