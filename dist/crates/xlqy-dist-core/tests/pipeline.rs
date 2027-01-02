//! End-to-end: scan -> build -> sign -> keyset -> channel -> assemble ->
//! verify, plus determinism, incremental reuse and tamper rejection.

use std::fs;
use std::path::Path;

use ed25519_dalek::SigningKey;
use xlqy_dist_core::build::{build, BuildReport, BuildSpec};
use xlqy_dist_core::envelope::TrustedKeys;
use xlqy_dist_core::keys::generate_signing_key;
use xlqy_dist_core::manifest_codec::{decode_manifest, encode_manifest};
use xlqy_dist_core::model::*;
use xlqy_dist_core::prior::PriorIndex;
use xlqy_dist_core::release::{
    sign_manifest, update_channel, write_keyset, ChannelSet, ChannelUpdate,
};
use xlqy_dist_core::scan::{scan, InputMapping, ScanOptions};
use xlqy_dist_core::site::assemble;
use xlqy_dist_core::site_verify::verify_site;
use xlqy_dist_core::store::Store;

fn noise(len: usize, mut state: u64) -> Vec<u8> {
    (0..len)
        .map(|_| {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            (state.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 56) as u8
        })
        .collect()
}

fn write_tree(root: &Path, big_seed: u64) {
    fs::create_dir_all(root.join("data/maps")).unwrap();
    fs::create_dir_all(root.join("assets/ui")).unwrap();
    fs::create_dir_all(root.join("empty")).unwrap();
    fs::write(
        root.join("data/maps/苗疆竹林.xmap"),
        b"map bytes ".repeat(1000),
    )
    .unwrap();
    fs::write(root.join("data/config.json"), br#"{"version":1}"#).unwrap();
    fs::write(root.join("assets/ui/a.png"), noise(300_000, 1)).unwrap();
    fs::write(root.join("assets/ui/b.png"), noise(300_000, 1)).unwrap(); // duplicate content
    fs::write(root.join("data/big.bin"), noise(20 * 1024 * 1024, big_seed)).unwrap();
    fs::write(root.join("data/zero"), b"").unwrap();
}

fn spec(build_seq: u64) -> BuildSpec {
    BuildSpec {
        product: Product::Game,
        platform: Platform::MacosArm64,
        version: format!("0.0.{build_seq}"),
        build_seq,
        source_commit: Some("test".into()),
        protocol_tag: vec![],
        save_schema_version: 1,
        min_launcher_build_seq: 0,
        launch: Some(LaunchSpec {
            executable: "content/data/zero".into(),
            args: vec![],
        }),
        created_unix: 1_700_000_000,
        params: PackParams::default(),
    }
}

fn run_build(
    tree: &Path,
    store: &Store,
    build_seq: u64,
    prior: &[Manifest],
) -> (Manifest, BuildReport) {
    let inputs = [InputMapping::parse(&format!("content={}", tree.display())).unwrap()];
    let items = scan(&inputs, &ScanOptions::default()).unwrap();
    let prior = PriorIndex::from_manifests(prior, store).unwrap();
    build(&items, &spec(build_seq), &prior, store).unwrap()
}

fn publish(
    store: &Store,
    manifest: &Manifest,
    key: &SigningKey,
    root: &SigningKey,
    build_seq: u64,
) {
    let pending = store.pending_path(manifest.product, manifest.platform, build_seq);
    fs::write(&pending, encode_manifest(manifest)).unwrap();
    if !store.keyset_path().exists() {
        write_keyset(store, &[root], &[key.verifying_key()], 1, 1).unwrap();
    }
    sign_manifest(store, &pending, key).unwrap();
    let sets = [ChannelSet {
        product: Product::Game,
        platform: Platform::MacosArm64,
        build_seq,
    }];
    let update = ChannelUpdate {
        name: "beta",
        sets: &sets,
        base_urls: &[],
        backup_base_urls: &["https://backup.example.com/".into()],
        clear_backup_base_urls: false,
        issued_unix: 1,
        expires_unix: 2,
        allow_downgrade: false,
    };
    update_channel(store, key, &update).unwrap();
}

#[test]
fn rebuilding_the_same_tree_is_byte_identical() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    write_tree(&dir.path().join("tree"), 5);
    let store_a = Store::open(&dir.path().join("a")).unwrap();
    let store_b = Store::open(&dir.path().join("b")).unwrap();

    // Act
    let (a, _) = run_build(&dir.path().join("tree"), &store_a, 1, &[]);
    let (b, _) = run_build(&dir.path().join("tree"), &store_b, 1, &[]);

    // Assert
    assert_eq!(encode_manifest(&a), encode_manifest(&b));
    assert_eq!(decode_manifest(&encode_manifest(&a)).unwrap(), a);
    assert!(a
        .entries
        .iter()
        .any(|e| e.path == "content/empty" && e.kind == EntryKind::Dir));
    let big = a
        .entries
        .iter()
        .find(|e| e.path == "content/data/big.bin")
        .unwrap();
    assert!(big.segments.len() > 2, "large file must be chunked");
}

#[test]
fn incremental_build_only_packs_changed_bytes() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let tree = dir.path().join("tree");
    write_tree(&tree, 5);
    let store = Store::open(&dir.path().join("store")).unwrap();
    let (v1, full) = run_build(&tree, &store, 1, &[]);
    let mut big = fs::read(tree.join("data/big.bin")).unwrap();
    big.splice(10_000_000..10_000_000, noise(5000, 77));
    fs::write(tree.join("data/big.bin"), big).unwrap();
    fs::write(tree.join("data/config.json"), br#"{"version":2}"#).unwrap();

    // Act
    let (_, delta) = run_build(&tree, &store, 2, &[v1]);

    // Assert
    assert!(delta.pieces_reused > 0);
    assert!(delta.blobs_reused > 0);
    assert!(
        delta.new_decoded_bytes < full.new_decoded_bytes / 3,
        "delta {} vs full {}",
        delta.new_decoded_bytes,
        full.new_decoded_bytes
    );
}

#[test]
fn assembled_site_verifies_and_rejects_a_tampered_blob() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let tree = dir.path().join("tree");
    write_tree(&tree, 5);
    let store = Store::open(&dir.path().join("store")).unwrap();
    let (key, root) = (
        generate_signing_key().unwrap(),
        generate_signing_key().unwrap(),
    );
    let (v1, _) = run_build(&tree, &store, 1, &[]);
    publish(&store, &v1, &key, &root, 1);
    let site = dir.path().join("site");
    assemble(&store, &site, 10).unwrap();
    let roots = TrustedKeys {
        keys: vec![root.verifying_key()],
        threshold: 1,
    };
    let clean = verify_site(&site, &roots);
    let blob = walkdir::WalkDir::new(site.join("v1/blobs"))
        .into_iter()
        .filter_map(Result::ok)
        .find(|e| e.file_type().is_file())
        .unwrap()
        .into_path();
    let mut bytes = fs::read(&blob).unwrap();
    bytes[0] ^= 1;
    fs::remove_file(&blob).unwrap(); // break the store hard link first
    fs::write(&blob, bytes).unwrap();

    // Act
    let tampered = verify_site(&site, &roots);

    // Assert
    let report = clean.unwrap();
    assert_eq!((report.channels, report.manifests), (1, 1));
    assert_eq!(
        report.channel_backups["beta"].1,
        ["https://backup.example.com/"]
    );
    assert_eq!(report.channel_files.len(), report.blobs + report.manifests);
    assert!(report
        .channel_files
        .iter()
        .all(|path| site.join(path).is_file()));
    assert!(tampered.is_err());
}

#[test]
fn site_signed_by_unknown_root_is_rejected() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let tree = dir.path().join("tree");
    write_tree(&tree, 9);
    let store = Store::open(&dir.path().join("store")).unwrap();
    let (key, root) = (
        generate_signing_key().unwrap(),
        generate_signing_key().unwrap(),
    );
    let (v1, _) = run_build(&tree, &store, 1, &[]);
    publish(&store, &v1, &key, &root, 1);
    let site = dir.path().join("site");
    assemble(&store, &site, 10).unwrap();
    let other = generate_signing_key().unwrap();

    // Act
    let result = verify_site(
        &site,
        &TrustedKeys {
            keys: vec![other.verifying_key()],
            threshold: 1,
        },
    );

    // Assert
    assert!(result.is_err());
}

#[test]
fn channel_seq_increments_and_refuses_downgrade() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let tree = dir.path().join("tree");
    write_tree(&tree, 5);
    let store = Store::open(&dir.path().join("store")).unwrap();
    let (key, root) = (
        generate_signing_key().unwrap(),
        generate_signing_key().unwrap(),
    );
    let (v1, _) = run_build(&tree, &store, 1, &[]);
    publish(&store, &v1, &key, &root, 1);
    let (v2, _) = run_build(&tree, &store, 2, &[v1]);
    publish(&store, &v2, &key, &root, 2);
    let sets = [ChannelSet {
        product: Product::Game,
        platform: Platform::MacosArm64,
        build_seq: 1,
    }];
    let downgrade = ChannelUpdate {
        name: "beta",
        sets: &sets,
        base_urls: &[],
        backup_base_urls: &[],
        clear_backup_base_urls: false,
        issued_unix: 3,
        expires_unix: 4,
        allow_downgrade: false,
    };

    // Act
    let result = update_channel(&store, &key, &downgrade);

    // Assert
    assert!(result.unwrap_err().to_string().contains("downgrade"));
    let current = fs::read(store.channel_path("beta")).unwrap();
    let parsed = xlqy_dist_core::envelope::parse_unverified(&current).unwrap();
    let pointer = xlqy_dist_core::channel_codec::decode_channel(&parsed.payload).unwrap();
    assert_eq!((pointer.seq, pointer.entries[0].build_seq), (2, 2));
}
