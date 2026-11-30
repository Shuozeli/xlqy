use std::time::Duration;

use bevy::prelude::*;
use xlqy_testkit::UiRenderTree;

use super::{gates, result, route, world_assets};
use crate::net::screenshot_probe::scenario::{config::Mode, Position, Scenario, Stage};

pub(super) fn game(world: &mut World, scenario: &mut Scenario) -> Result<(), String> {
    let session = &world.resource::<crate::SessionFlow>().0;
    if session.screen == xlqy_app::SessionScreen::CharacterCreate && !session.status.is_empty() {
        return Err(format!(
            "native E2E character creation rejected: {}",
            session.status
        ));
    }
    if session.screen != xlqy_app::SessionScreen::Game
        || crate::net::conn_display() != crate::ConnStatus::Live
    {
        return Ok(());
    }
    let snapshot = crate::FBS_WORLD.lock().unwrap().clone();
    let Some(snapshot) = snapshot else {
        return Ok(());
    };
    if snapshot.char.name != scenario.config.character {
        return Err(format!(
            "native E2E entered unexpected character: {}",
            snapshot.char.name
        ));
    }
    let grid = world.resource::<crate::MapGrid>();
    let walker = world.resource::<crate::Walker>();
    if !walker.have_pos || grid.loaded_for != snapshot.char.map || grid.world_w <= 0.0 {
        return Ok(());
    }
    let last_server = walker.last_server;
    if !images_ready(world, scenario)? {
        return Ok(());
    }
    scenario.ready_frames = scenario.ready_frames.saturating_add(1);
    if scenario.ready_frames < 3 {
        return Ok(());
    }
    scenario.start = Some(Position {
        map: snapshot.char.map,
        x: xlqy_core::source_coordinate(last_server.x),
        y: xlqy_core::source_coordinate(last_server.y),
    });
    gates::request_capture(world, scenario, "game")?;
    scenario.advance(Stage::GameCaptured);
    Ok(())
}

pub(super) fn game_captured(world: &mut World, scenario: &mut Scenario) -> Result<(), String> {
    if !scenario.capture_completed("game") {
        return Ok(());
    }
    match scenario.config.mode {
        Mode::Fresh => {
            scenario.advance(Stage::InventoryOpening);
        }
        Mode::Resume => {
            let prior = result::read_fresh(&scenario.config.prior_result_path())?;
            let actual = scenario.start.as_ref().expect("game snapshot recorded");
            result::verify_resume(&prior, &scenario.config.character, actual)?;
            result::write_resume(&scenario.config.result_path(), actual)?;
            scenario.advance(Stage::Finished);
            world.write_message(AppExit::Success);
        }
    }
    Ok(())
}

pub(super) fn inventory_opening(world: &mut World, scenario: &mut Scenario) -> Result<(), String> {
    if !scenario.input_sent {
        return Ok(());
    }
    if !world
        .resource::<crate::ui::UiRes>()
        .0
        .is_open(crate::ui::WindowId::Inventory)
    {
        return Err(
            "native E2E synthetic KeyE did not open inventory through production keyboard input"
                .into(),
        );
    }
    let trace = &world.resource::<crate::screen_ui::ScreenUiTrace>().0;
    let pending = check_inventory_images(trace)?;
    if !pending.is_empty() {
        if !scenario.asset_wait_reported && scenario.entered_at.elapsed() > Duration::from_secs(2) {
            eprintln!(
                "native E2E waiting for inventory images: {}",
                pending.join(", ")
            );
            scenario.asset_wait_reported = true;
        }
        scenario.asset_wait = pending;
        return Ok(());
    }
    scenario.asset_wait.clear();
    scenario.ready_frames = scenario.ready_frames.saturating_add(1);
    if scenario.ready_frames < 3 {
        return Ok(());
    }
    gates::request_capture(world, scenario, "inventory")?;
    scenario.advance(Stage::InventoryCaptured);
    Ok(())
}

// The new-character source grant fills every equipment slot and the first bag
// cell. Require representative item icons as well as the panel chrome so this
// screenshot cannot pass with an empty or unresolved inventory texture layer.
const INVENTORY_IMAGES: [&str; 9] = [
    "inventory.panel",
    "window.Inventory.close",
    "inventory.gold-icon",
    "inventory.vending",
    "inventory.previous",
    "inventory.next",
    "inventory.sort",
    "inventory.equip.0.icon",
    "inventory.bag.0.icon",
];

fn check_inventory_images(trace: &UiRenderTree) -> Result<Vec<String>, String> {
    let mut pending = Vec::new();
    for id in INVENTORY_IMAGES {
        let Some(node) = trace
            .nodes
            .iter()
            .find(|node| node.id == id && node.visible)
        else {
            pending.push(format!("{id}=Missing"));
            continue;
        };
        match node.components.image_asset_state.as_deref() {
            Some("Loaded") if node.components.image_present => {}
            Some("Failed") => {
                return Err(format!(
                    "native E2E inventory asset failed to load: {id} ({})",
                    node.components.image_path.as_deref().unwrap_or("no path")
                ));
            }
            state => pending.push(format!("{id}={}", state.unwrap_or("NoState"))),
        }
    }
    if !trace
        .nodes
        .iter()
        .any(|node| node.id == "inventory.bag.0" && node.visible)
    {
        pending.push("inventory.bag.0=Missing".into());
    }
    Ok(pending)
}

pub(super) fn inventory_captured(world: &mut World, scenario: &mut Scenario) -> Result<(), String> {
    if !scenario.capture_completed("inventory") {
        return Ok(());
    }
    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::KeyE);
    eprintln!("native E2E production KeyE opened and rendered inventory");
    scenario.advance(Stage::InventoryClosing);
    Ok(())
}

pub(super) fn inventory_closing(world: &mut World, scenario: &mut Scenario) -> Result<(), String> {
    if !scenario.input_sent {
        return Ok(());
    }
    if world
        .resource::<crate::ui::UiRes>()
        .0
        .is_open(crate::ui::WindowId::Inventory)
    {
        return Err("native E2E second synthetic KeyE did not close inventory".into());
    }
    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::KeyE);
    eprintln!("native E2E production KeyE closed inventory");
    scenario.advance(Stage::Move);
    Ok(())
}

pub(super) fn movement(world: &mut World, scenario: &mut Scenario) -> Result<(), String> {
    if scenario.route_attempt == 0 {
        route::start_next(world, scenario)?;
        return Ok(());
    }
    if !route::verify_injected(world, scenario)? {
        return Ok(());
    }
    if route::has_confirmed_finish(world, scenario) {
        if !images_ready(world, scenario)? {
            return Ok(());
        }
        let walker = world.resource::<crate::Walker>();
        scenario.finish = Some(Position {
            map: scenario.start.as_ref().expect("start captured").map.clone(),
            x: xlqy_core::source_coordinate(walker.last_server.x),
            y: xlqy_core::source_coordinate(walker.last_server.y),
        });
        gates::request_capture(world, scenario, "moved")?;
        scenario.advance(Stage::MovedCaptured);
    } else if scenario.route_started_at.elapsed() > Duration::from_secs(12) {
        route::start_next(world, scenario)?;
    }
    Ok(())
}

fn images_ready(world: &mut World, scenario: &mut Scenario) -> Result<bool, String> {
    let mut pending = gates::hud_images_ready(world)?;
    pending.extend(world_assets::ready(world)?);
    if pending.is_empty() {
        scenario.asset_wait.clear();
        return Ok(true);
    }
    if !scenario.asset_wait_reported && scenario.entered_at.elapsed() > Duration::from_secs(2) {
        eprintln!(
            "native E2E waiting for images: {}",
            pending
                .iter()
                .take(8)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        );
        scenario.asset_wait_reported = true;
    }
    scenario.asset_wait = pending;
    Ok(false)
}

pub(super) fn moved_captured(world: &mut World, scenario: &mut Scenario) -> Result<(), String> {
    if !scenario.capture_completed("moved") {
        return Ok(());
    }
    result::write_fresh(
        &scenario.config.result_path(),
        &scenario.config.character,
        scenario.start.as_ref().expect("start captured"),
        scenario.finish.as_ref().expect("finish captured"),
    )?;
    scenario.advance(Stage::Finished);
    world.write_message(AppExit::Success);
    Ok(())
}

#[cfg(test)]
mod tests {
    use xlqy_testkit::{UiComponentObservation, UiNodeKind, UiRenderNode, UiRenderTree};

    use super::{check_inventory_images, INVENTORY_IMAGES};

    fn loaded_trace() -> UiRenderTree {
        let mut nodes = INVENTORY_IMAGES
            .into_iter()
            .map(|id| UiRenderNode {
                id: id.into(),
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
                    image_path: Some(format!("xlqy://{id}.png")),
                    image_asset_state: Some("Loaded".into()),
                    ..Default::default()
                },
            })
            .collect::<Vec<_>>();
        nodes.push(UiRenderNode {
            id: "inventory.bag.0".into(),
            parent_id: None,
            kind: UiNodeKind::Button,
            rect: None,
            clip_rect: None,
            declared_z: None,
            computed_order: None,
            trace_metadata_present: true,
            visible: true,
            paint: Vec::new(),
            interaction: None,
            components: UiComponentObservation::default(),
        });
        UiRenderTree {
            nodes,
            ..Default::default()
        }
    }

    #[test]
    fn inventory_capture_requires_loaded_chrome_and_item_icons() {
        // Arrange
        let trace = loaded_trace();

        // Act
        let pending = check_inventory_images(&trace).unwrap();

        // Assert
        assert!(pending.is_empty());
    }

    #[test]
    fn inventory_capture_reports_missing_and_loading_assets() {
        // Arrange
        let mut trace = loaded_trace();
        trace.nodes.retain(|node| node.id != "inventory.bag.0.icon");
        let panel = trace
            .nodes
            .iter_mut()
            .find(|node| node.id == "inventory.panel")
            .unwrap();
        panel.components.image_asset_state = Some("Loading".into());

        // Act
        let pending = check_inventory_images(&trace).unwrap();

        // Assert
        assert!(pending.contains(&"inventory.panel=Loading".into()));
        assert!(pending.contains(&"inventory.bag.0.icon=Missing".into()));
    }

    #[test]
    fn inventory_capture_fails_with_the_broken_image_path() {
        // Arrange
        let mut trace = loaded_trace();
        let panel = trace
            .nodes
            .iter_mut()
            .find(|node| node.id == "inventory.panel")
            .unwrap();
        panel.components.image_asset_state = Some("Failed".into());

        // Act
        let error = check_inventory_images(&trace).unwrap_err();

        // Assert
        assert!(error.contains("inventory.panel"));
        assert!(error.contains("xlqy://inventory.panel.png"));
    }
}
