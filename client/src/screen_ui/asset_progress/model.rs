//! What the loading panel shows for one progress snapshot.

use crate::runtime::asset_loading::{megabytes, ProgressView};

/// Source-plane geometry of the panel (800x600 coordinates): a band centered
/// on the top edge, clear of the corner HUD panels and big enough to notice.
pub const BAND: (f32, f32, f32, f32) = (230.0, 4.0, 340.0, 52.0);
pub const TRACK_HEIGHT: f32 = 7.0;

#[derive(Clone, Debug, PartialEq)]
pub struct LoadingBar {
    /// Headline, 「正在下载游戏资源」, with the time left once it is known.
    pub title: String,
    /// Whole percent drawn at the right of the headline.
    pub percent: String,
    /// Files and megabytes, e.g. 「3/5 个文件 · 1.5/4.0 MB」.
    pub detail: String,
    /// Reassurance under the bar, or the failure count when some failed.
    pub hint: String,
    /// Some downloads in this batch failed.
    pub has_failures: bool,
    /// 0..=1 of the track filled.
    pub fraction: f32,
}

fn title(seconds_left: Option<u32>) -> String {
    match seconds_left {
        None => xlqy_core::tr!("正在下载游戏资源").to_string(),
        Some(seconds) if seconds < 60 => {
            xlqy_core::tr!("正在下载游戏资源 · 还需约 {} 秒", seconds)
        }
        Some(seconds) => {
            xlqy_core::tr!("正在下载游戏资源 · 还需约 {} 分钟", seconds.div_ceil(60))
        }
    }
}

pub fn project(progress: &ProgressView) -> LoadingBar {
    let fraction = progress.fraction.clamp(0.0, 1.0);
    let received = megabytes(progress.received_bytes);
    let detail = match progress.total_bytes {
        Some(total) => xlqy_core::tr!(
            "{}/{} 个文件 · {}/{} MB",
            progress.finished,
            progress.requests,
            received,
            megabytes(total)
        ),
        None => xlqy_core::tr!(
            "{}/{} 个文件 · {} MB",
            progress.finished,
            progress.requests,
            received
        ),
    };
    let has_failures = progress.failed > 0;
    let hint = if has_failures {
        xlqy_core::tr!("{} 个资源下载失败，请检查网络", progress.failed)
    } else {
        xlqy_core::tr!("首次进入需要下载，请稍候，游戏可以照常操作").to_string()
    };
    LoadingBar {
        title: title(progress.seconds_left),
        percent: format!("{}%", (fraction * 100.0).floor() as u32),
        detail,
        hint,
        has_failures,
        fraction,
    }
}
