//! Byte transport: HTTP(S) via `ureq` + rustls with the platform trust store
//! (design §4.4), and `file://` for local sites in tests. Bodies are
//! streamed to a sink after HTTP content decoding, capped at `limit` bytes.
//!
//! Timeouts are sized for slow, high-latency links (players in mainland
//! China reach the CDN with 0.3–1.5 s TTFB and a few hundred KB/s): there
//! is no whole-request deadline, only a connect / first-byte limit and a
//! *stall* limit (no byte for [`STALL`]). A slow but moving transfer is
//! never cut off; callers retry failures ([`crate::remote::RetryPolicy`],
//! [`crate::download`]).
//!
//! [`Transport::fetch_from`] resumes a partial body with `Range` where the
//! server honours it (206 + matching `Content-Range`). Cloudflare Pages
//! ignores Range (always 200 with the whole file), in which case the body
//! simply restarts at 0; a future mirror with Range support resumes.

use std::io::{Read, Seek, SeekFrom};
use std::time::Duration;

use anyhow::Result;

use crate::error::{fail, Failure, Kind};
use crate::mirrors::HttpStatus;

/// Connection set-up (DNS + TCP + TLS) limit per attempt.
pub const CONNECT: Duration = Duration::from_secs(20);
/// Request sent -> response headers.
pub const FIRST_BYTE: Duration = Duration::from_secs(60);
/// Longest wait for the next body byte before the attempt counts as stalled.
pub const STALL: Duration = Duration::from_secs(45);
/// Hard cap for one body (a 20 MiB blob at ~3 KB/s); only against trickles.
pub const BODY_CAP: Duration = Duration::from_secs(2 * 3600);

/// Streamed fetch. `sink` errors abort the transfer and are returned as-is.
pub trait Transport: Send + Sync {
    fn fetch(&self, url: &str, limit: u64, sink: &mut dyn FnMut(&[u8]) -> Result<()>)
        -> Result<u64>;

    /// Fetch the body from byte `offset` on if the server supports it.
    /// Returns `(start, n)`: the sink received bytes `start..start + n` of
    /// the file, where `start` is `offset` (resumed) or 0 (server sent the
    /// whole file; `restart` is called first so the caller can drop what it
    /// had). `limit` caps the whole file length.
    fn fetch_from(
        &self,
        url: &str,
        offset: u64,
        limit: u64,
        restart: &mut dyn FnMut() -> Result<()>,
        sink: &mut dyn FnMut(&[u8]) -> Result<()>,
    ) -> Result<(u64, u64)> {
        if offset > 0 {
            restart()?;
        }
        self.fetch(url, limit, sink).map(|n| (0, n))
    }

    /// The same with short time limits, for when another host could take over.
    fn impatient(&self) -> Option<&dyn Transport> {
        None
    }

    /// Fetch a whole small object into memory.
    fn get(&self, url: &str, limit: u64) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        self.fetch(url, limit, &mut |chunk| {
            out.extend_from_slice(chunk);
            Ok(())
        })?;
        Ok(out)
    }
}

/// `base` + `rel`, with exactly one `/` between them.
pub fn join_url(base: &str, rel: &str) -> String {
    format!("{}/{}", base.trim_end_matches('/'), rel.trim_start_matches('/'))
}

/// Random cache-busting query for mutable files (design §2.3).
pub fn nonce_query() -> String {
    let mut bytes = [0u8; 8];
    let _ = getrandom::getrandom(&mut bytes);
    format!("?n={}", hex::encode(bytes))
}

/// [`CONNECT`], [`FIRST_BYTE`] and [`STALL`] of [`Transport::impatient`].
const IMPATIENT: [Duration; 3] = [Duration::from_secs(8), Duration::from_secs(15), Duration::from_secs(15)];

/// Default transport: `http(s)://` and `file://`.
pub struct DefaultTransport {
    agent: ureq::Agent,
    impatient: Option<Box<DefaultTransport>>,
}

/// The OS verifier on desktop. On Android it needs a JVM context handed in
/// over JNI, so the Android logic updater (`crates/godot-client`) trusts the
/// bundled Mozilla roots instead, as its WebSocket TLS already does.
fn root_certs() -> ureq::tls::RootCerts {
    if cfg!(target_os = "android") {
        ureq::tls::RootCerts::WebPki
    } else {
        ureq::tls::RootCerts::PlatformVerifier
    }
}

impl DefaultTransport {
    pub fn new() -> Self {
        let [connect, first_byte, stall] = IMPATIENT;
        let impatient = Some(Box::new(Self::with_timeouts(connect, first_byte, stall)));
        Self { impatient, ..Self::with_timeouts(CONNECT, FIRST_BYTE, STALL) }
    }

    /// Custom connect / first-byte / stall limits (tests of slow mirrors).
    pub fn with_timeouts(connect: Duration, first_byte: Duration, stall: Duration) -> Self {
        let tls = ureq::tls::TlsConfig::builder().root_certs(root_certs()).build();
        let config = ureq::Agent::config_builder()
            .timeout_resolve(Some(connect))
            .timeout_connect(Some(connect))
            .timeout_recv_response(Some(first_byte))
            .timeout_per_read(Some(stall))
            .timeout_recv_body(Some(BODY_CAP))
            .user_agent(concat!("xlqy-launcher/", env!("CARGO_PKG_VERSION")))
            .tls_config(tls)
            .build();
        Self {
            agent: config.into(),
            impatient: None,
        }
    }

    fn file(url: &str) -> Result<std::fs::File> {
        let path = url.strip_prefix("file://").unwrap_or(url);
        let path = path.split('?').next().unwrap_or(path);
        // file:///C:/dir -> C:/dir on Windows.
        let path = match path.as_bytes() {
            [b'/', _, b':', ..] if cfg!(windows) => &path[1..],
            _ => path,
        };
        std::fs::File::open(path).map_err(|e| fail(Kind::Network, format!("GET {url}: {e}")))
    }

    fn check_scheme(url: &str) -> Result<()> {
        if url.starts_with("https://") || url.starts_with("http://") {
            Ok(())
        } else {
            Err(fail(Kind::Config, format!("unsupported URL scheme: {url}")))
        }
    }
}

impl Default for DefaultTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl Transport for DefaultTransport {
    fn impatient(&self) -> Option<&dyn Transport> {
        self.impatient.as_deref().map(|t| t as &dyn Transport)
    }

    fn fetch(
        &self,
        url: &str,
        limit: u64,
        sink: &mut dyn FnMut(&[u8]) -> Result<()>,
    ) -> Result<u64> {
        if url.starts_with("file://") {
            return pump(url, Self::file(url)?, limit, sink);
        }
        Self::check_scheme(url)?;
        let response = self
            .agent
            .get(url)
            .call()
            .map_err(|e| http_error(url, e))?;
        let reader = response
            .into_body()
            .into_with_config()
            .limit(limit.saturating_add(1))
            .reader();
        pump(url, reader, limit, sink)
    }

    fn fetch_from(
        &self,
        url: &str,
        offset: u64,
        limit: u64,
        restart: &mut dyn FnMut() -> Result<()>,
        sink: &mut dyn FnMut(&[u8]) -> Result<()>,
    ) -> Result<(u64, u64)> {
        if offset == 0 {
            return self.fetch(url, limit, sink).map(|n| (0, n));
        }
        if url.starts_with("file://") {
            let mut file = Self::file(url)?;
            file.seek(SeekFrom::Start(offset))
                .map_err(|e| fail(Kind::Network, format!("GET {url}: seek: {e}")))?;
            return pump(url, file, limit.saturating_sub(offset), sink).map(|n| (offset, n));
        }
        Self::check_scheme(url)?;
        // Byte offsets refer to the stored bytes: never let a proxy or CDN
        // re-encode a ranged response.
        let response = self
            .agent
            .get(url)
            .header("Range", format!("bytes={offset}-"))
            .header("Accept-Encoding", "identity")
            .call()
            .map_err(|e| http_error(url, e))?;
        let resumed = response.status().as_u16() == 206
            && response
                .headers()
                .get("content-range")
                .and_then(|v| v.to_str().ok())
                .and_then(content_range_start)
                == Some(offset);
        let (start, remaining) = if resumed {
            (offset, limit.saturating_sub(offset))
        } else if response.status().as_u16() == 200 {
            restart()?;
            (0, limit)
        } else {
            let code = response.status().as_u16();
            return Err(anyhow::Error::new(HttpStatus(code)).context(Failure {
                kind: Kind::Network,
                detail: format!("GET {url}: unexpected {code} for a range request"),
            }));
        };
        let reader = response
            .into_body()
            .into_with_config()
            .limit(remaining.saturating_add(1))
            .reader();
        pump(url, reader, remaining, sink).map(|n| (start, n))
    }
}

/// A failed request: always [`Kind::Network`]; an HTTP status answer also
/// carries [`HttpStatus`] ([`crate::mirrors::host_level`] tells a missing
/// file from a host that does not answer).
fn http_error(url: &str, e: ureq::Error) -> anyhow::Error {
    let detail = format!("GET {url}: {e}");
    match e {
        ureq::Error::StatusCode(code) => {
            anyhow::Error::new(HttpStatus(code)).context(Failure { kind: Kind::Network, detail })
        }
        _ => fail(Kind::Network, detail),
    }
}

/// `bytes 100-199/200` -> 100.
fn content_range_start(value: &str) -> Option<u64> {
    let rest = value.trim().strip_prefix("bytes ")?;
    rest.split('-').next()?.trim().parse().ok()
}

pub(crate) fn pump(
    url: &str,
    mut reader: impl Read,
    limit: u64,
    sink: &mut dyn FnMut(&[u8]) -> Result<()>,
) -> Result<u64> {
    let mut buf = vec![0u8; 256 * 1024];
    let mut total = 0u64;
    loop {
        let n = match reader.read(&mut buf) {
            Ok(0) => return Ok(total),
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(fail(Kind::Network, format!("GET {url}: read: {e}"))),
        };
        total += n as u64;
        if total > limit {
            return Err(fail(
                Kind::Integrity,
                format!("GET {url}: body exceeds expected {limit} bytes"),
            ));
        }
        sink(&buf[..n])?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn join_url_normalizes_slashes() {
        // Arrange
        let bases = ["https://dl.example.com", "https://dl.example.com/"];

        // Act
        let joined: Vec<String> = bases.iter().map(|b| join_url(b, "/v1/keys.xsg")).collect();

        // Assert
        assert!(joined.iter().all(|u| u == "https://dl.example.com/v1/keys.xsg"));
    }

    #[test]
    fn file_body_over_limit_is_an_integrity_failure() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big");
        std::fs::write(&path, vec![7u8; 1000]).unwrap();
        let url = format!("file://{}", path.display());

        // Act
        let result = DefaultTransport::new().get(&url, 999);

        // Assert
        let err = result.unwrap_err();
        assert_eq!(crate::error::kind_of(&err), Kind::Integrity);
    }

    #[test]
    fn missing_file_is_a_network_failure() {
        // Arrange
        let url = "file:///nonexistent/xlqy/keys.xsg?n=1";

        // Act
        let result = DefaultTransport::new().get(url, 10);

        // Assert
        assert_eq!(crate::error::kind_of(&result.unwrap_err()), Kind::Network);
    }

    #[test]
    fn content_range_start_parses_the_first_byte() {
        // Arrange
        let values = ["bytes 100-199/200", "bytes 0-9/*", "items 1-2/3"];

        // Act
        let starts: Vec<Option<u64>> = values.iter().map(|v| content_range_start(v)).collect();

        // Assert
        assert_eq!(starts, vec![Some(100), Some(0), None]);
    }

    #[test]
    fn file_fetch_from_resumes_at_the_offset() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("blob");
        std::fs::write(&path, b"0123456789").unwrap();
        let url = format!("file://{}", path.display());
        let mut got = Vec::new();

        // Act
        let (start, n) = DefaultTransport::new()
            .fetch_from(&url, 4, 10, &mut || panic!("file:// resumes"), &mut |c| {
                got.extend_from_slice(c);
                Ok(())
            })
            .unwrap();

        // Assert
        assert_eq!((start, n, got.as_slice()), (4, 6, &b"456789"[..]));
    }
}
