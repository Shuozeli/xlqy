//! The map section of the E2E render report: counted by the last drawn
//! frame, never assumed.

use serde_json::{json, Value};

use super::MapDrawStats;

/// `map` for `/render`. `textures` is `(loaded, loading, failed)` over every
/// texture the client has asked for, map or not; `failed_keys` names some of
/// the failed ones.
pub fn map_report(
    name: &str,
    background_ready: bool,
    stats: MapDrawStats,
    (loaded, loading, failed): (usize, usize, usize),
    failed_keys: &[String],
) -> Value {
    json!({
        "name": name,
        "ready": background_ready,
        "background": {
            "ready": background_ready,
            "expected": stats.tiles_expected,
            "loaded": stats.tiles_drawn,
            "loading": stats
                .tiles_expected
                .saturating_sub(stats.tiles_drawn + stats.tiles_failed),
            "failed": stats.tiles_failed,
        },
        "objects": {
            "visible": stats.objects_visible,
            "drawn": stats.objects_drawn,
            "failed": stats.objects_failed,
        },
        "textures": {
            "loaded": loaded,
            "loading": loading,
            "failed": failed,
            "failed_keys": failed_keys,
        },
    })
}
