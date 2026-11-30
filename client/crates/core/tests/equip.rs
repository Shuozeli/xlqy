//! 装备栏展示 + 背包↔装备移动（cursor-as-container），asserted on ViewState.
mod common;
use common::sim;
use xlqy_core::SlotRef;

#[test]
fn equip_from_bag_moves_item_into_slot() {
    let mut s = sim();
    s.dispatch("open:Inventory");

    // baseline: head empty, 暗龙冠 sits in bag slot 1
    let inv = s.view().inventory.unwrap();
    assert!(inv.equip[0].item.is_none(), "头槽初始为空");
    assert_eq!(inv.bag[1].item.as_ref().unwrap().name, "暗龙冠");

    // pick up bag:1 → drop onto equip:0 (head)
    s.dispatch("slotclick:Bag:1");
    s.dispatch("slotclick:Equip:0");

    assert_eq!(s.verbs_sent(), vec!["equip"]);
    let inv = s.view().inventory.unwrap();
    assert_eq!(
        inv.equip[0].item.as_ref().unwrap().name,
        "暗龙冠",
        "头槽=暗龙冠"
    );
    assert!(inv.bag[1].item.is_none(), "背包该格已空");
    assert!(s.view().cursor.is_none(), "光标已放下");
}

#[test]
fn holding_an_item_shows_its_source_slot_empty() {
    let mut s = sim();
    s.dispatch("open:Inventory");
    s.dispatch("slotclick:Bag:1"); // lift 暗龙冠 onto cursor

    let v = s.view();
    let cur = v.cursor.expect("光标应持物");
    assert_eq!(cur.name, "暗龙冠");
    assert_eq!(cur.source, SlotRef::Bag(1));
    assert!(v.inventory.unwrap().bag[1].item.is_none(), "源格渲染为空");
    assert!(s.actions_sent().is_empty(), "拿起是本地操作，不发服务器");
}

#[test]
fn wrong_equipment_target_is_rejected_without_dropping_the_cursor_item() {
    let mut s = sim();
    s.dispatch("open:Inventory");
    s.dispatch("slotclick:Bag:1"); // 暗龙冠 only targets head:0
    s.dispatch("slotclick:Equip:7"); // weapon

    assert!(s.actions_sent().is_empty());
    let cursor = s
        .view()
        .cursor
        .expect("wrong target must keep the item held");
    assert_eq!(cursor.name, "暗龙冠");
    assert_eq!(cursor.source, SlotRef::Bag(1));
}

#[test]
fn unequip_returns_item_to_bag() {
    let mut s = sim();
    s.dispatch("open:Inventory");
    // equip first
    s.dispatch("slotclick:Bag:2"); // 玄铁剑 (weapon, slot 7)
    s.dispatch("slotclick:Equip:7");
    assert_eq!(
        s.view().inventory.unwrap().equip[7]
            .item
            .as_ref()
            .unwrap()
            .name,
        "玄铁剑"
    );
    s.clear_sent();

    // now unequip: pick from equip:7 → drop into an empty bag slot (2 is now free)
    s.dispatch("slotclick:Equip:7");
    s.dispatch("slotclick:Bag:2");

    assert_eq!(s.verbs_sent(), vec!["unequip"]);
    let inv = s.view().inventory.unwrap();
    assert!(inv.equip[7].item.is_none(), "武器槽已空");
    assert_eq!(inv.bag[2].item.as_ref().unwrap().name, "玄铁剑", "回到背包");
}
