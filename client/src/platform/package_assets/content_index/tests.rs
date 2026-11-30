use super::*;

/// Written by `tools/web_assets/test_export_web_assets.py` from a tiny tree:
/// `maps/67aa247b.fbs` (3 B) and `tiles/杭州城/000{1,2}_f000.png` (6 + 7 B).
const FIXTURE: &[u8] = include_bytes!("fixture-v1.xwix");

fn encode(index: &ContentIndex) -> Vec<u8> {
    let mut body = Vec::new();
    for entry in &index.directories {
        body.extend_from_slice(&(entry.path.len() as u16).to_le_bytes());
        body.extend_from_slice(entry.path.as_bytes());
        body.extend_from_slice(&entry.files.to_le_bytes());
        body.extend_from_slice(&entry.bytes.to_le_bytes());
        body.extend_from_slice(&entry.digest);
    }
    let mut bytes = MAGIC.to_vec();
    bytes.extend_from_slice(&VERSION.to_le_bytes());
    bytes.extend_from_slice(&(index.directories.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&index.total_files.to_le_bytes());
    bytes.extend_from_slice(&index.total_bytes.to_le_bytes());
    bytes.extend_from_slice(&index.release);
    bytes.extend_from_slice(&fnv1a64(&body).to_le_bytes());
    bytes.extend(body);
    bytes
}

fn entry(path: &str, files: u32, bytes: u64, seed: u8) -> DirectoryEntry {
    DirectoryEntry {
        path: path.into(),
        files,
        bytes,
        digest: [seed; 16],
        shard: None,
    }
}

fn sample() -> ContentIndex {
    ContentIndex {
        total_files: 5,
        total_bytes: 600,
        release: [7; 16],
        directories: vec![
            entry("maps", 2, 100, 1),
            entry("tiles/天目山", 2, 300, 2),
            entry("tiles/杭州城", 1, 200, 3),
        ],
    }
}

#[test]
fn the_python_export_fixture_decodes() {
    // Arrange
    let bytes = FIXTURE;

    // Act
    let index = decode(bytes).expect("fixture decodes");

    // Assert
    let paths: Vec<_> = index.directories.iter().map(|e| e.path.as_str()).collect();
    assert_eq!(paths, ["maps", "tiles/杭州城"]);
    assert_eq!((index.total_files, index.total_bytes), (3, 16));
    assert_eq!(index.directories[1].files, 2);
}

#[test]
fn an_encoded_index_round_trips() {
    // Arrange
    let index = sample();

    // Act
    let decoded = decode(&encode(&index)).unwrap();

    // Assert
    assert_eq!(decoded, index);
}

#[test]
fn a_file_belongs_to_its_parent_directory() {
    // Arrange
    let index = sample();

    // Act
    let owner = index.directory_of("tiles/杭州城/0001_f000.png");

    // Assert
    assert_eq!(owner.map(|e| e.path.as_str()), Some("tiles/杭州城"));
    assert!(index.directory_of("tiles/天目").is_none());
    assert!(index.directory_of("root.bin").is_none());
}

#[test]
fn cache_keys_carry_the_directory_digest_and_detect_staleness() {
    // Arrange
    let mut index = sample();
    let key = index.cache_key("maps/67aa247b.fbs").unwrap();

    // Act
    index.directories[0].digest = [9; 16];

    // Assert
    assert_eq!(key, "0101010101010101/maps/67aa247b.fbs");
    assert!(!index.is_current(&key));
    assert!(index.is_current(&index.cache_key("maps/67aa247b.fbs").unwrap()));
    assert!(index.cache_key("unknown/x.png").is_none());
}

#[test]
fn malformed_indexes_fail_closed() {
    // Arrange
    let good = encode(&sample());
    let mut bad_magic = good.clone();
    bad_magic[0] = b'Y';
    let mut future = good.clone();
    future[8] = 3;
    let mut flipped = good.clone();
    *flipped.last_mut().unwrap() ^= 1;
    let mut trailing = good.clone();
    trailing.push(0);

    // Act
    let results = [
        decode(&bad_magic),
        decode(&future),
        decode(&flipped),
        decode(&trailing),
        decode(&good[..20]),
    ];

    // Assert
    assert_eq!(results[0], Err(IndexError::BadMagic));
    assert_eq!(results[1], Err(IndexError::UnsupportedVersion(3)));
    assert_eq!(results[2], Err(IndexError::Checksum));
    assert_eq!(results[3], Err(IndexError::Checksum));
    assert_eq!(results[4], Err(IndexError::Truncated));
}

#[test]
fn unsorted_unsafe_and_inconsistent_entries_are_rejected() {
    // Arrange
    let mut unsorted = sample();
    unsorted.directories.swap(1, 2);
    let mut unsafe_path = sample();
    unsafe_path.directories[0].path = "../maps".into();
    let mut totals = sample();
    totals.total_bytes += 1;

    // Act
    let results = [
        decode(&encode(&unsorted)),
        decode(&encode(&unsafe_path)),
        decode(&encode(&totals)),
    ];

    // Assert
    assert!(matches!(results[0], Err(IndexError::Unsorted(_))));
    assert!(matches!(results[1], Err(IndexError::UnsafePath(_))));
    assert_eq!(results[2], Err(IndexError::Totals));
}
