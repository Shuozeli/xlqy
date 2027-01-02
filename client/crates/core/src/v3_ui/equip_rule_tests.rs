//! Unit tests for `equip_rule` matching all 7 equipment slots & server parity.

use super::*;
use crate::equipment_progression::{InlayStack, InlayStat};
use crate::world::{ItemDef, ItemInstance, ItemReq};

fn equip_inst(i: i64, def_id: &str, equip_slot: i64, tier: i64) -> ItemInstance {
    ItemInstance {
        i,
        definition_id: def_id.into(),
        name: def_id.into(),
        qty: 1,
        equippable: true,
        equip_slot,
        item_class: tier,
        ..Default::default()
    }
}

fn def(id: &str, kind: ItemKind, level: i64) -> ItemDef {
    ItemDef {
        definition_id: id.into(),
        name: id.into(),
        kind,
        req: ItemReq {
            level,
            ..Default::default()
        },
        ..Default::default()
    }
}

#[test]
fn canonical_slot_mapping_matches_server_for_all_seven_slots() {
    let cases = [
        (ItemKind::Weapon, 6, 0),
        (ItemKind::Hat, 0, 1),
        (ItemKind::Adorn, 1, 2),
        (ItemKind::Cloth, 4, 3),
        (ItemKind::Wrist, 3, 4),
        (ItemKind::Ring, 2, 5),
        (ItemKind::Shoes, 5, 6),
    ];
    for (kind, src_kind, bit_idx) in cases {
        let expected = 1u16 << bit_idx;
        assert_eq!(canonical_item_kind_bit(kind), expected, "{kind:?}");
        assert_eq!(canonical_equip_slot_kind_bit(src_kind), expected, "src={src_kind}");
    }
    assert_eq!(canonical_item_kind_bit(ItemKind::Pet), 0);
    assert_eq!(canonical_item_kind_bit(ItemKind::Mount), 0);
    assert_eq!(canonical_equip_slot_kind_bit(7), 0);
    assert_eq!(canonical_equip_slot_kind_bit(8), 0);
}

#[test]
fn preview_bag_filter_counts_respects_slots_level_affixes_and_protections() {
    let defs = vec![
        def("sword_80", ItemKind::Weapon, 80),
        def("ring_40", ItemKind::Ring, 40),
        def("hat_60", ItemKind::Hat, 60),
        def("pet_fox", ItemKind::Pet, 1),
    ];
    let mut kept_gold = equip_inst(0, "sword_80", 6, 0);
    kept_gold.v3_innate_affixes = vec!["★ 天生：攻击吸血 +6%".into()];
    let junk_ring = equip_inst(1, "ring_40", 2, 0);
    let mut inlaid_hat = equip_inst(2, "hat_60", 0, 0);
    inlaid_hat.inlay_stacks = vec![InlayStack {
        stat: InlayStat::ALL[0],
        count: 1,
        bonus: 10,
    }];
    let mut bound_hat = equip_inst(3, "hat_60", 0, 0);
    bound_hat.bound = true;
    let pet = equip_inst(4, "pet_fox", 8, 4);
    let ore = ItemInstance {
        i: 5,
        name: "铁矿石".into(),
        qty: 50,
        ..Default::default()
    };
    let bag = vec![kept_gold, junk_ring, inlaid_hat, bound_hat, pet, ore];

    let rule = UiEquipFilterRule::preset_keep_immortal_plus();
    assert_eq!(preview_bag_filter_counts(&bag, &defs, &rule), (3, 1));

    // Only keep rings via slot_mask bit 5 (ring)
    let mut ring_only = UiEquipFilterRule::preset_keep_all();
    ring_only.slot_mask = 1 << 5;
    // inlaid_hat & bound_hat are always protected; junk_ring matches ring slot; kept_gold is sword -> recycled!
    assert_eq!(preview_bag_filter_counts(&bag, &defs, &ring_only), (3, 1));

    // Affix mask for lifesteal (bit 4)
    let mut lifesteal_rule = UiEquipFilterRule {
        match_mode: 1,
        tier_mask: TIER_MASK_EXPLICIT | ALL_TIERS_MASK,
        affix_mask: canonical_affix_bit("lifesteal").unwrap(),
        affix_require_gold: true,
        ..UiEquipFilterRule::preset_keep_all()
    };
    assert_eq!(preview_bag_filter_counts(&bag, &defs, &lifesteal_rule), (3, 1));
    lifesteal_rule.min_level = 90;
    assert_eq!(preview_bag_filter_counts(&bag, &defs, &lifesteal_rule), (2, 2));
}
