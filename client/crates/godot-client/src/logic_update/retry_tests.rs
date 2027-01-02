use super::{read, run_with, BootRecord, DefaultTransport, Phase, Site};
use crate::logic_update::runtime::Attempts;
use xlqy_launcher_core::error::{fail, Kind};
use xlqy_launcher_core::transport::Transport;

#[test]
fn failed_check_can_retry_without_restarting_and_ready_cannot_be_replaced() {
    let mut site = Site::new("retry");
    site.publish(2, 1);
    let cfg = site.config(1);
    let attempts = Attempts::default();
    let first = attempts.begin().unwrap();
    let mirror = site.dir.join("site");
    let offline = site.dir.join("offline");
    std::fs::rename(&mirror, &offline).unwrap();
    first.finish(run_with(&first, &cfg, &DefaultTransport::new(), 1));
    let failed = attempts.view();
    assert_eq!(failed.phase, Phase::Failed);
    assert!(failed.error.contains("网络"), "{failed:?}");
    assert!(!failed.error.contains("file://"));
    assert_eq!(BootRecord::load(&cfg.root).seq, 0);

    std::fs::rename(offline, mirror).unwrap();
    let next = attempts.begin().unwrap();
    assert_eq!(attempts.view().phase, Phase::Checking);
    assert!(attempts.view().error.is_empty());
    assert!(attempts.begin().is_none());
    next.finish(run_with(&next, &cfg, &DefaultTransport::new(), 1));

    assert_eq!(attempts.view().phase, Phase::Ready);
    assert!(attempts.begin().is_none());
    assert_eq!(BootRecord::load(&cfg.root).seq, 2);
    assert_eq!(read(&cfg.root, 2, "logic.zip"), "scripts 2");
}

struct InterruptDownload<'a>(&'a Attempts);

impl Transport for InterruptDownload<'_> {
    fn fetch(
        &self,
        url: &str,
        limit: u64,
        sink: &mut dyn FnMut(&[u8]) -> anyhow::Result<()>,
    ) -> anyhow::Result<u64> {
        if self.0.view().phase == Phase::Downloading {
            assert!(self.0.begin().is_none());
            return Err(fail(Kind::Network, "private transport details"));
        }
        DefaultTransport::new().fetch(url, limit, sink)
    }
}

#[test]
fn interrupted_download_retries_with_fresh_progress_and_the_newest_target() {
    let mut site = Site::new("interrupted");
    site.publish(2, 1);
    let cfg = site.config(1);
    let attempts = Attempts::default();
    let first = attempts.begin().unwrap();
    first.finish(run_with(&first, &cfg, &InterruptDownload(&attempts), 1));
    let stopped = attempts.view();
    assert_eq!(stopped.phase, Phase::Failed);
    assert!(stopped.error.contains("下载中断"), "{stopped:?}");
    assert_eq!(stopped.target_seq, 2);
    assert_eq!(BootRecord::load(&cfg.root).seq, 0);

    site.publish(3, 1);
    let next = attempts.begin().unwrap();
    let fresh = attempts.view();
    assert_eq!(
        (fresh.percent, fresh.target_seq, fresh.error.as_str()),
        (0, 0, "")
    );
    next.finish(run_with(
        &next,
        &site.config(1),
        &DefaultTransport::new(),
        1,
    ));

    assert_eq!(attempts.view().phase, Phase::Ready);
    assert_eq!(BootRecord::load(&cfg.root).seq, 3);
}

#[test]
fn failures_are_actionable_and_never_include_raw_details() {
    let attempts = Attempts::default();
    for (kind, reason) in [
        (Kind::Network, "网络"),
        (Kind::DiskFull, "空间不足"),
        (Kind::Permission, "无法写入"),
        (Kind::Signature, "签名"),
        (Kind::Integrity, "校验"),
        (Kind::LauncherTooOld, "安装包版本过低"),
        (Kind::Busy, "占用"),
        (Kind::Downgrade, "降级"),
    ] {
        let attempt = attempts.begin().unwrap();
        attempt.finish(Err(fail(kind, "private details").context("private URL")));
        let view = attempts.view();
        assert!(view.error.contains(reason), "{view:?}");
        assert!(!view.error.contains("private"));
    }
    attempts.begin().unwrap().fail_to_start();
    assert!(attempts.view().error.contains("启动更新任务"));
    for phase in [Phase::Latest, Phase::RolledBack] {
        attempts.begin().unwrap().finish(Ok(phase));
        assert_eq!(attempts.view().phase, phase);
    }
    assert!(attempts.view().error.contains("回退"));
    assert!(attempts.begin().is_some());
}
