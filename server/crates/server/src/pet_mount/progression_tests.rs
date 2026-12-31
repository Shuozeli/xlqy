//! 宠物资质, 坐骑升阶, 坐骑升级 50→90 and the progression declaration.
#![cfg(test)]
use std::path::Path;

use xlqy3_shared::equipment_upgrade::EquipmentUpgradeReject;
use xlqy3_shared::models::{ItemSlot, PlayerState};

use super::progression::{next_step, raise, Line};
use super::{test_items, test_rules_shared, PetMountRules, MOUNT_SLOT, PET_SLOT};
use crate::equipment::EffectiveItemStats;
use crate::equipment_lines::{apply_upgrade, upgrade_plan, EquipmentLineCatalogue, UpgradeContext};
use crate::equipment_progression::classes::ALL_ROLL_BITS;

const DAY: i32 = 20_776;

fn data() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

fn item(name: &str) -> ItemSlot {
    test_items().new_slot(name, 1).expect("catalogue item")
}

fn with_bag(mut player: PlayerState, name: &str, count: u16) -> PlayerState {
    let slot = player
        .inventory
        .bag
        .iter()
        .position(Option::is_none)
        .expect("free slot");
    player.inventory.bag[slot] = Some(test_items().new_slot(name, count).expect("material"));
    player
}

fn pet_owner(aptitude: u8) -> PlayerState {
    let mut player = PlayerState::default();
    let mut pet = item("雪刃虎");
    pet.pet_level = 30;
    pet.pet_life = 100;
    pet.pet_aptitude = aptitude;
    player.inventory.equip[PET_SLOT] = Some(pet);
    player
}

fn mount_owner(name: &str, tier: u8) -> PlayerState {
    let mut player = PlayerState::default();
    let mut mount = item(name);
    mount.mount_tier = tier;
    player.inventory.equip[MOUNT_SLOT] = Some(mount);
    player
}

fn bag_count(player: &PlayerState, name: &str) -> u32 {
    super::bag_count(player, name, DAY)
}

#[test]
fn aptitude_raises_one_level_for_the_declared_shards() {
    // Arrange
    let rules = test_rules_shared();
    let player = with_bag(pet_owner(2), "兽魂石", 10);
    let mut player = player;

    // Act
    let text = raise(&mut player, rules, Line::PetAptitude, DAY).expect("raised");

    // Assert
    let pet = player.inventory.equip[PET_SLOT].as_ref().unwrap();
    assert_eq!(pet.pet_aptitude, 3);
    assert_eq!(bag_count(&player, "兽魂石"), 10 - 3);
    assert!(text.contains("3级") && text.contains("+9%"), "{text}");
    assert_eq!(
        player
            .welfare
            .pending_grants
            .last()
            .map(|grant| grant.source.as_str()),
        Some("pet_aptitude:3")
    );
}

#[test]
fn aptitude_bonus_raises_every_pet_stat_by_its_percentage() {
    // Arrange
    let definition = test_items().definition("雪刃虎").unwrap();
    let base = pet_owner(0).inventory.equip[PET_SLOT].clone().unwrap();
    let mut raised = base.clone();
    raised.pet_aptitude = 10;
    let before = EffectiveItemStats::from_source(
        &base,
        definition,
        Some(crate::pet_mount::test_rules_shared()),
    );

    // Act
    let after = EffectiveItemStats::from_source(
        &raised,
        definition,
        Some(crate::pet_mount::test_rules_shared()),
    );

    // Assert
    assert_eq!(after.life, before.life * 135 / 100);
    assert_eq!(after.attack[0], before.attack[0] * 135 / 100);
    assert_eq!(after.defend[1], before.defend[1] * 135 / 100);
    assert_eq!(after.accuracy, before.accuracy * 135 / 100);
    assert_eq!(
        crate::crafting::source_pet_life_max(
            &raised,
            definition,
            Some(crate::pet_mount::test_rules_shared())
        ),
        crate::crafting::source_pet_life_max(
            &base,
            definition,
            Some(crate::pet_mount::test_rules_shared())
        ) * 135
            / 100
    );
}

#[test]
fn aptitude_without_enough_shards_changes_nothing() {
    // Arrange
    let rules = test_rules_shared();
    let mut player = with_bag(pet_owner(5), "兽魂石", 5);
    let before = player.clone();

    // Act
    let result = raise(&mut player, rules, Line::PetAptitude, DAY);

    // Assert
    assert_eq!(result, Err("兽魂石不足6个".into()));
    assert_eq!(player.inventory.bag, before.inventory.bag);
    assert_eq!(player.inventory.equip, before.inventory.equip);
}

#[test]
fn aptitude_stops_at_level_ten() {
    // Arrange
    let rules = test_rules_shared();
    let player = with_bag(pet_owner(10), "兽魂石", 100);

    // Act
    let next = next_step(&player, rules, Line::PetAptitude);

    // Assert
    assert!(next.is_err());
}

#[test]
fn aptitude_needs_an_equipped_pet() {
    // Arrange
    let rules = test_rules_shared();
    let mut player = with_bag(PlayerState::default(), "兽魂石", 10);

    // Act
    let result = raise(&mut player, rules, Line::PetAptitude, DAY);

    // Assert
    assert_eq!(result, Err("请先装备要提升资质的宠物".into()));
}

#[test]
fn mount_tier_takes_feathers_across_stacks_and_adds_flat_stats_but_no_speed() {
    // Arrange
    let rules = test_rules_shared();
    let player = with_bag(mount_owner("灵风", 0), "坐骑灵羽", 2);
    let mut player = with_bag(player, "坐骑灵羽", 2);
    let definition = test_items().definition("灵风").unwrap();
    let before = EffectiveItemStats::from_source(
        player.inventory.equip[MOUNT_SLOT].as_ref().unwrap(),
        definition,
        Some(crate::pet_mount::test_rules_shared()),
    );

    // Act
    raise(&mut player, rules, Line::MountTier, DAY).expect("tier 1");

    // Assert
    let mount = player.inventory.equip[MOUNT_SLOT].as_ref().unwrap();
    assert_eq!(mount.mount_tier, 1);
    assert_eq!(bag_count(&player, "坐骑灵羽"), 1);
    let after = EffectiveItemStats::from_source(
        mount,
        definition,
        Some(crate::pet_mount::test_rules_shared()),
    );
    let bonus = rules.mount_tier_bonus(1).unwrap();
    assert_eq!(after.attack[0] - before.attack[0], bonus.attack);
    assert_eq!(after.attack[1] - before.attack[1], bonus.attack);
    assert_eq!(after.defend[0] - before.defend[0], bonus.defend);
    assert_eq!(after.dodge - before.dodge, bonus.dodge);
    assert_eq!(
        definition.stats.speed, 5,
        "speed is the item's, never raised"
    );
}

#[test]
fn mount_tier_bonus_reaches_the_character_through_equipment_stats() {
    // Arrange
    let mut plain = mount_owner("灵风", 0);
    let mut raised = mount_owner("灵风", 10);
    crate::equipment::recalculate_player(&mut plain, test_items(), DAY);

    // Act
    crate::equipment::recalculate_player(&mut raised, test_items(), DAY);

    // Assert
    let bonus = test_rules_shared().mount_tier_bonus(10).unwrap();
    assert_eq!(raised.life_max - plain.life_max, bonus.life);
}

#[test]
fn the_tenth_tier_carries_the_visual_effect_flag() {
    // Arrange
    let nine = mount_owner("灵风", 9).inventory.equip[MOUNT_SLOT]
        .clone()
        .unwrap();
    let ten = mount_owner("灵风", 10).inventory.equip[MOUNT_SLOT]
        .clone()
        .unwrap();

    // Act
    let flags = (
        super::mount_has_tier_effect(Some(crate::pet_mount::test_rules_shared()), &nine),
        super::mount_has_tier_effect(Some(crate::pet_mount::test_rules_shared()), &ten),
    );

    // Assert
    assert_eq!(flags, (false, true));
}

#[test]
fn mount_tier_costs_sum_to_the_declared_total() {
    // Arrange
    let rules = test_rules_shared();
    let mut player = with_bag(mount_owner("金华", 0), "坐骑灵羽", 147);

    // Act
    for _ in 0..10 {
        raise(&mut player, rules, Line::MountTier, DAY).expect("tier");
    }

    // Assert
    assert_eq!(
        player.inventory.equip[MOUNT_SLOT]
            .as_ref()
            .unwrap()
            .mount_tier,
        10
    );
    assert_eq!(bag_count(&player, "坐骑灵羽"), 0);
    assert!(raise(&mut player, rules, Line::MountTier, DAY).is_err());
}

struct UpgradeWorld {
    crafting: crate::crafting::CraftingCatalogue,
    lines: EquipmentLineCatalogue,
}

fn upgrade_world() -> &'static UpgradeWorld {
    static WORLD: std::sync::OnceLock<UpgradeWorld> = std::sync::OnceLock::new();
    WORLD.get_or_init(|| {
        let mut lines = EquipmentLineCatalogue::load(&data(), test_items()).expect("lines");
        lines
            .install_mount_lines(test_rules_shared(), test_items())
            .expect("mount lines");
        UpgradeWorld {
            crafting: crate::crafting::CraftingCatalogue::load(&data(), test_items())
                .expect("crafting"),
            lines,
        }
    })
}

fn upgrade_context() -> UpgradeContext<'static> {
    let world = upgrade_world();
    UpgradeContext {
        items: test_items(),
        crafting: &world.crafting,
        lines: &world.lines,
        today: DAY,
    }
}

fn mount_in_craft(name: &str, feathers: u16) -> PlayerState {
    let mut player = PlayerState::default();
    let mut mount = item(name);
    mount.item_class = 3;
    mount.mount_tier = 4;
    player.inventory.craft[0] = Some(mount);
    player.inventory.bag[0] = Some(test_items().new_slot("无瑕升级宝石", 20).unwrap());
    if feathers > 0 {
        player.inventory.bag[1] = Some(test_items().new_slot("坐骑灵羽", feathers).unwrap());
    }
    player.gold = 10_000_000_000;
    player.numen = i32::MAX;
    player
}

#[test]
fn every_profession_mount_line_runs_from_fifty_to_ninety() {
    // Arrange
    let lines = &upgrade_world().lines;

    // Act
    let mounts: Vec<Vec<String>> = [
        "mount/释/通用/main",
        "mount/儒/通用/main",
        "mount/道/通用/main",
    ]
    .iter()
    .map(|id| {
        lines
            .line(id)
            .expect("mount line")
            .members
            .iter()
            .map(|member| format!("{}{}", member.tier, member.name))
            .collect()
    })
    .collect();

    // Assert
    assert_eq!(mounts[0], ["50雷霆", "60灵风", "70锦簇", "80烨火", "90天灵焰"]);
    assert_eq!(mounts[1], ["50乱羽", "60金华", "70青黛", "80风火", "90云晶雀"]);
    assert_eq!(mounts[2], ["50幻象", "60耀仙", "70御天", "80逐仙", "90化神剑"]);
}

#[test]
fn mount_upgrade_charges_feathers_and_the_gem_and_keeps_the_tier() {
    // Arrange
    let mut player = mount_in_craft("灵风", 25);
    let plan = upgrade_plan(upgrade_context(), &player).expect("plan");

    // Act
    let upgraded = apply_upgrade(upgrade_context(), &mut player, &plan).expect("upgrade");

    // Assert
    assert_eq!(plan.material, Some(("坐骑灵羽".into(), 20)));
    assert_eq!(upgraded.name, "锦簇");
    assert_eq!(upgraded.mount_tier, 4);
    assert_eq!(bag_count(&player, "坐骑灵羽"), 5);
    assert_eq!(
        bag_count(&player, "无瑕升级宝石"),
        20 - u32::from(plan.gem_count)
    );
}

#[test]
fn mount_upgrade_steps_cost_ten_twenty_forty_sixty_feathers() {
    // Arrange
    let names = ["雷霆", "灵风", "锦簇", "烨火"];

    // Act
    let counts: Vec<Option<(String, u16)>> = names
        .iter()
        .map(|name| {
            upgrade_plan(upgrade_context(), &mount_in_craft(name, 100))
                .unwrap()
                .material
        })
        .collect();

    // Assert
    assert_eq!(
        counts,
        [10, 20, 40, 60].map(|count| Some(("坐骑灵羽".to_owned(), count)))
    );
}

#[test]
fn mount_upgrade_without_feathers_is_refused_and_previewed() {
    // Arrange
    let player = mount_in_craft("灵风", 7);

    // Act
    let reject = upgrade_plan(upgrade_context(), &player).expect_err("short");
    let preview = crate::equipment_lines::preview(upgrade_context(), &player);

    // Assert
    assert_eq!(reject.kind, EquipmentUpgradeReject::MaterialShort);
    assert_eq!(reject.message, "坐骑灵羽不足20个");
    assert_eq!(
        (
            preview.material.as_str(),
            preview.material_count,
            preview.material_available
        ),
        ("坐骑灵羽", 20, 7)
    );
}

#[test]
fn a_ninety_mount_cannot_upgrade_further() {
    // Arrange
    let player = mount_in_craft("天灵焰", 100);

    // Act
    let reject = upgrade_plan(upgrade_context(), &player).expect_err("top");

    // Assert
    assert_eq!(reject.kind, EquipmentUpgradeReject::NotUpgradable);
}

#[test]
fn artifact_starter_mount_upgrades_from_sixty_to_ninety_preserving_tier_stars_and_refine() {
    // Arrange: class-4 神器 starter mount (like 新手礼包's 灵风) uses 完美升级宝石
    // (5/10/15) plus 坐骑灵羽 (20/40/60) and preserves mount_tier, enchant and refine_lines.
    use xlqy3_shared::equipment_progression::{RefineLine, RefineStat, RefineTier};
    let mut player = PlayerState::default();
    let mut mount = item("灵风");
    mount.item_class = 4;
    mount.quality = 4;
    mount.enchant = 7;
    mount.bound = true;
    mount.mount_tier = 10;
    mount.refine_lines = vec![RefineLine {
        stat: RefineStat::LifePercent,
        tier: RefineTier::Gold,
        value: 12,
    }];
    player.inventory.craft[0] = Some(mount);
    player.inventory.bag[0] = Some(test_items().new_slot("完美升级宝石", 30).unwrap());
    player.inventory.bag[1] = Some(test_items().new_slot("坐骑灵羽", 120).unwrap());
    player.gold = 10_000_000_000;
    player.numen = i32::MAX;

    // Act & Assert: 60 灵风 -> 70 锦簇 -> 80 烨火 -> 90 天灵焰
    for (expected_name, expected_gems, expected_feathers) in [
        ("锦簇", 5_u16, 20_u16),
        ("烨火", 10_u16, 40_u16),
        ("天灵焰", 15_u16, 60_u16),
    ] {
        let plan = upgrade_plan(upgrade_context(), &player).expect("artifact mount plan");
        assert_eq!((plan.gem.as_str(), plan.gem_count), ("完美升级宝石", expected_gems));
        assert_eq!(plan.material, Some(("坐骑灵羽".into(), expected_feathers)));
        let upgraded = apply_upgrade(upgrade_context(), &mut player, &plan).expect("apply");
        assert_eq!(upgraded.name, expected_name);
        assert_eq!(upgraded.item_class, 4);
        assert_eq!(upgraded.quality, 4);
        assert_eq!(upgraded.enchant, 7);
        assert_eq!(upgraded.mount_tier, 10);
        assert_eq!(upgraded.refine_lines.len(), 1);
    }
    assert_eq!(bag_count(&player, "完美升级宝石"), 0);
    assert_eq!(bag_count(&player, "坐骑灵羽"), 0);
}

#[test]
fn the_starter_mount_upgrades_to_ninety_and_keeps_every_attribute() {
    // Arrange
    let mut player = PlayerState::default();
    let mut mount = item("雷霆");
    (mount.item_class, mount.quality, mount.bound) = (2, 4, true);
    mount.appearance_flags = ALL_ROLL_BITS;
    player.inventory.craft[0] = Some(mount);
    player.inventory.bag[0] = Some(test_items().new_slot("精致升级宝石", 34).unwrap());
    player.inventory.bag[1] = Some(test_items().new_slot("坐骑灵羽", 130).unwrap());
    player.gold = 10_000_000_000;
    player.numen = i32::MAX;

    // Act
    let mut names = Vec::new();
    for _ in 0..4 {
        let plan = upgrade_plan(upgrade_context(), &player).expect("plan");
        names.push(apply_upgrade(upgrade_context(), &mut player, &plan).expect("upgrade").name);
    }

    // Assert
    assert_eq!(names, ["灵风", "锦簇", "烨火", "天灵焰"]);
    let mount = player.inventory.craft[0].as_ref().unwrap();
    assert_eq!((mount.item_class, mount.quality, mount.bound), (2, 4, true));
    assert_eq!(mount.appearance_flags, ALL_ROLL_BITS);
    assert_eq!(bag_count(&player, "精致升级宝石"), 0);
    assert_eq!(bag_count(&player, "坐骑灵羽"), 0);
}

#[test]
fn equipment_upgrades_carry_no_extra_material() {
    // Arrange
    let mut player = PlayerState::default();
    let mut weapon = item("霜冥刃");
    weapon.item_class = 3;
    player.inventory.craft[0] = Some(weapon);
    player.inventory.bag[0] = Some(test_items().new_slot("无瑕升级宝石", 20).unwrap());
    player.gold = 10_000_000_000;
    player.numen = i32::MAX;

    // Act
    let plan = upgrade_plan(upgrade_context(), &player).expect("plan");

    // Assert
    assert_eq!(plan.material, None);
}

const MINIMAL: &str = include_str!("../../../../../data/items/pet_mount_progression.json");

#[test]
fn the_production_progression_declaration_validates() {
    // Arrange
    let raw = std::fs::read_to_string(data().join("items/pet_mount_progression.json")).unwrap();

    // Act
    let rules = PetMountRules::parse(&raw, test_items()).expect("valid");

    // Assert
    assert_eq!(
        (
            rules.spring.heal,
            rules.spring.interval_secs,
            rules.spring.max_days
        ),
        (500, 5, 14)
    );
    let exchanges: Vec<(&str, i32)> = rules
        .spring
        .exchanges
        .iter()
        .map(|exchange| (exchange.id.as_str(), exchange.days))
        .collect();
    assert_eq!(exchanges, [("dew", 7), ("single_dew", 1), ("numen", 7), ("knot", 7)]);
    assert_eq!(rules.aptitude_bonus_pct(10), 35);
}

#[test]
fn an_unknown_progression_version_or_field_fails_closed() {
    // Arrange
    let future = MINIMAL.replace("\"schema_version\": 2", "\"schema_version\": 3");
    let previous = MINIMAL.replace("\"schema_version\": 2", "\"schema_version\": 1");
    let extra = MINIMAL.replace(
        "\"schema_version\": 2,",
        "\"schema_version\": 2, \"surprise\": 1,",
    );
    let retired_pool = MINIMAL.replace("\"heal\": 500,", "\"heal\": 500, \"cap\": 5000,");

    // Act
    let results = [
        PetMountRules::parse(&future, test_items()),
        PetMountRules::parse(&previous, test_items()),
        PetMountRules::parse(&extra, test_items()),
        PetMountRules::parse(&retired_pool, test_items()),
    ];

    // Assert
    assert!(results.iter().all(Result::is_err));
}

#[test]
fn out_of_order_or_unknown_progression_values_fail_closed() {
    // Arrange
    let unordered = MINIMAL.replace(
        "{ \"level\": 2, \"count\": 2, \"bonus_pct\": 6 }",
        "{ \"level\": 2, \"count\": 2, \"bonus_pct\": 2 }",
    );
    let unknown_item = MINIMAL.replace("\"name\": \"仙侣结\"", "\"name\": \"不存在的结\"");
    let over_cap = MINIMAL.replace("\"max_days\": 14", "\"max_days\": 5");
    let no_heal = MINIMAL.replace("\"heal\": 500", "\"heal\": 0");

    // Act
    let results = [
        PetMountRules::parse(&unordered, test_items()),
        PetMountRules::parse(&unknown_item, test_items()),
        PetMountRules::parse(&over_cap, test_items()),
        PetMountRules::parse(&no_heal, test_items()),
    ];

    // Assert
    assert!(results.iter().all(Result::is_err), "{results:?}");
}

#[test]
fn new_materials_are_declared_remake_items() {
    // Arrange
    let names = ["灵泉露", "兽魂石", "坐骑灵羽"];

    // Act
    let ids: Vec<String> = names
        .iter()
        .map(|name| test_items().definition(name).expect("declared").id.clone())
        .collect();

    // Assert
    assert_eq!(
        ids,
        names.map(|name| format!("{}{name}", crate::item_extensions::ID_PREFIX))
    );
    assert!(names.iter().all(|name| test_items()
        .definition(name)
        .unwrap()
        .behavior
        .stack
        .enabled));
}
