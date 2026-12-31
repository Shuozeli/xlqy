//! `upgrade_plan` / `apply_upgrade`: every line × tier × class, rejects in
//! source order, kept instance properties, refilled durability, gap charge.
#![cfg(test)]
use super::catalogue::EquipmentLineCatalogue;
use super::declaration_tests::items;
use super::plan::*;
use crate::crafting::CraftingCatalogue;
use std::path::Path;
use std::sync::OnceLock;
use xlqy3_shared::equipment_upgrade::{EquipmentUpgradeReject, EquipmentUpgradeStat};
use xlqy3_shared::models::PlayerState;

const CLASSES: [(i32, &str); 5] = [
    (0, "破碎升级宝石"),
    (1, "普通升级宝石"),
    (2, "精致升级宝石"),
    (3, "无瑕升级宝石"),
    (4, "完美升级宝石"),
];
const GEM_COUNTS: [(u8, u16); 9] = [
    (0, 1),
    (10, 1),
    (20, 2),
    (30, 3),
    (40, 4),
    (50, 4),
    (60, 5),
    (70, 10),
    (80, 15),
];
const RICH: u64 = 10_000_000_000;

struct Catalogues {
    crafting: CraftingCatalogue,
    lines: EquipmentLineCatalogue,
}

fn catalogues() -> &'static Catalogues {
    static CATALOGUES: OnceLock<Catalogues> = OnceLock::new();
    CATALOGUES.get_or_init(|| {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        Catalogues {
            crafting: CraftingCatalogue::load(&data, items()).expect("crafting"),
            lines: EquipmentLineCatalogue::load(&data, items()).expect("equipment lines"),
        }
    })
}

fn context() -> UpgradeContext<'static> {
    let cats = catalogues();
    UpgradeContext {
        items: items(),
        crafting: &cats.crafting,
        lines: &cats.lines,
        today: 20_000,
    }
}

fn player(item_name: &str, item_class: i32, gem: &str, gems: u16) -> PlayerState {
    let mut player = PlayerState::default();
    let mut item = items().new_slot(item_name, 1).expect("source item");
    item.item_class = item_class;
    player.inventory.craft[0] = Some(item);
    if gems > 0 {
        player.inventory.bag[0] = Some(items().new_slot(gem, gems).expect("gem"));
    }
    player.gold = RICH;
    player.numen = i32::MAX;
    player
}

fn reject_of(player: &PlayerState) -> (EquipmentUpgradeReject, String) {
    let reject = upgrade_plan(context(), player).expect_err("rejected");
    (reject.kind, reject.message)
}

#[test]
fn every_line_tier_and_class_upgrades_to_the_next_tier_for_its_gem() {
    // Arrange
    let cats = catalogues();
    let mut cases = 0;
    for line in cats.lines.lines().iter().filter(|line| line.upgradable) {
        for (tier, count) in GEM_COUNTS {
            let from = line.tier(tier).expect("member");
            let to = line.tier(tier + 10).expect("successor");
            for (item_class, gem) in CLASSES {
                let mut player = player(&from.name, item_class, gem, count + 1);
                let case = format!("{} {} class {item_class}", line.id, from.name);

                // Act
                let plan = upgrade_plan(context(), &player).unwrap_or_else(|r| panic!("{case}: {r:?}"));
                let item = apply_upgrade(context(), &mut player, &plan).expect("apply");

                // Assert
                assert_eq!((plan.gem.as_str(), plan.gem_count), (gem, count), "{case}");
                assert_eq!(item.name, to.name, "{case}");
                assert_eq!(item.item_class, item_class, "{case}");
                assert_eq!(player.inventory.craft[0].as_ref(), Some(&item), "{case}");
                assert_eq!(player.inventory.bag[0].as_ref().map(|gem| gem.quantity), Some(1), "{case}");
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 34 * 9 * 5);
}

#[test]
fn ninety_tier_items_cannot_upgrade() {
    // Arrange
    let line = catalogues().lines.line("weapon/释/男/main").unwrap();
    let player = player(&line.tier(90).unwrap().name, 4, "完美升级宝石", 20);

    // Act
    let reject = reject_of(&player);

    // Assert
    assert_eq!(reject, (EquipmentUpgradeReject::NotUpgradable, "该装备无法升级".into()));
}

#[test]
fn excluded_lines_cannot_upgrade() {
    // Arrange
    let names = ["天霜冥刃", "佳偶天成", "荣誉之戒", "君子", "启缘之戒", "赐福香囊"];

    // Act
    let rejects: Vec<_> = names
        .iter()
        .map(|name| reject_of(&player(name, 0, "破碎升级宝石", 20)).0)
        .collect();

    // Assert
    assert!(rejects.iter().all(|kind| *kind == EquipmentUpgradeReject::NotUpgradable), "{rejects:?}");
}

#[test]
fn non_equipment_cannot_upgrade() {
    // Arrange
    let player = player("止血草", 0, "破碎升级宝石", 20);

    // Act
    let reject = reject_of(&player);

    // Assert
    assert_eq!(reject.0, EquipmentUpgradeReject::NotUpgradable);
}

#[test]
fn an_unknown_class_is_rejected_first() {
    // Arrange: also two craft items and no gems, which are checked later.
    let mut player = player("霜冥刃", 5, "完美升级宝石", 0);
    player.inventory.craft[1] = Some(items().new_slot("止血草", 1).unwrap());

    // Act
    let reject = reject_of(&player);

    // Assert
    assert_eq!(reject.0, EquipmentUpgradeReject::WrongClass);
    assert_eq!(reject.1, "您合成栏中的物品不是凡器、法器、宝器、仙器或神器装备。");
}

#[test]
fn a_second_craft_item_is_rejected_before_upgradability() {
    // Arrange: 天霜冥刃 is not upgradable either.
    let mut player = player("天霜冥刃", 4, "完美升级宝石", 0);
    player.inventory.craft[1] = Some(items().new_slot("止血草", 1).unwrap());

    // Act
    let reject = reject_of(&player);

    // Assert
    assert_eq!(reject, (EquipmentUpgradeReject::CraftSlotCount, "生活技能栏只能放置一件物品".into()));
}

#[test]
fn an_empty_craft_slot_reads_class_zero_then_fails_the_count() {
    // Arrange
    let mut player = player("霜冥刃", 0, "破碎升级宝石", 5);
    player.inventory.craft[0] = None;

    // Act
    let reject = reject_of(&player);

    // Assert
    assert_eq!(reject.0, EquipmentUpgradeReject::CraftSlotCount);
}

#[test]
fn upgradability_is_checked_before_gems() {
    // Arrange
    let player = player("天霜冥刃", 4, "完美升级宝石", 0);

    // Act
    let reject = reject_of(&player);

    // Assert
    assert_eq!(reject.0, EquipmentUpgradeReject::NotUpgradable);
}

/// The gems of `stacks`: units, and whether they are bound.
fn with_gems(stacks: &[(u16, bool)]) -> PlayerState {
    let mut player = player("霜冥刃", 4, "完美升级宝石", 0);
    for (place, (units, bound)) in stacks.iter().enumerate() {
        let mut gems = items().new_slot("完美升级宝石", *units).expect("gem");
        gems.bound = *bound;
        player.inventory.bag[place] = Some(gems);
    }
    player
}

fn gems(player: &PlayerState) -> Vec<(u16, bool)> {
    let bag = player.inventory.bag.iter().flatten();
    bag.map(|gems| (gems.quantity, gems.bound)).collect()
}

#[test]
fn gems_of_several_stacks_count_together() {
    // Arrange
    let mut player = with_gems(&[(3, false), (4, true)]);

    // Act
    let shown = preview(context(), &player);
    let plan = upgrade_plan(context(), &player).expect("plan");
    apply_upgrade(context(), &mut player, &plan).expect("apply");

    // Assert
    assert_eq!((shown.gem_count, shown.gem_available), (5, 7));
    assert_eq!(gems(&player), [(2, false)]);
}

#[test]
fn too_few_gems_in_all_stacks_are_refused() {
    // Arrange
    let player = with_gems(&[(3, false), (1, true)]);

    // Act
    let reject = reject_of(&player);
    let preview = preview(context(), &player);

    // Assert
    assert_eq!(reject, (EquipmentUpgradeReject::GemShort, "完美升级宝石不足5个".into()));
    assert_eq!((preview.gem_count, preview.gem_available), (5, 4));
    assert_eq!(preview.target.map(|item| item.name), Some("古锭刀".into()));
}

/// The piece keeps the binding it had, whatever the gems are and however
/// many stacks they come from.
#[test]
fn several_stacks_bind_the_piece_no_more_and_no_less_than_one() {
    // Arrange
    let carried = [&[(5, true)][..], &[(3, true), (2, false)]];

    for bound in [false, true] {
        // Act
        let after = carried.map(|stacks| {
            let mut player = with_gems(stacks);
            player.inventory.craft[0].as_mut().unwrap().bound = bound;
            let plan = upgrade_plan(context(), &player).expect("plan");
            let upgraded = apply_upgrade(context(), &mut player, &plan);
            upgraded.expect("apply").bound
        });

        // Assert
        assert_eq!(after, [bound; 2]);
    }
}

#[test]
fn gems_that_are_gone_since_the_plan_cost_nothing() {
    // Arrange
    let mut player = with_gems(&[(3, false), (4, true)]);
    let plan = upgrade_plan(context(), &player).expect("plan");
    player.inventory.bag[1] = None;
    let gold = player.gold;

    // Act
    let result = apply_upgrade(context(), &mut player, &plan);

    // Assert
    assert!(result.is_err());
    assert_eq!((gems(&player), player.gold), (vec![(3, false)], gold));
}

#[test]
fn the_wrong_class_gem_is_short() {
    // Arrange: a 仙器 needs 无瑕, not 完美.
    let player = player("霜冥刃", 3, "完美升级宝石", 5);

    // Act
    let reject = reject_of(&player);

    // Assert
    assert_eq!(reject, (EquipmentUpgradeReject::GemShort, "无瑕升级宝石不足5个".into()));
}

fn refined_enhanced() -> PlayerState {
    let mut player = player("霜冥刃", 2, "精致升级宝石", 5);
    let item = player.inventory.craft[0].as_mut().unwrap();
    item.quality = 1;
    item.enchant = 2;
    player
}

#[test]
fn a_refined_enhanced_item_pays_exactly_the_cost_gap() {
    // Arrange: 霜冥刃 L60 → 古锭刀 L70, 宝器 quality 1 (score 11), 2 stars.
    // 炼化 step s costs base(s) × (1 + level mult) × (1 + 2-star mult 4):
    // L60 ×1×5, L70 ×11×5, so each step's gap is 50 × base(s);
    // Σ base(1..=11) = 54 000 → 2 700 000 gold and numen.
    // 强化 star k costs factor(k) × level × class: gaps (30 + 60) × 10 × 2
    // = 1 800 gold and (1 + 2) × 10 × 2 = 60 numen.
    let player = refined_enhanced();

    // Act
    let plan = upgrade_plan(context(), &player).expect("plan");

    // Assert
    assert_eq!((plan.gold, plan.numen), (2_701_800, 2_700_060));
    assert_eq!((plan.gem.as_str(), plan.gem_count), ("精致升级宝石", 5));
}

#[test]
fn an_unrefined_unenhanced_item_pays_only_gems() {
    // Arrange
    let player = player("霜冥刃", 0, "破碎升级宝石", 5);

    // Act
    let plan = upgrade_plan(context(), &player).expect("plan");

    // Assert
    assert_eq!((plan.gold, plan.numen), (0, 0));
}

#[test]
fn apply_charges_exactly_the_plan() {
    // Arrange
    let mut player = refined_enhanced();
    let plan = upgrade_plan(context(), &player).expect("plan");
    let (gold, numen) = (player.gold, player.numen);

    // Act
    apply_upgrade(context(), &mut player, &plan).expect("apply");

    // Assert
    assert_eq!(gold - player.gold, plan.gold);
    assert_eq!(numen - player.numen, plan.numen);
    assert!(player.inventory.bag[0].is_none(), "the 5-gem stack is consumed");
}

#[test]
fn short_gold_is_rejected_after_gems() {
    // Arrange
    let mut player = refined_enhanced();
    player.gold = 2_701_799;

    // Act
    let reject = reject_of(&player);

    // Assert
    assert_eq!(reject, (EquipmentUpgradeReject::GoldShort, "升级所需金钱不足".into()));
}

#[test]
fn short_numen_is_rejected_after_gold() {
    // Arrange
    let mut player = refined_enhanced();
    player.numen = 2_700_059;

    // Act
    let reject = reject_of(&player);

    // Assert
    assert_eq!(reject, (EquipmentUpgradeReject::NumenShort, "升级所需元神不足".into()));
}

#[test]
fn upgrade_keeps_instance_properties_and_refills_durability() {
    // Arrange
    let mut player = player("霜冥刃", 3, "无瑕升级宝石", 5);
    let item = player.inventory.craft[0].as_mut().unwrap();
    item.quality = 2;
    item.enchant = 7;
    item.gem_count = 2;
    item.appearance_flags = 1 << 20;
    item.bound = true;
    item.wear = 1;
    item.wu_xing = xlqy3_shared::wu_xing::WuXing::Fire;
    let before = item.clone();
    let plan = upgrade_plan(context(), &player).expect("plan");
    let target = items().definition("古锭刀").unwrap();

    // Act
    let item = apply_upgrade(context(), &mut player, &plan).expect("apply");

    // Assert
    assert_eq!(item.name, "古锭刀");
    assert_eq!(item.kind, target.kind.source_id);
    assert_eq!(
        (item.item_class, item.quality, item.enchant, item.gem_count, item.bound, item.wu_xing),
        (before.item_class, before.quality, before.enchant, before.gem_count, before.bound, before.wu_xing)
    );
    assert_eq!(item.appearance_flags, before.appearance_flags);
    assert_eq!(item.source_instance_id, before.source_instance_id);
    let base = target.stats.durability_max;
    let mut wear_max = base + (3 * 5 + 2) * base / 10;
    wear_max += wear_max / 10;
    assert_eq!((item.wear, item.wear_max), (wear_max, wear_max));
}

#[test]
fn preview_compares_effective_stats_and_reports_costs() {
    // Arrange
    let player = player("霜冥刃", 0, "破碎升级宝石", 7);

    // Act
    let preview = preview(context(), &player);

    // Assert
    assert_eq!(preview.reject, EquipmentUpgradeReject::None);
    assert_eq!(preview.current.as_ref().map(|item| item.tier), Some(60));
    assert_eq!(preview.target.as_ref().map(|item| item.line_id.as_str()), Some("weapon/释/男/main"));
    assert_eq!((preview.gem_count, preview.gem_available), (5, 7));
    let attack = preview
        .stats
        .iter()
        .find(|row| row.stat == EquipmentUpgradeStat::PhysicalAttack)
        .expect("物攻 row");
    assert_eq!((attack.before, attack.after), (118, 294));
    let level = preview
        .stats
        .iter()
        .find(|row| row.stat == EquipmentUpgradeStat::RequiredLevel)
        .expect("需求等级 row");
    assert_eq!((level.before, level.after), (60, 70));
}
