//! The look at the other hosts while the workers download from the present
//! one ([`super::chosen`]): stalls, a host that became slow, a faster one.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::chosen::Chosen;
use super::Shared;

/// After a change: slower than this share of before is worse, and the chance
/// to go back in one window.
const WORSE: f64 = 0.9;
const BACK: f64 = 0.35;
/// The chance to wait for the next look before a change for the better.
const WAIT: f64 = 0.6;

impl Chosen {
    /// Runs beside the workers: a host that stalls is replaced, and now and
    /// then the others get the chance to be clearly faster.
    pub(super) fn watch(&self, s: &Shared<'_>, done: &AtomicBool) {
        let window = self.policy.look_after / 2;
        let count = |host: usize| self.bytes[host].load(Ordering::Relaxed);
        let mut totals = Totals { seen: vec![None; self.hosts.len()], fresh: self.policy.look_after * 30 };
        // The speed is that of all transfers, also of those that still end at
        // the last host: a change was right if everything together got faster.
        let all = || (0..self.hosts.len()).map(count).sum::<u64>();
        // The present host, all bytes at the start of the window, and when.
        let mut mark = (self.now(), all(), Instant::now());
        let mut moving = (count(mark.0), Instant::now());
        // While a change is not sure: the last host.
        let mut last = None;
        let (mut pause, mut last_look, mut at_look) = (spread(self.policy.look_after), Instant::now(), 0.0);
        while !done.load(Ordering::Acquire) && !s.progress.cancelled() {
            std::thread::sleep(Duration::from_millis(100));
            let host = self.now();
            let (bytes, busy) = (count(host), self.busy[host].load(Ordering::Acquire));
            if host != mark.0 {
                last = (!self.sure.load(Ordering::Acquire)).then_some(mark.0);
                mark = (host, all(), Instant::now());
                moving = (bytes, Instant::now());
                (pause, last_look, at_look) = (spread(self.policy.look_after), Instant::now(), 0.0);
                continue;
            }
            if busy == 0 || bytes != moving.0 {
                moving = (bytes, Instant::now());
            }
            if moving.1.elapsed() >= self.policy.stall {
                s.health.leave_out(&self.hosts[host]);
                self.replace(s, host, &format!("no byte for {:.0} s", moving.1.elapsed().as_secs_f64()));
                moving.1 = Instant::now();
                continue;
            }
            if s.opts.limit_rate.is_some() || busy == 0 || mark.2.elapsed() < window {
                continue;
            }
            let bytes = all();
            let speed = (bytes - mark.1) as f64 / mark.2.elapsed().as_secs_f64();
            mark = (host, bytes, Instant::now());
            totals.seen[host] = Some((speed, Instant::now()));
            // The change was wrong: back. Not at once, by lot: when many came
            // together, the first who go make it better for the rest.
            let before = last.and_then(|last| Some((last, totals.of(last)?)));
            if let Some((back, before)) = before.filter(|(_, before)| speed < before * WORSE && random() < BACK) {
                self.change(s, back, true, &format!("{:.0} KB/s against {:.0} KB/s", before / 1000.0, speed / 1000.0));
                continue;
            }
            // The host may be good at first and then fill with other players.
            let fell = speed < at_look / 2.0 && last_look.elapsed() >= self.policy.look_after;
            if speed >= self.policy.enough as f64 || (last_look.elapsed() < pause && !fell) {
                continue;
            }
            at_look = speed;
            let busy = self.busy.iter().map(|busy| busy.load(Ordering::Acquire)).sum();
            if self.look_around(s, host, speed, busy, &totals) {
                pause = spread(self.policy.look_after);
            } else {
                self.sure.store(true, Ordering::Release);
                last = None;
                pause = spread((last_look.elapsed().max(self.policy.look_after) * 2).min(self.policy.look_after * 5));
            }
            last_look = Instant::now();
            mark = (host, all(), Instant::now());
        }
    }

    /// Is another host better than `speed` over `busy` connections? One that
    /// was in use a moment ago is known; of the others one connection is
    /// tried, one host after the other. True: there is a better one.
    fn look_around(&self, s: &Shared<'_>, host: usize, speed: f64, busy: usize, totals: &Totals) -> bool {
        let mut best: Option<(usize, f64, bool)> = None;
        for i in (0..self.hosts.len()).filter(|&i| i != host && !s.health.cooling(&self.hosts[i])) {
            let known = totals.of(i);
            let margin = match known {
                // About as fast is enough to go back up the list.
                Some(_) if i < host => 1.0 / self.policy.up,
                Some(_) => (self.policy.up + self.policy.down) / 2.0,
                None if i < host => self.policy.up,
                None => self.policy.down,
            };
            if known.is_some_and(|known| known < speed * margin) {
                continue;
            }
            self.measure(s, &[i], self.policy.limit.min(Duration::from_secs(3)));
            let one = self.rates.lock().unwrap_or_else(|p| p.into_inner())[i].unwrap_or(0.0);
            let hoped = known.unwrap_or(f64::MAX).min(one * busy as f64);
            if hoped > speed * margin && best.is_none_or(|(_, so_far, _)| hoped > so_far * 1.5) {
                best = Some((i, hoped, known.is_some()));
            }
        }
        let _one = self.changing.lock().unwrap_or_else(|p| p.into_inner());
        let Some((to, hoped, known)) = best.filter(|_| self.now() == host) else {
            return false;
        };
        // By lot: of many who see a free host at the same time only some go,
        // and the next look tells the others whether there is room for them.
        if random() < WAIT {
            return true;
        }
        self.change(s, to, known, &format!("up to {:.0} KB/s against {:.0} KB/s", hoped / 1000.0, speed / 1000.0));
        true
    }
}

/// What the hosts really sent while they were in use. Hoping again and again
/// for the speed of one free connection would mean jumping to and fro.
struct Totals {
    seen: Vec<Option<(f64, Instant)>>,
    fresh: Duration,
}

impl Totals {
    fn of(&self, host: usize) -> Option<f64> {
        self.seen[host].filter(|(_, at)| at.elapsed() < self.fresh).map(|(speed, _)| speed)
    }
}

/// Between half and twice `d`: many players must not look and jump together.
fn spread(d: Duration) -> Duration {
    d.mul_f64(0.5 + random() * 1.5)
}

/// 0 to 1.
fn random() -> f64 {
    let mut r = [0u8; 1];
    let _ = getrandom::getrandom(&mut r);
    f64::from(r[0]) / 255.0
}
