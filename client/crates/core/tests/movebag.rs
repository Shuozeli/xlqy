//! 背包内换位/交换/整理 —— 现在通过 `movebag`/`sortbag` server verb 真正落地，
//! FakeBackend 回写快照，交换/移动**持久化**（不再只是光标层）。
mod common;
use common::sim;

#[test]
fn move_to_empty_slot_relocates_item() {
    let mut s = sim();
    s.dispatch("open:Inventory");
    // 拿起 Bag:1 暗龙冠 → 放到空格 Bag:10
    s.dispatch("slotclick:Bag:1");
    s.dispatch("slotclick:Bag:10");

    assert_eq!(s.verbs_sent(), vec!["movebag"]);
    let xlqy_core::ServerAction::Act { arg, idx, .. } = &s.actions_sent()[0] else {
        panic!("bag move must emit an ordinary server action")
    };
    assert_eq!((arg.as_str(), *idx), ("1", 10), "arg=源 idx=目标");

    let inv = s.view().inventory.unwrap();
    assert!(s.view().cursor.is_none(), "服务器完成移动，光标清空");
    assert!(inv.bag[1].item.is_none(), "源格已空");
    assert_eq!(
        inv.bag[10].item.as_ref().unwrap().name,
        "暗龙冠",
        "移动到 Bag:10"
    );
}

#[test]
fn swap_two_filled_slots_persists() {
    let mut s = sim();
    s.dispatch("open:Inventory");
    // 拿起 Bag:0 强化宝石 → 落到已占用的 Bag:1 暗龙冠 → 交换
    s.dispatch("slotclick:Bag:0");
    s.dispatch("slotclick:Bag:1");

    assert_eq!(s.verbs_sent(), vec!["movebag"]);
    assert!(s.view().cursor.is_none(), "交换由服务器完成，光标不再挂物");
    let inv = s.view().inventory.unwrap();
    assert_eq!(
        inv.bag[0].item.as_ref().unwrap().name,
        "暗龙冠",
        "Bag:0 ← 暗龙冠"
    );
    assert_eq!(
        inv.bag[1].item.as_ref().unwrap().name,
        "强化宝石",
        "Bag:1 ← 强化宝石"
    );
}

#[test]
fn held_item_can_be_moved_to_an_empty_slot_on_another_page() {
    let mut s = sim();
    s.dispatch("open:Inventory");
    s.dispatch("slotclick:Bag:0");
    s.dispatch("bagpage:1");
    s.dispatch("slotclick:Bag:45");

    assert_eq!(s.verbs_sent(), vec!["movebag"]);
    let page_two = s.view().inventory.unwrap();
    assert_eq!(page_two.bag_page, 1);
    assert_eq!(page_two.bag[5].index, 45);
    assert_eq!(page_two.bag[5].item.as_ref().unwrap().name, "强化宝石");
    s.dispatch("bagpage:0");
    assert!(s.view().inventory.unwrap().bag[0].item.is_none());
}

#[test]
fn last_page_move_preserves_the_global_slot() {
    let mut s = sim();
    s.dispatch("open:Inventory");
    s.dispatch("slotclick:Bag:0");
    s.dispatch("bagpage:24");
    s.dispatch("slotclick:Bag:999");

    assert_eq!(s.verbs_sent(), vec!["movebag"]);
    let page = s.view().inventory.unwrap();
    assert_eq!(page.bag[39].index, 999);
    assert_eq!(page.bag[39].item.as_ref().unwrap().name, "强化宝石");
    s.dispatch("bagpage:0");
    assert!(s.view().inventory.unwrap().bag[0].item.is_none());
}

#[test]
fn sortbag_compacts_items_to_front() {
    let mut s = sim();
    s.dispatch("open:Inventory");
    // fixture 有物在 0,1,2,5。
    s.dispatch("sortbag");

    assert_eq!(s.verbs_sent(), vec!["sortbag"]);
    let inv = s.view().inventory.unwrap();
    // 整理后全部压到 0..3，回城符搬到 index 3
    let names: Vec<_> = inv
        .bag
        .iter()
        .filter_map(|c| c.item.as_ref().map(|it| it.name.clone()))
        .collect();
    assert_eq!(names, vec!["强化宝石", "暗龙冠", "玄铁剑", "回城符"]);
    assert_eq!(
        inv.bag[3].item.as_ref().unwrap().name,
        "回城符",
        "回城符压到 index 3"
    );
}
