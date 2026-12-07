//! 物品 tooltip = 静态 ItemDef(目录) ⋈ ItemSlot(实例)。显示属性按原版依次
//! 计算品质、认主与强化，需求达标与否对比角色 —— 全断言结构化 state。
mod common;
use common::sim;
use xlqy_core::{EquipSlot, ItemKind, SlotRef};

#[test]
fn shop_shelf_hint_carries_full_definition_wear() {
    // Arrange (SHOP-09: KmItem::Load sets m_Wear = m_WearMax)
    let mut world = xlqy_core::WorldSnapshot::default();
    world.item_defs = std::sync::Arc::new(vec![xlqy_core::world::ItemDef {
        definition_id: "item-铁剑".into(),
        name: "铁剑".into(),
        kind: ItemKind::Weapon,
        equip_slot: 6,
        stats: xlqy_core::ItemStats {
            durability_max: 40,
            ..Default::default()
        },
        ..Default::default()
    }]);

    // Act
    let tooltip = xlqy_core::item_definition_tooltip(&world, "item-铁剑").expect("shelf hint");

    // Assert
    assert_eq!((tooltip.wear, tooltip.wear_max), (40, 40));
}

#[test]
fn equipment_tooltip_merges_def_and_instance() {
    let s = sim();
    let t = s.tooltip(SlotRef::Bag(1)).expect("暗龙冠有 tooltip");
    assert_eq!(t.name, "暗龙冠");
    assert_eq!(t.kind, ItemKind::Hat);
    assert_eq!(t.equip_slot, Some(EquipSlot::Head));
    // 原版 hover 展示实例实际属性，而不是裸图鉴值。
    assert_eq!(t.defend, [40, 22, 0, 0, 0, 0]);
    assert_eq!(t.accuracy, 12);
    assert_eq!(t.life, 142);
    // 实例修饰
    assert_eq!(t.enchant, 5);
    assert_eq!((t.wear, t.wear_max), (90, 100));
    assert!(t.bound, "认主");
    assert_eq!(t.quality, 3);
    // 本作规则（用户，2026-12-07）：强化不加等级要求，5 星的 Lv8 头盔仍是 Lv8
    // （原版 DrawHint/CanEquip 是 Lv8 + 5×2 = Lv18）。
    assert_eq!((t.req_level, t.req_strength), (8, 20));
    assert!(t.req_met, "Lv8、力量 30 的角色满足 Lv8、力量 20");
}

#[test]
fn requirement_unmet_flags_false() {
    let s = sim();
    let t = s.tooltip(SlotRef::Bag(2)).expect("玄铁剑");
    assert_eq!(t.name, "玄铁剑");
    assert_eq!(t.attack, [40, 0, 0, 0, 0, 0]);
    assert_eq!(t.req_level, 10);
    assert!(!t.req_met, "角色 Lv8 < 需求 Lv10 → 不满足");
}

#[test]
fn tooltip_follows_the_item_after_equip() {
    let mut s = sim();
    s.dispatch("open:Inventory");
    s.dispatch("slotclick:Bag:1"); // 拿起暗龙冠
    s.dispatch("slotclick:Equip:0"); // 装到头
                                     // 现在 tooltip 从装备槽解析，仍是暗龙冠 + 同样的实例修饰
    let t = s
        .tooltip(SlotRef::Equip(EquipSlot::Head))
        .expect("头槽有暗龙冠");
    assert_eq!(t.name, "暗龙冠");
    assert_eq!(t.enchant, 5);
    assert_eq!(t.defend[0], 40);
    // 背包该格已空 → 无 tooltip
    assert!(s.tooltip(SlotRef::Bag(1)).is_none());
}

#[test]
fn non_equipment_has_no_equip_slot() {
    let s = sim();
    let gem = s.tooltip(SlotRef::Bag(0)).expect("强化宝石");
    assert_eq!(gem.kind, ItemKind::Gem);
    assert_eq!(gem.equip_slot, None, "材料不可装备");
    assert_eq!(gem.attack, [0; 6]);
    assert!(gem.req_met);
}

#[test]
fn empty_slot_has_no_tooltip() {
    let s = sim();
    assert!(s.tooltip(SlotRef::Bag(20)).is_none(), "空格无 tooltip");
}

#[test]
fn item_view_carries_enchant_badge() {
    let mut s = sim();
    s.dispatch("open:Inventory");
    let inv = s.view().inventory.unwrap();
    assert_eq!(
        inv.bag[1].item.as_ref().unwrap().enchant,
        5,
        "暗龙冠 +5 徽标"
    );
    assert_eq!(inv.bag[2].item.as_ref().unwrap().enchant, 0);
}

// 原版每个物品窗口都用同一条 OnMouseMove 规则取 m_HintItem，再在 Draw 里
// DrawHint（Shop.cpp:182/123、Store.cpp:133、SeeItem.cpp:82,89、Equip.cpp:345）。
// 商店的 m_ItemList 由 Load(FileName) 装入未强化的基础 KmItem，所以商店 hint
// 走的是同一段 DrawHintPos，只是没有实例修饰。
#[test]
fn shop_entry_exposes_the_source_hint_built_from_its_resolved_definition() {
    use xlqy_core::{ItemDef, ItemKind, ItemReq, ShopEntry, ShopSnap, UiModel, WorldSnapshot};
    // Arrange
    let world = WorldSnapshot {
        item_defs: vec![ItemDef {
            definition_id: "item/shop-hat".into(),
            name: "暗龙冠".into(),
            kind: ItemKind::Hat,
            req: ItemReq {
                level: 8,
                ..Default::default()
            },
            ..Default::default()
        }].into(),
        shop: Some(ShopSnap {
            items: vec![ShopEntry {
                item_id: "item/shop-hat".into(),
                item_name: "暗龙冠".into(),
                available: true,
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    // Act
    let shop = xlqy_core::project_shop(&UiModel::default(), &world).unwrap();
    // Assert
    let hint = shop.items[0].tooltip.as_ref().expect("商店物品必须有 hint");
    assert_eq!(hint.name, "暗龙冠");
    assert_eq!(hint.kind, ItemKind::Hat);
    // 货架物品是未强化的基础物品，需求等级不叠加星级。
    assert_eq!(hint.enchant, 0);
    assert_eq!(hint.req_level, 8);
}

#[test]
fn shop_entry_without_a_unique_definition_has_no_hint() {
    use xlqy_core::{ItemDef, ShopEntry, ShopSnap, UiModel, WorldSnapshot};
    for ids in [vec!["item/other"], vec!["item/dup", "item/dup"]] {
        // Arrange: 缺失或歧义的身份不得借用别的物品来画 hint。
        let world = WorldSnapshot {
            item_defs: ids
                .iter()
                .map(|id| ItemDef {
                    definition_id: (*id).into(),
                    name: "同名物品".into(),
                    ..Default::default()
                })
                .collect::<Vec<_>>()
                .into(),
            shop: Some(ShopSnap {
                items: vec![ShopEntry {
                    item_id: "item/dup".into(),
                    item_name: "同名物品".into(),
                    available: true,
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        // Act
        let shop = xlqy_core::project_shop(&UiModel::default(), &world).unwrap();
        // Assert
        assert!(shop.items[0].tooltip.is_none(), "{ids:?}");
    }
}
