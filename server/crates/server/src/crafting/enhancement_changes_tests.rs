//! `data/items/enhancement_changes.json`: what it declares, that a wrong file
//! stops the server, and that 强化 itself follows it.
#![cfg(test)]
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use rand::{rngs::StdRng, Rng, SeedableRng};
use xlqy3_shared::models::PlayerState;

use super::super::{CraftingCatalogue, SourceEquipmentEnhancementOutcome, STAR_GUARD_ITEM};
use super::{EnhancementChanges, PATH};
use crate::items::ItemCatalogue;

const TODAY: i32 = 20_000;

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

fn live() -> serde_json::Value {
    let raw = std::fs::read(data_dir().join(PATH)).expect("live declaration");
    serde_json::from_slice(&raw).expect("JSON")
}

fn parse(value: &serde_json::Value) -> anyhow::Result<EnhancementChanges> {
    EnhancementChanges::parse(value.to_string().as_bytes())
}

fn catalogues() -> &'static (ItemCatalogue, CraftingCatalogue) {
    static CATALOGUES: OnceLock<(ItemCatalogue, CraftingCatalogue)> = OnceLock::new();
    CATALOGUES.get_or_init(|| {
        let items = ItemCatalogue::load(&data_dir()).expect("items");
        let crafting = CraftingCatalogue::load(&data_dir(), &items).expect("crafting");
        (items, crafting)
    })
}

/// 暗龙冠 (level 10) as 神器 at `star`, every material in the bag.
fn smith(star: u8) -> PlayerState {
    let items = &catalogues().0;
    let mut player = PlayerState {
        gold: 100_000_000,
        numen: 10_000_000,
        ..PlayerState::default()
    };
    let mut piece = items.new_slot("暗龙冠", 1).expect("piece");
    piece.item_class = 4;
    piece.enchant = star;
    player.inventory.craft[0] = Some(piece);
    for (index, (name, count)) in [
        ("强化宝石", 99),
        ("强化幸运符", 5),
        ("强化灵符", 5),
        (STAR_GUARD_ITEM, 5),
    ]
    .into_iter()
    .enumerate()
    {
        player.inventory.bag[index] = Some(items.new_slot(name, count).expect("material"));
    }
    player
}

fn star(player: &PlayerState) -> u8 {
    player.inventory.craft[0].as_ref().expect("piece").enchant
}

fn carried(player: &PlayerState, name: &str) -> u16 {
    let bag = player.inventory.bag.iter().flatten();
    bag.filter(|item| item.name == name)
        .map(|item| item.quantity)
        .sum()
}

/// A seed whose first d100 roll is above every success rate below +15.
fn losing_seed() -> u64 {
    (0..10_000)
        .find(|seed| StdRng::seed_from_u64(*seed).gen_range(1..=100) == 100)
        .expect("losing seed")
}

fn enhance(player: &mut PlayerState, today: i32) -> SourceEquipmentEnhancementOutcome {
    let (items, crafting) = catalogues();
    let mut rng = StdRng::seed_from_u64(losing_seed());
    crafting
        .enhance_source_equipment(player, items, today, &mut rng)
        .expect("enhancement")
}

#[test]
fn the_live_declaration_holds_the_owner_decision() {
    // Arrange
    let value = live();

    // Act
    let changes = parse(&value).expect("live declaration");

    // Assert
    assert_eq!(
        changes,
        EnhancementChanges {
            numen_divisor: 8,
            no_setback_star: 7,
            sure_below_star: 10,
            charge_refinement_gap: false,
            charge_enhancement_gap: true,
        }
    );
}

#[test]
fn a_wrong_declaration_stops_the_server() {
    // Arrange
    let edits: [(&str, serde_json::Value); 8] = [
        ("/schema_version", 2.into()),
        ("/format", "other".into()),
        ("/numen_price/divide_by", 0.into()),
        ("/numen_price/divide_by", 101.into()),
        ("/numen_price/reason", " ".into()),
        ("/no_setback_star/value", 17.into()),
        ("/daily_sure_success/below_star", 17.into()),
        ("/upgrade_charge/refinement_gap", "no".into()),
    ];
    let mut unknown = live();
    unknown["daily_sure_success"]["per_day"] = 2.into();
    let mut missing = live();
    missing.as_object_mut().unwrap().remove("upgrade_charge");

    // Act
    let mut accepted = Vec::new();
    for (pointer, wrong) in edits {
        let mut value = live();
        *value.pointer_mut(pointer).expect("declared field") = wrong;
        if parse(&value).is_ok() {
            accepted.push(pointer);
        }
    }

    // Assert
    assert!(accepted.is_empty(), "accepted {accepted:?}");
    assert!(parse(&unknown).is_err());
    assert!(parse(&missing).is_err());
}

#[test]
fn numen_costs_an_eighth_at_every_star_and_gold_and_gems_stay() {
    // Arrange: factor × level 60 × 神器 (class 4).
    let (items, crafting) = catalogues();
    let definition = items.definition("霜冥刃").expect("level 60 weapon");
    let original_gold = [
        100, 200, 300, 400, 500, 600, 700, 800, 900, 1000, 2000, 3000, 4000, 5000, 6000, 7000,
    ];

    // Act
    let prices: Vec<_> = (0..16)
        .map(|star| {
            crafting
                .enhancement_attempt_cost(definition, 4, star)
                .expect("price")
        })
        .collect();

    // Assert
    for (factor, price) in original_gold.into_iter().zip(prices) {
        let gold = factor * 240;
        assert_eq!(price, (gold, i32::try_from(gold / 10 / 8).unwrap()));
    }
}

#[test]
fn the_first_enhancement_of_a_day_succeeds_and_uses_no_charm_or_pity() {
    // Arrange
    let mut player = smith(5);
    player.equipment_progress.enhance_pity_points = 120;

    // Act
    let first = enhance(&mut player, TODAY);
    let second = enhance(&mut player, TODAY);

    // Assert
    assert_eq!((first.success, first.star_after), (Some(true), 6));
    assert!(!first.luck_charm_consumed && !first.star_guard_consumed);
    assert!(!first.protection_charm_consumed);
    assert_eq!(
        (first.gem_quantity, first.gold_spent, first.numen_spent),
        (6, 4_800, 60)
    );
    assert_eq!(
        first.messages,
        [
            "恭喜你，强化成功！",
            "每日必成已使用，本次强化必定成功；明天0点后再有一次。",
            "强化保底：120/200（满了下一次强化必定成功）",
        ]
    );
    assert_eq!(second.success, Some(false));
    assert!(second.luck_charm_consumed);
    assert_eq!(
        player.equipment_progress.enhance_pity_points, 180,
        "120 + 60 of +6"
    );
}

#[test]
fn the_sure_success_comes_back_after_the_day_boundary() {
    // Arrange
    let mut player = smith(0);

    // Act
    let outcomes: Vec<_> = [TODAY, TODAY, TODAY + 1, TODAY + 1]
        .into_iter()
        .map(|day| enhance(&mut player, day).success)
        .collect();

    // Assert: the losing seed fails every attempt that is not sure.
    assert_eq!(outcomes, [Some(true), Some(false), Some(true), Some(false)]);
}

#[test]
fn a_piece_at_ten_stars_neither_gets_nor_uses_the_sure_success() {
    // Arrange
    let mut ten = smith(10);
    let mut nine = smith(9);

    // Act
    let at_ten = enhance(&mut ten, TODAY);
    let at_nine = enhance(&mut nine, TODAY);

    // Assert
    assert_eq!(at_ten.success, Some(false));
    assert_eq!(ten.enhance_sure_day, 0, "still available for another piece");
    assert_eq!((at_nine.success, star(&nine)), (Some(true), 10));
}

#[test]
fn a_refused_attempt_keeps_the_sure_success() {
    // Arrange
    let mut player = smith(3);
    player.numen = 0;

    // Act
    let outcome = enhance(&mut player, TODAY);

    // Assert
    assert!(!outcome.changed);
    assert_eq!(player.enhance_sure_day, 0);
}

#[test]
fn a_failure_never_takes_a_piece_below_seven_stars() {
    // Arrange
    let without_charms = |from: u8| {
        let mut player = smith(from);
        player.enhance_sure_day = TODAY;
        for slot in 1..4 {
            player.inventory.bag[slot] = None;
        }
        player
    };

    // Act
    let after: Vec<_> = (0..16)
        .map(|from| {
            let mut player = without_charms(from);
            enhance(&mut player, TODAY);
            star(&player)
        })
        .collect();

    // Assert: stars 0..=7 stay; above it the original loss stops at +7.
    assert_eq!(after, [0, 1, 2, 3, 4, 5, 6, 7, 7, 8, 8, 8, 11, 11, 11, 11]);
}

#[test]
fn no_charm_is_used_up_when_a_failure_costs_no_star() {
    // Arrange
    let mut player = smith(7);
    player.enhance_sure_day = TODAY;

    // Act
    let outcome = enhance(&mut player, TODAY);

    // Assert
    assert_eq!((outcome.success, star(&player)), (Some(false), 7));
    assert_eq!(
        (
            carried(&player, "强化灵符"),
            carried(&player, STAR_GUARD_ITEM)
        ),
        (5, 5)
    );
    assert_eq!(
        carried(&player, "强化幸运符"),
        4,
        "the rate was still raised"
    );
}

#[test]
fn the_prompt_and_the_table_state_todays_sure_success() {
    // Arrange
    let (items, crafting) = catalogues();
    let mut player = smith(3);

    // Act
    let before = crafting.enhance_source_equipment_prompt(&player, items, TODAY);
    let table_before = crafting.enhancement_table(&player, TODAY);
    player.enhance_sure_day = TODAY;
    let after = crafting.enhance_source_equipment_prompt(&player, items, TODAY);
    let table_after = crafting.enhancement_table(&player, TODAY);

    // Assert
    let (before, after) = (before.unwrap().unwrap(), after.unwrap().unwrap());
    assert_eq!((before.success_percent, before.failure_regress), (100, 0));
    assert_eq!((after.success_percent, after.failure_regress), (70, 0));
    assert_eq!((before.numen, after.numen), (40, 40));
    assert_eq!(
        (table_before.sure_available, table_after.sure_available),
        (true, false)
    );
    assert_eq!((table_after.rows.len(), table_after.numen_divisor), (16, 8));
    assert_eq!(table_after.rows[11].failure_regress, 3);
    assert_eq!(table_after.rows[9].failure_regress, 1);
}

/// The save of a character who used 每日必成, read by a server from before the
/// rule: the same model without the field, so the field is simply unknown.
#[test]
fn a_rollback_reads_the_save_and_an_old_save_has_an_unused_sure_success() {
    // Arrange
    let mut player = smith(0);
    enhance(&mut player, TODAY);
    let saved = serde_json::to_value(&player).expect("save");
    let old = serde_json::to_value(smith(0)).expect("old save");

    // Act
    let reloaded: PlayerState = serde_json::from_value(saved.clone()).expect("reload");
    let from_old: PlayerState = serde_json::from_value(old.clone()).expect("old reload");

    // Assert: the field stays out of the parts that refuse unknown fields.
    assert_eq!(saved["enhance_sure_day"], TODAY);
    assert!(saved["equipment_progress"]
        .get("enhance_sure_day")
        .is_none());
    assert!(old.get("enhance_sure_day").is_none());
    assert_eq!(
        (reloaded.enhance_sure_day, from_old.enhance_sure_day),
        (TODAY, 0)
    );
}
