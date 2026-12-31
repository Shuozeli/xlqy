//! Shared progress counters (design §4.3: bytes, speed, ETA, phase). Workers
//! update atomics; the UI polls [`Progress::snapshot`].

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::Mutex;
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Phase {
    Idle = 0,
    Checking = 1,
    Downloading = 2,
    Writing = 3,
    Verifying = 4,
    Committing = 5,
    Done = 6,
    Failed = 7,
    /// Copying verified blobs from an offline payload (完整版) or from files.
    Seeding = 8,
    /// Splitting oversized sprite sheets into per-frame PNGs (`split`).
    Optimizing = 9,
    /// Copying the game folder to its new location (移动游戏目录).
    Moving = 10,
    /// Making the pictures for the graphics card (`xbp`).
    Pictures = 11,
}

impl Phase {
    fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Checking,
            2 => Self::Downloading,
            3 => Self::Writing,
            4 => Self::Verifying,
            5 => Self::Committing,
            6 => Self::Done,
            7 => Self::Failed,
            8 => Self::Seeding,
            9 => Self::Optimizing,
            10 => Self::Moving,
            11 => Self::Pictures,
            _ => Self::Idle,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Checking => "checking",
            Self::Downloading => "downloading",
            Self::Writing => "writing",
            Self::Verifying => "verifying",
            Self::Committing => "committing",
            Self::Done => "done",
            Self::Failed => "failed",
            Self::Seeding => "seeding",
            Self::Optimizing => "optimizing",
            Self::Moving => "moving",
            Self::Pictures => "pictures",
        }
    }
    pub fn zh(self) -> &'static str {
        match self {
            Self::Idle => "就绪",
            Self::Checking => "正在检查更新",
            Self::Downloading => "正在下载",
            Self::Writing => "正在写入文件",
            Self::Verifying => "正在校验",
            Self::Committing => "正在完成安装",
            Self::Done => "完成",
            Self::Failed => "失败",
            Self::Seeding => "正在读取安装文件",
            Self::Optimizing => "正在优化图片",
            Self::Moving => "正在移动游戏文件",
            Self::Pictures => "正在生成高清图片",
        }
    }
}

#[derive(Default)]
pub struct Progress {
    phase: AtomicU8,
    pub total_bytes: AtomicU64,
    pub done_bytes: AtomicU64,
    pub blobs_total: AtomicU64,
    pub blobs_done: AtomicU64,
    pub cancel: AtomicBool,
    /// Network attempts that failed and were retried since [`Progress::begin`]
    /// (slow / flaky network: the UI says 网络较慢，正在重试 instead of failing).
    pub retries: AtomicU64,
    speed: Mutex<Option<SpeedSample>>,
}

struct SpeedSample {
    at: Instant,
    bytes: u64,
    bps: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub phase: Phase,
    pub total_bytes: u64,
    pub done_bytes: u64,
    pub blobs_total: u64,
    pub blobs_done: u64,
    pub speed_bps: f64,
    pub eta_secs: Option<u64>,
    pub retries: u64,
}

impl Progress {
    /// Start of a user-visible operation: clear cancel and retry state.
    pub fn begin(&self) {
        self.cancel.store(false, Ordering::Relaxed);
        self.retries.store(0, Ordering::Relaxed);
        self.reset(0, 0);
    }
    /// One network attempt failed and will be retried.
    pub fn note_retry(&self, what: &str) {
        let n = self.retries.fetch_add(1, Ordering::Relaxed) + 1;
        crate::logfile::write(&format!("retry #{n}: {what}"));
    }
    pub fn set_phase(&self, phase: Phase) {
        let old = self.phase.swap(phase as u8, Ordering::Relaxed);
        if old != phase as u8 {
            crate::logfile::write(&format!("phase {}", phase.as_str()));
        }
    }
    pub fn phase(&self) -> Phase {
        Phase::from_u8(self.phase.load(Ordering::Relaxed))
    }
    pub fn reset(&self, total_bytes: u64, blobs_total: u64) {
        self.total_bytes.store(total_bytes, Ordering::Relaxed);
        self.done_bytes.store(0, Ordering::Relaxed);
        self.blobs_total.store(blobs_total, Ordering::Relaxed);
        self.blobs_done.store(0, Ordering::Relaxed);
        *self.speed.lock().unwrap_or_else(|p| p.into_inner()) = None;
    }
    pub fn add_bytes(&self, n: u64) {
        self.done_bytes.fetch_add(n, Ordering::Relaxed);
    }
    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// Current counters plus an exponentially smoothed speed and ETA.
    pub fn snapshot(&self) -> Snapshot {
        let done = self.done_bytes.load(Ordering::Relaxed);
        let total = self.total_bytes.load(Ordering::Relaxed);
        let now = Instant::now();
        let mut guard = self.speed.lock().unwrap_or_else(|p| p.into_inner());
        let bps = match guard.as_mut() {
            None => {
                *guard = Some(SpeedSample {
                    at: now,
                    bytes: done,
                    bps: 0.0,
                });
                0.0
            }
            Some(s) => {
                let dt = now.duration_since(s.at).as_secs_f64();
                if dt >= 0.5 {
                    let instant = done.saturating_sub(s.bytes) as f64 / dt;
                    s.bps = if s.bps == 0.0 {
                        instant
                    } else {
                        0.7 * s.bps + 0.3 * instant
                    };
                    s.at = now;
                    s.bytes = done;
                }
                s.bps
            }
        };
        let eta_secs = (bps > 1.0).then(|| (total.saturating_sub(done) as f64 / bps) as u64);
        Snapshot {
            phase: self.phase(),
            total_bytes: total,
            done_bytes: done,
            blobs_total: self.blobs_total.load(Ordering::Relaxed),
            blobs_done: self.blobs_done.load(Ordering::Relaxed),
            speed_bps: bps,
            eta_secs,
            retries: self.retries.load(Ordering::Relaxed),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_reports_counters_and_phase() {
        // Arrange
        let progress = Progress::default();
        progress.reset(1000, 4);
        progress.set_phase(Phase::Downloading);
        progress.add_bytes(250);

        // Act
        let snap = progress.snapshot();

        // Assert
        assert_eq!(snap.phase, Phase::Downloading);
        assert_eq!((snap.done_bytes, snap.total_bytes, snap.blobs_total), (250, 1000, 4));
        assert_eq!(snap.eta_secs, None); // no speed sample yet
    }
}
