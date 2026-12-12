use super::{contents, mount::MountRules, open, replace_source_newcomer_equipment, PACK_ITEM};
use crate::{
    equipment,
    equipment_progression::classes::{self, IMMORTAL_CLASS, TOP_QUALITY},
    inventory::ItemScriptUse,
    items::ItemCatalogue,
};
use rand::{rngs::StdRng, SeedableRng};
use std::{collections::HashMap, path::Path, sync::OnceLock};
use xlqy3_shared::equipment_progression::{RefineStat, RefineTier};
use xlqy3_shared::models::{AscClass, Gender, ItemContainer, ItemSlot, PlayerState, Profession};

/// `TopLevel` of a 白名: the level cap the starter gear must fit.
const WHITE_NAME_CAP: i32 = 60;
/// Every starter equipment piece is tier 50 (user decision 2026-11-19).
const STARTER_TIER: u8 = 50;
const COMBINATIONS: [(Profession, Gender); 6] = [
    (Profession::Buddhist, Gender::Male),
    (Profession::Buddhist, Gender::Female),
    (Profession::Scholar, Gender::Male),
    (Profession::Scholar, Gender::Female),
    (Profession::Taoist, Gender::Male),
    (Profession::Taoist, Gender::Female),
];
/// Source kinds of the eight equipment slots, in `ProfessionSet` order.
const SLOT_KINDS: [u8; 8] = [0, 1, 2, 2, 3, 4, 5, 6];
const SLOT_NAMES: [&str; 7] = [
    "hat",
    "adornment",
    "ring",
    "bracer",
    "clothes",
    "shoes",
    "weapon",
];

fn data_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

fn items() -> &'static ItemCatalogue {
    static ITEMS: OnceLock<ItemCatalogue> = OnceLock::new();
    ITEMS.get_or_init(|| ItemCatalogue::load(&data_dir()).expect("items"))
}

fn player(profession: Profession, gender: Gender) -> PlayerState {
    PlayerState {
        profession,
        gender,
        ..PlayerState::default()
    }
}

fn source_profession(profession: Profession) -> i32 {
    match profession {
        Profession::Buddhist => 1,
        Profession::Scholar => 2,
        Profession::Taoist => 3,
        Profession::None => 0,
    }
}

fn source_gender(gender: Gender) -> i32 {
    match gender {
        Gender::Male => 1,
        Gender::Female => 2,
    }
}

fn stat_vector(name: &str) -> Vec<i32> {
    let stats = &items().definition(name).expect(name).stats;
    let mut vector = Vec::new();
    vector.extend(stats.attack);
    vector.extend(stats.defend);
    vector.extend([stats.accuracy, stats.dodge, stats.life, stats.thew]);
    vector.extend([stats.mana, stats.luck, stats.speed]);
    vector.extend(stats.restore);
    vector.extend(stats.fetch);
    vector.extend(stats.enhance);
    vector
}

fn lines() -> &'static crate::equipment_lines::EquipmentLineCatalogue {
    static LINES: OnceLock<crate::equipment_lines::EquipmentLineCatalogue> = OnceLock::new();
    LINES.get_or_init(|| {
        crate::equipment_lines::EquipmentLineCatalogue::load(&data_dir(), items()).expect("lines")
    })
}

fn rules() -> MountRules<'static> {
    static REFINE: OnceLock<crate::equipment_progression::refine::RefineRules> = OnceLock::new();
    static MOUNT_LINES: OnceLock<crate::equipment_lines::EquipmentLineCatalogue> = OnceLock::new();
    let pet_mount = crate::pet_mount::test_rules_shared();
    MountRules {
        items: items(),
        lines: MOUNT_LINES.get_or_init(|| {
            let mut lines =
                crate::equipment_lines::EquipmentLineCatalogue::load(&data_dir(), items())
                    .expect("lines");
            lines.install_mount_lines(pet_mount, items()).expect("mount lines");
            lines
        }),
        refine: REFINE.get_or_init(|| {
            crate::equipment_progression::refine::RefineRules::load(&data_dir(), items())
                .expect("refine")
        }),
        pet_mount,
    }
}

/// The level-60 base of the sect's 坐骑升级 line (decision 2026-11-22).
fn maxed_mount_name(profession: Profession) -> &'static str {
    match profession {
        Profession::Buddhist => "灵风",
        Profession::Scholar => "金华",
        Profession::Taoist => "耀仙",
        Profession::None => unreachable!(),
    }
}

fn requirement_level(name: &str) -> i32 {
    items().definition(name).expect(name).requirements.level
}

/// The tier-50 member of each `slot` line `profession`/`gender` can wear,
/// with whether its line is the upgradable main line.
fn tier_fifty_candidates(slot: &str, profession: i32, gender: i32) -> Vec<(String, bool)> {
    lines()
        .lines()
        .iter()
        .filter(|line| {
            line.slot == slot
                && [0, profession].contains(&line.profession)
                && [0, gender].contains(&line.gender)
        })
        .filter_map(|line| {
            line.members
                .iter()
                .find(|member| member.tier == STARTER_TIER)
                .map(|member| (member.name.clone(), line.upgradable))
        })
        .collect()
}

/// A level-60 白名 whose attributes meet any requirement, so only the level,
/// profession and gender checks of `validate_equippable` decide.
fn capped_white_name(profession: Profession, gender: Gender) -> PlayerState {
    let mut player = player(profession, gender);
    (player.level, player.asc_class) = (WHITE_NAME_CAP as u8, AscClass::Mortal);
    (player.strength, player.celerity, player.body, player.soul) = (999, 999, 999, 999);
    player
}

fn pack_for(profession: Profession, gender: Gender) -> Vec<ItemSlot> {
    open::contents_for(
        &player(profession, gender),
        &rules(),
        &mut StdRng::seed_from_u64(7),
    )
    .expect("pack contents")
}

/// Exactly one bit in each class-three `SetItemAppe` range and nothing else.
fn assert_one_class_three_roll(item: &ItemSlot) {
    let mut seen = 0_u32;
    for &range in classes::roll_ranges(IMMORTAL_CLASS) {
        let bits = item.appearance_flags & classes::range_mask(range);
        assert_eq!(bits.count_ones(), 1, "{} roll in {range:?}", item.name);
        seen |= bits;
    }
    assert_eq!(item.appearance_flags, seen, "{} has extra bits", item.name);
    assert!(
        item.inlay_stacks.is_empty(),
        "{} has inlay stacks",
        item.name
    );
}

#[test]
fn pack_holds_eight_immortal_pieces_the_maxed_mount_the_pet_and_the_pills() {
    for (profession, gender) in COMBINATIONS {
        // Arrange
        let set = contents::profession_set(profession, gender).unwrap();

        // Act
        let pack = pack_for(profession, gender);

        // Assert
        let names = pack
            .iter()
            .map(|item| item.name.as_str())
            .collect::<Vec<_>>();
        let mut expected = set.equipment.to_vec();
        expected.extend([maxed_mount_name(profession), contents::PET]);
        expected.push(contents::ASCENSION_PILL);
        expected.extend(contents::SCROLLS.map(|(name, _)| name));
        expected.push(contents::EXP_PILL);
        assert_eq!(names, expected, "{profession:?} {gender:?}");
        assert!(pack.iter().all(|item| item.bound), "every grant is bound");
        let pill = pack
            .iter()
            .find(|item| item.name == contents::ASCENSION_PILL)
            .unwrap();
        assert_eq!(pill.quantity, 1, "{}", contents::ASCENSION_PILL);
        for later in ["二次飞升丹", "三次飞升丹", "四次飞升丹"] {
            assert!(
                pack.iter().all(|item| item.name != later),
                "{later} comes from the previous pill, not the pack"
            );
        }
        for (name, quantity) in [
            ("土地卷轴", 1),
            ("试炼卷轴", 1),
            ("七星符", 10_000),
            ("七宝卷轴", 1),
            ("五行卷轴", 1),
        ] {
            let scroll = pack.iter().find(|item| item.name == name).unwrap();
            assert_eq!(scroll.quantity, quantity, "{name}");
        }
        let exp_pills = pack.iter().find(|item| item.name == "经验丹").unwrap();
        assert_eq!(exp_pills.quantity, 3, "user decision 2026-11-22");
    }
}

#[test]
fn every_equipment_piece_is_a_top_immortal_item_without_stars() {
    for (profession, gender) in COMBINATIONS {
        // Arrange
        let source_profession = source_profession(profession);
        let source_gender = source_gender(gender);

        // Act
        let pack = pack_for(profession, gender);

        // Assert
        for (item, kind) in pack.iter().zip(SLOT_KINDS) {
            let definition = items().definition(&item.name).unwrap();
            assert_eq!(item.kind, kind, "{} slot", item.name);
            assert_eq!(item.item_class, IMMORTAL_CLASS, "{} 仙器", item.name);
            assert_eq!(item.quality, TOP_QUALITY, "{} 极品", item.name);
            assert_one_class_three_roll(item);
            assert_eq!(item.enchant, 0, "{} 强化 0", item.name);
            assert_eq!(item.wear, item.wear_max, "{} full durability", item.name);
            assert!([0, source_profession].contains(&definition.requirements.profession));
            assert!([0, source_gender].contains(&definition.requirements.gender));
        }
    }
}

#[test]
fn a_level_sixty_white_name_can_wear_every_pack_equipment_piece() {
    // An earlier pack held tier-60 头戴/佩戴/戒指/护腕/鞋子 that need level
    // 62–68; the old test only compared profession and gender.
    for (profession, gender) in COMBINATIONS {
        // Arrange
        let player = capped_white_name(profession, gender);
        let today = crate::inventory::source_local_day();

        // Act
        let pack = pack_for(profession, gender);

        // Assert
        let mut ring_slot = equipment::default_slot_for_kind(2).unwrap();
        for item in pack.iter().take(8) {
            let slot = if item.kind == 2 {
                ring_slot += 1;
                ring_slot - 1
            } else {
                equipment::default_slot_for_kind(item.kind).unwrap()
            };
            assert_eq!(
                equipment::validate_equippable(&player, items(), item, slot, today),
                Ok(()),
                "{profession:?} {gender:?} {} (level {})",
                item.name,
                requirement_level(&item.name)
            );
        }
    }
}

#[test]
fn every_equipment_piece_is_a_tier_fifty_line_member() {
    for (profession, gender) in COMBINATIONS {
        // Arrange
        let set = contents::profession_set(profession, gender).unwrap();

        // Act
        let chosen = set.equipment;

        // Assert: clothes and weapon too (they were tier 60 before 2026-11-19).
        for (name, kind) in chosen.into_iter().zip(SLOT_KINDS) {
            let slot = SLOT_NAMES[usize::from(kind)];
            let candidates =
                tier_fifty_candidates(slot, source_profession(profession), source_gender(gender));
            assert!(
                candidates.iter().any(|(candidate, _)| candidate == name),
                "{name} is not a tier-50 {slot}: {candidates:?}"
            );
            assert!(requirement_level(name) <= WHITE_NAME_CAP, "{name} level");
        }
    }
}

#[test]
fn every_equipment_piece_is_the_best_line_at_tier_fifty() {
    for (profession, gender) in COMBINATIONS {
        // Arrange
        let set = contents::profession_set(profession, gender).unwrap();

        // Act
        let chosen = set.equipment;

        // Assert
        for (name, kind) in chosen.into_iter().zip(SLOT_KINDS) {
            let slot = SLOT_NAMES[usize::from(kind)];
            let candidates =
                tier_fifty_candidates(slot, source_profession(profession), source_gender(gender));
            let best = stat_vector(name);
            let total = |vector: &[i32]| vector.iter().map(|value| i64::from(*value)).sum::<i64>();
            for (candidate, _) in &candidates {
                let other = stat_vector(candidate);
                assert!(
                    total(&best) >= total(&other),
                    "{name} has a lower stat total than {candidate}"
                );
                if slot != "ring" {
                    assert!(
                        best.iter().zip(&other).all(|(best, other)| best >= other),
                        "{name} does not dominate {candidate}"
                    );
                }
            }
            let main = candidates
                .iter()
                .any(|(candidate, main)| candidate == name && *main);
            let only_unupgradable_best = slot == "ring";
            assert!(
                main || only_unupgradable_best,
                "{name} should be the main line"
            );
        }
    }
}

#[test]
fn rings_use_the_qiyuan_ring_line() {
    // Arrange
    let male = contents::profession_set(Profession::Buddhist, Gender::Male).unwrap();
    let female = contents::profession_set(Profession::Taoist, Gender::Female).unwrap();

    // Act
    let rings = [
        male.equipment[2],
        male.equipment[3],
        female.equipment[2],
        female.equipment[3],
    ];

    // Assert
    assert_eq!(rings, ["启缘银戒", "启缘银戒", "缘启银戒", "缘启银戒"]);
}

#[test]
fn mount_is_the_sects_maxed_level_sixty_artifact() {
    for (profession, gender) in COMBINATIONS {
        // Arrange
        let source_profession = source_profession(profession);

        // Act
        let mount = pack_for(profession, gender).into_iter().nth(8).unwrap();

        // Assert
        let definition = items().definition(&mount.name).unwrap();
        assert_eq!(mount.name, maxed_mount_name(profession));
        assert_eq!(mount.kind, 7, "{} is a mount", mount.name);
        assert_eq!(mount.item_class, classes::ARTIFACT_CLASS, "神器");
        assert_eq!(mount.quality, TOP_QUALITY);
        assert_eq!(
            mount.appearance_flags & classes::ALL_ROLL_BITS,
            classes::ALL_ROLL_BITS,
            "every 附加属性 bit"
        );
        assert_eq!(mount.mount_tier, 10, "坐骑升阶 10");
        assert_eq!(definition.requirements.level, 60, "the line's level-60 base");
        assert_eq!(definition.requirements.profession, source_profession);
        assert_eq!((mount.enchant, mount.bound), (0, true));
        assert_eq!(mount.wear, mount.wear_max);
        assert!(mount.inlay_stacks.is_empty(), "no 镶嵌");
        let lines = mount
            .refine_lines
            .iter()
            .map(|line| (line.stat, line.tier, line.value))
            .collect::<Vec<_>>();
        assert_eq!(
            lines,
            [
                (RefineStat::LifePercent, RefineTier::Gold, 12),
                (RefineStat::MagicDefensePercent, RefineTier::Gold, 12),
                (RefineStat::PhysicalDefensePercent, RefineTier::Gold, 12),
            ]
        );
        assert!(rules().is_maxed(&mount, profession));
    }
}

#[test]
fn maxed_mount_switches_on_the_templates_restore_and_element_defence() {
    // Arrange: 灵风 carries 回复生命 12 and 火/电/冰防 12, gated by roll bits.
    let mount = rules().new_maxed(Profession::Buddhist).unwrap();
    let definition = items().definition(&mount.name).unwrap();

    // Act
    let stats = equipment::EffectiveItemStats::from_source(
        &mount,
        definition,
        Some(crate::pet_mount::test_rules_shared()),
    );

    // Assert
    assert!(stats.restore[0] >= 12, "回复生命 {:?}", stats.restore);
    assert!(stats.defend[2..5].iter().all(|value| *value >= 12), "{:?}", stats.defend);
}

#[test]
fn maxing_an_old_pack_mount_keeps_the_instance_and_is_idempotent() {
    // Arrange: a 2026-11-19 pack 灵风 (仙器, one class-three roll) with stars.
    let mut old = items()
        .new_task_reward_slot("灵风", IMMORTAL_CLASS, TOP_QUALITY, 1 << 20, true, 3)
        .unwrap();
    old.source_instance_id = 41;

    // Act
    let maxed = rules().maxed(&old, Profession::Buddhist).unwrap();

    // Assert: the level and model stay.
    assert_eq!(maxed.name, "灵风");
    assert_eq!((maxed.source_instance_id, maxed.enchant, maxed.bound), (41, 3, true));
    assert_eq!(rules().maxed(&maxed, Profession::Buddhist).unwrap(), maxed);
}

#[test]
fn maxing_keeps_a_level_seventy_eighty_or_ninety_mount_at_its_level() {
    for name in ["锦簇", "烨火", "天灵焰"] {
        // Arrange
        let old = items()
            .new_task_reward_slot(name, IMMORTAL_CLASS, TOP_QUALITY, 1 << 21, true, 0)
            .unwrap();

        // Act
        let maxed = rules().maxed(&old, Profession::Buddhist).unwrap();

        // Assert
        assert_eq!(maxed.name, name, "never lowered or raised");
        assert!(rules().is_maxed(&maxed, Profession::Buddhist), "{name}");
    }
}

#[test]
fn a_fresh_character_rides_the_pack_mount_after_its_first_exp_pill() {
    // Arrange: open the pack, use one 经验丹 (level 1 -> the 白名 cap 60).
    let world = creation_world();
    let mut player = onboarded(&world, 0, 0);
    let intent = pack_use(&player);
    let rules = MountRules::from_world(&world).unwrap();
    open::open(&mut player, &rules, &intent, &mut StdRng::seed_from_u64(1))
        .unwrap()
        .unwrap();
    xlqy3_shared::formulas::add_exp(&mut player, crate::task_ir::exp_pill::EXP_PILL_EXP);
    assert_eq!(player.level, 60);
    let slot = player
        .inventory
        .bag
        .iter()
        .position(|item| item.as_ref().is_some_and(|item| item.kind == 7))
        .unwrap();

    // Act
    let equipped = equipment::equip_from_bag(
        &mut player,
        &world.data.items,
        u8::try_from(slot).unwrap(),
        crate::inventory::source_local_day(),
    );
    player.mount_active = true;
    world.data.mounts.synchronize_player(&mut player);

    // Assert
    assert!(equipped.is_ok(), "{equipped:?}");
    let mount = player.inventory.equip[crate::pet_mount::MOUNT_SLOT].as_ref().unwrap();
    assert!(rules.is_maxed(mount, Profession::Buddhist));
    assert!(player.is_mounted(), "the maxed 灵风 is rideable");
}

#[test]
fn snowblade_tiger_is_level_eighty_with_sixteen_stars_and_full_faith() {
    // Arrange
    let items = items();

    // Act
    let pet = open::starter_pet(items).expect("pet");

    // Assert
    let definition = items.definition("雪刃虎").unwrap();
    assert_eq!((pet.name.as_str(), pet.kind), ("雪刃虎", 8));
    assert_eq!((pet.item_class, pet.quality), (4, 4), "神兽 极品");
    assert_eq!(pet.pet_level, 80);
    assert_eq!(pet.pet_faith, 220, "驯兽卷轴 upper bound");
    assert_eq!(pet.enchant, 16, "owner request 2026-12-11 (was 7)");
    assert_eq!(
        pet.enchant,
        crate::crafting::SOURCE_EQUIPMENT_ENHANCEMENT_STAR_CAP,
        "the 强化 maximum; 神兽 (class 4) allow up to 20, so no rule changes"
    );
    assert_eq!(
        pet.pet_exp,
        79 * 79 * 79 * 5,
        "least EXP a level-80 神兽 holds"
    );
    assert_eq!(
        pet.pet_life,
        equipment::EffectiveItemStats::from_source(
            &pet,
            definition,
            Some(crate::pet_mount::test_rules_shared())
        )
        .life
    );
    assert!(pet.pet_life > 0 && pet.bound);
}

fn equip_pet_at(level: u8, asc_class: AscClass) -> Result<(), &'static str> {
    let mut player = player(Profession::Buddhist, Gender::Male);
    (player.level, player.asc_class) = (level, asc_class);
    player.inventory.bag[0] = Some(open::starter_pet(items()).unwrap());
    equipment::equip_from_bag(
        &mut player,
        items(),
        0,
        crate::inventory::source_local_day(),
    )
    .map(|_| ())
    .map_err(|error| error.0)
}

#[test]
fn starter_pet_item_level_is_its_level_less_faith_above_150() {
    // Arrange
    let pet = open::starter_pet(items()).unwrap();

    // Act
    let item_level = crate::pets::source_item_level(&pet);

    // Assert: KsItem::LoadItemData 80 - (220 - 150), never below 1.
    assert_eq!(item_level, 10);
}

#[test]
fn white_name_character_wears_the_starter_pet_from_level_10() {
    // Arrange: the pet's item level is 10 and its 16 stars add nothing
    // (XLQY2 rule, owner 2026-12-07; the original needed 10 + 7 x 2 = 24).
    let below = 9;
    let at = 10;

    // Act
    let rejected = equip_pet_at(below, AscClass::Mortal);
    let accepted = equip_pet_at(at, AscClass::Mortal);

    // Assert
    assert_eq!(rejected, Err("level-requirement"));
    assert_eq!(accepted, Ok(()));
}

#[test]
fn ascended_level_one_character_wears_the_starter_pet() {
    // Arrange: SpcCanEquipItem raises an ascended level to TopLevel[class-1].
    let level = 1;

    // Act
    let accepted = equip_pet_at(level, AscClass::First);

    // Assert
    assert_eq!(accepted, Ok(()));
}

fn creation_world() -> crate::world::World {
    let data = data_dir();
    let skills = crate::skills::SkillCatalogue::load_required(&data).expect("skills");
    let mounts = crate::mounts::MountCatalogue::load(&data).expect("mounts");
    let task_ir = crate::task_ir::TaskIrCatalogue::load(&data).expect("task IR");
    let task_objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load_with_ir(&data, &task_ir)
            .expect("task objectives");
    let mut world = crate::world::World::new(
        HashMap::new(),
        skills,
        crate::passability::PassabilityMap::new(),
        mounts,
    );
    world.data_mut().items = ItemCatalogue::load(&data).expect("items");
    world.data_mut().task_ir = Some(task_ir);
    world.data_mut().task_objectives = task_objectives;
    super::mount::install_test_rules(&mut world);
    world
}

fn onboarded(world: &crate::world::World, gender: u16, profession: u16) -> PlayerState {
    let mut player = crate::db::build_source_character(&crate::db::SourceCharacterCreationSpec {
        name: "新手礼包".into(),
        source_gender: gender,
        source_portrait: 0,
        source_profession: profession,
        spawn_index: 0,
    })
    .expect("source constructor");
    crate::session::new_character::onboard(world, &mut player).expect("onboarding");
    player
}

fn pack_use(player: &PlayerState) -> ItemScriptUse {
    let slot = player
        .inventory
        .bag
        .iter()
        .position(|item| item.as_ref().is_some_and(|item| item.name == PACK_ITEM))
        .expect("starter pack in the bag");
    ItemScriptUse {
        container: ItemContainer::Bag,
        slot: slot as u8,
        selected_item: player.inventory.bag[slot].clone().unwrap(),
        script_file: r"\task\物品\新手大礼包.txt".into(),
        delay_ticks: 0,
    }
}

#[test]
fn new_character_is_a_level_one_white_name_with_only_the_letter_and_the_pack() {
    // Arrange
    let world = creation_world();

    // Act
    let player = onboarded(&world, 1, 2);

    // Assert
    assert_eq!((player.level, player.asc_class), (1, AscClass::Mortal));
    assert_eq!((player.gold, player.item_gold), (1_000_000, 100_000)); // user 2026-11-19
    assert!(player.inventory.equip.iter().all(Option::is_none));
    let mut bag = player
        .inventory
        .bag
        .iter()
        .flatten()
        .map(|item| item.name.as_str())
        .collect::<Vec<_>>();
    bag.sort_unstable();
    assert_eq!(bag, ["尺素仙笺", "新手大礼包"]);
    assert!(!player.skills.is_empty(), "source newcomer skills stay");
}

#[test]
fn opening_the_pack_consumes_it_and_adds_every_item() {
    // Arrange
    let world = creation_world();
    let mut player = onboarded(&world, 0, 0);
    let intent = pack_use(&player);

    // Act
    let outcome = open::open(
        &mut player,
        &MountRules::from_world(&world).unwrap(),
        &intent,
        &mut StdRng::seed_from_u64(1),
    )
    .expect("open");

    // Assert
    assert_eq!(outcome, Ok(()));
    let bag = player.inventory.bag.iter().flatten().collect::<Vec<_>>();
    assert!(bag.iter().all(|item| item.name != PACK_ITEM));
    for expected in pack_for(Profession::Buddhist, Gender::Male) {
        let count = bag
            .iter()
            .filter(|item| item.name == expected.name)
            .map(|item| u32::from(item.quantity))
            .sum::<u32>();
        assert!(
            count >= u32::from(expected.quantity),
            "{} missing",
            expected.name
        );
    }
    assert_eq!(bag.len(), 1 + 17, "尺素仙笺 plus seventeen pack stacks");
}

#[test]
fn a_full_bag_keeps_the_pack_and_changes_nothing() {
    // Arrange
    let world = creation_world();
    let mut player = onboarded(&world, 1, 1);
    for slot in player
        .inventory
        .bag
        .iter_mut()
        .filter(|slot| slot.is_none())
        .skip(10)
    {
        *slot = Some(world.data.items.new_slot("霜冥刃", 1).unwrap());
    }
    player.inventory.normalize_source_item_order();
    let intent = pack_use(&player);
    let before = format!("{player:?}");

    // Act
    let outcome = open::open(
        &mut player,
        &MountRules::from_world(&world).unwrap(),
        &intent,
        &mut StdRng::seed_from_u64(1),
    )
    .expect("open");

    // Assert
    assert_eq!(outcome, Err(open::OpenRejection::BagFull));
    assert_eq!(format!("{player:?}"), before);
}

#[test]
fn replacing_source_equipment_rejects_an_unexpected_bag() {
    // Arrange
    let mut player = PlayerState::default();
    player.inventory.bag[0] = Some(items().new_slot("经验丹", 1).unwrap());

    // Act
    let result = replace_source_newcomer_equipment(&mut player);

    // Assert
    assert!(result.is_err());
}

#[test]
fn sixteen_star_snowblade_tiger_stats_follow_the_source_enhancement_rule() {
    // Arrange: the same pet at 0 stars; 强化 multiplies every stat by
    // `pow(1.15f, stars)` truncated toward zero (KsItem::InitItemData).
    let items = items();
    let rules = Some(crate::pet_mount::test_rules_shared());
    let definition = items.definition("雪刃虎").unwrap();
    let pet = open::starter_pet(items).expect("pet");
    let mut plain = pet.clone();
    plain.enchant = 0;
    let multiplier = 1.15_f32.powi(16);

    // Act
    let stats = equipment::EffectiveItemStats::from_source(&pet, definition, rules);
    let base = equipment::EffectiveItemStats::from_source(&plain, definition, rules);

    // Assert
    let scaled = |value: i32| (value as f32 * multiplier) as i32;
    assert_eq!(stats.life, scaled(base.life));
    assert_eq!(stats.accuracy, scaled(base.accuracy));
    assert_eq!(stats.dodge, scaled(base.dodge));
    for index in 0..=4 {
        assert_eq!(stats.attack[index], scaled(base.attack[index]), "attack {index}");
        assert_eq!(stats.defend[index], scaled(base.defend[index]), "defend {index}");
    }
    assert!(stats.life > base.life * 9, "x{multiplier:.3}");
    assert_eq!(pet.pet_life, stats.life, "the pack pet starts at full life");
}
