//! The touch renderer's scene (facade API v2): the map's typed frame in,
//! the scene, map frame and obstacle bits out. Every position, facing,
//! sheet key and mount is decided in Rust.

use wasm_bindgen::prelude::wasm_bindgen;

use super::WebFacade;
use crate::projection::{self, SceneMapGridView, SceneMapResourceView, SceneView};

#[wasm_bindgen]
impl WebFacade {
    /// Hero, visible entities (sheets, geometry, tap action), portals,
    /// effect cues and HUD lists.
    pub fn scene_view(&self) -> Option<SceneView> {
        projection::project_scene(&self.client)
    }

    /// The page fetched `scene_view().player.map_fbs_asset` (a typed
    /// `S2cMapResource`): tiles, ground and scene objects.
    pub fn on_map_resource(&mut self, bytes: &[u8]) {
        self.client.on_map_resource(bytes);
    }

    /// The current map's tiles and objects, once its frame is loaded.
    pub fn map_scene(&self) -> Option<SceneMapResourceView> {
        projection::project_map_resource(&self.client)
    }

    /// The current map's obstacle bits (procedural terrain, minimap).
    pub fn map_grid(&self) -> Option<SceneMapGridView> {
        projection::project_map_grid(&self.client)
    }

    /// Spend a skill point on `skill_id` (技能升级).
    pub fn upgrade_skill(&mut self, skill_id: String) {
        self.client
            .send_hero_command(xlqy_app::ClientCommand::UpgradeSkill { skill_id });
    }

    /// Remove `skill_id` from the quick bar.
    pub fn clear_quick_skill(&mut self, skill_id: String) {
        self.client
            .send_hero_command(xlqy_app::ClientCommand::ClearQuickSkill { skill_id });
    }

    /// 复活 by `method` (source revive menu value).
    pub fn revive(&mut self, method: u8) {
        self.client
            .send_hero_command(xlqy_app::ClientCommand::Revive { method });
    }
}
