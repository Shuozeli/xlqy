//! The pictures and movements of the skills (`ui_skills` of the build script).

use std::collections::HashMap;

use serde::Deserialize;
use xlqy_core::SkillVisualStage;

/// Every skill effect, by its id.
#[derive(Debug, Default, Deserialize)]
pub struct SkillArtManifest {
    presentations: HashMap<String, SkillArt>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct SkillArt {
    #[serde(rename = "func_name")]
    pub function: String,
    pub move_code: i32,
    pub move_type: String,
    pub follow: Option<i64>,
    pub attached: Option<String>,
    pub duration: Option<u32>,
    pub projectile_speed: Option<u16>,
    pub max_distance: Option<u32>,
    pub position: i32,
    pub direction: u8,
    pub send_frame_ms: u64,
    pub stages: SkillArtStages,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct SkillArtStages {
    pub cast: Option<SkillArtStage>,
    pub fly: Option<SkillArtStage>,
    pub explode: Option<SkillArtStage>,
}

#[derive(Debug, Default, Deserialize)]
pub struct SkillArtStage {
    /// The pictures, one direction after the other.
    pub frames: Vec<String>,
    pub frame_ms: u64,
    #[serde(rename = "w")]
    pub width: f64,
    #[serde(rename = "h")]
    pub height: f64,
    #[serde(rename = "cx")]
    pub center_x: f64,
    #[serde(rename = "cy")]
    pub center_y: f64,
    pub quad_offsets: [[i32; 2]; 4],
    pub directions: usize,
    pub frames_per_direction: usize,
    pub sound: Option<String>,
}

impl SkillArtStage {
    pub(super) fn frames_in_direction(&self) -> usize {
        match self.frames_per_direction {
            0 => self.frames.len(),
            count => count.min(self.frames.len()),
        }
    }
}

impl SkillArt {
    pub fn stage(&self, stage: SkillVisualStage) -> Option<&SkillArtStage> {
        match stage {
            SkillVisualStage::Cast => self.stages.cast.as_ref(),
            SkillVisualStage::Fly => self.stages.fly.as_ref(),
            SkillVisualStage::Explode => self.stages.explode.as_ref(),
        }
    }

    /// The sound that starts with this stage.
    pub fn stage_sound(&self, stage: SkillVisualStage) -> Option<&str> {
        let sound_of = |stage| self.stage(stage).and_then(|art| art.sound.as_deref());
        let cast = sound_of(SkillVisualStage::Cast);
        let flies = self
            .stages
            .fly
            .as_ref()
            .is_some_and(|fly| !fly.frames.is_empty());
        match stage {
            SkillVisualStage::Cast => cast,
            SkillVisualStage::Fly => cast.filter(|_| self.move_code != 0),
            SkillVisualStage::Explode => {
                sound_of(SkillVisualStage::Explode).or(cast.filter(|_| !flies))
            }
        }
    }
}

impl SkillArtManifest {
    /// The one built into the app.
    pub fn built_in() -> Self {
        let bytes = include_bytes!(concat!(env!("OUT_DIR"), "/ui_skills.json"));
        serde_json::from_slice(bytes).unwrap_or_default()
    }

    pub fn skill(&self, id: &str) -> Option<&SkillArt> {
        self.presentations.get(id)
    }
}

#[cfg(test)]
#[path = "skill_art_tests.rs"]
mod tests;
