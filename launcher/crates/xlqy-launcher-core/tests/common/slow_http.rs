//! In-process HTTP/1.1 test server for an assembled site directory that
//! behaves like a slow / flaky link to the CDN (players in mainland China):
//! per-request latency before the first byte, a byte rate, connections that
//! break off mid-body, optional Range support (Cloudflare Pages has none).
//! Test fixture only: loopback, ephemeral port, octet-stream bodies.

use std::io::{BufRead, BufReader, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Debug, Default)]
pub struct Behaviour {
    /// Delay before the response headers (TTFB).
    pub latency: Duration,
    /// Body bytes per second; 0 = unlimited.
    pub rate: u64,
    /// Every Nth request (1-based) breaks off after `drop_after` body bytes.
    pub drop_every: usize,
    pub drop_after: u64,
    /// Answer `Range: bytes=N-` with 206 (else 200 + whole file, like Pages).
    pub honor_range: bool,
    /// Paths starting with this answer 404 (a file the mirror lacks).
    pub not_found_prefix: Option<String>,
    /// Paths starting with `.0` wait `.1` before the headers (a timeout).
    pub stall_prefix: Option<(String, Duration)>,
    /// Paths starting with this get their first body byte flipped.
    pub corrupt_prefix: Option<String>,
    /// `(prefix, n, after)`: the first `n` requests for paths starting with
    /// `prefix` break off after `after` body bytes (a link that keeps
    /// resetting one long transfer).
    pub drop_prefix: Option<(String, usize, u64)>,
    /// `(prefix, after, hold)`: every request for a path starting with
    /// `prefix` sends `after` body bytes, then goes silent for `hold` with
    /// the connection open (a TLS session that stalls mid-body: Unicom to
    /// Cloudflare), then closes.
    pub stall_after: Option<(String, u64, Duration)>,
    /// `(for, rate)`: requests arriving within `for` of the server start
    /// get `rate` bytes/s instead of `rate` above (a throttled link that
    /// recovers).
    pub rate_until: Option<(Duration, u64)>,
    /// `(n, rate)`: requests after the `n`th get `rate` bytes/s (a host that
    /// becomes slow).
    pub rate_after: Option<(usize, u64)>,
    /// Bytes/s for all connections together (a line shared by all players);
    /// 0 = no such limit.
    pub total: u64,
}

pub struct SlowServer {
    pub base: String,
    /// Requests seen per `drop_prefix` (shared by connection threads).
    prefix_hits: Arc<AtomicUsize>,
    pub requests: Arc<AtomicUsize>,
    /// `<path> <range or ->` per request, in arrival order.
    pub log: Arc<Mutex<Vec<String>>>,
    /// Body bytes written (all requests, broken ones included).
    pub bytes_sent: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    addr: std::net::SocketAddr,
}

impl SlowServer {
    pub fn start(root: &Path, behaviour: Behaviour) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let requests = Arc::new(AtomicUsize::new(0));
        let log = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let prefix_hits = Arc::new(AtomicUsize::new(0));
        let bytes_sent = Arc::new(AtomicU64::new(0));
        let root = root.to_path_buf();
        let started = std::time::Instant::now();
        let shared = Arc::new(Mutex::new(started));
        {
            let (requests, log, stop, hits) = (requests.clone(), log.clone(), stop.clone(), prefix_hits.clone());
            let sent = bytes_sent.clone();
            let shared = shared.clone();
            std::thread::spawn(move || {
                for conn in listener.incoming() {
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    let Ok(conn) = conn else { continue };
                    let n = requests.fetch_add(1, Ordering::Relaxed) + 1;
                    let (root, b, log, hits) = (root.clone(), behaviour.clone(), log.clone(), hits.clone());
                    let sent = sent.clone();
                    let shared = shared.clone();
                    std::thread::spawn(move || {
                        let mut b = b;
                        if let Some((until, rate)) = b.rate_until {
                            if started.elapsed() < until {
                                b.rate = rate;
                            }
                        }
                        if let Some((_, rate)) = b.rate_after.filter(|(first, _)| n > *first) {
                            b.rate = rate;
                        }
                        let _ = serve(conn, &root, &b, n, &log, &hits, &sent, &shared);
                    });
                }
            });
        }
        Self { base: format!("http://{addr}/"), prefix_hits, requests, log, bytes_sent, stop, addr }
    }

    pub fn request_count(&self) -> usize {
        self.requests.load(Ordering::Relaxed)
    }

    /// Requests that matched `Behaviour::drop_prefix`.
    pub fn prefix_hits(&self) -> usize {
        self.prefix_hits.load(Ordering::Relaxed)
    }

    pub fn paths(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }

    pub fn bytes(&self) -> u64 {
        self.bytes_sent.load(Ordering::Relaxed)
    }
}

impl Drop for SlowServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = TcpStream::connect(self.addr);
    }
}

#[allow(clippy::too_many_arguments)]
fn serve(
    mut conn: TcpStream,
    root: &PathBuf,
    b: &Behaviour,
    n: usize,
    log: &Mutex<Vec<String>>,
    prefix_hits: &AtomicUsize,
    bytes_sent: &AtomicU64,
    shared: &Mutex<std::time::Instant>,
) -> std::io::Result<()> {
    let mut reader = BufReader::new(conn.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let target = line.split_whitespace().nth(1).unwrap_or("/").to_string();
    let mut range: Option<u64> = None;
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h)? == 0 || h == "\r\n" {
            break;
        }
        let lower = h.to_ascii_lowercase();
        if let Some(v) = lower.strip_prefix("range: bytes=") {
            range = v.trim().trim_end_matches('-').parse().ok();
        }
    }
    let path = target.split('?').next().unwrap_or("/").trim_start_matches('/');
    log.lock()
        .unwrap()
        .push(format!("{path} {}", range.map_or("-".into(), |r| r.to_string())));
    std::thread::sleep(b.latency);
    if let Some((prefix, wait)) = &b.stall_prefix {
        if path.starts_with(prefix.as_str()) {
            std::thread::sleep(*wait);
        }
    }
    let missing = b.not_found_prefix.as_ref().is_some_and(|p| path.starts_with(p.as_str()));
    let body = if missing { Err(()) } else { std::fs::read(root.join(path)).map_err(|_| ()) };
    let Ok(mut body) = body else {
        conn.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
        return Ok(());
    };
    if b.corrupt_prefix.as_ref().is_some_and(|p| path.starts_with(p.as_str())) && !body.is_empty() {
        body[0] ^= 0xff;
    }
    let start = match range {
        Some(r) if b.honor_range && (r as usize) < body.len() => r as usize,
        _ => 0,
    };
    let head = if start > 0 {
        format!(
            "HTTP/1.1 206 Partial Content\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{}/{}\r\nConnection: close\r\n\r\n",
            body.len() - start,
            body.len() - 1,
            body.len()
        )
    } else {
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
    };
    conn.write_all(head.as_bytes())?;
    let body = &body[start..];
    let mut cut = (b.drop_every > 0 && n % b.drop_every == 0).then_some(b.drop_after as usize);
    if let Some((prefix, count, after)) = &b.drop_prefix {
        if path.starts_with(prefix.as_str()) && prefix_hits.fetch_add(1, Ordering::Relaxed) < *count {
            cut = Some(*after as usize);
        }
    }
    let stall = b.stall_after.as_ref().filter(|(p, _, _)| path.starts_with(p.as_str()));
    let mut sent = 0usize;
    for chunk in body.chunks(8192) {
        if let Some((_, after, hold)) = stall {
            let after = *after as usize;
            if sent + chunk.len() > after {
                let part = &chunk[..after.saturating_sub(sent)];
                conn.write_all(part)?;
                conn.flush()?;
                bytes_sent.fetch_add(part.len() as u64, Ordering::Relaxed);
                std::thread::sleep(*hold);
                let _ = conn.shutdown(Shutdown::Both);
                return Ok(());
            }
        }
        if let Some(limit) = cut {
            if sent + chunk.len() > limit {
                let part = &chunk[..limit.saturating_sub(sent)];
                conn.write_all(part)?;
                conn.flush()?;
                bytes_sent.fetch_add(part.len() as u64, Ordering::Relaxed);
                let _ = conn.shutdown(Shutdown::Both);
                return Ok(());
            }
        }
        if b.total > 0 {
            // When the line is free for this chunk.
            let turn = {
                let mut free = shared.lock().unwrap();
                *free = (*free).max(std::time::Instant::now()) + Duration::from_secs_f64(chunk.len() as f64 / b.total as f64);
                *free
            };
            std::thread::sleep(turn.saturating_duration_since(std::time::Instant::now()));
        }
        conn.write_all(chunk)?;
        bytes_sent.fetch_add(chunk.len() as u64, Ordering::Relaxed);
        sent += chunk.len();
        if b.rate > 0 {
            std::thread::sleep(Duration::from_secs_f64(chunk.len() as f64 / b.rate as f64));
        }
    }
    conn.flush()
}

/// A host that accepts TCP connections and never answers (holds them open
/// until dropped): for an `https://` URL the TLS handshake hangs (a
/// Cloudflare edge that Unicom cannot complete a handshake with), for
/// `http://` the response never comes.
pub struct HangServer {
    pub https_base: String,
    pub http_base: String,
    accepted: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    addr: std::net::SocketAddr,
}

impl HangServer {
    pub fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let accepted = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        {
            let (accepted, stop) = (accepted.clone(), stop.clone());
            std::thread::spawn(move || {
                let mut held = Vec::new();
                for conn in listener.incoming() {
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    if let Ok(conn) = conn {
                        accepted.fetch_add(1, Ordering::Relaxed);
                        held.push(conn);
                    }
                }
            });
        }
        Self {
            https_base: format!("https://{addr}/"),
            http_base: format!("http://{addr}/"),
            accepted,
            stop,
            addr,
        }
    }

    /// Connections accepted so far (each one a request attempt).
    pub fn accepted(&self) -> usize {
        self.accepted.load(Ordering::Relaxed)
    }
}

impl Drop for HangServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = TcpStream::connect(self.addr);
    }
}
