#![cfg(feature = "test-world-harness")]

//! Source NM_SPC_CHANGE / NM_MAP_MPC carry m_ClothClass and m_WeaponClass
//! (GameServer GameMain.cpp:7984-8027) to every observer, so a nearby player
//! sees another player's 衣服特效 / 武器特效.

mod support;

use anyhow::Result;
use support::{ProductionServer, TestWorldCredentials};
use xlqy3_shared::models::{C2sMsg, NpcView, S2cMsg};

const WORLD: &str = include_str!("../../test-world/tests/fixtures/equipment-effects.world.json");
const DIVINE_ID: &str = "entity/player/神兵者";

fn divine_view(message: &S2cMsg) -> Option<&NpcView> {
    match message {
        S2cMsg::NpcSpawned { npc } | S2cMsg::NpcChanged { npc } if npc.id == DIVINE_ID => Some(npc),
        S2cMsg::NpcVisibility { npcs, .. } => npcs.iter().find(|npc| npc.id == DIVINE_ID),
        _ => None,
    }
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_observer_sees_divine_weapon_and_treasure_clothes_classes() -> Result<()> {
    // Arrange
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let mut observer = server.login("observer").await?;

    // Act
    let _divine = server.login("divine").await?;
    let seen = observer
        .receive_until(|message| divine_view(message).is_some())
        .await?;

    // Assert
    let view = divine_view(&seen).expect("matched divine view");
    anyhow::ensure!(
        (view.cloth_class, view.weapon_class) == (2, 4),
        "observer saw classes {:?}",
        (view.cloth_class, view.weapon_class)
    );
    anyhow::ensure!(
        view.weapon_appearance != 0,
        "the divine weapon must be visible"
    );
    server.shutdown().await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_unequipping_the_divine_weapon_clears_its_glow_for_observers() -> Result<()> {
    // Arrange
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let mut observer = server.login("observer").await?;
    let mut divine = server.login("divine").await?;
    observer
        .receive_until(|message| divine_view(message).is_some_and(|view| view.weapon_class == 4))
        .await?;

    // Act
    divine.send(C2sMsg::Unequip { equip_slot: 7 }).await?;
    let changed = observer
        .receive_until(|message| divine_view(message).is_some_and(|view| view.weapon_class == 0))
        .await?;

    // Assert
    let view = divine_view(&changed).expect("matched divine view");
    anyhow::ensure!(view.weapon_appearance == 0, "the weapon layer must be gone");
    anyhow::ensure!(view.cloth_class == 2, "the clothes aura must remain");
    server.shutdown().await
}
