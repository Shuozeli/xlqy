use super::*;
use crate::{items::ItemCatalogue, skills::SkillCatalogue, world::World};
use std::{collections::HashMap, path::Path};
use xlqy3_shared::models::*;

fn items() -> ItemCatalogue {
    ItemCatalogue::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data"))
        .expect("source item catalogue")
}

#[tokio::test]
async fn stopped_assistant_repairs_then_identifies_through_ordinary_item_authority() {
    // Arrange
    let items = items();
    let mut player = PlayerState {
        name: "维护助手测试".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "测试地图".into(),
            ..Default::default()
        },
        wallet: xlqy3_shared::models::PlayerWallet {
            gold: 1_000_000,
            ..Default::default()
        },
        ..Default::default()
    };
    player.assistant_profile.config.auto_repair = true;
    player.assistant_profile.config.auto_identify = true;
    let mut item = items.new_slot("金鳞刀", 1).expect("equipment fixture");
    item.item_class = 0;
    item.identified = false;
    item.wear_max = 100;
    item.wear = 50;
    player.inventory.bag[7] = Some(item);
    player.inventory.normalize_source_item_order();

    let mut world = World::new(
        HashMap::new(),
        SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    world.data_mut().items = items;
    let world = crate::world::share(world);
    let mut revision = 0;
    let mut bytes = crate::session::Out::new();
    let mut visibility = SessionVisibility::new(
        &player.name,
        &player.location.map,
        player.location.x,
        player.location.y,
        &[],
    );

    // Act: runtime is absent/Idle; source maintenance is independent of Run.
    execute(
        "maintenance-test",
        &mut revision,
        &mut player,
        &world,
        "invalid://native-world-without-storage",
        &mut bytes,
        &mut None,
        &mut visibility,
        600,
    )
    .await
    .unwrap();

    // Assert
    let item = player.inventory.bag[7].as_ref().unwrap();
    assert_eq!(item.wear, item.wear_max);
    assert!(item.identified);
    assert!(player.wallet.gold < 1_000_000);
    let accepted: Vec<ActionKind> = crate::session::outgoing::game_messages(&bytes)
        .into_iter()
        .filter_map(|message| match message {
            S2cMsg::ActionResult {
                kind,
                result: ActionResultKind::Accepted,
                ..
            } if matches!(kind, ActionKind::Repair | ActionKind::Identify) => Some(kind),
            _ => None,
        })
        .collect();
    assert_eq!(accepted, [ActionKind::Repair, ActionKind::Identify]);
    assert!(world
        .lease()
        .await
        .assistant_runtimes
        .get(&player.name)
        .is_none_or(|runtime| runtime.phase == crate::assistant::Phase::Idle));
}

#[tokio::test]
async fn non_due_or_dead_maintenance_emits_no_service_messages() {
    for (counter, dead) in [(599, false), (600, true)] {
        // Arrange
        let mut player = PlayerState {
            name: format!("维护门禁-{counter}-{dead}"),
            location: xlqy3_shared::models::PlayerLocation {
                map: "测试地图".into(),
                ..Default::default()
            },
            actor: xlqy3_shared::models::ActorState {
                dead: dead,
                ..Default::default()
            },
            ..Default::default()
        };
        player.assistant_profile.config.auto_repair = true;
        player.assistant_profile.config.auto_identify = true;
        let world = crate::world::share(World::new(
            HashMap::new(),
            SkillCatalogue::default(),
            crate::passability::PassabilityMap::new(),
            crate::mounts::MountCatalogue::default(),
        ));
        let mut bytes = crate::session::Out::new();
        let mut revision = 0;
        let mut visibility = SessionVisibility::new(
            &player.name,
            &player.location.map,
            player.location.x,
            player.location.y,
            &[],
        );

        // Act
        execute(
            "maintenance-gate-test",
            &mut revision,
            &mut player,
            &world,
            "invalid://native-world-without-storage",
            &mut bytes,
            &mut None,
            &mut visibility,
            counter,
        )
        .await
        .unwrap();

        // Assert
        assert!(bytes.is_empty());
    }
}

/// The equipment the full main-story prologue character wears in chapter 12
/// (月光宝盒), in source equipment-slot order.
const CHAPTER_TWELVE_EQUIPMENT: [&str; 8] = [
    "碧玉笄",
    "藤花项链",
    "花雕戒指",
    "花雕戒指",
    "曙光镯",
    "天音之裙",
    "紫玉连珠靴",
    "青霜剑",
];

fn chapter_twelve_story_character(items: &ItemCatalogue) -> PlayerState {
    let mut player = PlayerState {
        name: "主线仙甲".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "仙霞岭".into(),
            ..Default::default()
        },
        wallet: xlqy3_shared::models::PlayerWallet {
            gold: 99_990,
            ..Default::default()
        },
        ..Default::default()
    };
    // A freshly created character carries the Assistant.cpp GetFromIniFile
    // first-open values, including 自动修理 = 1 (Assistant.cpp:121).
    player.assistant_profile.config = crate::db::source_assistant_config();
    player.inventory.equip = CHAPTER_TWELVE_EQUIPMENT
        .iter()
        .map(|name| Some(items.new_slot(name, 1).expect("chapter-12 equipment")))
        .collect();
    player.inventory.bag[0] = Some(items.new_slot("红升散", 6).expect("chapter-12 medicine"));
    player.inventory.bag[1] = Some(items.new_slot("益元丹", 24).expect("chapter-12 medicine"));
    player
}

fn maintenance_world(items: ItemCatalogue) -> crate::world::SharedWorld {
    let mut world = World::new(
        HashMap::new(),
        SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    world.data_mut().items = items;
    crate::world::share(world)
}

async fn run_maintenance_callbacks(
    player: &mut PlayerState,
    world: &crate::world::SharedWorld,
    callbacks: u64,
) {
    let mut revision = 0;
    let mut bytes = crate::session::Out::new();
    let mut visibility = SessionVisibility::new(
        &player.name,
        &player.location.map,
        player.location.x,
        player.location.y,
        &[],
    );
    for counter in 1..=callbacks {
        execute(
            "chapter-twelve-maintenance",
            &mut revision,
            player,
            world,
            "invalid://native-world-without-storage",
            &mut bytes,
            &mut None,
            &mut visibility,
            counter,
        )
        .await
        .unwrap();
    }
}

#[tokio::test]
async fn chapter_twelve_idle_story_character_without_wear_keeps_every_gold_coin() {
    // Arrange
    let items = items();
    let mut player = chapter_twelve_story_character(&items);
    let world = maintenance_world(items);

    // Act: 685 s of 100 ms source callbacks while the assistant is stopped.
    run_maintenance_callbacks(&mut player, &world, 6_850).await;

    // Assert
    assert!(player.assistant_profile.config.auto_repair);
    assert_eq!(player.wallet.gold, 99_990);
}

#[tokio::test]
async fn chapter_twelve_fight_wear_costs_exactly_the_source_repair_all_price_on_the_next_callback()
{
    // Arrange: a guardian fight wears the weapon through NpcBeAttackBySpc ->
    // SubWeaponWear (GameMain.cpp:13903) and the armour through
    // SpcBeAttackByMpc -> SubEquipWear (GameMain.cpp:13868). The fight ends
    // between two AutoRepairItem callbacks, so the charge lands on the walk.
    let items = items();
    let mut player = chapter_twelve_story_character(&items);
    let source_repair_all_price = |player: &PlayerState| -> u64 {
        player
            .inventory
            .equip
            .iter()
            .flatten()
            .filter(|item| item.wear_max > 0 && item.wear < item.wear_max)
            .map(|item| {
                // RepairAllItem (GameMain.cpp:13149): m_Cost * missing /
                // m_WearMax, plus Cost * m_Class / 2; honor 0 skips
                // PkRepairItemCost.
                let base = i64::from(items.definition(&item.name).unwrap().economy.base_price);
                let mut cost =
                    base * i64::from(item.wear_max - item.wear) / i64::from(item.wear_max);
                cost += cost * i64::from(item.item_class) / 2;
                u64::try_from(cost).unwrap()
            })
            .sum()
    };
    let mut hits = 0;
    while source_repair_all_price(&player) == 0 {
        crate::combat::apply_source_weapon_wear(&mut player, &items, 120);
        crate::combat::apply_source_armour_wear(&mut player, &items, 120, false);
        hits += 1;
        assert!(hits < 100_000, "fight wear never cost a coin");
    }
    let expected = source_repair_all_price(&player);
    let world = maintenance_world(items);

    // Act: the next AutoRepairItem 全部修理 callback (m_Timer % 600 == 0).
    run_maintenance_callbacks(&mut player, &world, 600).await;

    // Assert
    assert_eq!(player.wallet.gold, 99_990 - expected);
    assert!(player
        .inventory
        .equip
        .iter()
        .flatten()
        .all(|item| item.wear == item.wear_max));
}
