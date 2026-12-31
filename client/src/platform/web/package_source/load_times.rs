//! How long loading took, for the render report.

use super::stream;
use crate::package_assets::stream::stats::{FramePath, StaticLoad, StreamReport};

/// Where a static image's load time went (`StaticLoad`).
#[derive(Default)]
pub(super) struct LoadParts {
    pub(super) fetch_ms: f64,
    pub(super) decode_ms: f64,
}

pub(super) fn ms_to_us(ms: f64) -> u64 {
    (ms.max(0.0) * 1000.0) as u64
}

/// Count one static image load (`asset_stream` in the report).
pub(crate) fn record_static(load: StaticLoad) {
    stream::state().stats.record_static(load);
}

/// Count one generated frame's load time (`asset_stream` in the report).
pub(super) fn record_frame(path: FramePath, ms: f64) {
    stream::state()
        .stats
        .record_frame(path, (ms.max(0.0) * 1000.0) as u64);
}

/// Asset stream counters for the render report (`asset_stream`).
pub fn asset_stream_report() -> Option<StreamReport> {
    Some(stream::report())
}
