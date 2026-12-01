//! What the touch renderer draws beside the world store: the current map's
//! full typed frame (tiles, ground and scene objects) and recent skill
//! presentations (`S2cSkillPresentation`) as effect cues.

use std::collections::VecDeque;

use crate::WebClient;

/// Recent presentation cues kept for the renderer (newest last).
pub const FX_LIMIT: usize = 16;

/// One presentation cue on the current map.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FxEvent {
    /// Increases by one per cue (the renderer starts each once).
    pub seq: u32,
    pub kind: u8,
    pub actor_id: String,
    pub target_id: String,
    pub x: i32,
    pub y: i32,
    pub skill_id: String,
}

/// Renderer-side map and effect state.
#[derive(Clone, Debug, Default)]
pub struct SceneState {
    pub(crate) map_resource: Option<xlqy_core::MapResource>,
    pub(crate) fx: VecDeque<FxEvent>,
    pub(crate) fx_seq: u32,
}

impl SceneState {
    pub fn map_resource(&self) -> Option<&xlqy_core::MapResource> {
        self.map_resource.as_ref()
    }

    pub fn fx(&self) -> impl Iterator<Item = &FxEvent> {
        self.fx.iter()
    }
}

fn base_map(map: &str) -> &str {
    map.split('@').next().unwrap_or_default()
}

impl WebClient {
    /// The page fetched the current map's typed frame (`map_fbs_asset`, a
    /// size-prefixed `S2cMapResource`). Another map's or a malformed frame
    /// is dropped (fail closed).
    pub fn on_map_resource(&mut self, bytes: &[u8]) {
        let current = self
            .world()
            .map(|world| base_map(&world.char.map).to_owned());
        match xlqy_wire::decode_s2c(bytes) {
            xlqy_wire::S2cKind::MapResource(resource)
                if current.as_deref() == Some(resource.map.as_str()) =>
            {
                self.game.scene.map_resource = Some(*resource);
                self.revision = self.revision.wrapping_add(1);
            }
            _ => self.rejected_frames += 1,
        }
    }

    /// Keep a presentation cue of the current map for the renderer.
    pub(crate) fn record_fx(&mut self, event: &xlqy_core::SkillPresentation) {
        let Some(world) = self.world() else {
            return;
        };
        if !event.map_id.is_empty() && event.map_id != world.char.map {
            return;
        }
        let (x, y) = if event.target_x > 0 || event.target_y > 0 {
            (event.target_x, event.target_y)
        } else {
            (event.actor_x, event.actor_y)
        };
        let scene = &mut self.game.scene;
        scene.fx_seq = scene.fx_seq.wrapping_add(1);
        scene.fx.push_back(FxEvent {
            seq: scene.fx_seq,
            kind: event.kind as u8,
            actor_id: event.actor_id.clone(),
            target_id: event.target_id.clone(),
            x: i32::from(x),
            y: i32::from(y),
            skill_id: event.skill_id.clone(),
        });
        while scene.fx.len() > FX_LIMIT {
            scene.fx.pop_front();
        }
    }

    /// A map change drops the previous map's frame and cues.
    pub(crate) fn scene_observe_map(&mut self, map: &str) {
        let scene = &mut self.game.scene;
        if scene
            .map_resource
            .as_ref()
            .is_some_and(|resource| resource.map != base_map(map))
        {
            scene.map_resource = None;
        }
        scene.fx.clear();
    }
}
