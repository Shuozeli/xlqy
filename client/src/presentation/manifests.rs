use serde_json::Value;

const HUD: &str = include_str!(concat!(env!("OUT_DIR"), "/ui_hud.json"));
const WINDOWS: &str = include_str!(concat!(env!("OUT_DIR"), "/ui_windows.json"));
const SKILLS: &str = include_str!(concat!(env!("OUT_DIR"), "/ui_skills.json"));
const CURSORS: &str = include_str!(concat!(env!("OUT_DIR"), "/ui_cursors.json"));

pub struct EmbeddedManifests {
    pub hud: Value,
    pub windows: Value,
    pub skills: Value,
    pub cursors: Value,
}

fn absolutize(value: &mut Value, asset_base: &str) {
    match value {
        Value::String(url) if url.starts_with("assets/") => {
            *url = format!("{}/{url}", asset_base.trim_end_matches('/'));
        }
        Value::Array(values) => {
            for value in values {
                absolutize(value, asset_base);
            }
        }
        Value::Object(values) => {
            for value in values.values_mut() {
                absolutize(value, asset_base);
            }
        }
        _ => {}
    }
}

fn parse(source: &str, asset_base: &str) -> Value {
    let mut value =
        serde_json::from_str(source).expect("build-generated UI manifest is valid JSON");
    absolutize(&mut value, asset_base);
    value
}

pub fn embedded_manifests(asset_base: &str) -> EmbeddedManifests {
    EmbeddedManifests {
        hud: parse(HUD, asset_base),
        windows: parse(WINDOWS, asset_base),
        skills: parse(SKILLS, asset_base),
        cursors: parse(CURSORS, asset_base),
    }
}

/// One skill's whole effect set, typed from the embedded skills manifest:
/// every stage frame once, the decoded bytes the set occupies (each frame a
/// `w` x `h` RGBA canvas, 320x240 when undeclared) and its sounds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SkillEffectSet {
    pub frames: Vec<String>,
    pub bytes: usize,
    pub sounds: Vec<String>,
}

#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct EffectStage {
    w: Option<usize>,
    h: Option<usize>,
    frames: Vec<String>,
}

#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct EffectSounds {
    cast: Option<String>,
    explode: Option<String>,
}

#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct EffectPresentation {
    stages: std::collections::BTreeMap<String, EffectStage>,
    sounds: EffectSounds,
}

#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct EffectManifest {
    presentations: std::collections::HashMap<String, EffectPresentation>,
}

/// Effect sets of every skill presentation in a skills manifest. A manifest
/// that does not match the declared shape yields no sets (nothing preloads).
pub fn skill_effect_sets(skills: &Value) -> std::collections::HashMap<String, SkillEffectSet> {
    let manifest = <EffectManifest as serde::Deserialize>::deserialize(skills).unwrap_or_default();
    manifest
        .presentations
        .into_iter()
        .map(|(id, presentation)| {
            let mut set = SkillEffectSet::default();
            let mut seen = std::collections::HashSet::new();
            for stage in presentation.stages.into_values() {
                let canvas = stage.w.unwrap_or(320) * stage.h.unwrap_or(240) * 4;
                for frame in stage.frames {
                    if seen.insert(frame.clone()) {
                        set.frames.push(frame);
                        set.bytes = set.bytes.saturating_add(canvas);
                    }
                }
            }
            set.sounds = [presentation.sounds.cast, presentation.sounds.explode]
                .into_iter()
                .flatten()
                .collect();
            (id, set)
        })
        .collect()
}

/// One `KmGame::WeatherEffect` declaration (GameMain.cpp 4472-4488):
/// Init 运动/速度/时间/数量 and the 图像 frames of its `KmFallItem` layer.
#[derive(Clone, Debug, Default, PartialEq, serde::Deserialize)]
#[serde(default)]
pub struct WeatherDeclaration {
    /// `运动`: 0 vertical, 1 diagonal, 2 drifting.
    pub motion: i32,
    /// `速度`, in screen pixels per source tick.
    pub speed: i32,
    /// `时间`, the layer's source timer in seconds.
    pub duration_seconds: i32,
    /// `数量`, particles added by one Start.
    pub particle_count: i32,
    pub w: Option<f32>,
    pub h: Option<f32>,
    pub cx: Option<f32>,
    pub cy: Option<f32>,
    pub frames: Vec<String>,
}

#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct WeatherManifest {
    weather_effects: std::collections::HashMap<String, WeatherDeclaration>,
}

/// Weather layers of a skills manifest; a malformed manifest declares none,
/// so an unknown weather presentation fails closed (nothing is drawn).
pub fn weather_declarations(
    skills: &Value,
) -> std::collections::HashMap<String, WeatherDeclaration> {
    <WeatherManifest as serde::Deserialize>::deserialize(skills)
        .unwrap_or_default()
        .weather_effects
}

/// Every `.png` reference in a declaration, in document order, once each.
pub fn png_references(value: &Value) -> Vec<String> {
    fn walk(value: &Value, out: &mut Vec<String>) {
        match value {
            Value::String(text) if text.ends_with(".png") => out.push(text.clone()),
            Value::Array(values) => values.iter().for_each(|value| walk(value, out)),
            Value::Object(values) => values.values().for_each(|value| walk(value, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(value, &mut out);
    let mut seen = std::collections::HashSet::new();
    out.retain(|uri| seen.insert(uri.clone()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifests_have_render_contract_and_absolute_urls() {
        let manifests = embedded_manifests("http://assets.example");
        assert_eq!(manifests.hud["canvas"]["width"], 800);
        assert!(manifests.hud["images"]["main-panel"]
            .as_str()
            .unwrap()
            .starts_with("http://assets.example/assets/"));
        assert_eq!(
            manifests.hud["image_frames"]["button-status"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert!(manifests.hud["image_frames"]["button-status"][1]
            .as_str()
            .unwrap()
            .ends_with("/assets/ui/game-hud/button-status_f001.png"));
        assert!(manifests.windows["char"]["values"].is_object());
        assert!(manifests.windows["images"]["panel-inventory"]
            .as_str()
            .unwrap()
            .contains("/assets/ui/items/"));
        assert!(manifests.windows["trade"]["self_items"].is_object());
        assert!(manifests.windows["images"]["trade-panel"]
            .as_str()
            .unwrap()
            .contains("/assets/ui/trade/"));
        assert_eq!(manifests.skills["frames"].as_array().unwrap().len(), 4);
        assert!(manifests.skills["layout"].as_array().unwrap().len() > 100);
        assert_eq!(manifests.cursors["cursors"].as_array().unwrap().len(), 6);
        assert!(manifests.cursors["cursors"][0]["frames"][0]["url"]
            .as_str()
            .unwrap()
            .ends_with("/assets/ui/cursors/move_f000.png"));
    }
}
