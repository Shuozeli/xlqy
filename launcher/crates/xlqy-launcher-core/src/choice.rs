//! Which host a download comes from: whichever is fast for this player now.
//!
//! All hosts (the configured CDN and the mirrors of the signed channel
//! pointer) are asked for the same small real piece at the same time. The
//! fastest wins; when others are about as fast, the first of them in the list
//! does, so a small mirror at its end serves only those whom it really helps.
//! A host that does not answer costs nothing: nobody waits for it.
//!
//! `download/chosen.rs` goes on measuring during the download and changes the
//! host when the present one fails, stalls, or another is clearly faster.
//! Every file is checked against the signed manifest, whichever host sent it.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use crate::error::{fail, Kind};
use crate::transport::{DefaultTransport, Transport};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChoicePolicy {
    /// Bytes asked of every host.
    pub piece: u64,
    /// Longest wait for the piece; after it the host with the most bytes wins.
    pub limit: Duration,
    /// The small signed files come from the configured host (the source) if it
    /// answers within this, whoever else was faster.
    pub head_start: Duration,
    /// First look at the other hosts during a download; later ones are rarer.
    pub look_after: Duration,
    /// How much faster than the present host another must be: a host further
    /// down the list, and one further up.
    pub down: f64,
    pub up: f64,
    /// No look around while the download is at least this fast (bytes/s).
    pub enough: u64,
    /// No byte for this long: the host stalls.
    pub stall: Duration,
}

impl Default for ChoicePolicy {
    fn default() -> Self {
        Self {
            piece: 512 * 1024,
            limit: Duration::from_secs(4),
            head_start: Duration::from_secs(3),
            look_after: Duration::from_secs(10),
            down: 2.0,
            up: 1.2,
            enough: 3_000_000,
            stall: Duration::from_secs(8),
        }
    }
}

/// Hosts within this factor of the fastest are about as fast.
const ABOUT: f64 = 1.5;
/// Added to every time, so that milliseconds between fast hosts say nothing.
const NOISE: f64 = 0.15;

/// What one host did in a race.
#[derive(Debug, Default)]
pub struct Tried {
    /// Bytes per second; `None`: it failed or sent nothing yet.
    pub rate: Option<f64>,
    pub body: Vec<u8>,
    /// The whole piece (or the whole file, if smaller) arrived.
    pub complete: bool,
    pub error: Option<anyhow::Error>,
}

/// Can `hosts` be raced? (Tests and offline payloads use `file://`.)
pub fn raceable(hosts: &[String]) -> bool {
    hosts.len() > 1 && hosts.iter().all(|h| h.starts_with("http://") || h.starts_with("https://"))
}

/// The first host in the list that is about as fast as the fastest.
pub fn winner(tried: &[Tried]) -> Option<usize> {
    let best = tried.iter().filter_map(|t| t.rate).fold(0.0, f64::max);
    tried.iter().position(|t| t.rate.is_some_and(|rate| rate > 0.0 && rate * ABOUT >= best))
}

/// What the hosts are asked for: path and length (`None`: a small file whose
/// length nobody knows). Several: a host that lacks one is asked for the next.
pub type Piece = (String, Option<u64>);

/// Every host at work on the same question. The threads are not joined: a
/// dead host may hang until its time limit.
struct Running {
    started: Instant,
    over: Arc<AtomicBool>,
    bytes: Vec<Arc<AtomicU64>>,
    answers: mpsc::Receiver<(usize, Vec<u8>, bool, Option<anyhow::Error>)>,
    open: Vec<bool>,
    tried: Vec<Tried>,
}

impl Running {
    fn start(hosts: &[String], pieces: &[Piece], policy: &ChoicePolicy) -> Self {
        let over = Arc::new(AtomicBool::new(false));
        let (piece, limit) = (policy.piece, policy.limit);
        let (tx, answers) = mpsc::channel();
        let bytes = hosts.iter().enumerate().map(|(i, host)| {
            let bytes = Arc::new(AtomicU64::new(0));
            let asked: Vec<(String, Option<u64>)> = pieces.iter().map(|(rel, len)| (crate::transport::join_url(host, rel), *len)).collect();
            let (mine, over, tx) = (bytes.clone(), over.clone(), tx.clone());
            std::thread::spawn(move || {
                let transport = DefaultTransport::with_timeouts(limit, limit, limit);
                let mut last = (Vec::new(), false, None);
                for (url, len) in asked {
                    last = ask(&transport, &url, len, piece, &mine, &over);
                    if !last.2.as_ref().is_some_and(crate::mirrors::missing) {
                        break;
                    }
                }
                let _ = tx.send((i, last.0, last.1, last.2));
            });
            bytes
        });
        let bytes = bytes.collect();
        let tried = hosts.iter().map(|_| Tried::default()).collect();
        Self { started: Instant::now(), over, bytes, answers, open: vec![true; hosts.len()], tried }
    }

    fn secs(&self) -> f64 {
        self.started.elapsed().as_secs_f64() + NOISE
    }

    /// The next answer, if one comes now.
    fn next(&mut self) -> Option<usize> {
        let (i, body, complete, error) = self.answers.recv_timeout(Duration::from_millis(20)).ok()?;
        self.open[i] = false;
        self.tried[i] = Tried { rate: complete.then(|| body.len().max(1) as f64 / self.secs()), body, complete, error };
        Some(i)
    }

    /// Stop the others; what they have sent so far tells their speed.
    fn end(mut self) -> Vec<Tried> {
        self.over.store(true, Ordering::Relaxed);
        let secs = self.secs();
        for i in (0..self.open.len()).filter(|&i| self.open[i]) {
            let bytes = self.bytes[i].load(Ordering::Relaxed);
            self.tried[i].rate = (bytes > 0).then(|| bytes as f64 / secs);
        }
        self.tried
    }
}

/// One request, ended after `piece` bytes: the body, whether all that was
/// asked for came, and why not.
fn ask(t: &DefaultTransport, url: &str, len: Option<u64>, piece: u64, sent: &AtomicU64, over: &AtomicBool) -> (Vec<u8>, bool, Option<anyhow::Error>) {
    let want = len.map_or(u64::MAX, |len| len.min(piece));
    let mut body = Vec::new();
    let result = t.fetch(url, len.unwrap_or(crate::remote::MAX_SMALL_FILE), &mut |chunk| {
        body.extend_from_slice(chunk);
        sent.store(body.len() as u64, Ordering::Relaxed);
        if body.len() as u64 >= want || over.load(Ordering::Relaxed) {
            return Err(fail(Kind::Cancelled, "enough"));
        }
        Ok(())
    });
    let complete = body.len() as u64 >= want || (len.is_none() && result.is_ok());
    let error = (!complete).then(|| result.err().unwrap_or_else(|| fail(Kind::Integrity, "too short")));
    (body, complete, error)
}

/// How fast is each of `hosts`? All are asked at once.
pub fn race(hosts: &[String], pieces: &[Piece], policy: &ChoicePolicy, cancelled: &dyn Fn() -> bool) -> Vec<Tried> {
    let mut run = Running::start(hosts, pieces, policy);
    let mut end = policy.limit;
    while run.started.elapsed() < end && run.open.contains(&true) && !cancelled() {
        if let Some(i) = run.next().filter(|&i| run.tried[i].complete) {
            // Others before it in the list may still be about as fast.
            end = end.min(Duration::from_secs_f64((run.secs() * ABOUT - NOISE).max(0.0)));
            if !run.open[..i].contains(&true) {
                break;
            }
        }
    }
    run.end()
}

/// The small file `rel` from every host. The `source` (the first host, if it
/// is among them) is enough; without it all the others that answer in time,
/// since a mirror may still have an older file than the next one.
pub fn gather(hosts: &[String], source: bool, rel: &str, policy: &ChoicePolicy, cancelled: &dyn Fn() -> bool) -> Vec<Tried> {
    let mut run = Running::start(hosts, &[(rel.to_owned(), None)], policy);
    while run.started.elapsed() < policy.limit && run.open.contains(&true) && !cancelled() {
        run.next();
        let others_done = !run.open[usize::from(source)..].contains(&true) && run.tried.iter().any(|t| t.complete);
        if (source && run.tried[0].complete) || (others_done && run.started.elapsed() >= policy.head_start) {
            break;
        }
    }
    run.end()
}

/// `https://a/ 830 KB/s, https://b/ no answer` for the log.
pub fn describe(hosts: &[String], tried: &[Tried]) -> String {
    let words = hosts.iter().zip(tried).map(|(host, t)| match (&t.error, t.rate) {
        (Some(e), _) => format!("{host} failed ({e:#})"),
        (None, Some(rate)) => format!("{host} {:.0} KB/s", rate / 1000.0),
        (None, None) => format!("{host} no answer yet"),
    });
    words.collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rates(rates: &[f64]) -> Vec<Tried> {
        rates.iter().map(|&rate| Tried { rate: (rate > 0.0).then_some(rate), ..Tried::default() }).collect()
    }

    #[test]
    fn a_clearly_faster_host_wins() {
        // Arrange
        let tried = rates(&[100.0, 0.0, 400.0]);

        // Act
        let host = winner(&tried);

        // Assert
        assert_eq!(host, Some(2));
    }

    #[test]
    fn about_equally_fast_hosts_go_by_the_list() {
        // Arrange
        let tried = rates(&[0.0, 300.0, 200.0, 400.0]);

        // Act
        let host = winner(&tried);

        // Assert
        assert_eq!(host, Some(1));
    }

    #[test]
    fn nobody_answers_nobody_wins() {
        // Arrange
        let tried = rates(&[0.0, 0.0]);

        // Act
        let host = winner(&tried);

        // Assert
        assert_eq!(host, None);
    }
}
