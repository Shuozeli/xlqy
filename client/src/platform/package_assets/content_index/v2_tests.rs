//! Packed (v2) index, shards and pack extraction against the fixture the
//! Python exporter writes (`tools/web_assets/test_export_web_assets.py
//! --write-fixture`): `maps/67aa247b.fbs` ("map", single) and
//! `tiles/杭州城/000{1,2}_f000.png` ("tile-1", "tile-22") in one pack.

use super::shard::{decode_shard, Placement, SINGLE};
use super::*;
use crate::package_assets::stream::packed::{Locate, Locator};

const ROOT: &[u8] = include_bytes!("fixture-v2/root.xwix");
const MAPS: &[u8] = include_bytes!("fixture-v2/maps.xwis");
const TILES: &[u8] = include_bytes!("fixture-v2/tiles.xwis");
const PACK: &[u8] = include_bytes!("fixture-v2/tiles.xpk");
const CITY: &str = "tiles/杭州城";

fn root() -> ContentIndex {
    decode(ROOT).expect("v2 fixture decodes")
}

fn entry(index: &ContentIndex, path: &str) -> DirectoryEntry {
    index.directory_of(&format!("{path}/x")).unwrap().clone()
}

fn locator() -> Locator {
    Locator::new(Some(Arc::new(root())))
}

use std::sync::Arc;

#[test]
fn the_v2_root_names_a_shard_per_directory() {
    // Arrange / Act
    let index = root();

    // Assert
    assert!(index.is_packed());
    assert_eq!((index.total_files, index.total_bytes), (3, 16));
    let tiles = entry(&index, CITY).shard.unwrap();
    assert_eq!(tiles.bytes as usize, TILES.len());
    assert_eq!(entry(&index, "maps").shard.unwrap().bytes as usize, MAPS.len());
    assert!(tiles.path().starts_with("index/") && tiles.path().ends_with(".xwis"));
}

#[test]
fn a_v1_index_is_not_packed() {
    // Arrange / Act
    let index = decode(include_bytes!("fixture-v1.xwix")).unwrap();

    // Assert
    assert!(!index.is_packed());
    assert!(index.directories.iter().all(|entry| entry.shard.is_none()));
}

#[test]
fn shards_place_single_and_packed_files() {
    // Arrange
    let index = root();

    // Act
    let tiles = decode_shard(TILES, &entry(&index, CITY)).unwrap();
    let maps = decode_shard(MAPS, &entry(&index, "maps")).unwrap();

    // Assert
    assert_eq!(maps.file("67aa247b.fbs").unwrap().placement, Placement::Single);
    assert_eq!(tiles.packs.len(), 1);
    assert_eq!(tiles.packs[0].bytes as usize, PACK.len());
    assert_eq!(
        tiles.file("0002_f000.png").unwrap().placement,
        Placement::Packed { pack: 0, offset: 6 }
    );
    assert!(tiles.file("0003_f000.png").is_none());
}

#[test]
fn a_pack_unpacks_into_every_member() {
    // Arrange
    let shard = decode_shard(TILES, &entry(&root(), CITY)).unwrap();

    // Act
    let members = shard.unpack(0, PACK).unwrap();

    // Assert
    assert_eq!(
        members,
        [
            (format!("{CITY}/0001_f000.png"), b"tile-1".to_vec()),
            (format!("{CITY}/0002_f000.png"), b"tile-22".to_vec()),
        ]
    );
}

#[test]
fn corrupted_or_truncated_packs_fail_closed() {
    // Arrange
    let shard = decode_shard(TILES, &entry(&root(), CITY)).unwrap();
    let mut flipped = PACK.to_vec();
    flipped[3] ^= 1;

    // Act
    let results = [shard.unpack(0, &flipped), shard.unpack(0, &PACK[..10]), shard.unpack(1, PACK)];

    // Assert
    assert!(matches!(results[0], Err(IndexError::FileChecksum(_))));
    assert_eq!(results[1], Err(IndexError::PackLength));
    assert_eq!(results[2], Err(IndexError::PackLength));
}

#[test]
fn a_shard_of_another_directory_or_version_is_rejected() {
    // Arrange
    let index = root();
    let mut flipped = TILES.to_vec();
    *flipped.last_mut().unwrap() ^= 1;
    let mut future = TILES.to_vec();
    future[8] = 2;
    let mut v1_entry = entry(&index, CITY);
    v1_entry.shard = None;

    // Act
    let results = [
        decode_shard(MAPS, &entry(&index, CITY)),
        decode_shard(&flipped, &entry(&index, CITY)),
        decode_shard(&future, &entry(&index, CITY)),
        decode_shard(TILES, &v1_entry),
    ];

    // Assert
    assert!(matches!(results[0], Err(IndexError::ShardMismatch(_))));
    assert_eq!(results[1], Err(IndexError::Checksum));
    assert_eq!(results[2], Err(IndexError::UnsupportedVersion(2)));
    assert!(matches!(results[3], Err(IndexError::ShardMismatch(_))));
}

#[test]
fn a_packed_file_outside_its_pack_is_rejected() {
    // Arrange: rewrite the second tile's offset (last u32 of the shard)
    // past the pack, then fix the checksum so only placement is wrong.
    let mut moved = TILES.to_vec();
    let at = moved.len() - 4;
    moved[at..].copy_from_slice(&9u32.to_le_bytes());
    let sum = fnv1a64(&moved[shard::SHARD_HEADER_BYTES..]);
    moved[36..44].copy_from_slice(&sum.to_le_bytes());

    // Act
    let result = decode_shard(&moved, &entry(&root(), CITY));

    // Assert
    assert!(matches!(result, Err(IndexError::BadPlacement(_))));
    assert_ne!(SINGLE, 9);
}

#[test]
fn shard_keys_are_current_while_the_root_lists_them() {
    // Arrange
    let mut index = root();
    let key = entry(&index, CITY).shard.unwrap().cache_key();

    // Act
    let before = index.is_current(&key);
    index.directories[1].shard = Some(ShardRef {
        digest: [7; 16],
        bytes: 1,
    });

    // Assert
    assert!(before);
    assert!(!index.is_current(&key));
    assert!(!index.is_current("index/zz"));
}

#[test]
fn the_locator_needs_the_shard_before_placing_a_file() {
    // Arrange
    let locator = locator();

    // Act
    let located = locator.locate(&format!("{CITY}/0001_f000.png"));

    // Assert
    assert!(matches!(located, Locate::NeedShard { ref directory, .. } if directory == CITY));
}

#[test]
fn the_locator_sends_packed_files_to_their_pack_and_single_files_to_their_url() {
    // Arrange
    let mut locator = locator();
    assert!(locator.insert_shard(CITY, TILES));
    assert!(locator.insert_shard("maps", MAPS));

    // Act
    let packed = locator.locate(&format!("{CITY}/0002_f000.png"));
    let single = locator.locate("maps/67aa247b.fbs");
    let unknown = [
        locator.locate(&format!("{CITY}/9999_f000.png")),
        locator.locate("nowhere/a.png"),
        locator.locate("root.bin"),
    ];

    // Assert
    let Locate::Pack { directory, pack, path } = packed else {
        panic!("packed file: {packed:?}");
    };
    assert_eq!((directory.as_str(), pack), (CITY, 0));
    assert!(path.starts_with("packs/") && path.ends_with(".xpk"));
    assert!(matches!(single, Locate::Single { ref file } if file.matches(b"map")));
    assert_eq!(unknown, [Locate::Missing, Locate::Missing, Locate::Missing]);
    assert_eq!(locator.unpack(CITY, 0, PACK).map(|m| m.len()), Some(2));
    // Chunked PackUnpacker with max_files=1 spreads the 2-member pack across
    // 2 separate steps, matching the browser's frame-budgeted unpack loop.
    let mut unpacker = locator
        .unpacker(CITY, 0, PACK)
        .expect("pack unpacker");
    assert!(!unpacker.is_done());
    let step1 = unpacker.step(PACK, 1, 1).expect("first step");
    assert_eq!(step1.len(), 1);
    assert!(!unpacker.is_done());
    // Oversized single member (max_bytes = 0) still advances 1 file per step.
    let step2 = unpacker.step(PACK, 8, 0).expect("second step");
    assert_eq!(step2.len(), 1);
    assert!(unpacker.is_done());
    let mut combined = step1;
    combined.extend(step2);
    assert_eq!(Some(combined), locator.unpack(CITY, 0, PACK));

    // Corrupted byte mid-pack fails closed during chunked step.
    let mut bad_pack = PACK.to_vec();
    bad_pack[0] ^= 0xff;
    let mut bad_unpacker = locator.unpacker(CITY, 0, &bad_pack).expect("length matches");
    assert!(bad_unpacker.step(&bad_pack, 1, 1024).is_none());
}

#[test]
fn the_locator_rejects_a_wrong_shard_and_keeps_asking_for_it() {
    // Arrange
    let mut locator = locator();

    // Act
    let accepted = locator.insert_shard(CITY, MAPS);

    // Assert
    assert!(!accepted);
    assert!(!locator.has_shard(CITY));
    assert!(matches!(
        locator.locate(&format!("{CITY}/0001_f000.png")),
        Locate::NeedShard { .. }
    ));
}

#[test]
fn without_a_packed_index_every_file_has_its_own_url() {
    // Arrange
    let v1 = Locator::new(Some(Arc::new(decode(include_bytes!("fixture-v1.xwix")).unwrap())));
    let none = Locator::new(None);

    // Act / Assert
    assert_eq!(v1.locate("maps/67aa247b.fbs"), Locate::Url);
    assert_eq!(none.locate("anything/x.png"), Locate::Url);
    assert!(!v1.is_packed() && !none.is_packed());
}

#[test]
fn the_locator_knows_the_size_of_a_pack_for_the_loading_bar() {
    // Arrange
    let mut locator = locator();
    assert!(locator.insert_shard(CITY, TILES));

    // Act
    let sizes = (
        locator.pack_bytes(CITY, 0),
        locator.pack_bytes(CITY, 7),
        locator.pack_bytes("maps", 0),
    );

    // Assert
    assert_eq!(sizes, (Some(PACK.len() as u64), None, None));
}
