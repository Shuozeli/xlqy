//! Offline payloads (docs/offline-bundle.md): one platform's game + launcher
//! out of an assembled site, verified; the launcher extracted byte-exact.

use std::fs;
use std::path::Path;

use ed25519_dalek::SigningKey;
use xlqy_dist_core::build::{build, BuildSpec};
use xlqy_dist_core::envelope::TrustedKeys;
use xlqy_dist_core::keys::generate_signing_key;
use xlqy_dist_core::manifest_codec::encode_manifest;
use xlqy_dist_core::model::*;
use xlqy_dist_core::offline::{extract, make_payload, read_chain, read_marker, MARKER_FILE};
use xlqy_dist_core::prior::PriorIndex;
use xlqy_dist_core::release::{
    sign_manifest, update_channel, write_keyset, ChannelSet, ChannelUpdate,
};
use xlqy_dist_core::scan::{scan, InputMapping, ScanOptions};
use xlqy_dist_core::site::assemble;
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

struct Site {
    _dir: tempfile::TempDir,
    root: std::path::PathBuf,
    site: std::path::PathBuf,
    roots: TrustedKeys,
    launcher: Manifest,
}

fn publish(
    store: &Store,
    key: &SigningKey,
    prior: &mut Vec<Manifest>,
    tree: &Path,
    product: Product,
    platform: Platform,
    exe: &str,
) -> Manifest {
    let inputs = [InputMapping::parse(&format!("={}", tree.display())).unwrap()];
    let items = scan(&inputs, &ScanOptions::default()).unwrap();
    let index = PriorIndex::from_manifests(prior, store).unwrap();
    let spec = BuildSpec {
        product,
        platform,
        version: "1.0.0".into(),
        build_seq: 1,
        source_commit: None,
        protocol_tag: vec![],
        save_schema_version: 1,
        min_launcher_build_seq: 0,
        launch: Some(LaunchSpec {
            executable: exe.into(),
            args: vec![],
        }),
        created_unix: 1_700_000_000,
        params: PackParams::default(),
    };
    let (m, _) = build(&items, &spec, &index, store).unwrap();
    let pending = store.pending_path(product, platform, 1);
    fs::write(&pending, encode_manifest(&m)).unwrap();
    sign_manifest(store, &pending, key).unwrap();
    prior.push(m.clone());
    m
}

/// Game for both platforms + a macOS launcher, channel `stable`.
fn site() -> Site {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let game = root.join("game");
    fs::create_dir_all(game.join("data")).unwrap();
    fs::write(game.join("data/苗疆竹林.xmap"), b"map ".repeat(3000)).unwrap();
    fs::write(game.join("data/a.png"), noise(500_000, 1)).unwrap();
    fs::create_dir_all(root.join("win/bin")).unwrap();
    fs::write(root.join("win/bin/server.exe"), noise(200_000, 9)).unwrap();
    let launcher_tree = root.join("launcher");
    fs::create_dir_all(launcher_tree.join("L.app/Contents/MacOS")).unwrap();
    fs::write(
        launcher_tree.join("L.app/Contents/MacOS/l"),
        noise(70_000, 3),
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(
            launcher_tree.join("L.app/Contents/MacOS/l"),
            fs::Permissions::from_mode(0o755),
        )
        .unwrap();
    }
    let store = Store::open(&root.join("store")).unwrap();
    let (key, root_key) = (
        generate_signing_key().unwrap(),
        generate_signing_key().unwrap(),
    );
    write_keyset(&store, &[&root_key], &[key.verifying_key()], 1, 1).unwrap();
    let mut prior = Vec::new();
    publish(
        &store,
        &key,
        &mut prior,
        &game,
        Product::Game,
        Platform::MacosArm64,
        "data/a.png",
    );
    publish(
        &store,
        &key,
        &mut prior,
        &root.join("win"),
        Product::Game,
        Platform::WindowsX64,
        "bin/server.exe",
    );
    let launcher = publish(
        &store,
        &key,
        &mut prior,
        &launcher_tree,
        Product::Launcher,
        Platform::MacosArm64,
        "L.app/Contents/MacOS/l",
    );
    let sets = [
        ChannelSet {
            product: Product::Game,
            platform: Platform::MacosArm64,
            build_seq: 1,
        },
        ChannelSet {
            product: Product::Game,
            platform: Platform::WindowsX64,
            build_seq: 1,
        },
        ChannelSet {
            product: Product::Launcher,
            platform: Platform::MacosArm64,
            build_seq: 1,
        },
    ];
    let update = ChannelUpdate {
        name: "stable",
        sets: &sets,
        base_urls: &["https://dl.example/".to_string()],
        backup_base_urls: &[],
        clear_backup_base_urls: false,
        issued_unix: 1,
        expires_unix: 2,
        allow_downgrade: false,
    };
    update_channel(&store, &key, &update).unwrap();
    let site = root.join("site");
    assemble(&store, &site, 10).unwrap();
    let roots = TrustedKeys {
        keys: vec![root_key.verifying_key()],
        threshold: 1,
    };
    Site {
        _dir: dir,
        root,
        site,
        roots,
        launcher,
    }
}

#[test]
fn payload_holds_one_platform_and_verifies() {
    // Arrange
    let s = site();
    let out = s.root.join("payload");

    // Act
    let report = make_payload(&s.site, &out, &s.roots, "stable", Platform::MacosArm64).unwrap();

    // Assert
    let marker = read_marker(&out).unwrap();
    assert_eq!(
        (marker.channel.as_str(), marker.platform),
        ("stable", Platform::MacosArm64)
    );
    assert_eq!(fs::read_dir(out.join("v1/manifests")).unwrap().count(), 2);
    assert_eq!(report.files, report.blobs + 5); // keys, pointer, 2 manifests, marker
    let chain = read_chain(&out, &s.roots, "stable").unwrap();
    assert!(chain
        .select(&out, Product::Game, Platform::WindowsX64)
        .is_err());
    assert!(out.join(MARKER_FILE).is_file());
    assert_eq!(
        fs::read(out.join("v1/channels/stable.xsg")).unwrap(),
        fs::read(s.site.join("v1/channels/stable.xsg")).unwrap()
    );
}

#[test]
fn payload_is_not_made_from_a_tampered_site() {
    // Arrange
    let s = site();
    let blob = s.site.join(xlqy_dist_core::store::blob_rel_path(
        &s.launcher.blobs[0].sha256,
    ));
    let mut bytes = fs::read(&blob).unwrap();
    bytes[0] ^= 1;
    fs::remove_file(&blob).unwrap();
    fs::write(&blob, bytes).unwrap();
    let out = s.root.join("payload");

    // Act
    let result = make_payload(&s.site, &out, &s.roots, "stable", Platform::MacosArm64);

    // Assert
    assert!(result.is_err());
    assert!(!out.exists());
    assert_eq!(
        fs::read_dir(&s.root)
            .unwrap()
            .filter(|e| {
                e.as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .contains("partial")
            })
            .count(),
        0
    );
}

#[test]
fn payload_is_refused_for_an_unknown_root() {
    // Arrange
    let s = site();
    let other = TrustedKeys {
        keys: vec![generate_signing_key().unwrap().verifying_key()],
        threshold: 1,
    };

    // Act
    let result = make_payload(
        &s.site,
        &s.root.join("payload"),
        &other,
        "stable",
        Platform::MacosArm64,
    );

    // Assert
    assert!(result.is_err());
}

#[test]
fn extracted_launcher_is_byte_exact() {
    // Arrange
    let s = site();
    let out = s.root.join("payload");
    make_payload(&s.site, &out, &s.roots, "stable", Platform::MacosArm64).unwrap();
    let dest = s.root.join("extracted");

    // Act
    extract(&out, &s.launcher, &dest).unwrap();

    // Assert
    assert_eq!(
        fs::read(dest.join("L.app/Contents/MacOS/l")).unwrap(),
        fs::read(s.root.join("launcher/L.app/Contents/MacOS/l")).unwrap()
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(dest.join("L.app/Contents/MacOS/l"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o755);
    }
}
