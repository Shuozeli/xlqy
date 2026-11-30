//! Headless download verifier: fetches a release over the launcher's own
//! transport, retry and mirror code, verifies every blob against the signed
//! manifest and reports throughput. Nothing is installed.
//!
//! ```text
//! xlqy-launcher-verify [--base-url U]... [--channel stable] [--product game]
//!     [--platform windows-x64 | --all] [--concurrency 6] [--configured-only]
//!     [--root R] [--work DIR] [--delete-as-you-go] [--keep] [--limit N]
//!     [--backup-base-url U]... [--no-backup] [--unreachable HOST]...
//! ```
//!
//! * The signed chain (`keys.xsg` -> channel -> manifest) goes through
//!   `remote::fetch_release_with` and each blob through
//!   `download::download_blobs`, i.e. the launcher's transport (20 s
//!   connect / 60 s first byte / 45 s stall), retries and mirror demotion.
//! * Blob bases are the pointer's `base_urls`, then `--base-url`s, then the
//!   `mirrors.txt` of `--root` (as the launcher does); `--configured-only`
//!   uses only `--base-url`s (to test one mirror in isolation).
//! * Backup mirrors (launcher build 5, `mirrors.rs`): `--backup-base-url`s,
//!   else the built-in backup when the bases are the default CDN (as the
//!   launcher CLI does); `--no-backup` disables them. With backups the run
//!   is one `download::download_blobs_tiered` call over all blobs (one
//!   shared mirror cooldown, exactly like an install); each blob reports
//!   the mirror that served it, and `requests_backup=` counts every request
//!   (chain and blobs, failed attempts included) sent to a backup.
//! * `--unreachable HOST` makes every request to HOST fail like a refused
//!   connection (a host-level failure), e.g. the pointer's signed
//!   `dl.example.com`, without touching the system's network config.
//! * Every worker downloads one blob at a time into its own directory, so
//!   with `--delete-as-you-go` peak disk use is about one blob per worker.
//! * Output is `key=value` lines; exit status is 0 only if every blob
//!   verified.

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use xlqy_launcher_core::dist::hex_hash;
use xlqy_launcher_core::dist::model::{BlobRef, Platform, Product};
use xlqy_launcher_core::dist::trust::TrustState;
use xlqy_launcher_core::download::{self, DownloadOptions};
use xlqy_launcher_core::layout::Layout;
use xlqy_launcher_core::mirrors::{self, Tiers};
use xlqy_launcher_core::progress::Progress;
use xlqy_launcher_core::remote::{self, Fetch};
use xlqy_launcher_core::transport::{DefaultTransport, Transport};
use xlqy_launcher_core::{ops, roots};

struct Args {
    base_urls: Vec<String>,
    channel: String,
    product: Product,
    platform: Platform,
    all: bool,
    concurrency: usize,
    configured_only: bool,
    root: Option<PathBuf>,
    work: Option<PathBuf>,
    delete_as_you_go: bool,
    keep: bool,
    limit: Option<usize>,
    backup_base_urls: Vec<String>,
    no_backup: bool,
    unreachable: Vec<String>,
}

fn parse(args: &[String]) -> Result<Args> {
    let mut a = Args {
        base_urls: Vec::new(),
        channel: "stable".into(),
        product: Product::Game,
        platform: Platform::WindowsX64,
        all: false,
        concurrency: DownloadOptions::default().concurrency,
        configured_only: false,
        root: None,
        work: None,
        delete_as_you_go: false,
        keep: false,
        limit: None,
        backup_base_urls: Vec::new(),
        no_backup: false,
        unreachable: Vec::new(),
    };
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = || {
            it.next()
                .with_context(|| format!("{arg} needs a value"))
                .cloned()
        };
        match arg.as_str() {
            "--base-url" => a.base_urls.push(value()?),
            "--channel" => a.channel = value()?,
            "--product" => a.product = Product::parse(&value()?)?,
            "--platform" => a.platform = Platform::parse(&value()?)?,
            "--all" => a.all = true,
            "--concurrency" => a.concurrency = value()?.parse::<usize>()?.clamp(1, 32),
            "--configured-only" => a.configured_only = true,
            "--root" => a.root = Some(value()?.into()),
            "--work" => a.work = Some(value()?.into()),
            "--delete-as-you-go" => a.delete_as_you_go = true,
            "--keep" => a.keep = true,
            "--limit" => a.limit = Some(value()?.parse()?),
            "--backup-base-url" => a.backup_base_urls.push(value()?),
            "--no-backup" => a.no_backup = true,
            "--unreachable" => a.unreachable.push(value()?.to_ascii_lowercase()),
            "-h" | "--help" => {
                println!(
                    "{}",
                    include_str!("xlqy-launcher-verify.rs")
                        .lines()
                        .take_while(|l| l.starts_with("//!"))
                        .map(|l| l.trim_start_matches("//!"))
                        .collect::<Vec<_>>()
                        .join("\n")
                );
                std::process::exit(0);
            }
            other => bail!("unknown argument {other:?}"),
        }
    }
    if a.base_urls.is_empty() {
        a.base_urls.push(remote::DEFAULT_BASE_URL.into());
    }
    if a.no_backup && !a.backup_base_urls.is_empty() {
        bail!("--no-backup conflicts with --backup-base-url");
    }
    if a.configured_only && a.root.is_some() {
        bail!("--configured-only ignores mirrors.txt; drop --root");
    }
    Ok(a)
}

/// The launcher's transport, timing the first body byte of each request.
struct TimedTransport {
    inner: DefaultTransport,
    /// URL (without query) -> first-byte times of its attempts, in order.
    first_byte: Mutex<HashMap<String, Vec<Duration>>>,
    /// Hosts whose requests fail as if the connection were refused.
    unreachable: Vec<String>,
    /// Every request URL (without query), in order, failed ones included.
    requests: Mutex<Vec<String>>,
}

fn url_host(url: &str) -> String {
    let rest = url.split("://").nth(1).unwrap_or(url);
    let authority = rest.split('/').next().unwrap_or(rest);
    let host = authority.rsplit('@').next().unwrap_or(authority);
    host.split(':').next().unwrap_or(host).to_ascii_lowercase()
}

impl TimedTransport {
    /// Log the request; refuse it when its host is `--unreachable`.
    fn admit(&self, url: &str) -> Result<()> {
        let key = url.split('?').next().unwrap_or(url).to_string();
        self.requests.lock().unwrap().push(key);
        let host = url_host(url);
        if self.unreachable.iter().any(|h| *h == host) {
            bail!("connect {host}: connection refused (simulated by --unreachable)");
        }
        Ok(())
    }

    fn record(&self, url: &str, started: Instant) {
        let key = url.split('?').next().unwrap_or(url).to_string();
        self.first_byte
            .lock()
            .unwrap()
            .entry(key)
            .or_default()
            .push(started.elapsed());
    }

    fn take(&self, url_prefix_free_key: &str) -> Vec<Duration> {
        self.first_byte
            .lock()
            .unwrap()
            .remove(url_prefix_free_key)
            .unwrap_or_default()
    }

    fn timed_sink<'s>(
        &'s self,
        url: &'s str,
        started: Instant,
        sink: &'s mut dyn FnMut(&[u8]) -> Result<()>,
    ) -> impl FnMut(&[u8]) -> Result<()> + 's {
        let mut seen = false;
        move |chunk| {
            if !seen {
                seen = true;
                self.record(url, started);
            }
            sink(chunk)
        }
    }
}

impl Transport for TimedTransport {
    fn fetch(
        &self,
        url: &str,
        limit: u64,
        sink: &mut dyn FnMut(&[u8]) -> Result<()>,
    ) -> Result<u64> {
        self.admit(url)?;
        let started = Instant::now();
        let mut timed = self.timed_sink(url, started, sink);
        self.inner.fetch(url, limit, &mut timed)
    }

    fn fetch_from(
        &self,
        url: &str,
        offset: u64,
        limit: u64,
        restart: &mut dyn FnMut() -> Result<()>,
        sink: &mut dyn FnMut(&[u8]) -> Result<()>,
    ) -> Result<(u64, u64)> {
        self.admit(url)?;
        let started = Instant::now();
        let mut timed = self.timed_sink(url, started, sink);
        self.inner
            .fetch_from(url, offset, limit, restart, &mut timed)
    }
}

fn ms(d: Duration) -> u128 {
    d.as_millis()
}

fn kib_per_s(bytes: u64, d: Duration) -> f64 {
    bytes as f64 / 1024.0 / d.as_secs_f64().max(1e-6)
}

fn median(mut v: Vec<u128>) -> Option<u128> {
    v.sort_unstable();
    (!v.is_empty()).then(|| v[v.len() / 2])
}

#[derive(Default)]
struct Totals {
    ok: AtomicU64,
    failed: AtomicU64,
    bytes: AtomicU64,
    retries: AtomicU64,
    attempt_failures: AtomicU64,
    first_byte_ms: Mutex<Vec<u128>>,
    peak_disk: AtomicU64,
    on_disk: AtomicU64,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(true) => std::process::exit(0),
        Ok(false) => std::process::exit(1),
        Err(e) => {
            eprintln!("error={e:#}");
            std::process::exit(2);
        }
    }
}

fn run(raw: &[String]) -> Result<bool> {
    let a = parse(raw)?;
    let work = a.work.clone().unwrap_or_else(|| {
        std::env::temp_dir().join(format!("xlqy-launcher-verify-{}", std::process::id()))
    });
    std::fs::create_dir_all(&work).with_context(|| format!("create {}", work.display()))?;
    if std::env::var_os("XLQY_LAUNCHER_LOG_DIR").is_none() {
        // Set before any thread starts; keeps the launcher log in the work dir.
        std::env::set_var("XLQY_LAUNCHER_LOG_DIR", work.join("logs"));
    }
    let result = verify(&a, &work);
    if !a.keep {
        let _ = std::fs::remove_dir_all(&work);
        println!("work_dir_removed={}", work.display());
    }
    result
}

fn verify(a: &Args, work: &Path) -> Result<bool> {
    let roots = roots::embedded_roots()?;
    println!("root_key_ids={}", roots::embedded_root_ids().join(","));
    let transport = TimedTransport {
        inner: DefaultTransport::new(),
        first_byte: Mutex::new(HashMap::new()),
        unreachable: a.unreachable.clone(),
        requests: Mutex::new(Vec::new()),
    };
    let mut bases = a.base_urls.clone();
    if let Some(root) = &a.root {
        for m in ops::remembered_mirrors(&Layout::new(root)) {
            if !bases.contains(&m) {
                bases.push(m);
            }
        }
    }
    println!("bases={}", bases.join(" "));
    let backups: Vec<String> = if a.no_backup {
        Vec::new()
    } else if !a.backup_base_urls.is_empty() {
        a.backup_base_urls.clone()
    } else if a.configured_only {
        Vec::new()
    } else {
        mirrors::builtin_backups(&bases)
    };
    println!("backup_bases={}", backups.join(" "));
    if !a.unreachable.is_empty() {
        println!("unreachable={}", a.unreachable.join(" "));
    }

    let targets: Vec<(Product, Platform)> = if a.all {
        vec![
            (Product::Game, Platform::WindowsX64),
            (Product::Game, Platform::MacosArm64),
            (Product::Launcher, Platform::WindowsX64),
            (Product::Launcher, Platform::MacosArm64),
        ]
    } else {
        vec![(a.product, a.platform)]
    };

    let chain_progress = Progress::default();
    let fetch = Fetch {
        transport: &transport,
        policy: remote::RetryPolicy::default(),
        progress: Some(&chain_progress),
        local_manifests: None,
        backup_bases: backups.clone(),
        health: Default::default(),
        manifest_download: None,
    };
    let mut blobs: Vec<BlobRef> = Vec::new();
    let mut seen = BTreeSet::new();
    let mut mirrors: Vec<String> = Vec::new();
    let mut tiers = Tiers::default();
    for (product, platform) in &targets {
        let started = Instant::now();
        let mut trust = TrustState::default();
        let release = remote::fetch_release_with(
            &fetch, &bases, &a.channel, *product, *platform, &roots, &mut trust,
        )
        .with_context(|| format!("{} {}", product.as_str(), platform.as_str()))?;
        println!(
            "release product={} platform={} version={} build={} channel_seq={} manifest={} manifest_bytes={} blobs={} chain_secs={:.2} expired={}",
            product.as_str(),
            platform.as_str(),
            release.manifest.version,
            release.manifest.build_seq,
            release.pointer.seq,
            hex_hash(&release.manifest_sha256),
            release.manifest_bytes.len(),
            release.manifest.blobs.len(),
            started.elapsed().as_secs_f64(),
            release.expired,
        );
        mirrors = if a.configured_only {
            bases.clone()
        } else {
            release.mirrors.clone()
        };
        tiers = if a.configured_only {
            Tiers::build(&bases, std::iter::empty(), &backups)
        } else {
            release.tiers()
        };
        for blob in &release.manifest.blobs {
            if seen.insert(blob.sha256) {
                blobs.push(blob.clone());
            }
        }
    }
    let mut chain_fb: Vec<(String, Vec<Duration>)> =
        transport.first_byte.lock().unwrap().drain().collect();
    chain_fb.sort();
    for (url, fbs) in chain_fb {
        let list: Vec<String> = fbs.iter().map(|d| ms(*d).to_string()).collect();
        println!("chain_first_byte url={url} ms={}", list.join(","));
    }
    println!(
        "chain_retries={}",
        chain_progress.retries.load(Ordering::Relaxed)
    );
    if let Some(limit) = a.limit {
        blobs.truncate(limit);
    }
    let total_bytes: u64 = blobs.iter().map(|b| b.stored_length).sum();
    println!(
        "plan blobs={} bytes={} mirrors={} backup_mirrors={} concurrency={} delete_as_you_go={}",
        blobs.len(),
        total_bytes,
        if tiers.backup.is_empty() { mirrors.join(" ") } else { tiers.primary.join(" ") },
        tiers.backup.join(" "),
        a.concurrency,
        a.delete_as_you_go
    );
    if !tiers.backup.is_empty() {
        return verify_tiered(a, work, &transport, &tiers, blobs);
    }

    let queue = Mutex::new(blobs.into_iter().collect::<VecDeque<_>>());
    let totals = Totals::default();
    let out = Mutex::new(());
    let started = Instant::now();
    std::thread::scope(|scope| {
        for worker in 0..a.concurrency {
            let (queue, totals, out, transport, mirrors) =
                (&queue, &totals, &out, &transport, &mirrors);
            let dir = work.join(format!("w{worker}"));
            let delete = a.delete_as_you_go;
            scope.spawn(move || loop {
                let Some(blob) = queue.lock().unwrap().pop_front() else {
                    return;
                };
                one_blob(transport, mirrors, &dir, &blob, delete, totals, out);
            });
        }
    });
    let elapsed = started.elapsed();
    let ok = totals.ok.load(Ordering::Relaxed);
    let failed = totals.failed.load(Ordering::Relaxed);
    let bytes = totals.bytes.load(Ordering::Relaxed);
    let fb = totals.first_byte_ms.lock().unwrap().clone();
    println!(
        "total ok={ok} failed={failed} bytes={bytes} secs={:.1} kib_per_s={:.0} mbit_per_s={:.2} retries={} attempt_failures={} first_byte_ms_median={} first_byte_ms_max={} peak_disk_bytes={}",
        elapsed.as_secs_f64(),
        kib_per_s(bytes, elapsed),
        bytes as f64 * 8.0 / 1e6 / elapsed.as_secs_f64().max(1e-6),
        totals.retries.load(Ordering::Relaxed),
        totals.attempt_failures.load(Ordering::Relaxed),
        median(fb.clone()).map_or("-".into(), |v| v.to_string()),
        fb.iter().max().map_or("-".into(), |v| v.to_string()),
        totals.peak_disk.load(Ordering::Relaxed),
    );
    print_requests(&transport, &tiers);
    println!("result={}", if failed == 0 { "ok" } else { "FAILED" });
    Ok(failed == 0)
}

fn one_blob(
    transport: &TimedTransport,
    mirrors: &[String],
    dir: &Path,
    blob: &BlobRef,
    delete: bool,
    totals: &Totals,
    out: &Mutex<()>,
) {
    let progress = Progress::default();
    let failures = Mutex::new(Vec::<String>::new());
    let log = |line: &str| {
        if line.starts_with("attempt ") {
            failures.lock().unwrap().push(line.to_string());
        }
    };
    let opts = DownloadOptions {
        concurrency: 1,
        ..DownloadOptions::default()
    };
    let started = Instant::now();
    let result = download::download_blobs(
        transport,
        mirrors,
        dir,
        std::slice::from_ref(blob),
        &opts,
        &progress,
        &log,
    );
    let secs = started.elapsed();
    let sha = hex_hash(&blob.sha256);
    // Independent re-check of the stored bytes against the signed manifest.
    let verified = result.is_ok() && download::cache_hit(dir, blob);
    let path = download::cached_path(dir, &blob.sha256);
    if verified {
        let now = totals
            .on_disk
            .fetch_add(blob.stored_length, Ordering::Relaxed)
            + blob.stored_length;
        totals.peak_disk.fetch_max(now, Ordering::Relaxed);
    }
    let mut first_bytes = Vec::new();
    for m in mirrors {
        let url = xlqy_launcher_core::transport::join_url(
            m,
            &xlqy_launcher_core::dist::store::blob_rel_path(&blob.sha256),
        );
        first_bytes.extend(transport.take(&url).into_iter().map(ms));
    }
    if delete {
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir_all(dir);
        if verified {
            totals
                .on_disk
                .fetch_sub(blob.stored_length, Ordering::Relaxed);
        }
    }
    let retries = progress.retries.load(Ordering::Relaxed);
    let failures = failures.into_inner().unwrap();
    totals.retries.fetch_add(retries, Ordering::Relaxed);
    totals
        .attempt_failures
        .fetch_add(failures.len() as u64, Ordering::Relaxed);
    if let Some(first) = first_bytes.last() {
        totals.first_byte_ms.lock().unwrap().push(*first);
    }
    let _guard = out.lock().unwrap();
    for f in &failures {
        println!("attempt_failure sha={} {f}", &sha[..12]);
    }
    let fb: Vec<String> = first_bytes.iter().map(u128::to_string).collect();
    if verified {
        totals.ok.fetch_add(1, Ordering::Relaxed);
        totals
            .bytes
            .fetch_add(blob.stored_length, Ordering::Relaxed);
        println!(
            "file sha={} bytes={} secs={:.2} kib_per_s={:.0} first_byte_ms={} retries={retries} status=ok",
            &sha[..12],
            blob.stored_length,
            secs.as_secs_f64(),
            kib_per_s(blob.stored_length, secs),
            if fb.is_empty() { "-".into() } else { fb.join(",") },
        );
    } else {
        totals.failed.fetch_add(1, Ordering::Relaxed);
        let why = match &result {
            Err(e) => format!("{e:#}"),
            Ok(_) => "downloaded bytes failed the size/sha256 re-check".into(),
        };
        println!(
            "file sha={} bytes={} secs={:.2} retries={retries} status=FAILED error={}",
            &sha[..12],
            blob.stored_length,
            secs.as_secs_f64(),
            why.replace('\n', " ")
        );
    }
}

/// Count requests sent to each tier (chain and blobs, failures included).
fn print_requests(transport: &TimedTransport, tiers: &Tiers) {
    let reqs = transport.requests.lock().unwrap();
    let under = |url: &String, bases: &[String]| {
        bases
            .iter()
            .any(|b| url.starts_with(b.trim_end_matches('/')))
    };
    let backup = reqs.iter().filter(|u| under(u, &tiers.backup)).count();
    let primary = reqs.iter().filter(|u| under(u, &tiers.primary)).count();
    println!(
        "requests total={} primary={} backup={} other={}",
        reqs.len(),
        primary,
        backup,
        reqs.len() - primary - backup
    );
    println!("requests_backup={backup}");
}

/// One tiered download over all blobs, like an install: a single shared
/// cooldown, blobs fall back to the backup tier only after failing on the
/// primary tier. With `--delete-as-you-go` each blob is re-checked and
/// deleted as soon as it is fetched.
fn verify_tiered(
    a: &Args,
    work: &Path,
    transport: &TimedTransport,
    tiers: &Tiers,
    blobs: Vec<BlobRef>,
) -> Result<bool> {
    let dir = work.join("cache");
    let by_sha: HashMap<String, BlobRef> =
        blobs.iter().map(|b| (hex_hash(&b.sha256), b.clone())).collect();
    let started = Instant::now();
    let opts = DownloadOptions {
        concurrency: a.concurrency,
        ..DownloadOptions::default()
    };
    let progress = Progress::default();
    let verified = Mutex::new(BTreeSet::<String>::new());
    let from_backup = AtomicU64::new(0);
    let backup_bytes = AtomicU64::new(0);
    let attempt_failures = AtomicU64::new(0);
    let on_disk = AtomicU64::new(0);
    let peak = AtomicU64::new(0);
    let out = Mutex::new(());
    let log = |line: &str| {
        let _guard = out.lock().unwrap();
        let t = started.elapsed().as_secs_f64();
        if let Some(rest) = line.strip_prefix("fetched ") {
            let mut parts = rest.splitn(3, ' ');
            let (sha, n, url) = (
                parts.next().unwrap_or(""),
                parts.next().unwrap_or("0"),
                parts.next().unwrap_or(""),
            );
            let backup = tiers.backup.iter().any(|b| url.starts_with(b.trim_end_matches('/')));
            let ok = by_sha
                .get(sha)
                .is_some_and(|b| download::cache_hit(&dir, b));
            if ok {
                verified.lock().unwrap().insert(sha.to_string());
                let len: u64 = n.parse().unwrap_or(0);
                let now = on_disk.fetch_add(len, Ordering::Relaxed) + len;
                peak.fetch_max(now, Ordering::Relaxed);
                if backup {
                    from_backup.fetch_add(1, Ordering::Relaxed);
                    backup_bytes.fetch_add(len, Ordering::Relaxed);
                }
                if a.delete_as_you_go {
                    if let Some(b) = by_sha.get(sha) {
                        let _ = std::fs::remove_file(download::cached_path(&dir, &b.sha256));
                        on_disk.fetch_sub(len, Ordering::Relaxed);
                    }
                }
            }
            println!(
                "file sha={} bytes={n} t={t:.1} source={} status={}",
                &sha[..sha.len().min(12)],
                if backup { "backup" } else { "primary" },
                if ok { "ok" } else { "FAILED" }
            );
        } else {
            if line.starts_with("attempt ") {
                attempt_failures.fetch_add(1, Ordering::Relaxed);
            }
            println!("log t={t:.1} {line}");
        }
    };
    let result =
        download::download_blobs_tiered(transport, tiers, &dir, &blobs, &opts, &progress, &log);
    let elapsed = started.elapsed();
    if let Err(e) = &result {
        println!("download_error={}", format!("{e:#}").replace('\n', " "));
    }
    let verified = verified.into_inner().unwrap();
    let ok = verified.len() as u64;
    let failed = blobs.len() as u64 - ok;
    let bytes: u64 = blobs
        .iter()
        .filter(|b| verified.contains(&hex_hash(&b.sha256)))
        .map(|b| b.stored_length)
        .sum();
    let bb = backup_bytes.load(Ordering::Relaxed);
    println!(
        "total ok={ok} failed={failed} bytes={bytes} secs={:.1} kib_per_s={:.0} mbit_per_s={:.2} from_backup={} backup_bytes={bb} retries={} attempt_failures={} peak_disk_bytes={}",
        elapsed.as_secs_f64(),
        kib_per_s(bytes, elapsed),
        bytes as f64 * 8.0 / 1e6 / elapsed.as_secs_f64().max(1e-6),
        from_backup.load(Ordering::Relaxed),
        progress.retries.load(Ordering::Relaxed),
        attempt_failures.load(Ordering::Relaxed),
        peak.load(Ordering::Relaxed),
    );
    print_requests(transport, tiers);
    let _ = std::fs::remove_dir_all(&dir);
    println!("result={}", if failed == 0 && result.is_ok() { "ok" } else { "FAILED" });
    Ok(failed == 0 && result.is_ok())
}
