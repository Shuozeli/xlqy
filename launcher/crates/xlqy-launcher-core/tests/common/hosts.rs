//! Hosts of a set speed and content for the tests of the choice of the host.

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use xlqy_dist_core::model::{Manifest, PackParams};
use xlqy_launcher_core::choice::ChoicePolicy;
use xlqy_launcher_core::install::InstallReport;
use xlqy_launcher_core::ops;
use xlqy_launcher_core::progress::Progress;
use xlqy_launcher_core::transport::DefaultTransport;

use super::slow_http::{Behaviour, SlowServer};
use super::{config, noise, Publisher, GAME};

pub const DOWN: &str = "http://127.0.0.1:1/";
pub const FAST: u64 = 4_000_000;
pub const SLOW: u64 = 40_000;

/// A mirror that can start before the site it serves is written.
pub struct Mirror {
    pub dir: tempfile::TempDir,
    pub server: SlowServer,
}

impl Mirror {
    pub fn new(behaviour: Behaviour) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let server = SlowServer::start(dir.path(), behaviour);
        Self { dir, server }
    }

    pub fn rate(rate: u64) -> Self {
        Self::new(Behaviour { rate, honor_range: true, ..Behaviour::default() })
    }

    /// Put the whole site on it.
    pub fn fill(&self, publisher: &Publisher) {
        let site = tempfile::tempdir_in(self.dir.path()).unwrap();
        publisher.assemble(&site.path().join("v"));
        copy(&site.path().join("v"), self.dir.path());
    }

    /// Requests for blobs: how many, and for how many different ones.
    pub fn blobs(&self) -> (usize, usize) {
        let mut paths: Vec<String> = self.server.paths().into_iter().filter(|p| p.starts_with("v1/blobs/")).collect();
        let all = paths.len();
        paths.iter_mut().for_each(|p| *p = p.split(' ').next().unwrap().to_owned());
        paths.sort();
        paths.dedup();
        (all, paths.len())
    }
}

/// A game of blobs of 300 kB, published, and the launcher that installs it.
pub struct Run {
    pub publisher: Publisher,
    pub dir: tempfile::TempDir,
    pub manifest: Manifest,
    pub cfg: ops::Config,
}

impl Run {
    /// Publish `files` blobs on `mirrors` with the signed list `list`, for a
    /// launcher that knows `primary`.
    pub fn new(primary: &str, mirrors: &[&Mirror], list: &[&str], files: u64) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut publisher = Publisher::new(dir.path());
        publisher.params = PackParams { blob_target_decoded: 256 * 1024, ..PackParams::default() };
        publisher.backup_base_urls = list.iter().map(|url| url.to_string()).collect();
        let tree = dir.path().join("tree");
        write_game(&tree, files);
        let manifest = publisher.publish(&tree, 1, &[]);
        mirrors.iter().for_each(|mirror| mirror.fill(&publisher));
        let mut cfg = config(&dir.path().join("game"), vec![primary.into()], publisher.roots());
        cfg.download.choose = Some(ChoicePolicy {
            piece: 64 * 1024,
            limit: Duration::from_millis(1500),
            head_start: Duration::from_millis(500),
            look_after: Duration::from_millis(500),
            stall: Duration::from_secs(1),
            ..ChoicePolicy::default()
        });
        Self { publisher, dir, manifest, cfg }
    }

    pub fn install(&self) -> (anyhow::Result<InstallReport>, Duration) {
        let started = Instant::now();
        let result = ops::update(&self.cfg, &DefaultTransport::new(), &Progress::default());
        (result.map(|(_, report)| report), started.elapsed())
    }

    /// `download source:` lines of the game's log.
    pub fn choices(&self) -> Vec<String> {
        let log = fs::read_to_string(self.cfg.layout().log_file()).unwrap_or_default();
        log.lines().filter(|line| line.contains("download source: ")).map(str::to_owned).collect()
    }

    pub fn installed(&self) -> bool {
        let tree = self.dir.path().join("tree/content/assets/p0.bin");
        let there = self.cfg.layout().version_dir(1).join("content/assets/p0.bin");
        fs::read(tree).unwrap() == fs::read(there).unwrap_or_default()
    }
}

pub fn write_game(root: &Path, files: u64) {
    fs::create_dir_all(root.join("app/bin")).unwrap();
    fs::create_dir_all(root.join("content/assets")).unwrap();
    fs::write(root.join(GAME), "#!/bin/sh\nexit 0\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(root.join(GAME), fs::Permissions::from_mode(0o755)).unwrap();
    }
    for i in 0..files {
        fs::write(root.join(format!("content/assets/p{i}.bin")), noise(300_000, 40 + i)).unwrap();
    }
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        let to = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy(&entry.path(), &to);
        } else {
            fs::copy(entry.path(), to).unwrap();
        }
    }
}
