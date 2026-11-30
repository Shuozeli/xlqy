mod gates;
mod in_game;
mod result;
mod route;
mod world_assets;

use std::fs::OpenOptions;
use std::io::Write;
use std::time::Duration;

use bevy::prelude::*;

use super::{capture, config::Mode, Scenario, Stage};
use gates::{images_loaded, request_capture, require_node};

const STAGE_TIMEOUT: Duration = Duration::from_secs(120);

pub(super) fn drive(world: &mut World) {
    let mut scenario = world
        .remove_resource::<Scenario>()
        .expect("native E2E scenario resource installed");
    let outcome = if let Some(reason) = scenario.failure.take() {
        Err(reason)
    } else if scenario.entered_at.elapsed() > STAGE_TIMEOUT {
        Err(format!(
            "native E2E timed out at {} after {} seconds; pending images: {}",
            scenario.stage.label(),
            STAGE_TIMEOUT.as_secs(),
            scenario
                .asset_wait
                .iter()
                .take(8)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        ))
    } else {
        tick(world, &mut scenario)
    };
    match outcome {
        Ok(()) => {
            world.insert_resource(scenario);
        }
        Err(reason) => {
            eprintln!("native E2E failed: {reason}");
            let path = scenario.config.path("error", "txt");
            if let Ok(mut file) = OpenOptions::new().write(true).create_new(true).open(&path) {
                let _ = writeln!(file, "{reason}");
            }
            world.insert_resource(scenario);
            world.write_message(AppExit::error());
        }
    }
}

fn tick(world: &mut World, scenario: &mut Scenario) -> Result<(), String> {
    match scenario.stage {
        Stage::Login => login(world, scenario),
        Stage::Lobby => lobby(world, scenario),
        Stage::LobbyCaptured => lobby_captured(world, scenario),
        Stage::Create => create(world, scenario),
        Stage::CreateCaptured => create_captured(world, scenario),
        Stage::Game => in_game::game(world, scenario),
        Stage::GameCaptured => in_game::game_captured(world, scenario),
        Stage::InventoryOpening => in_game::inventory_opening(world, scenario),
        Stage::InventoryCaptured => in_game::inventory_captured(world, scenario),
        Stage::InventoryClosing => in_game::inventory_closing(world, scenario),
        Stage::Move => in_game::movement(world, scenario),
        Stage::MovedCaptured => in_game::moved_captured(world, scenario),
        Stage::Finished => Ok(()),
    }
}

fn login(world: &mut World, scenario: &mut Scenario) -> Result<(), String> {
    if !capture::login_image_ready(&scenario.config.login_path())? {
        return Ok(());
    }
    require_node(
        world,
        if scenario.config.mode == Mode::Fresh {
            "session.login.register"
        } else {
            "session.login.submit"
        },
    )?;
    let events = &mut world.resource_mut::<crate::SessionUiEvents>().0;
    events.extend([
        xlqy_app::SessionEvent::EditAccount(scenario.config.account.clone()),
        xlqy_app::SessionEvent::EditPassword("local-e2e-only".into()),
        match scenario.config.mode {
            Mode::Fresh => xlqy_app::SessionEvent::SubmitRegistration,
            Mode::Resume => xlqy_app::SessionEvent::SubmitLogin,
        },
    ]);
    scenario.advance(Stage::Lobby);
    Ok(())
}

fn lobby(world: &mut World, scenario: &mut Scenario) -> Result<(), String> {
    let session = &world.resource::<crate::SessionFlow>().0;
    if session.screen == xlqy_app::SessionScreen::Login && !session.status.is_empty() {
        return Err(format!("native E2E login rejected: {}", session.status));
    }
    if session.screen != xlqy_app::SessionScreen::CharacterSelect {
        return Ok(());
    }
    match scenario.config.mode {
        Mode::Fresh if !session.characters.is_empty() => {
            return Err("fresh native E2E requires an account with no characters".into());
        }
        Mode::Resume
            if !session
                .characters
                .iter()
                .any(|value| value.name == scenario.config.character) =>
        {
            return Err("resume native E2E character is missing from lobby".into());
        }
        _ => {}
    }
    if !images_loaded(
        world,
        &[
            "session.character-select.background",
            "session.character-select.panel",
        ],
    ) {
        return Ok(());
    }
    if scenario.config.mode == Mode::Resume
        && !images_loaded(world, &["session.character-select.hero"])
    {
        return Ok(());
    }
    require_node(
        world,
        if scenario.config.mode == Mode::Fresh {
            "session.character-select.create"
        } else {
            "session.character-select.enter"
        },
    )?;
    request_capture(world, scenario, "select")?;
    scenario.advance(Stage::LobbyCaptured);
    Ok(())
}

fn lobby_captured(world: &mut World, scenario: &mut Scenario) -> Result<(), String> {
    if !scenario.capture_completed("select") {
        return Ok(());
    }
    match scenario.config.mode {
        Mode::Fresh => {
            world
                .resource_mut::<crate::SessionUiEvents>()
                .0
                .push(xlqy_app::SessionEvent::OpenCharacterCreate);
            scenario.advance(Stage::Create);
        }
        Mode::Resume => {
            let session = &world.resource::<crate::SessionFlow>().0;
            let index = session
                .characters
                .iter()
                .position(|character| character.name == scenario.config.character)
                .ok_or("resume character disappeared before selection")?;
            let events = &mut world.resource_mut::<crate::SessionUiEvents>().0;
            events.extend([
                xlqy_app::SessionEvent::SelectCharacter(index),
                xlqy_app::SessionEvent::SubmitSelectedCharacter,
            ]);
            scenario.advance(Stage::Game);
        }
    }
    Ok(())
}

fn create(world: &mut World, scenario: &mut Scenario) -> Result<(), String> {
    if world.resource::<crate::SessionFlow>().0.screen != xlqy_app::SessionScreen::CharacterCreate {
        return Ok(());
    }
    if !images_loaded(
        world,
        &[
            "session.character-create.background",
            "session.character-create.panel",
            "session.character-create.hero",
        ],
    ) {
        return Ok(());
    }
    require_node(world, "session.character-create.confirm")?;
    request_capture(world, scenario, "create")?;
    scenario.advance(Stage::CreateCaptured);
    Ok(())
}

fn create_captured(world: &mut World, scenario: &mut Scenario) -> Result<(), String> {
    if !scenario.capture_completed("create") {
        return Ok(());
    }
    world.resource_mut::<crate::SessionUiEvents>().0.extend([
        xlqy_app::SessionEvent::ChooseArchetype(xlqy_app::SourceArchetype::WarriorMale),
        xlqy_app::SessionEvent::EditCharacterName(scenario.config.character.clone()),
        xlqy_app::SessionEvent::SubmitCharacterCreate,
    ]);
    scenario.advance(Stage::Game);
    Ok(())
}
