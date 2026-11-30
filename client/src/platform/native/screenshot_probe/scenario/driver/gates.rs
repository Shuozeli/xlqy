use bevy::prelude::*;
use xlqy_testkit::UiRenderTree;

use super::super::{capture, Scenario};
use crate::screen_ui::ScreenUiTrace;

pub(super) fn request_capture(
    world: &mut World,
    scenario: &mut Scenario,
    label: &'static str,
) -> Result<(), String> {
    if scenario.capture_pending.is_some() {
        return Err("native E2E attempted overlapping GPU captures".into());
    }
    let target = world
        .resource::<super::super::super::LoginScreenshotProbe>()
        .target
        .clone()
        .ok_or("native E2E offscreen target is missing")?;
    capture::request(world, target, &scenario.config.path(label, "png"), label)?;
    scenario.capture_pending = Some(label);
    Ok(())
}

pub(super) fn images_loaded(world: &World, ids: &[&str]) -> bool {
    let trace = &world.resource::<ScreenUiTrace>().0;
    ids.iter().all(|id| {
        trace.nodes.iter().any(|node| {
            node.id == *id
                && node.visible
                && node.components.image_asset_state.as_deref() == Some("Loaded")
        })
    })
}

pub(super) fn require_node(world: &World, id: &str) -> Result<(), String> {
    let trace = &world.resource::<ScreenUiTrace>().0;
    if trace.nodes.iter().any(|node| node.id == id && node.visible) {
        Ok(())
    } else {
        Err(format!("native E2E missing rendered UI control: {id}"))
    }
}

/// Only capture gameplay once the HUD we are actually drawing has resolved its
/// image assets. Egui paints a white loading arc for Pending textures, so a
/// visible Game screen alone is not evidence of a complete screenshot.
pub(super) fn hud_images_ready(world: &World) -> Result<Vec<String>, String> {
    check_hud_images(&world.resource::<ScreenUiTrace>().0)
}

const REQUIRED_HUD_IMAGES: [&str; 21] = [
    "hud",
    "hud.current-skill",
    "hud.assistant-toggle",
    "hud.action.status",
    "hud.action.inventory",
    "hud.action.task",
    "hud.action.guild",
    "hud.action.battle",
    "hud.action.mount",
    "hud.action.action",
    "hud.action.skill",
    "hud.action.crafting",
    "hud.action.team",
    "hud.action.friend",
    "hud.action.trade",
    "hud.action.interact",
    "hud.action.shop",
    "hud.action.pet",
    "hud.action.help",
    "hud.action.system",
    "hud.action.exit",
];

fn check_hud_images(trace: &UiRenderTree) -> Result<Vec<String>, String> {
    let mut pending = Vec::new();
    let hud_images: Vec<_> = trace
        .nodes
        .iter()
        .filter(|node| {
            node.visible
                && (node.id == "hud" || node.id.starts_with("hud."))
                && node.components.image_present
        })
        .collect();

    for id in REQUIRED_HUD_IMAGES {
        if !hud_images.iter().any(|node| node.id == id) {
            pending.push(format!("{id}=Missing"));
        }
    }
    for node in hud_images {
        match node.components.image_asset_state.as_deref() {
            Some("Loaded") => {}
            Some("Failed") => {
                return Err(format!(
                    "native E2E HUD asset failed to load: {} ({})",
                    node.id,
                    node.components.image_path.as_deref().unwrap_or("no path")
                ));
            }
            state => pending.push(format!("{}={}", node.id, state.unwrap_or("NoState"))),
        }
    }
    Ok(pending)
}

#[cfg(test)]
mod tests {
    use xlqy_testkit::{UiComponentObservation, UiNodeKind, UiRenderNode, UiRenderTree};

    use super::{check_hud_images, REQUIRED_HUD_IMAGES};

    fn hud_trace() -> UiRenderTree {
        // Arrange: a complete rendered HUD, not just an empty trace.
        UiRenderTree {
            nodes: REQUIRED_HUD_IMAGES
                .iter()
                .map(|id| UiRenderNode {
                    id: (*id).into(),
                    parent_id: None,
                    kind: UiNodeKind::Image,
                    rect: None,
                    clip_rect: None,
                    declared_z: None,
                    computed_order: None,
                    trace_metadata_present: true,
                    visible: true,
                    paint: Vec::new(),
                    interaction: None,
                    components: UiComponentObservation {
                        image_present: true,
                        image_asset_state: Some("Loaded".into()),
                        ..Default::default()
                    },
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn game_capture_requires_all_expected_hud_images() {
        // Arrange
        let mut trace = hud_trace();
        trace.nodes.retain(|node| node.id != "hud.action.inventory");

        // Act
        let pending = check_hud_images(&trace).unwrap();

        // Assert
        assert_eq!(pending, ["hud.action.inventory=Missing"]);
    }

    #[test]
    fn game_capture_waits_for_visible_loading_icon() {
        // Arrange
        let mut trace = hud_trace();
        trace.nodes[4].components.image_asset_state = Some("Loading".into());

        // Act
        let pending = check_hud_images(&trace).unwrap();

        // Assert
        assert_eq!(pending, [format!("{}=Loading", trace.nodes[4].id)]);
    }

    #[test]
    fn game_capture_rejects_failed_visible_icon() {
        // Arrange
        let mut trace = hud_trace();
        trace.nodes[4].components.image_asset_state = Some("Failed".into());
        trace.nodes[4].components.image_path = Some("xlqy://missing.png".into());

        // Act
        let error = check_hud_images(&trace).unwrap_err();

        // Assert
        assert!(error.contains(&trace.nodes[4].id));
        assert!(error.contains("xlqy://missing.png"));
    }

    #[test]
    fn game_capture_accepts_fully_loaded_hud() {
        // Arrange
        let trace = hud_trace();

        // Act
        let pending = check_hud_images(&trace).unwrap();

        // Assert
        assert!(pending.is_empty());
    }
}
