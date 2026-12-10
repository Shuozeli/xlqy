//! 锻造神器: preview, confirm, cost, kept fields and the class-four reroll.
use super::*;
use crate::crafting::CraftingCatalogue;
use crate::equipment_lines::EquipmentLineCatalogue;
use crate::items::ItemCatalogue;
use rand::{rngs::StdRng, SeedableRng};
use std::path::Path;
use std::sync::OnceLock;
use xlqy3_shared::equipment_progression::{RefineLine, RefineStat, RefineTier};

const RICH_GOLD: u64 = 100_000_000;
const RICH_NUMEN: i32 = 10_000_000;

struct Catalogues {
    items: ItemCatalogue,
    crafting: CraftingCatalogue,
    lines: EquipmentLineCatalogue,
}

fn catalogues() -> &'static Catalogues {
    static CATALOGUES: OnceLock<Catalogues> = OnceLock::new();
    CATALOGUES.get_or_init(|| {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let items = ItemCatalogue::load(&data).expect("items");
        Catalogues {
            crafting: CraftingCatalogue::load(&data, &items).expect("crafting"),
            lines: EquipmentLineCatalogue::load(&data, &items).expect("lines"),
            items,
        }
    })
}

fn context() -> UpgradeContext<'static> {
    let cats = catalogues();
    UpgradeContext {
        items: &cats.items,
        crafting: &cats.crafting,
        lines: &cats.lines,
        today: 20_000,
    }
}

/// `name` as a 极品 仙器 with five stars, two gems, a 仙器 roll, a timed
/// effect, a non-roll permanent bit and two 洗练 lines.
fn immortal(name: &str) -> ItemSlot {
    let mut item = catalogues().items.new_slot(name, 1).expect("item");
    item.item_class = IMMORTAL_CLASS;
    item.quality = 4;
    item.enchant = 5;
    item.gem_count = 2;
    item.bound = true;
    item.source_instance_id = 77;
    item.appearance_flags = (1 << 3) | (1 << 22) | (1 << 12) | (1 << 16) | (1 << 8) | (1 << 23);
    item.inlay_stacks = vec![xlqy3_shared::equipment_progression::InlayStack {
        stat: xlqy3_shared::equipment_progression::InlayStat::FireAttack,
        count: 2,
        bonus: 16,
    }];
    item.refine_lines = vec![
        RefineLine {
            stat: RefineStat::FireAttack,
            tier: RefineTier::Gold,
            value: 50,
        },
        RefineLine {
            stat: RefineStat::DodgePercent,
            tier: RefineTier::White,
            value: 1,
        },
    ];
    item
}

fn player_with(item: ItemSlot, fragment: &str, fragments: u16) -> PlayerState {
    let mut player = PlayerState::default();
    player.inventory.craft[0] = Some(item);
    if fragments > 0 {
        player.inventory.bag[0] = Some(
            catalogues()
                .items
                .new_slot(fragment, fragments)
                .expect("fragment"),
        );
    }
    player.wallet.gold = RICH_GOLD;
    player.progress.numen = RICH_NUMEN;
    player
}

#[test]
fn preview_of_a_sixty_level_immortal_weapon_quotes_fragments_gold_and_numen() {
    // Arrange
    let player = player_with(immortal("霜冥刃"), FRAGMENT, 10);

    // Act
    let preview = preview(context(), &player);

    // Assert
    assert_eq!(preview.reject, EquipmentUpgradeReject::None);
    assert_eq!(preview.mode, EquipmentUpgradeMode::ForgeArtifact);
    let current = preview.current.expect("current");
    let target = preview.target.expect("target");
    assert_eq!((current.item_class, target.item_class), (3, 4));
    assert_eq!(current.template_id, target.template_id);
    assert_eq!((preview.gem.as_str(), preview.gem_count), (FRAGMENT, 10));
    assert_eq!(preview.gold_cost, 60 * GOLD_PER_LEVEL);
    assert_eq!(preview.numen_cost, 60 * NUMEN_PER_LEVEL);
    let attack = preview
        .stats
        .iter()
        .find(|row| row.stat == EquipmentUpgradeStat::PhysicalAttack)
        .expect("attack row");
    assert!(attack.after > attack.before, "神器 raises the class score");
}

#[test]
fn confirm_keeps_the_instance_and_rerolls_the_class_four_bits() {
    // Arrange
    let item = immortal("霜冥刃");
    let mut player = player_with(item.clone(), FRAGMENT, 12);
    let plan = forge_plan(context(), &player).expect("plan");

    // Act
    let forged =
        apply_forge(context(), &mut player, &plan, &mut StdRng::seed_from_u64(3)).expect("forge");

    // Assert
    assert_eq!(forged.item_class, ARTIFACT_CLASS);
    assert_eq!(
        (
            forged.name.as_str(),
            forged.quality,
            forged.enchant,
            forged.gem_count,
            forged.bound
        ),
        (item.name.as_str(), 4, 5, 2, true)
    );
    assert_eq!(forged.inlay_stacks, item.inlay_stacks);
    assert_eq!(forged.refine_lines, item.refine_lines);
    assert_eq!(forged.source_instance_id, 77);
    assert_ne!(forged.appearance_flags & (1 << 23), 0, "non-roll bit kept");
    for &range in classes::roll_ranges(ARTIFACT_CLASS) {
        let permanent = forged.appearance_flags & classes::range_mask(range);
        assert_eq!(
            permanent.count_ones(),
            1,
            "one class-four roll in {range:?}"
        );
    }
    assert_eq!(forged.wear, forged.wear_max);
    assert!(forged.wear_max > item.wear_max);
    assert_eq!(player.inventory.craft[0].as_ref(), Some(&forged));
    assert_eq!(player.inventory.bag[0].as_ref().unwrap().quantity, 2);
    assert_eq!(player.wallet.gold, RICH_GOLD - 60 * GOLD_PER_LEVEL);
    let ledger = player
        .welfare
        .pending_grants
        .last()
        .expect("forge ledger row");
    assert_eq!(ledger.source, format!("{SOURCE_FORGE}:{}", plan.name));
    assert_eq!(ledger.gold, -i64::try_from(60 * GOLD_PER_LEVEL).unwrap());
    assert_eq!(ledger.numen, -i64::from(60 * NUMEN_PER_LEVEL));
    assert_eq!(ledger.items, [(FRAGMENT.to_owned(), 10)]);
    assert_eq!(player.progress.numen, RICH_NUMEN - 60 * NUMEN_PER_LEVEL);
}

#[test]
fn forging_keeps_inlay_stacks_and_non_roll_bits() {
    let item = immortal("霜冥刃");
    let definition = catalogues().items.definition("霜冥刃").unwrap();

    // Act
    let forged = forged_item(&item, definition, 1 << 5).expect("forged");

    // Assert
    assert_eq!(forged.inlay_stacks, item.inlay_stacks);
    assert_eq!(forged.appearance_flags, (1 << 5) | (1 << 23));
}

#[test]
fn seventy_level_items_need_the_seventy_level_fragment() {
    // Arrange
    let player = player_with(immortal("古锭刀"), FRAGMENT, 10);

    // Act
    let rejection = forge_plan(context(), &player).expect_err("wrong fragment");

    // Assert
    assert_eq!(rejection.kind, EquipmentUpgradeReject::GemShort);
    assert_eq!(rejection.message, format!("{HIGH_FRAGMENT}不足10个"));
}

#[test]
fn only_immortal_equipment_and_mounts_can_be_forged() {
    // Arrange
    let mut artifact = immortal("霜冥刃");
    artifact.item_class = ARTIFACT_CLASS;
    let player = player_with(artifact, FRAGMENT, 10);

    // Act
    let rejection = forge_plan(context(), &player).expect_err("already 神器");

    // Assert
    assert_eq!(
        (rejection.kind, rejection.message.as_str()),
        (EquipmentUpgradeReject::NotForgeable, NOT_FORGEABLE)
    );
}

#[test]
fn an_immortal_mount_forges_too() {
    // Arrange
    let mut mount = catalogues().items.new_slot("灵风", 1).expect("mount");
    mount.item_class = IMMORTAL_CLASS;
    let mut player = player_with(mount, FRAGMENT, 10);
    let plan = forge_plan(context(), &player).expect("mount plan");

    // Act
    let forged = apply_forge(context(), &mut player, &plan, &mut StdRng::seed_from_u64(1))
        .expect("forge mount");

    // Assert
    assert_eq!((forged.kind, forged.item_class), (7, ARTIFACT_CLASS));
}

#[test]
fn gold_and_numen_shortfalls_reject_in_order() {
    // Arrange
    let mut poor = player_with(immortal("霜冥刃"), FRAGMENT, 10);
    poor.wallet.gold = 0;
    let mut numenless = player_with(immortal("霜冥刃"), FRAGMENT, 10);
    numenless.progress.numen = 0;

    // Act
    let gold = forge_plan(context(), &poor).expect_err("gold");
    let numen = forge_plan(context(), &numenless).expect_err("numen");

    // Assert
    assert_eq!(gold.kind, EquipmentUpgradeReject::GoldShort);
    assert_eq!(numen.kind, EquipmentUpgradeReject::NumenShort);
}
