use super::*;
use crate::items::ItemCatalogue;
use rand::{rngs::StdRng, SeedableRng};
use std::path::Path;
use std::sync::OnceLock;

struct Fixtures {
    items: ItemCatalogue,
    rules: InlayRules,
}

fn fixtures() -> &'static Fixtures {
    static FIXTURES: OnceLock<Fixtures> = OnceLock::new();
    FIXTURES.get_or_init(|| {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let items = ItemCatalogue::load(&data).expect("items");
        let rules = InlayRules::load(&data, &items).expect("inlay rules");
        Fixtures { items, rules }
    })
}

fn ctx() -> InlayContext<'static> {
    InlayContext {
        rules: &fixtures().rules,
        today: 20_800,
    }
}

#[test]
fn production_inlay_declaration_loads_all_nineteen_gems() {
    let f = fixtures();
    assert_eq!(f.rules.stats.len(), 19);
    for stat in InlayStat::ALL {
        let rule = f.rules.rule_for(stat).expect("rule exists");
        assert!(f.items.definition(&rule.gem).is_some());
    }
    let mut rng = StdRng::seed_from_u64(42);
    for _ in 0..50 {
        let gem = f.rules.roll_random_gem(&mut rng).expect("rolled gem");
        assert!(f.items.definition(gem).is_some());
    }
}

#[test]
fn exponential_cost_and_uncapped_additive_stacking_work_on_equipment_and_mounts() {
    let f = fixtures();
    let mut player = PlayerState::default();
    let mut weapon = f.items.new_source_slot("霜冥刃", 1).unwrap();
    weapon.identified = true;
    player.inventory.craft[0] = Some(weapon);

    // FireAttack base_cost = 5 -> stack 0 costs 5, stack 1 costs 10, stack 2 costs 20 (total 35).
    player.inventory.bag[0] = Some(f.items.new_source_slot("火攻宝石", 20).unwrap());
    player.inventory.bag[1] = Some(f.items.new_source_slot("火攻宝石", 15).unwrap());

    let r1 = apply(ctx(), &mut player, InlayStat::FireAttack).expect("stack 1");
    assert_eq!((r1.cost, r1.new_stacks, r1.total_bonus), (5, 1, 8));

    let r2 = apply(ctx(), &mut player, InlayStat::FireAttack).expect("stack 2");
    assert_eq!((r2.cost, r2.new_stacks, r2.total_bonus), (10, 2, 16));

    // Spans remaining 5 in bag[0] + 15 in bag[1].
    let r3 = apply(ctx(), &mut player, InlayStat::FireAttack).expect("stack 3");
    assert_eq!((r3.cost, r3.new_stacks, r3.total_bonus), (20, 3, 24));
    assert_eq!(count_bag_gems(&player, "火攻宝石", 20_800), 0);

    // Stack 4 requires 40 gems -> rejected with GemShort.
    let err = apply(ctx(), &mut player, InlayStat::FireAttack).unwrap_err();
    assert_eq!(err.0, EquipmentInlayReject::GemShort);

    // Mounts (kind == 7) can also be inlaid with no cap.
    let mut mount = ItemSlot {
        name: "白龙马".into(),
        quantity: 1,
        kind: 7,
        identified: true,
        ..ItemSlot::default()
    };
    player.inventory.craft[0] = Some(mount.clone());
    player.inventory.bag[0] = Some(f.items.new_source_slot("生命宝石", 7).unwrap());
    assert_eq!(apply(ctx(), &mut player, InlayStat::Life).unwrap().cost, 1);
    assert_eq!(apply(ctx(), &mut player, InlayStat::Life).unwrap().cost, 2);
    let m3 = apply(ctx(), &mut player, InlayStat::Life).unwrap();
    assert_eq!((m3.cost, m3.new_stacks, m3.total_bonus), (4, 3, 300));
    mount = player.inventory.craft[0].clone().unwrap();
    assert_eq!(item_bonuses(&mount).life, 300);
}
