//! The manifest and the blobs are fetched from the configured mirrors
//! first, in the same order as `keys.xsg` and the channel pointer; the
//! pointer's signed `base_urls` come after them.

mod common;

use std::sync::Mutex;

use anyhow::Result;
use common::*;
use xlqy_launcher_core::error::{fail, Kind};
use xlqy_launcher_core::ops;
use xlqy_launcher_core::progress::Progress;
use xlqy_launcher_core::transport::{DefaultTransport, Transport};

const POINTER_MIRROR: &str = "https://pointer-mirror.invalid/";

/// `file://` for the local site; the pointer's mirror answers with an error.
/// Every URL is recorded.
#[derive(Default)]
struct Recording {
    inner: DefaultTransport,
    urls: Mutex<Vec<String>>,
}

impl Transport for Recording {
    fn fetch(
        &self,
        url: &str,
        limit: u64,
        sink: &mut dyn FnMut(&[u8]) -> Result<()>,
    ) -> Result<u64> {
        self.urls.lock().unwrap().push(url.to_string());
        if url.starts_with(POINTER_MIRROR) {
            return Err(fail(Kind::Network, format!("GET {url}: refused")));
        }
        self.inner.fetch(url, limit, sink)
    }
}

#[test]
fn manifest_and_blobs_come_from_the_configured_mirror_first() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    write_tree(&dir.path().join("tree"), 1);
    let mut publisher = Publisher::new(dir.path());
    let manifest = publisher.publish(&dir.path().join("tree"), 1, &[POINTER_MIRROR.to_string()]);
    let site = publisher.assemble(&dir.path().join("site"));
    let cfg = config(
        &dir.path().join("game"),
        vec![site.clone()],
        publisher.roots(),
    );
    let net = Recording::default();

    // Act
    let (release, report) = ops::update(&cfg, &net, &Progress::default()).unwrap();

    // Assert
    let urls = net.urls.lock().unwrap();
    assert!(
        urls.iter().all(|u| !u.starts_with(POINTER_MIRROR)),
        "{urls:?}"
    );
    assert!(urls
        .iter()
        .any(|u| u.starts_with(&site) && u.contains("/v1/manifests/")));
    assert_eq!(report.blobs_fetched, manifest.blobs.len());
    assert_eq!(release.mirrors, vec![site, POINTER_MIRROR.to_string()]);
}
