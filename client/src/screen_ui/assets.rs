use bevy::prelude::Resource;
use serde_json::Value;

/// Runtime-resolved, build-validated source UI declarations. JSON remains an
/// offline declaration format; the browser never fetches these manifests.
#[derive(Resource)]
pub struct ScreenAssets {
    pub windows: Value,
    pub skills: Value,
    pub cursors: Value,
}

impl Default for ScreenAssets {
    fn default() -> Self {
        let manifests = crate::presentation::embedded_manifests(crate::static_asset_base());
        Self {
            windows: manifests.windows,
            skills: manifests.skills,
            cursors: manifests.cursors,
        }
    }
}

impl ScreenAssets {
    pub fn image(&self, id: &str) -> Option<&str> {
        self.windows["images"][id].as_str()
    }

    pub fn image_frame(&self, id: &str, frame: usize) -> Option<&str> {
        self.windows["image_frames"][id][frame].as_str()
    }
}
