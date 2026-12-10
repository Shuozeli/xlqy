use super::*;
use rand::{rngs::StdRng, SeedableRng};
use std::path::Path;
use std::sync::OnceLock;
use xlqy3_shared::equipment_progression::{
    InlayStack, InlayStat, RefineLine, RefineStat, RefineTier,
};

struct Fixtures {
    items: ItemCatalogue,
    rules: RecycleRules,
}

fn fixtures() -> &'static Fixtures {
    static FIXTURES: OnceLock<Fixtures> = OnceLock::new();
    FIXTURES.get_or_init(|| {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let items = ItemCatalogue::load(&data).expect("items");
        let rules = RecycleRules::load(&data, &items).expect("recycle rules");
        Fixtures { items, rules }
    })
}

fn ctx() -> RecycleContext<'static> {
    RecycleContext {
        rules: &fixtures().rules,
        items: &fixtures().items,
        today: 20_800,
    }
}

fn make_gear(class: i32, identified: bool) -> ItemSlot {
    let mut item = fixtures().items.new_source_slot("霜冥刃", 1).unwrap();
    item.item_class = class;
    item.identified = identified;
    item.bound = false;
    item
}

#[test]
fn production_recycle_declaration_loads_all_four_classes() {
    let f = fixtures();
    assert_eq!(f.rules.classes.len(), 4);
    assert_eq!(f.rules.rule_for(1).unwrap().enhance_gem_ppm, 1_000);
    assert_eq!(f.rules.daily_caps.enhance_gem, 2);
}

#[test]
fn protected_items_are_skipped_and_unidentified_above_mortal_are_recycled() {
    let mut player = PlayerState::default();
    // Mortal (class 0) -> skipped.
    player.inventory.bag[0] = Some(make_gear(0, true));
    // Unidentified 法器 (class 1) -> recyclable!
    player.inventory.bag[1] = Some(make_gear(1, false));
    // Bound 宝器 -> skipped.
    let mut bound_gear = make_gear(2, true);
    bound_gear.bound = true;
    player.inventory.bag[2] = Some(bound_gear);
    // Enchanted 宝器 -> skipped.
    let mut enchanted = make_gear(2, true);
    enchanted.enchant = 1;
    player.inventory.bag[3] = Some(enchanted);
    // Inlaid 宝器 -> skipped.
    let mut inlaid = make_gear(2, true);
    inlaid.inlay_stacks.push(InlayStack {
        stat: InlayStat::Life,
        count: 1,
        bonus: 100,
    });
    player.inventory.bag[4] = Some(inlaid);
    // Refined 仙器 -> skipped.
    let mut refined = make_gear(3, true);
    refined.refine_lines.push(RefineLine {
        stat: RefineStat::FireAttack,
        tier: RefineTier::Blue,
        value: 15,
    });
    player.inventory.bag[5] = Some(refined);
    // Clean 神器 (class 4) -> recyclable when mask includes bit 3.
    player.inventory.bag[6] = Some(make_gear(4, true));

    let preview = state(ctx(), &player, 0b1111, String::new());
    assert_eq!(preview.count_class1, 1);
    assert_eq!(preview.count_class2, 0);
    assert_eq!(preview.count_class3, 0);
    assert_eq!(preview.count_class4, 1);
    assert_eq!(preview.preview_items, 2);
    assert_eq!(preview.preview_gold, 51_000);
    assert_eq!(preview.preview_numen, 151);

    let mut rng = StdRng::seed_from_u64(7);
    let outcome = execute(ctx(), &mut player, 0b1111, &mut rng);
    assert_eq!(outcome.recycled_count, 2);
    // Only the 5 protected weapons remain in the bag; the 2 recycled ones are gone.
    let remaining_weapons = player
        .inventory
        .bag
        .iter()
        .flatten()
        .filter(|i| i.name == "霜冥刃")
        .count();
    assert_eq!(remaining_weapons, 5);
    assert!(player
        .inventory
        .bag
        .iter()
        .flatten()
        .any(|i| i.name == "神器碎片"));
    // All protected items remain untouched.
    assert!(player.inventory.bag[0].is_some());
    assert!(player.inventory.bag[2].is_some());
    assert!(player.inventory.bag[3].is_some());
    assert!(player.inventory.bag[4].is_some());
    assert!(player.inventory.bag[5].is_some());
    // 神器 guarantees 1 fragment.
    assert!(outcome
        .items
        .iter()
        .any(|(name, qty)| name == "神器碎片" && *qty >= 1));
}

/// A bag holding one clean 神器 in slot 0 and bound (unrecyclable) gear in
/// every other slot.
fn full_bag_with_one_artifact() -> PlayerState {
    let mut player = PlayerState::default();
    for slot in player.inventory.bag.iter_mut() {
        let mut bound = make_gear(2, true);
        bound.bound = true;
        *slot = Some(bound);
    }
    player.inventory.bag[0] = Some(make_gear(4, true));
    player
}

/// A seed whose 神器 recycle yields at least two different items.
fn two_output_seed() -> u64 {
    (0..10_000)
        .find(|seed| {
            let mut player = PlayerState::default();
            player.inventory.bag[0] = Some(make_gear(4, true));
            let outcome = execute(
                ctx(),
                &mut player,
                0b1000,
                &mut StdRng::seed_from_u64(*seed),
            );
            outcome.items.len() >= 2
        })
        .expect("a two-output seed")
}

#[test]
fn recycle_with_no_room_for_the_outputs_refuses_and_keeps_everything() {
    // Arrange: the recycled 神器 frees one slot, but two outputs need two.
    let seed = two_output_seed();
    let mut player = full_bag_with_one_artifact();
    let before = player.clone();

    // Act
    let outcome = execute(ctx(), &mut player, 0b1000, &mut StdRng::seed_from_u64(seed));

    // Assert
    assert_eq!(outcome.recycled_count, 0);
    assert!(
        outcome.message.starts_with("背包已满"),
        "{}",
        outcome.message
    );
    assert_eq!(player.inventory.bag, before.inventory.bag);
    assert_eq!(player.wallet.gold, before.wallet.gold);
    assert_eq!(player.progress.numen, before.progress.numen);
    assert_eq!(
        player.equipment_progress.recycle_refine_stones_today,
        before.equipment_progress.recycle_refine_stones_today
    );
    assert!(player.welfare.pending_grants.is_empty());
}

#[test]
fn recycle_gold_stops_at_max_gold_and_reports_only_the_credit() {
    // Arrange: one clean 神器 near the 2,100,000,000 cap.
    let mut player = PlayerState::default();
    player.inventory.bag[0] = Some(make_gear(4, true));
    player.wallet.gold = crate::shop::SOURCE_MAX_GOLD - 100;
    let mut rng = StdRng::seed_from_u64(7);

    // Act
    let outcome = execute(ctx(), &mut player, 0b1111, &mut rng);

    // Assert
    assert_eq!(outcome.recycled_count, 1);
    assert_eq!(player.wallet.gold, crate::shop::SOURCE_MAX_GOLD);
    assert_eq!(outcome.gold, 100);
    let ledger = player
        .welfare
        .pending_grants
        .last()
        .expect("recycle ledger row");
    assert_eq!(ledger.gold, 100);
}
