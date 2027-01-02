//! `xlqy-dist`: XLQY desktop release tool (design §6.2). Everything is local:
//! `assemble` writes an uploadable Cloudflare Pages site directory; nothing
//! here deploys or contacts Cloudflare.

use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use anyhow::{ensure, Context, Result};
use clap::{Parser, Subcommand};
use xlqy_dist_core::build::{build, BuildSpec};
use xlqy_dist_core::envelope::{parse_unverified, TrustedKeys, MANIFEST_TYPE};
use xlqy_dist_core::keys::{
    default_release_key_path, load_public_key, load_signing_key, write_new_keypair,
};
use xlqy_dist_core::manifest_codec::{decode_manifest, encode_manifest};
use xlqy_dist_core::model::{LaunchSpec, Manifest, PackParams, Platform, Product};
use xlqy_dist_core::prior::PriorIndex;
use xlqy_dist_core::release::{
    sign_manifest, update_channel, write_keyset, ChannelSet, ChannelUpdate,
};
use xlqy_dist_core::scan::{scan, InputMapping, ScanOptions};
use xlqy_dist_core::store::Store;
use xlqy_dist_core::{hex_hash, offline, release_packs, sha256, site, site_verify};

#[derive(Parser)]
#[command(name = "xlqy-dist", about = "XLQY desktop distribution release tool")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Create a new Ed25519 key pair (<out> 0600 + <out>.pub). Never inside a git tree.
    Keygen {
        #[arg(long)]
        out: PathBuf,
    },
    /// Root-sign the key set (keys.xsg) listing the release public keys.
    Keyset {
        #[arg(long)]
        store: PathBuf,
        #[arg(long = "root-key", required = true)]
        root_keys: Vec<PathBuf>,
        #[arg(long = "release-pub", required = true)]
        release_pubs: Vec<PathBuf>,
        #[arg(long)]
        version: u64,
        #[arg(long, default_value_t = 1)]
        threshold: u8,
    },
    /// Compute entries, reuse previous blobs, pack new blobs, write an unsigned manifest.
    Build(BuildArgs),
    /// Sign pending manifests with the release key.
    Sign {
        #[arg(long)]
        store: PathBuf,
        /// Defaults to ~/.config/xlqy-release/release-ed25519.key.
        #[arg(long)]
        key: Option<PathBuf>,
        #[arg(required = true)]
        pending: Vec<PathBuf>,
    },
    /// Write the next signed channel pointer (seq + 1) into the store. Does not publish.
    Channel {
        #[arg(long)]
        store: PathBuf,
        #[arg(long)]
        channel: String,
        /// product/platform=build_seq, e.g. game/macos-arm64=42.
        #[arg(long = "set", required = true)]
        sets: Vec<String>,
        #[arg(long)]
        key: Option<PathBuf>,
        /// Primary mirror (repeatable); omitted = keep the previous pointer's.
        #[arg(long = "base-url")]
        base_urls: Vec<String>,
        /// Backup mirror (repeatable; `backup_base_urls`, read by launcher
        /// build 5+ only, ignored by older launchers); omitted = keep the
        /// previous pointer's. Used only after a file failed on every primary.
        #[arg(long = "backup-base-url")]
        backup_base_urls: Vec<String>,
        /// Write the pointer without backup mirrors.
        #[arg(long)]
        clear_backup_base_urls: bool,
        #[arg(long, default_value_t = 30)]
        expires_days: u64,
        #[arg(long)]
        allow_downgrade: bool,
    },
    /// Assemble an uploadable Pages site directory (hard links into the store).
    Assemble {
        #[arg(long)]
        store: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value_t = 10)]
        keep_recent: usize,
    },
    /// Verify an assembled site locally: gates, signatures, every blob and file digest.
    Verify {
        #[arg(long)]
        site: PathBuf,
        #[arg(long = "root-pub", required = true)]
        root_pubs: Vec<PathBuf>,
        #[arg(long, default_value_t = 1)]
        root_threshold: usize,
        /// Export the authenticated channel dependencies for mirror staging.
        #[arg(long)]
        mirror_plan: Option<PathBuf>,
    },
    /// Offline payload ("完整版", docs/offline-bundle.md): copy one channel's game +
    /// launcher builds for one platform out of an assembled site, verified in full.
    OfflinePayload {
        #[arg(long)]
        site: PathBuf,
        #[arg(long = "root-pub", required = true)]
        root_pubs: Vec<PathBuf>,
        #[arg(long, default_value_t = 1)]
        root_threshold: usize,
        #[arg(long)]
        channel: String,
        #[arg(long)]
        platform: String,
        /// New payload directory (must not exist).
        #[arg(long)]
        out: PathBuf,
        /// Also write the payload's signed launcher build into this new directory.
        #[arg(long)]
        extract_launcher: Option<PathBuf>,
    },
    /// Files that the launcher installs from (docs/file-packs.md): one with the
    /// art for every platform, and for each platform one with the rest of the
    /// release and one with what is new since an older build.
    FilePacks(FilePacksArgs),
}

#[derive(clap::Args)]
struct FilePacksArgs {
    #[arg(long)]
    site: PathBuf,
    #[arg(long = "root-pub", required = true)]
    root_pubs: Vec<PathBuf>,
    #[arg(long, default_value_t = 1)]
    root_threshold: usize,
    /// Every channel whose players may use the files; repeatable.
    #[arg(long = "channel", required = true)]
    channels: Vec<String>,
    #[arg(long = "platform", required = true)]
    platforms: Vec<String>,
    /// Make a new asset pack with this word in its name, e.g. 2026-12.
    #[arg(long, conflicts_with = "assets", required_unless_present = "assets")]
    new_assets: Option<String>,
    /// The asset pack that players already have.
    #[arg(long)]
    assets: Option<PathBuf>,
    /// Also write update packs: what is new since this game build.
    #[arg(long)]
    since_build: Option<u64>,
    #[arg(long)]
    out: PathBuf,
}

#[derive(clap::Args)]
struct BuildArgs {
    #[arg(long)]
    store: PathBuf,
    #[arg(long)]
    product: String,
    #[arg(long)]
    platform: String,
    #[arg(long)]
    version: String,
    #[arg(long)]
    build_seq: u64,
    /// DEST=SRC mapping into the install tree; repeatable.
    #[arg(long = "input", required = true)]
    inputs: Vec<String>,
    /// Install-tree path of the executable to launch.
    #[arg(long)]
    launch: Option<String>,
    #[arg(long = "arg")]
    launch_args: Vec<String>,
    /// Previous manifest(s) (.xsg or .xrm) whose blobs may be reused.
    #[arg(long = "previous")]
    previous: Vec<PathBuf>,
    /// Defaults to $SOURCE_DATE_EPOCH, else 0, so rebuilds are identical.
    #[arg(long)]
    created_unix: Option<u64>,
    #[arg(long)]
    source_commit: Option<String>,
    #[arg(long, default_value_t = 0)]
    save_schema_version: u32,
    #[arg(long, default_value_t = 0)]
    min_launcher_build_seq: u64,
    #[arg(long = "exclude-name", default_values_t = vec![".DS_Store".to_string()])]
    exclude_names: Vec<String>,
    /// Fail if content contains files with this extension (e.g. json).
    #[arg(long = "forbid-ext")]
    forbid_exts: Vec<String>,
}

fn run_file_packs(args: FilePacksArgs) -> Result<()> {
    let roots = TrustedKeys {
        keys: args.root_pubs.iter().map(|p| load_public_key(p)).collect::<Result<Vec<_>>>()?,
        threshold: args.root_threshold,
    };
    let platforms = args.platforms.iter().map(|p| Platform::parse(p)).collect::<Result<Vec<_>>>()?;
    let art = match (&args.new_assets, &args.assets) {
        (Some(word), _) => release_packs::Art::New(word),
        (None, Some(path)) => release_packs::Art::Existing(path),
        (None, None) => anyhow::bail!("--new-assets or --assets"),
    };
    let packs = release_packs::make_packs(&release_packs::Request {
        site: &args.site,
        roots: &roots,
        channels: &args.channels,
        platforms: &platforms,
        art,
        since_build: args.since_build,
        out: &args.out,
    })?;
    for pack in packs {
        println!("pack={}", pack.path.display());
        println!("kind={}", pack.info.kind.as_str());
        println!("version={}", pack.info.version);
        println!("files={}", pack.names().count());
        println!("bytes={}", std::fs::metadata(&pack.path)?.len());
    }
    Ok(())
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Keygen { out } => {
            let public = write_new_keypair(&out)?;
            println!(
                "wrote {} (+ .pub), key id {}",
                out.display(),
                hex::encode(xlqy_dist_core::keys::key_id(&public))
            );
        }
        Command::Keyset {
            store,
            root_keys,
            release_pubs,
            version,
            threshold,
        } => {
            let store = Store::open(&store)?;
            let roots = root_keys
                .iter()
                .map(|p| load_signing_key(p))
                .collect::<Result<Vec<_>>>()?;
            let release = release_pubs
                .iter()
                .map(|p| load_public_key(p))
                .collect::<Result<Vec<_>>>()?;
            write_keyset(
                &store,
                &roots.iter().collect::<Vec<_>>(),
                &release,
                version,
                threshold,
            )?;
            println!(
                "wrote {} (version {version})",
                store.keyset_path().display()
            );
        }
        Command::Build(args) => run_build(args)?,
        Command::Sign {
            store,
            key,
            pending,
        } => {
            let store = Store::open(&store)?;
            let key = load_signing_key(&key_path(key)?)?;
            for path in pending {
                let (sha, length) = sign_manifest(&store, &path, &key)?;
                println!(
                    "signed {} -> manifests/{}.xsg ({length} bytes)",
                    path.display(),
                    hex_hash(&sha)
                );
            }
        }
        Command::Channel {
            store,
            channel,
            sets,
            key,
            base_urls,
            backup_base_urls,
            clear_backup_base_urls,
            expires_days,
            allow_downgrade,
        } => {
            let store = Store::open(&store)?;
            let key = load_signing_key(&key_path(key)?)?;
            let sets = sets
                .iter()
                .map(|s| ChannelSet::parse(s))
                .collect::<Result<Vec<_>>>()?;
            let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
            let update = ChannelUpdate {
                name: &channel,
                sets: &sets,
                base_urls: &base_urls,
                backup_base_urls: &backup_base_urls,
                clear_backup_base_urls,
                issued_unix: now,
                expires_unix: now + expires_days * 86_400,
                allow_downgrade,
            };
            let pointer = update_channel(&store, &key, &update)?;
            println!(
                "channel {} seq {} ({} entries); not published",
                pointer.channel,
                pointer.seq,
                pointer.entries.len()
            );
            println!("  base_urls: {:?}", pointer.base_urls);
            println!("  backup_base_urls: {:?}", pointer.backup_base_urls);
        }
        Command::Assemble {
            store,
            out,
            keep_recent,
        } => {
            let store = Store::open(&store)?;
            let report = site::assemble(&store, &out, keep_recent)?;
            println!(
                "assembled {}: {} files, {} bytes, {} manifests, {} channels, {} blobs, largest {} ({} bytes)",
                out.display(), report.stats.files, report.stats.total_bytes, report.manifests,
                report.channels, report.blobs, report.stats.max_file, report.stats.max_file_bytes
            );
        }
        Command::Verify {
            site,
            root_pubs,
            root_threshold,
            mirror_plan,
        } => {
            let keys = root_pubs
                .iter()
                .map(|p| load_public_key(p))
                .collect::<Result<Vec<_>>>()?;
            let started = Instant::now();
            let report = site_verify::verify_site(
                &site,
                &TrustedKeys {
                    keys,
                    threshold: root_threshold,
                },
            )?;
            if let Some(path) = mirror_plan {
                use std::io::Write;
                let mut plan = std::fs::File::create_new(path)?;
                for (name, (hash, urls)) in &report.channel_backups {
                    writeln!(
                        plan,
                        "channel {name} {} {}",
                        hex_hash(hash),
                        urls.join(" ")
                    )?;
                }
                for file in &report.channel_files {
                    writeln!(plan, "file {file}")?;
                }
            }
            println!(
                "verify OK in {:.1}s: {} files ({} bytes, max {} = {} bytes), keyset v{}, {} channels, {} manifests, {} blobs ({} decoded bytes), {} file entries",
                started.elapsed().as_secs_f64(), report.stats.files, report.stats.total_bytes,
                report.stats.max_file, report.stats.max_file_bytes, report.keyset_version,
                report.channels, report.manifests, report.blobs, report.decoded_bytes, report.file_entries
            );
        }
        Command::FilePacks(args) => run_file_packs(args)?,
        Command::OfflinePayload {
            site,
            root_pubs,
            root_threshold,
            channel,
            platform,
            out,
            extract_launcher,
        } => {
            let roots = TrustedKeys {
                keys: root_pubs
                    .iter()
                    .map(|p| load_public_key(p))
                    .collect::<Result<Vec<_>>>()?,
                threshold: root_threshold,
            };
            let platform = Platform::parse(&platform)?;
            let started = Instant::now();
            let r = offline::make_payload(&site, &out, &roots, &channel, platform)?;
            let m = &r.marker;
            println!("payload={}", out.display());
            println!("channel={}", m.channel);
            println!("platform={}", m.platform.as_str());
            println!("game_build_seq={}", m.game_build_seq);
            println!("game_version={}", m.game_version);
            println!("game_install_size={}", r.game_install_size);
            println!("launcher_build_seq={}", m.launcher_build_seq);
            println!("launcher_version={}", m.launcher_version);
            println!("blobs={}", r.blobs);
            println!("blob_bytes={}", r.blob_bytes);
            println!("blobs_linked={}", r.linked);
            println!("files={}", r.files);
            println!("total_bytes={}", r.total_bytes);
            if let Some(dir) = extract_launcher {
                let chain = offline::read_chain(&out, &roots, &channel)?;
                let launcher = chain.select(&out, Product::Launcher, platform)?;
                offline::extract(&out, &launcher.manifest, &dir)?;
                let exe = launcher
                    .manifest
                    .launch
                    .as_ref()
                    .map(|l| l.executable.clone())
                    .unwrap_or_default();
                println!("launcher_dir={}", dir.display());
                println!("launcher_executable={exe}");
            }
            println!("verified_secs={:.1}", started.elapsed().as_secs_f64());
        }
    }
    Ok(())
}

fn key_path(key: Option<PathBuf>) -> Result<PathBuf> {
    key.map_or_else(default_release_key_path, Ok)
}

fn load_previous(path: &Path) -> Result<Manifest> {
    let bytes = std::fs::read(path).with_context(|| format!("read {}", path.display()))?;
    let payload = if path.extension().and_then(|e| e.to_str()) == Some("xsg") {
        let parsed = parse_unverified(&bytes)?;
        ensure!(
            parsed.payload_type == MANIFEST_TYPE,
            "{} is not a manifest",
            path.display()
        );
        parsed.payload
    } else {
        bytes
    };
    decode_manifest(&payload)
}

fn run_build(args: BuildArgs) -> Result<()> {
    let started = Instant::now();
    let store = Store::open(&args.store)?;
    let inputs = args
        .inputs
        .iter()
        .map(|i| InputMapping::parse(i))
        .collect::<Result<Vec<_>>>()?;
    let options = ScanOptions {
        exclude_names: args.exclude_names,
        forbidden_extensions: args
            .forbid_exts
            .iter()
            .map(|e| e.to_ascii_lowercase())
            .collect(),
    };
    let items = scan(&inputs, &options)?;
    let scanned = started.elapsed();
    let previous = args
        .previous
        .iter()
        .map(|p| load_previous(p))
        .collect::<Result<Vec<_>>>()?;
    let prior = PriorIndex::from_manifests(&previous, &store)?;
    let created_unix = match args.created_unix {
        Some(value) => value,
        None => std::env::var("SOURCE_DATE_EPOCH")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0),
    };
    let spec = BuildSpec {
        product: Product::parse(&args.product)?,
        platform: Platform::parse(&args.platform)?,
        version: args.version,
        build_seq: args.build_seq,
        source_commit: args.source_commit,
        protocol_tag: vec![],
        save_schema_version: args.save_schema_version,
        min_launcher_build_seq: args.min_launcher_build_seq,
        launch: args.launch.map(|executable| LaunchSpec {
            executable,
            args: args.launch_args,
        }),
        created_unix,
        params: PackParams::default(),
    };
    if let Some(launch) = &spec.launch {
        ensure!(
            items.iter().any(|i| i.path() == launch.executable),
            "launch executable {:?} is not in the install tree",
            launch.executable
        );
    }
    let (manifest, r) = build(&items, &spec, &prior, &store)?;
    let payload = encode_manifest(&manifest);
    let pending = store.pending_path(spec.product, spec.platform, spec.build_seq);
    xlqy_dist_core::store::write_atomic(&pending, &payload)?;
    println!(
        "pending manifest: {} ({} bytes, sha256 {})",
        pending.display(),
        payload.len(),
        hex_hash(&sha256(&payload))
    );
    println!(
        "entries {} (files {}, chunked {}), install {} bytes; pieces {} (reused {}); blobs {} total = {} new + {} reused",
        r.entries, r.files, r.chunked_files, r.install_size, r.pieces, r.pieces_reused,
        r.blobs_total, r.blobs_new, r.blobs_reused
    );
    println!(
        "new blob bytes: stored {} decoded {} ({} newly written); reused blob stored bytes {}; all referenced stored bytes {}",
        r.new_stored_bytes, r.new_decoded_bytes, r.blobs_newly_written, r.reused_stored_bytes, r.total_stored_bytes
    );
    println!(
        "timing: scan {:.1}s, total {:.1}s",
        scanned.as_secs_f64(),
        started.elapsed().as_secs_f64()
    );
    Ok(())
}
