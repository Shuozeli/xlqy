//! Test fixtures: publish local sites with `xlqy-dist-core` (throwaway keys)
//! and point the launcher at them through `file://` URLs.

#![allow(dead_code)]

pub mod hosts;
pub mod packs;
pub mod slow_http;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use ed25519_dalek::SigningKey;
use xlqy_dist_core::build::{build, BuildSpec};
use xlqy_dist_core::envelope::TrustedKeys;
use xlqy_dist_core::keys::generate_signing_key;
use xlqy_dist_core::manifest_codec::encode_manifest;
use xlqy_dist_core::model::*;
use xlqy_dist_core::prior::PriorIndex;
use xlqy_dist_core::release::{
    sign_manifest, update_channel, write_keyset, ChannelSet, ChannelUpdate,
};
use xlqy_dist_core::scan::{scan, InputMapping, ScanOptions};
use xlqy_dist_core::site::assemble;
use xlqy_dist_core::store::Store;
use xlqy_launcher_core::download::DownloadOptions;
use xlqy_launcher_core::ops::Config;
use xlqy_launcher_core::remote::RetryPolicy;

pub const CHANNEL: &str = "beta";
pub const GAME: &str = if cfg!(windows) { "app/bin/game.cmd" } else { "app/bin/game.sh" };

pub fn noise(len: usize, mut state: u64) -> Vec<u8> {
    (0..len)
        .map(|_| {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            (state.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 56) as u8
        })
        .collect()
}

/// A small game tree: app part + content part (Chinese paths, a chunked
/// big file, duplicates, an empty file, a symlink on unix). `variant`
/// changes a few files so v2 differs from v1.
pub fn write_tree(root: &Path, variant: u64) {
    fs::create_dir_all(root.join("app/bin")).unwrap();
    fs::create_dir_all(root.join("content/data/maps")).unwrap();
    fs::create_dir_all(root.join("content/assets/ui")).unwrap();
    let game = "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$XLQY_TEST_OUT\"\nprintf 'env=%s\\ncwd=%s\\n' \"$XLQY_CONTENT_DIR\" \"$(pwd)\" >> \"$XLQY_TEST_OUT\"\n";
    fs::write(root.join("app/bin/game.sh"), game).unwrap();
    // Windows stand-in game: a batch file (std runs .cmd through cmd.exe).
    let cmd = "@echo off\r\necho %*> \"%XLQY_TEST_OUT%\"\r\necho env=%XLQY_CONTENT_DIR%>> \"%XLQY_TEST_OUT%\"\r\necho cwd=%CD%>> \"%XLQY_TEST_OUT%\"\r\n";
    fs::write(root.join("app/bin/game.cmd"), cmd).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(root.join("app/bin/game.sh"), fs::Permissions::from_mode(0o755))
            .unwrap();
        let _ = fs::remove_file(root.join("app/current"));
        std::os::unix::fs::symlink("bin", root.join("app/current")).unwrap();
    }
    fs::write(root.join("content/data/maps/苗疆竹林.xmap"), b"map ".repeat(5000)).unwrap();
    fs::write(root.join("content/data/zero"), b"").unwrap();
    fs::write(root.join("content/assets/ui/a.png"), noise(400_000, 1)).unwrap();
    fs::write(root.join("content/assets/ui/b.png"), noise(400_000, 1)).unwrap();
    for i in 0..40u64 {
        let seed = if i < 4 { 100 + i + variant * 1000 } else { 100 + i };
        fs::write(
            root.join(format!("content/assets/ui/sprite{i:02}.png")),
            noise(300_000, seed),
        )
        .unwrap();
    }
    // Chunked file whose tail changes per variant (FastCDC keeps the rest).
    let mut big = noise(24 * 1024 * 1024, 5);
    big.extend_from_slice(format!("tail-{variant}").as_bytes());
    fs::write(root.join("content/data/big.bin"), big).unwrap();
    fs::write(root.join("content/data/version.txt"), format!("v{variant}")).unwrap();
}

pub struct Publisher {
    pub store: Store,
    pub release: SigningKey,
    pub root: SigningKey,
    pub manifests: Vec<Manifest>,
    /// Packing for the next builds (tests use small blobs to get many).
    pub params: PackParams,
    /// Signed `backup_base_urls` of the next pointers.
    pub backup_base_urls: Vec<String>,
}

impl Publisher {
    pub fn new(dir: &Path) -> Self {
        Self {
            store: Store::open(&dir.join("store")).unwrap(),
            release: generate_signing_key().unwrap(),
            root: generate_signing_key().unwrap(),
            manifests: Vec::new(),
            params: PackParams::default(),
            backup_base_urls: Vec::new(),
        }
    }

    pub fn roots(&self) -> TrustedKeys {
        TrustedKeys {
            keys: vec![self.root.verifying_key()],
            threshold: 1,
        }
    }

    /// Build `tree` as `build_seq` (reusing earlier blobs), sign, point the
    /// channel at it.
    pub fn publish(&mut self, tree: &Path, build_seq: u64, base_urls: &[String]) -> Manifest {
        self.publish_as(Product::Game, tree, build_seq, base_urls, GAME)
    }

    /// Same as [`Self::publish`] for any product (the launcher's own channel entry).
    pub fn publish_as(
        &mut self,
        product: Product,
        tree: &Path,
        build_seq: u64,
        base_urls: &[String],
        executable: &str,
    ) -> Manifest {
        let inputs = [InputMapping::parse(&format!("={}", tree.display())).unwrap()];
        let items = scan(&inputs, &ScanOptions::default()).unwrap();
        let prior = PriorIndex::from_manifests(&self.manifests, &self.store).unwrap();
        let spec = BuildSpec {
            product,
            platform: xlqy_launcher_core::current_platform(),
            version: format!("0.0.{build_seq}"),
            build_seq,
            source_commit: None,
            protocol_tag: vec![],
            save_schema_version: 1,
            min_launcher_build_seq: 0,
            launch: Some(LaunchSpec {
                executable: executable.into(),
                args: vec!["--from-manifest".into()],
            }),
            created_unix: 1_700_000_000,
            params: self.params.clone(),
        };
        let (manifest, _) = build(&items, &spec, &prior, &self.store).unwrap();
        let pending = self.store.pending_path(manifest.product, manifest.platform, build_seq);
        fs::write(&pending, encode_manifest(&manifest)).unwrap();
        if !self.store.keyset_path().exists() {
            write_keyset(&self.store, &[&self.root], &[self.release.verifying_key()], 1, 1)
                .unwrap();
        }
        sign_manifest(&self.store, &pending, &self.release).unwrap();
        let sets = [ChannelSet {
            product,
            platform: manifest.platform,
            build_seq,
        }];
        let update = ChannelUpdate {
            name: CHANNEL,
            sets: &sets,
            base_urls,
            backup_base_urls: &self.backup_base_urls,
            clear_backup_base_urls: false,
            issued_unix: 1,
            expires_unix: 0,
            allow_downgrade: false,
        };
        update_channel(&self.store, &self.release, &update).unwrap();
        self.manifests.push(manifest.clone());
        manifest
    }

    /// Assemble a fresh site directory and return its `file://` URL.
    pub fn assemble(&self, out: &Path) -> String {
        assemble(&self.store, out, 10).unwrap();
        file_url(out)
    }
}

pub fn file_url(path: &Path) -> String {
    let text = path.display().to_string().replace('\\', "/");
    if text.starts_with('/') {
        format!("file://{text}/")
    } else {
        format!("file:///{text}/")
    }
}

/// Keep test runs out of the user's real launcher log.
pub fn quiet_user_log() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let dir = std::env::temp_dir().join(format!("xlqy-launcher-test-logs-{}", std::process::id()));
        std::env::set_var(xlqy_launcher_core::logfile::ENV, dir);
    });
}

pub fn config(root: &Path, base_urls: Vec<String>, roots: TrustedKeys) -> Config {
    quiet_user_log();
    Config {
        root: root.to_path_buf(),
        base_urls,
        backup_urls: Vec::new(),
        channel: CHANNEL.into(),
        product: Product::Game,
        platform: xlqy_launcher_core::current_platform(),
        download: DownloadOptions {
            concurrency: 3,
            attempts_per_mirror: 2,
            backoff_base: Duration::from_millis(1),
            backoff_max: Duration::from_millis(5),
            limit_rate: None,
            seeds: Vec::new(),
            mirror_cooldown: Duration::from_secs(60),
            // Deterministic: tests never depend on where the machine is.
            region: xlqy_launcher_core::region::RegionPolicy::Fixed(xlqy_launcher_core::region::Region::Abroad),
            ..DownloadOptions::default()
        },
        fetch: RetryPolicy {
            attempts: 2,
            backoff_base: Duration::from_millis(1),
            backoff_max: Duration::from_millis(5),
            primary_rounds: 1,
        },
        threads: 4,
        roots,
        launcher_build_seq: 1,
        payload: None,
    }
}

/// Paths of every blob file in an assembled site.
pub fn site_blobs(site: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for dir in fs::read_dir(site.join("v1/blobs")).unwrap().flatten() {
        for f in fs::read_dir(dir.path()).unwrap().flatten() {
            out.push(f.path());
        }
    }
    out.sort();
    out
}

/// `write_tree` plus one declared actor sheet (indexed, 2 frames x 2
/// directions, wider than the client's 4096 px worker-decode limit).
pub fn write_tree_with_big_sheet(root: &std::path::Path) {
    write_tree(root, 1);
    write_map_tile(root);
    let sheets = root.join("content/assets/enemies/sheets");
    fs::create_dir_all(&sheets).unwrap();
    let (width, height) = (4100_u32, 4_u32);
    let mut png_bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png_bytes, width, height);
        encoder.set_color(png::ColorType::Indexed);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_palette(vec![0, 0, 0, 200, 10, 10, 10, 200, 10]);
        encoder.set_trns(vec![0]);
        let data: Vec<u8> = (0..width * height).map(|i| (i % 3) as u8).collect();
        encoder.write_header().unwrap().write_image_data(&data).unwrap();
    }
    fs::write(sheets.join("abc1.png"), png_bytes).unwrap();
    fs::create_dir_all(root.join("content/data/sprites")).unwrap();
    fs::write(
        root.join("content/data/sprites/actor_sprites.json"),
        r#"{"schema_version":1,"enemies":{"a":{"category":"enemies","id":"abc1","fw":2050.0,"fh":2.0,"dirs":2,"frames":2,"actions":[]}}}"#,
    )
    .unwrap();
}

/// One indexed ground tile under `content/assets/tiles/` (a map pack group).
pub fn write_map_tile(root: &std::path::Path) {
    let tiles = root.join("content/assets/tiles/七星洞");
    fs::create_dir_all(&tiles).unwrap();
    let mut png_bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png_bytes, 8, 4);
        encoder.set_color(png::ColorType::Indexed);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_palette(vec![10, 20, 30, 40, 50, 60]);
        let data: Vec<u8> = (0..32).map(|i| (i % 2) as u8).collect();
        encoder.write_header().unwrap().write_image_data(&data).unwrap();
    }
    fs::write(tiles.join("0001_f000.png"), png_bytes).unwrap();
}
