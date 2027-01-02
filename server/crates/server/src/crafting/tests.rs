#![cfg(test)]

use super::*;
use rand::{rngs::StdRng, SeedableRng};

fn data_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

fn catalogues() -> (ItemCatalogue, CraftingCatalogue) {
    let items = ItemCatalogue::load(&data_dir()).expect("source items");
    let crafting = CraftingCatalogue::load(&data_dir(), &items).expect("source crafting");
    (items, crafting)
}

fn learned_player(skill: &str, level: u8) -> PlayerState {
    let mut player = PlayerState::default();
    player.level = 120;
    player.gold = 1_000_000;
    player.numen = 1_000_000;
    player.skills.push(SkillEntry {
        skill_id: String::new(),
        name: skill.to_string(),
        level,
        exp: 0,
        cooldown_ticks: 0,
    });
    player
}

fn put_material(
    player: &mut PlayerState,
    items: &ItemCatalogue,
    index: usize,
    name: &str,
    quantity: u16,
    class: i32,
    quality: i32,
) {
    let mut item = items.new_slot(name, quantity).expect("source material");
    item.item_class = class;
    item.quality = quality;
    player.inventory.craft[index] = Some(item);
}

#[test]
fn manual_decomposition_uses_the_same_three_material_qualities() {
    let (items, crafting) = catalogues();
    let mut player = learned_player("", 0);
    put_material(&mut player, &items, 0, "金鳞刀", 1, 0, 1);
    let outcome = decompose(
        CraftOperation::Decompose,
        &mut player,
        &crafting,
        &items,
        &mut StdRng::seed_from_u64(7),
    );
    assert!(outcome.ok);
    let output = player.inventory.craft.iter().flatten().next().unwrap();
    assert_eq!((output.kind, output.item_class, output.quality), (10, 0, 2));
}

#[test]
fn decomposition_with_an_empty_duplicated_row_still_rolls_the_named_rows() {
    // Arrange: 分解.txt 青龙刀 (line 523) writes 材料2 twice, leaving row 3
    // empty; Decompose still rolls 铅矿石 15% then 牛筋 40%.
    let (items, crafting) = catalogues();

    // Act
    let outputs = (0..200_u64)
        .map(|seed| {
            let mut player = learned_player("", 0);
            put_material(&mut player, &items, 0, "青龙刀", 1, 0, 0);
            let outcome = decompose(
                CraftOperation::Decompose,
                &mut player,
                &crafting,
                &items,
                &mut StdRng::seed_from_u64(seed),
            );
            (outcome.ok, outcome.output)
        })
        .collect::<Vec<_>>();

    // Assert
    assert!(outputs.iter().all(|(ok, _)| *ok));
    assert!(outputs.iter().any(|(_, output)| output == "铅矿石"));
    assert!(outputs.iter().any(|(_, output)| output == "牛筋"));
}

#[test]
fn selected_catalogue_loads_all_source_families() {
    let (_, crafting) = catalogues();
    assert_eq!(crafting.recipes.len(), 375);
    assert_eq!(crafting.decomposition.len(), 210);
    assert_eq!(crafting.enchantments.len(), 19);
    assert_eq!(crafting.life_skills.len(), 13);
    assert_eq!(
        crafting
            .equipment_enhancement
            .as_ref()
            .expect("source equipment enhancement")
            .rules_by_star
            .len(),
        usize::from(SOURCE_EQUIPMENT_ENHANCEMENT_STAR_CAP)
    );
    assert_eq!(crafting.len(), 626);
    let recipes = crafting.recipe_definitions();
    assert_eq!(recipes.len(), SOURCE_RECIPE_COUNT);
    assert!(recipes.windows(2).all(|pair| {
        (pair[0].action, pair[0].recipe.as_str()) <= (pair[1].action, pair[1].recipe.as_str())
    }));
    assert!(recipes.iter().all(|recipe| !recipe.operation.is_empty()
        && !recipe.recipe.is_empty()
        && !recipe.output_item_name.is_empty()));
}

#[test]
fn pet_revival_and_taming_use_the_exact_windows_cost_edges() {
    let (items, crafting) = catalogues();
    let pet_name = items
        .definitions()
        .find(|definition| definition.kind.source_id == 8)
        .expect("source pet")
        .name
        .clone();
    let mut pet = items.new_slot(&pet_name, 1).expect("pet item");
    pet.pet_level = 3;
    pet.quality = 2;
    pet.item_class = 1;
    pet.pet_life = 0;
    pet.pet_faith = 50;

    // Selected `CombRelive`: level * (2 + quality + class * 5).
    let exact_revival_cost = 3 * (2 + 2 + 5);
    let mut player = PlayerState {
        gold: exact_revival_cost,
        ..PlayerState::default()
    };
    player.inventory.craft[0] = Some(pet);
    let mut rng = StdRng::seed_from_u64(1);
    let revived = execute(
        CraftOperation::RevivePet as u8,
        "",
        &mut player,
        &crafting,
        &items,
        20_000,
        &mut rng,
    );
    assert_eq!(revived.quantity, 1);
    assert_eq!(player.gold, 0);
    assert!(player.inventory.craft[0]
        .as_ref()
        .is_some_and(|pet| pet.pet_life
            == source_pet_life_max(
                pet,
                items.definition(&pet.name).expect("validated pet"),
                Some(crate::pet_mount::test_rules_shared())
            )));

    // Selected `TamePet`: faith 50 and 51 both cost 100; the next point
    // costs 200. Each completed service invocation advances one point.
    player.gold = 400;
    for (expected_faith, expected_gold) in [(51, 300), (52, 200), (53, 0)] {
        let tamed = execute(
            CraftOperation::TamePet as u8,
            "",
            &mut player,
            &crafting,
            &items,
            20_000,
            &mut rng,
        );
        assert_eq!(tamed.quantity, 1);
        assert_eq!(
            player.inventory.craft[0]
                .as_ref()
                .expect("retained pet")
                .pet_faith,
            expected_faith,
        );
        assert_eq!(player.gold, expected_gold);
    }
}

fn enhancement_player(
    items: &ItemCatalogue,
    item_name: &str,
    item_class: i32,
    star: u8,
) -> PlayerState {
    let mut player = PlayerState {
        name: "强化测试者".into(),
        gold: 1_000_000,
        numen: 1_000_000,
        ..PlayerState::default()
    };
    let mut equipment = items.new_slot(item_name, 1).expect("enhancement item");
    equipment.item_class = item_class;
    equipment.enchant = star;
    player.inventory.craft[0] = Some(equipment);
    player
}

fn put_carry(
    player: &mut PlayerState,
    items: &ItemCatalogue,
    index: usize,
    name: &str,
    quantity: u16,
) {
    player.inventory.bag[index] = Some(items.new_slot(name, quantity).expect("carry item"));
}

#[test]
fn source_equipment_enhancement_rejects_in_windows_order_without_mutation() {
    let (items, crafting) = catalogues();
    let mut rng = StdRng::seed_from_u64(1);

    let cases = [
        (
            "暗龙冠",
            4,
            16,
            true,
            1_000_000,
            1_000_000,
            "装备强化次数已经达到上限",
        ),
        (
            "金鳞刀",
            1,
            0,
            true,
            1_000_000,
            1_000_000,
            "零级装备和凡器装备不能强化",
        ),
        (
            "暗龙冠",
            0,
            0,
            true,
            1_000_000,
            1_000_000,
            "零级装备和凡器装备不能强化",
        ),
        (
            "暗龙冠",
            1,
            3,
            true,
            1_000_000,
            1_000_000,
            "装备强化次数已经达到上限",
        ),
        (
            "暗龙冠",
            1,
            0,
            false,
            1_000_000,
            1_000_000,
            "强化宝石数量不足",
        ),
        ("暗龙冠", 1, 0, true, 59, 1_000_000, "强化所需金钱不足"),
        ("暗龙冠", 1, 0, true, 60, 1, "强化所需元神不足"),
    ];

    for (name, class, star, has_gem, gold, numen, message) in cases {
        let mut player = enhancement_player(&items, name, class, star);
        player.gold = gold;
        player.numen = numen;
        if has_gem {
            put_carry(&mut player, &items, 0, "强化宝石", 100);
        }
        put_carry(&mut player, &items, 1, "强化幸运符", 1);
        put_carry(&mut player, &items, 2, "强化灵符", 1);
        let checkpoint = player.clone();

        let outcome = crafting
            .enhance_source_equipment(&mut player, &items, 20_000, &mut rng)
            .expect("source rejection");

        assert!(!outcome.changed, "{name}/{class}/{star}");
        assert_eq!(outcome.success, None);
        assert_eq!(outcome.messages, [message]);
        assert_eq!(
            serde_json::to_value(&player).expect("serialize rejected player"),
            serde_json::to_value(&checkpoint).expect("serialize rejection checkpoint"),
            "{name}/{class}/{star}"
        );
    }
}

#[test]
fn enhancement_refuses_a_gem_whatever_its_class() {
    // Arrange
    let (items, crafting) = catalogues();
    let mut player = enhancement_player(&items, "生命宝石", 1, 0);
    put_carry(&mut player, &items, 0, "强化宝石", 100);
    let mut rng = StdRng::seed_from_u64(1);

    // Act
    let outcome = crafting
        .enhance_source_equipment(&mut player, &items, 20_000, &mut rng)
        .unwrap();

    // Assert
    assert!(!outcome.changed);
    assert_eq!(outcome.messages, ["当前物品无法强化"]);
    assert_eq!(player.inventory.bag[0].as_ref().unwrap().quantity, 100);
    assert_eq!((player.gold, player.numen), (1_000_000, 1_000_000));
}

#[test]
fn source_equipment_enhancement_success_consumes_costs_and_luck_charm() {
    let (items, crafting) = catalogues();
    let mut player = enhancement_player(&items, "暗龙冠", 1, 0);
    player.gold = 1_000;
    player.numen = 100;
    put_carry(&mut player, &items, 0, "强化宝石", 1);
    put_carry(&mut player, &items, 1, "强化幸运符", 1);
    put_carry(&mut player, &items, 2, "强化灵符", 1);
    let mut rng = StdRng::seed_from_u64(2);

    let outcome = crafting
        .enhance_source_equipment(&mut player, &items, 20_000, &mut rng)
        .expect("source enhancement success");

    assert!(outcome.changed);
    assert_eq!(outcome.success, Some(true));
    assert_eq!((outcome.star_before, outcome.star_after), (0, 1));
    assert_eq!((outcome.gold_spent, outcome.numen_spent), (60, 2));
    assert_eq!(outcome.gem_quantity, 1);
    assert!(outcome.luck_charm_consumed);
    assert!(!outcome.protection_charm_consumed);
    assert_eq!(outcome.messages, ["恭喜你，强化成功！"]);
    assert_eq!(
        outcome.audit_detail.as_deref(),
        Some("强化成功，物品=暗龙冠,次数=1")
    );
    assert_eq!((player.gold, player.numen), (940, 98));
    assert_eq!(player.inventory.craft[0].as_ref().unwrap().enchant, 1);
    assert!(player.inventory.bag[0].is_none());
    assert!(player.inventory.bag[1].is_none());
    assert_eq!(player.inventory.bag[2].as_ref().unwrap().name, "强化灵符");
}

fn enhancement_pet_player(
    items: &ItemCatalogue,
    item_class: i32,
    star: u8,
    pet_level: u8,
    pet_faith: i32,
) -> PlayerState {
    let mut player = enhancement_player(items, "雪刃虎", item_class, star);
    let pet = player.inventory.craft[0].as_mut().expect("enhancement pet");
    pet.pet_level = pet_level;
    pet.pet_faith = pet_faith;
    player
}

#[test]
fn source_pet_enhancement_charges_faith_adjusted_pet_level() {
    // Arrange: catalogue level 0, pet level 80, faith 220 -> m_Level 10.
    let (items, crafting) = catalogues();
    assert_eq!(
        items.definition("雪刃虎").expect("pet").requirements.level,
        0
    );
    let mut player = enhancement_pet_player(&items, 4, 0, 80, 220);
    player.gold = 10_000;
    player.numen = 1_000;
    put_carry(&mut player, &items, 0, "强化宝石", 1);
    put_carry(&mut player, &items, 1, "强化幸运符", 1);
    let mut rng = StdRng::seed_from_u64(0);

    // Act: star 0 succeeds at 90% + 10% luck charm = 100%.
    let outcome = crafting
        .enhance_source_equipment(&mut player, &items, 20_000, &mut rng)
        .expect("source pet enhancement");

    // Assert: 强化金钱 30 × 10 × 4, 强化元神 1 × 10 × 4.
    assert_eq!(outcome.success, Some(true));
    assert_eq!((outcome.star_before, outcome.star_after), (0, 1));
    assert_eq!((outcome.gold_spent, outcome.numen_spent), (1_200, 40));
    assert_eq!((player.gold, player.numen), (8_800, 960));
    assert_eq!(player.inventory.craft[0].as_ref().unwrap().enchant, 1);
    assert!(player.inventory.bag[0].is_none());
}

#[test]
fn source_pet_enhancement_uses_pet_level_when_faith_is_at_most_150() {
    // Arrange: faith 150 leaves m_Level at the pet level (30).
    let (items, crafting) = catalogues();
    let mut player = enhancement_pet_player(&items, 4, 10, 30, 150);
    player.gold = 1_000_000;
    player.numen = 1_000_000;
    put_carry(&mut player, &items, 0, "强化宝石", 15);
    let mut rng = StdRng::seed_from_u64(0);

    // Act
    let outcome = crafting
        .enhance_source_equipment(&mut player, &items, 20_000, &mut rng)
        .expect("source pet enhancement attempt");

    // Assert: star 10 costs 2 gems, 240 × 30 × 4 gold, 8 × 30 × 4 numen.
    assert!(outcome.changed);
    assert_eq!(outcome.gem_quantity, 2);
    assert_eq!((outcome.gold_spent, outcome.numen_spent), (28_800, 960));
}

#[test]
fn source_pet_enhancement_rejects_common_pets_and_the_sixteen_star_cap() {
    // Arrange: a class-0 (凡兽) pet and a 16-star class-4 pet.
    let (items, crafting) = catalogues();
    let cases = [
        (0, 0, "零级装备和凡器装备不能强化"),
        (4, 16, "装备强化次数已经达到上限"),
    ];

    for (class, star, message) in cases {
        let mut player = enhancement_pet_player(&items, class, star, 80, 220);
        put_carry(&mut player, &items, 0, "强化宝石", 100);
        let checkpoint = player.clone();

        // Act
        let outcome = crafting
            .enhance_source_equipment(
                &mut player,
                &items,
                20_000,
                &mut StdRng::seed_from_u64(0),
            )
            .expect("source pet rejection");

        // Assert
        assert!(!outcome.changed, "{class}/{star}");
        assert_eq!(outcome.messages, [message]);
        assert_eq!(
            serde_json::to_value(&player).expect("serialize rejected player"),
            serde_json::to_value(&checkpoint).expect("serialize rejection checkpoint"),
        );
    }
}

#[test]
fn full_enhancement_pity_turns_a_failed_roll_into_a_success() {
    // Arrange: a roll that fails a 70% star, with the pity points full.
    let (items, crafting) = catalogues();
    let mut player = enhancement_player(&items, "暗龙冠", 4, 3);
    player.gold = 10_000;
    player.numen = 1_000;
    player.equipment_progress.enhance_pity_points =
        crate::equipment_progression::enhance_pity::THRESHOLD;
    put_carry(&mut player, &items, 0, "强化宝石", 4);
    let seed = (0_u64..10_000)
        .find(|seed| StdRng::seed_from_u64(*seed).gen_range(1..=100) > 70)
        .expect("deterministic failure seed");

    // Act
    let outcome = crafting
        .enhance_source_equipment(
            &mut player,
            &items,
            20_000,
            &mut StdRng::seed_from_u64(seed),
        )
        .expect("guaranteed enhancement");

    // Assert
    assert_eq!(outcome.success, Some(true));
    assert_eq!((outcome.star_before, outcome.star_after), (3, 4));
    assert_eq!(
        outcome.messages,
        ["强化保底生效，本次强化必定成功", "恭喜你，强化成功！"]
    );
    assert_eq!(player.equipment_progress.enhance_pity_points, 0);
}

#[test]
fn star_guard_keeps_the_star_of_a_failed_enhancement_before_the_charm() {
    // Arrange
    let (items, crafting) = catalogues();
    let mut player = enhancement_player(&items, "暗龙冠", 4, 3);
    player.gold = 10_000;
    player.numen = 1_000;
    put_carry(&mut player, &items, 0, "强化宝石", 4);
    put_carry(&mut player, &items, 1, "强化灵符", 1);
    put_carry(&mut player, &items, 2, STAR_GUARD_ITEM, 2);
    let seed = (0_u64..10_000)
        .find(|seed| {
            let mut rng = StdRng::seed_from_u64(*seed);
            rng.gen_range(1..=100) > 70
        })
        .expect("deterministic failure seed");

    // Act
    let outcome = crafting
        .enhance_source_equipment(
            &mut player,
            &items,
            20_000,
            &mut StdRng::seed_from_u64(seed),
        )
        .expect("guarded enhancement failure");

    // Assert
    assert_eq!(outcome.success, Some(false));
    assert_eq!((outcome.star_before, outcome.star_after), (3, 3));
    assert!(outcome.star_guard_consumed);
    assert!(!outcome.protection_charm_consumed);
    assert_eq!(outcome.messages[1], "使用1个『强化保护』，本次强化不掉星。");
    let carried = |name: &str| -> u16 {
        player
            .inventory
            .bag
            .iter()
            .flatten()
            .filter(|slot| slot.name == name)
            .map(|slot| slot.quantity)
            .sum()
    };
    assert_eq!(carried(STAR_GUARD_ITEM), 1);
    assert_eq!(carried("强化灵符"), 1);
    assert_eq!(
        outcome.audit_detail.as_deref(),
        Some("强化失败，物品=暗龙冠,次数=3")
    );
}

#[test]
fn source_equipment_enhancement_failure_logs_before_protection_recovery() {
    let (items, crafting) = catalogues();
    let mut player = enhancement_player(&items, "暗龙冠", 4, 3);
    player.gold = 10_000;
    player.numen = 1_000;
    put_carry(&mut player, &items, 0, "强化宝石", 1);
    put_carry(&mut player, &items, 1, "强化灵符", 1);
    let seed = (0_u64..10_000)
        .find(|seed| {
            let mut rng = StdRng::seed_from_u64(*seed);
            rng.gen_range(1..=100) > 70
        })
        .expect("deterministic failure seed");
    let mut rng = StdRng::seed_from_u64(seed);

    let outcome = crafting
        .enhance_source_equipment(&mut player, &items, 20_000, &mut rng)
        .expect("source enhancement failure");

    assert_eq!(outcome.success, Some(false));
    assert_eq!((outcome.star_before, outcome.star_after), (3, 1));
    assert_eq!((outcome.gold_spent, outcome.numen_spent), (960, 32));
    assert!(!outcome.luck_charm_consumed);
    assert!(outcome.protection_charm_consumed);
    assert_eq!(
        outcome.messages,
        [
            "对不起，强化失败！",
            "使用1张『强化灵符』，失败损失减少1步。",
            "强化保底：70/200（满了下一次强化必定成功）",
        ]
    );
    assert_eq!(player.equipment_progress.enhance_pity_points, 70);
    assert_eq!(
        outcome.audit_detail.as_deref(),
        Some("强化失败，物品=暗龙冠,次数=0")
    );
    assert_eq!((player.gold, player.numen), (9_040, 968));
    assert_eq!(player.inventory.craft[0].as_ref().unwrap().enchant, 1);
    assert!(player.inventory.bag[0].is_none());
    assert!(player.inventory.bag[1].is_none());
}

/// First seed whose single `GmRandom(1, 100)` roll satisfies `accept`.
fn enhancement_seed(accept: impl Fn(i32) -> bool) -> u64 {
    (0_u64..10_000)
        .find(|seed| accept(StdRng::seed_from_u64(*seed).gen_range(1..=100)))
        .expect("deterministic enhancement seed")
}

fn artifact_at_star(items: &ItemCatalogue, star: u8) -> PlayerState {
    let mut player = enhancement_player(items, "暗龙冠", 4, star);
    player.gold = 1_000_000_000;
    player.numen = 1_000_000_000;
    put_carry(&mut player, items, 0, "强化宝石", 100);
    player
}

#[test]
fn source_equipment_enhancement_luck_charm_adds_ten_percent() {
    // Arrange: star 15 succeeds on roll <= 40, or <= 50 with 强化幸运符.
    let (items, crafting) = catalogues();
    let seed = enhancement_seed(|roll| (41..=50).contains(&roll));
    let mut lucky = artifact_at_star(&items, 15);
    put_carry(&mut lucky, &items, 1, "强化幸运符", 1);
    let mut plain = artifact_at_star(&items, 15);

    // Act
    let with_charm = crafting
        .enhance_source_equipment(&mut lucky, &items, 20_000, &mut StdRng::seed_from_u64(seed))
        .expect("lucky enhancement");
    let without_charm = crafting
        .enhance_source_equipment(&mut plain, &items, 20_000, &mut StdRng::seed_from_u64(seed))
        .expect("plain enhancement");

    // Assert
    assert_eq!(with_charm.success, Some(true));
    assert_eq!(with_charm.star_after, 16);
    assert!(with_charm.luck_charm_consumed);
    assert_eq!(with_charm.gem_quantity, 7);
    assert_eq!(lucky.inventory.bag[0].as_ref().unwrap().quantity, 93);
    assert_eq!(without_charm.success, Some(false));
    assert_eq!(without_charm.star_after, 14, "star 15 loses one");
}

/// The gems of a 15-star artifact in stacks of `gems`: units, 认主 and
/// last day.
fn artifact_with_gems(items: &ItemCatalogue, gems: &[(u16, bool, i32)]) -> PlayerState {
    let mut player = artifact_at_star(items, 15);
    for (index, (quantity, bound, expires_at_day)) in gems.iter().enumerate() {
        put_carry(&mut player, items, index, "强化宝石", *quantity);
        let gem = player.inventory.bag[index].as_mut().unwrap();
        gem.bound = *bound;
        gem.expires_at_day = *expires_at_day;
    }
    player.inventory.normalize_source_item_order();
    player
}

#[test]
fn an_enhancement_takes_its_gems_from_all_stacks() {
    // Arrange
    let (items, crafting) = catalogues();
    let gems = [
        (4, false, 0),
        (3, true, 0),
        (2, false, 30_000),
        (1, false, 19_999),
    ];
    let mut player = artifact_with_gems(&items, &gems);

    // Act
    let outcome = crafting
        .enhance_source_equipment(&mut player, &items, 20_000, &mut StdRng::seed_from_u64(0))
        .expect("enhancement");

    // Assert
    assert!(outcome.changed);
    assert_eq!(outcome.gem_quantity, 7);
    let left: Vec<_> = player.inventory.bag.iter().flatten().collect();
    let left: Vec<_> = left.iter().map(|gem| (gem.quantity, gem.bound)).collect();
    assert_eq!(left, [(2, false), (1, false)], "the last one is expired");
}

#[test]
fn too_few_gems_in_all_stacks_are_refused_and_stay() {
    // Arrange
    let (items, crafting) = catalogues();
    let gems = [(4, false, 0), (2, true, 0), (1, false, 19_999)];
    let mut player = artifact_with_gems(&items, &gems);
    let before = serde_json::to_value(&player).unwrap();

    // Act
    let outcome = crafting
        .enhance_source_equipment(&mut player, &items, 20_000, &mut StdRng::seed_from_u64(0))
        .expect("refusal");

    // Assert
    assert!(!outcome.changed);
    assert_eq!(outcome.messages, ["强化宝石数量不足"]);
    assert_eq!(serde_json::to_value(&player).unwrap(), before);
}

#[test]
fn source_equipment_enhancement_stops_at_the_global_star_cap() {
    // Arrange: class four allows 20 in 强化次数, but EnhanceSpcItem caps at 16.
    let (items, crafting) = catalogues();
    let mut player = artifact_at_star(&items, 16);
    let checkpoint = player.clone();

    // Act
    let outcome = crafting
        .enhance_source_equipment(&mut player, &items, 20_000, &mut StdRng::seed_from_u64(0))
        .expect("capped enhancement");

    // Assert
    assert!(!outcome.changed);
    assert_eq!(outcome.messages, ["装备强化次数已经达到上限"]);
    assert_eq!(
        serde_json::to_value(&player).expect("serialize capped player"),
        serde_json::to_value(&checkpoint).expect("serialize cap checkpoint"),
    );
}

#[test]
fn source_equipment_enhancement_star_zero_failure_keeps_the_charm_and_the_star() {
    // Arrange: 失败倒退 0=0. The Windows host incremented after any
    // failure that found 强化灵符 (a failed +0 became +1); the remake
    // uses the charm only when the failure loses a star.
    let (items, crafting) = catalogues();
    let seed = enhancement_seed(|roll| roll > 90);
    let mut player = artifact_at_star(&items, 0);
    put_carry(&mut player, &items, 1, "强化灵符", 1);

    // Act
    let outcome = crafting
        .enhance_source_equipment(
            &mut player,
            &items,
            20_000,
            &mut StdRng::seed_from_u64(seed),
        )
        .expect("star-zero failure");

    // Assert
    assert_eq!(outcome.success, Some(false));
    assert!(!outcome.protection_charm_consumed);
    assert_eq!((outcome.star_before, outcome.star_after), (0, 0));
    assert_eq!(player.inventory.craft[0].as_ref().unwrap().enchant, 0);
    assert_eq!(player.inventory.bag[1].as_ref().unwrap().name, "强化灵符");
}

#[test]
fn upgrade_and_enhancement_gems_combine_ten_to_one() {
    // Arrange: 合成.txt:538-566.
    let (items, crafting) = catalogues();
    let chain = [
        ("破碎升级宝石", "普通升级宝石"),
        ("普通升级宝石", "精致升级宝石"),
        ("精致升级宝石", "无瑕升级宝石"),
        ("无瑕升级宝石", "完美升级宝石"),
        ("强化宝石碎片", "强化宝石"),
    ];
    for (input, output) in chain {
        let mut player = PlayerState::default();
        player.inventory.craft[0] = Some(items.new_slot(input, 12).expect("gem input"));

        // Act
        let outcome = execute(
            CraftOperation::Combine as u8,
            output,
            &mut player,
            &crafting,
            &items,
            20_000,
            &mut StdRng::seed_from_u64(0),
        );

        // Assert
        assert!(outcome.ok, "{input} -> {output}: {}", outcome.reason);
        assert_eq!(outcome.consumed, [format!("{input}×10")]);
        assert_eq!(player.inventory.craft[0].as_ref().unwrap().quantity, 2);
        let made = player.inventory.craft[1].as_ref().expect("combined gem");
        assert_eq!((made.name.as_str(), made.quantity), (output, 1));
    }
}

#[test]
fn upgrade_gem_combine_rejects_nine_without_consuming() {
    // Arrange
    let (items, crafting) = catalogues();
    let mut player = PlayerState::default();
    player.inventory.craft[0] = Some(items.new_slot("无瑕升级宝石", 9).expect("gem input"));

    // Act
    let outcome = execute(
        CraftOperation::Combine as u8,
        "完美升级宝石",
        &mut player,
        &crafting,
        &items,
        20_000,
        &mut StdRng::seed_from_u64(0),
    );

    // Assert
    assert!(!outcome.ok);
    assert_eq!(outcome.reason, "missing-item:无瑕升级宝石");
    assert_eq!(player.inventory.craft[0].as_ref().unwrap().quantity, 9);
    assert!(player.inventory.craft[1].is_none());
}

#[test]
fn equipment_recipe_uses_craft_container_quality_and_progress() {
    let (items, crafting) = catalogues();
    let recipe = crafting.recipe(4, "金鳞刀").expect("weapon recipe").clone();
    let mut player = learned_player("造武器", 0);
    for (index, ingredient) in recipe.ingredients.iter().enumerate() {
        put_material(
            &mut player,
            &items,
            index,
            &ingredient.item.item_name,
            ingredient.quantity,
            if index == 0 { 1 } else { 0 },
            if index == 0 { 2 } else { 0 },
        );
    }
    let mut rng = StdRng::seed_from_u64(4);
    let outcome = execute(
        4,
        "金鳞刀",
        &mut player,
        &crafting,
        &items,
        20_000,
        &mut rng,
    );
    assert!(outcome.ok, "{}", outcome.reason);
    let output = player
        .inventory
        .craft
        .iter()
        .flatten()
        .find(|item| item.name == "金鳞刀")
        .expect("crafted weapon");
    assert!(output.appearance_flags != 0);
    assert!(output.wear_max > 0 && output.wear == output.wear_max);
    assert_eq!(player.skills[0].exp, 2);
}

#[test]
fn medicine_uses_cursor_then_reports_floor_output() {
    let (items, crafting) = catalogues();
    let recipe = crafting
        .recipe(7, "止血散")
        .expect("medicine recipe")
        .clone();
    let mut player = learned_player("制药", 0);
    put_material(
        &mut player,
        &items,
        0,
        &recipe.ingredients[0].item.item_name,
        recipe.ingredients[0].quantity * 2,
        0,
        0,
    );
    let mut rng = StdRng::seed_from_u64(7);
    let first = execute(
        7,
        "止血散",
        &mut player,
        &crafting,
        &items,
        20_000,
        &mut rng,
    );
    assert!(first.ok);
    assert_eq!(player.inventory.cursor.as_ref().unwrap().name, "止血散");
    let second = execute(
        7,
        "止血散",
        &mut player,
        &crafting,
        &items,
        20_000,
        &mut rng,
    );
    assert!(second.ok);
    assert_eq!(second.floor_output.as_ref().unwrap().name, "止血散");
    assert_eq!(player.skills[0].exp, 2);
    assert_eq!(
        player.inventory.source_item_receipts.len(),
        1,
        "floor output is not a client item receipt"
    );
    assert_eq!(player.inventory.source_item_receipts[0].name, "止血散");
    assert_eq!(player.inventory.source_item_receipts[0].quantity, 1);
}

#[test]
fn epuration_preserves_source_quotient_remainder_and_binding() {
    let (items, crafting) = catalogues();
    let mut player = learned_player("", 0);
    put_material(&mut player, &items, 0, "孔雀石", 32, 2, 0);
    let item = player.inventory.craft[0].as_mut().unwrap();
    item.bound = true;
    item.expires_at_day = 22_222;
    let mut rng = StdRng::seed_from_u64(11);
    let outcome = execute(11, "", &mut player, &crafting, &items, 20_000, &mut rng);
    assert!(outcome.ok);
    let outputs: Vec<_> = player.inventory.craft.iter().flatten().collect();
    assert_eq!(outputs.len(), 2);
    assert_eq!((outputs[0].quantity, outputs[0].quality), (2, 2));
    assert_eq!(outcome.consumed, ["孔雀石×30"]);
    assert_eq!((outputs[1].quantity, outputs[1].quality), (2, 0));
    assert!(outputs
        .iter()
        .all(|item| item.bound && item.expires_at_day == 22_222));
}

#[test]
fn material_epuration_preserves_step_costs_legacy_stacks_and_gem_rules() {
    let (items, crafting) = catalogues();
    let mut rng = StdRng::seed_from_u64(11);
    for (name, quality, required, target) in [
        ("孔雀石", 0, 15, 2),
        ("孔雀石", 1, 5, 2),
        ("孔雀石", 2, 72, 4),
        ("孔雀石", 3, 9, 4),
        ("生命宝石", 0, 2, 1),
    ] {
        let mut player = learned_player("", 0);
        put_material(&mut player, &items, 0, name, required - 1, 2, quality);
        let run = |p: &mut PlayerState, rng: &mut StdRng| {
            execute(11, "", p, &crafting, &items, 20_000, rng)
        };
        assert_eq!(run(&mut player, &mut rng).reason, "material-quantity-too-low");
        let slot = player.inventory.craft[0].as_mut().unwrap();
        assert_eq!((slot.quantity, slot.quality), (required - 1, quality));
        slot.quantity = required;
        assert!(run(&mut player, &mut rng).ok);
        let output = player.inventory.craft[0].as_ref().unwrap();
        assert_eq!((output.item_class, output.quality, output.quantity), (2, target, 1));
    }
}

#[test]
fn full_craft_box_cannot_destroy_leftover_materials() {
    let (items, crafting) = catalogues();
    let mut player = learned_player("", 0);
    for index in 0..player.inventory.craft.len() {
        put_material(&mut player, &items, index, "孔雀石", 16, 2, 0);
    }
    let mut rng = StdRng::seed_from_u64(11);
    let result = execute(11, "", &mut player, &crafting, &items, 20_000, &mut rng);
    assert_eq!(result.reason, "craft-container-full");
    assert!(player.inventory.craft.iter().all(|slot| {
        slot.as_ref().is_some_and(|s| (s.quality, s.quantity) == (0, 16))
    }));
}

#[test]
fn optional_material_refinement_quotes_and_charges_all_crossed_steps() {
    let (items, crafting) = catalogues();
    let mut rng = StdRng::seed_from_u64(11);
    let mut player = learned_player("", 0);
    put_material(&mut player, &items, 0, "孔雀石", 1, 0, 0);
    player.level = 2;
    let run = |p: &mut PlayerState, rng: &mut StdRng| {
        execute(14, "", p, &crafting, &items, 20_000, rng)
    };
    assert_eq!(run(&mut player, &mut rng).reason, "refine-player-level-too-low:3");
    player.level = 120;
    for (cost, class, grade) in [(30, 0, 2), (70, 0, 4), (300, 1, 0)] {
        let before = (player.gold, player.numen);
        assert_eq!(
            crafting.cost_prompt(14, &player, &items),
            Some(CostPrompt::Confirm(format!(
                "炼化孔雀石需要金钱{cost}，元神{cost}。确定开始炼化吗？"
            )))
        );
        assert!(run(&mut player, &mut rng).ok);
        assert_eq!(before.0 - player.gold, cost as u64);
        assert_eq!(before.1 - player.numen, cost);
        let slot = player.inventory.craft[0].as_ref().unwrap();
        assert_eq!((slot.item_class, slot.quality), (class, grade));
    }
}

#[test]
fn repair_identify_and_destroy_apply_ordered_source_guards() {
    let (items, crafting) = catalogues();
    let mut player = learned_player("", 0);
    let mut equipment = items.new_slot("金鳞刀", 1).unwrap();
    equipment.wear = 50;
    player.inventory.craft[0] = Some(equipment);
    let mut rng = StdRng::seed_from_u64(18);
    let identify = execute(19, "", &mut player, &crafting, &items, 20_000, &mut rng);
    assert_eq!(identify.reason, "item-already-identified");
    let repair = execute(18, "", &mut player, &crafting, &items, 20_000, &mut rng);
    assert!(repair.ok);
    assert_eq!(player.inventory.craft[0].as_ref().unwrap().wear, 100);
    player.item_lock = true;
    let locked = execute(20, "", &mut player, &crafting, &items, 20_000, &mut rng);
    assert!(!locked.ok);
    assert_eq!(locked.reason, "item-lock");
    assert!(player.inventory.craft[0].is_some());
}

#[test]
fn a_locked_inventory_refuses_every_life_skill_without_mutation() {
    // Arrange (ITEM-05)
    let (items, crafting) = catalogues();
    let mut player = learned_player("", 0);
    let equipment = items.new_slot("金鳞刀", 1).unwrap();
    player.inventory.craft[0] = Some(equipment);
    player.item_lock = true;
    let before = player.inventory.clone();
    let mut rng = StdRng::seed_from_u64(3);

    // Act
    let outcomes: Vec<_> = [10_u8, 11, 13, 14, 15, 18, 19]
        .into_iter()
        .map(|action| execute(action, "", &mut player, &crafting, &items, 20_000, &mut rng))
        .collect();

    // Assert
    assert!(outcomes
        .iter()
        .all(|outcome| !outcome.ok && outcome.reason == "item-lock-life-skill"));
    assert_eq!(
        serde_json::to_value(&player.inventory).unwrap(),
        serde_json::to_value(&before).unwrap()
    );
}

#[test]
fn refine_cost_prompt_names_the_cost_refine_item_charges() {
    // Arrange (ITEM-04): CheckRefine for a 金鳞刀.
    let (items, crafting) = catalogues();
    let mut player = learned_player("", 0);
    let blade = items.new_slot("金鳞刀", 1).unwrap();
    let definition = items.definition("金鳞刀").unwrap();
    let score = blade.item_class * 5 + blade.quality;
    let (gold, numen) = crafting
        .refinement_step_cost(definition, &blade, score + 1)
        .expect("equipment refines");
    player.inventory.craft[0] = Some(blade);

    // Act
    let prompt = crafting.cost_prompt(14, &player, &items);

    // Assert
    assert_eq!(
        prompt,
        Some(CostPrompt::Confirm(format!(
            "炼化金鳞刀需要金钱{gold}，元神{numen}。确定开始炼化吗？"
        )))
    );
}

#[test]
fn cost_prompts_refuse_with_the_original_texts() {
    // Arrange
    let (items, crafting) = catalogues();
    let mut maxed = learned_player("", 0);
    let mut blade = items.new_slot("金鳞刀", 1).unwrap();
    blade.item_class = 4;
    maxed.inventory.craft[0] = Some(blade);
    let empty = learned_player("", 0);

    // Act
    let refine_maxed = crafting.cost_prompt(14, &maxed, &items);
    let nothing = crafting.cost_prompt(14, &empty, &items);

    // Assert (Combined.cpp:1203)
    assert_eq!(refine_maxed, Some(CostPrompt::Refuse("此物品已经无法炼化".into())));
    assert_eq!(nothing, None);
}

#[test]
fn refine_cost_prompt_refuses_the_last_step_without_a_price_row() {
    // Arrange: 仙器极品 (score 19); the 炼化 table has no target-20 row.
    let (items, crafting) = catalogues();
    let mut player = learned_player("", 0);
    let mut blade = items.new_slot("金鳞刀", 1).unwrap();
    blade.item_class = 3;
    blade.quality = 4;
    player.inventory.craft[0] = Some(blade);

    // Act
    let prompt = crafting.cost_prompt(14, &player, &items);

    // Assert
    assert_eq!(
        prompt,
        Some(CostPrompt::Refuse(
            "此物品已炼化到仙器极品，不能再炼化".into()
        ))
    );
}

#[test]
fn sublimation_is_refused_and_leaves_the_pet_and_the_money_alone() {
    // Arrange
    let (items, crafting) = catalogues();
    let mut player = learned_player("", 0);
    player.level = 90;
    player.gold = 10_000_000;
    player.numen = 10_000_000;
    let mut pet = items.new_slot("雪刃虎", 1).unwrap();
    pet.pet_level = 90;
    player.inventory.craft[0] = Some(pet);
    let before = serde_json::to_value(&player).unwrap();

    // Act
    let prompt = crafting.cost_prompt(15, &player, &items);
    let outcome = execute(
        CraftOperation::Sublime as u8,
        "",
        &mut player,
        &crafting,
        &items,
        20_000,
        &mut StdRng::seed_from_u64(0),
    );

    // Assert
    assert_eq!(prompt, Some(CostPrompt::Refuse(sublimation_removed().into())));
    assert_eq!((outcome.ok, outcome.reason.as_str()), (false, "sublimation-removed"));
    assert_eq!(serde_json::to_value(&player).unwrap(), before);
}

#[test]
fn refine_level_gate_names_the_required_character_level() {
    // Arrange (ITEM-12, GameMain.cpp:15408): a 3品 blade needs 15 * 3.
    let (items, crafting) = catalogues();
    let mut player = learned_player("", 0);
    player.level = 1;
    let mut blade = items.new_slot("金鳞刀", 1).unwrap();
    blade.item_class = 3;
    blade.quality = 0;
    player.inventory.craft[0] = Some(blade);

    // Act
    let outcome = execute(
        CraftOperation::Refine as u8,
        "",
        &mut player,
        &crafting,
        &items,
        20_000,
        &mut StdRng::seed_from_u64(0),
    );

    // Assert
    assert!(!outcome.ok);
    assert_eq!(outcome.reason, "refine-player-level-too-low:45");
}

/// Two craft items appended in order, then the older one (slot 0) is
/// consumed so slot 0 is free for the next product.
fn craft_bar_with_freed_head_slot(items: &ItemCatalogue) -> PlayerState {
    let mut player = learned_player("", 0);
    assert!(insert_craft(
        &mut player,
        items.new_slot("青龙刀", 1).unwrap()
    ));
    assert!(insert_craft(
        &mut player,
        items.new_slot("金鳞刀", 1).unwrap()
    ));
    let consumed = player.inventory.craft[0].take().unwrap();
    player
        .inventory
        .note_source_item_removed(consumed.source_instance_id);
    player
}

#[test]
fn new_product_in_a_freed_lower_slot_joins_the_craft_list_tail() {
    // Arrange: GameMain.cpp:14862 `m_CombItem.AddTail(GetItem)`.
    let (items, _) = catalogues();
    let mut player = craft_bar_with_freed_head_slot(&items);
    assert!(insert_craft(
        &mut player,
        items.new_slot("止血草", 1).unwrap()
    ));
    assert_eq!(player.inventory.craft[0].as_ref().unwrap().name, "止血草");

    // Act
    let head = first_craft_item(&player).map(|(index, item)| (index, item.name.clone()));

    // Assert: the older 金鳞刀 in slot 1 is still the list head.
    assert_eq!(head, Some((1, "金鳞刀".to_string())));
}

#[test]
fn destroy_rechecks_the_only_stack_when_the_timer_finishes() {
    let (items, crafting) = catalogues();
    let mut player = learned_player("", 0);
    let mut item = items.new_slot("小还丹", 2).unwrap();
    item.bound = true;
    item.source_instance_id = 21;
    let guard = item.discard_guard();
    player.inventory.craft[3] = Some(item.clone());
    assert!(validate_destroy(&player, guard).is_ok());
    let run = |player: &mut PlayerState, stamp| {
        execute_guarded(
            20,
            "",
            player,
            &crafting,
            &items,
            20_000,
            &mut StdRng::seed_from_u64(7),
            stamp,
        )
    };
    assert!(!run(&mut player, 0).ok);
    player.inventory.craft[0] = Some(items.new_slot("止血草", 1).unwrap());
    assert_eq!(run(&mut player, guard).reason, "stale-discard");
    assert!(player.inventory.craft[0].is_some());
    player.inventory.craft[0] = None;
    player.inventory.craft[3].as_mut().unwrap().quantity = 1;
    assert_eq!(run(&mut player, guard).reason, "stale-discard");
    player.inventory.craft[3] = Some(item.clone());
    player.inventory.craft[3]
        .as_mut()
        .unwrap()
        .source_instance_id += 1;
    assert_eq!(run(&mut player, guard).reason, "stale-discard");
    player.inventory.craft[3] = Some(item);
    assert!(run(&mut player, guard).ok);
    assert!(player.inventory.craft[3].is_none());
}

#[test]
fn item_moved_into_a_freed_lower_craft_slot_joins_the_list_tail() {
    // Arrange: GameMain.cpp:3028 `case emComb: m_CombItem.AddTail(Item)`.
    let (items, _) = catalogues();
    let mut player = craft_bar_with_freed_head_slot(&items);
    player.inventory.bag[0] = Some(items.new_slot("止血草", 1).unwrap());

    // Act
    crate::inventory::move_item(
        &mut player.inventory,
        &items,
        ItemContainer::Bag,
        0,
        ItemContainer::Craft,
        0,
    )
    .expect("move into craft");

    // Assert
    assert_eq!(player.inventory.craft[0].as_ref().unwrap().name, "止血草");
    assert_eq!(player.inventory.source_ordered_craft_indices(), [1, 0]);
}
