//! A site, the files made out of it, and a network that counts.

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use anyhow::Result;
use xlqy_dist_core::filepack::{FilePack, PackKind};
use xlqy_dist_core::model::{Manifest, PackParams};
use xlqy_dist_core::release_packs::{make_packs, Art, Request};
use xlqy_launcher_core::error::{fail, Kind};
use xlqy_launcher_core::filepacks::{install_prepared, prepare, Prepared};
use xlqy_launcher_core::install::InstallReport;
use xlqy_launcher_core::layout::Layout;
use xlqy_launcher_core::ops::{self, Config};
use xlqy_launcher_core::progress::Progress;
use xlqy_launcher_core::transport::{DefaultTransport, Transport};
use xlqy_launcher_core::verify::verify_tree;

use super::*;

pub const NOWHERE: &str = "https://dl.invalid/";

/// Real `file://` transport that records what is asked for; `https` fails.
#[derive(Default)]
pub struct Network {
    pub inner: DefaultTransport,
    pub urls: Mutex<Vec<String>>,
}

impl Transport for Network {
    fn fetch(&self, url: &str, limit: u64, sink: &mut dyn FnMut(&[u8]) -> Result<()>) -> Result<u64> {
        self.urls.lock().unwrap().push(url.to_string());
        if url.starts_with("https://") {
            return Err(fail(Kind::Network, format!("GET {url}: connection refused")));
        }
        self.inner.fetch(url, limit, sink)
    }
}

impl Network {
    pub fn blobs(&self) -> usize {
        self.urls.lock().unwrap().iter().filter(|url| url.contains("/v1/blobs/")).count()
    }
}

pub struct Fixture {
    pub _dir: tempfile::TempDir,
    pub work: PathBuf,
    pub publisher: Publisher,
    pub builds: Vec<Manifest>,
}

impl Fixture {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let work = dir.path().to_path_buf();
        let mut publisher = Publisher::new(&work);
        publisher.params = PackParams { blob_target_decoded: 256 * 1024, ..PackParams::default() };
        let mut fixture = Self { _dir: dir, work, publisher, builds: Vec::new() };
        fixture.publish(1);
        fixture
    }

    /// Build `n`: other data than the one before, and four other pictures.
    pub fn publish(&mut self, n: u64) {
        write_tree(&self.work.join("tree"), n);
        self.publisher.manifests.clear(); // custom pack params: full build
        let m = self.publisher.publish(&self.work.join("tree"), n, &[]);
        self.publisher.assemble(&self.site(n));
        self.builds.push(m);
    }

    pub fn site(&self, n: u64) -> PathBuf {
        self.work.join(format!("site{n}"))
    }

    pub fn packs(&self, n: u64, art: Art, since_build: Option<u64>, out: &str) -> Vec<FilePack> {
        make_packs(&Request {
            site: &self.site(n),
            roots: &self.publisher.roots(),
            channels: &[CHANNEL.to_owned()],
            platforms: &[xlqy_launcher_core::current_platform()],
            art,
            since_build,
            out: &self.work.join(out),
        })
        .unwrap()
    }

    pub fn config(&self, root: &str, base: &str) -> Config {
        config(&self.work.join(root), vec![base.to_owned()], self.publisher.roots())
    }

    pub fn online(&self, root: &str, n: u64) -> Config {
        self.config(root, &file_url(&self.site(n)))
    }

    /// Install build `n` over the network.
    pub fn installed(&self, root: &str, n: u64) -> Config {
        let cfg = self.online(root, n);
        ops::update(&cfg, &Network::default(), &Progress::default()).unwrap();
        cfg
    }
}

pub fn of(packs: &[FilePack], kind: PackKind) -> FilePack {
    packs.iter().find(|pack| pack.info.kind == kind).unwrap().clone()
}

pub fn current(cfg: &Config) -> Option<u64> {
    ops::status(&Layout::new(&cfg.root)).unwrap().current.map(|c| c.build_seq)
}

pub fn whole(cfg: &Config, m: &Manifest) -> bool {
    verify_tree(&Layout::new(&cfg.root).version_dir(m.build_seq), m, true, 4, None).is_empty()
}

pub fn install(cfg: &Config, packs: &[FilePack], net: &Network) -> Result<(Prepared, InstallReport)> {
    let prepared = prepare(cfg, packs, net, &Progress::default())?;
    let report = install_prepared(cfg, packs, &prepared, net, &Progress::default())?;
    Ok((prepared, report))
}

/// Write `bytes` as another file, for damage.
pub fn copy_with(pack: &FilePack, name: &str, change: impl FnOnce(&mut Vec<u8>)) -> PathBuf {
    let mut bytes = fs::read(&pack.path).unwrap();
    change(&mut bytes);
    let path = pack.path.with_file_name(name);
    fs::write(&path, bytes).unwrap();
    path
}
