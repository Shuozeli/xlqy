//! 产品背包在保留原版 8×5 可见区的前提下扩展为25 页。
mod common;
use common::{sim, world};
use xlqy_core::{ItemInstance, Sim};

#[test]
fn default_inventory_is_first_of_twenty_five_pages() {
    let mut s = sim();
    s.dispatch("open:Inventory");
    let inv = s.view().inventory.unwrap();
    assert_eq!(inv.bag_page, 0);
    assert_eq!(inv.bag_pages, 25);
    assert_eq!(inv.bag.len(), 40);
    assert_eq!(inv.bag[0].index, 0);
    assert_eq!(inv.bag[0].item.as_ref().unwrap().name, "强化宝石");
    assert_eq!(
        inv.bag[0].item.as_ref().unwrap().icon,
        "item-visual/test/强化宝石"
    );
}

#[test]
fn page_command_projects_stable_global_slots() {
    let mut snapshot = world();
    snapshot.bag.push(ItemInstance {
        i: 45,
        name: "跨页验证物品".into(),
        qty: 1,
        ..Default::default()
    });
    let mut s = Sim::new(snapshot);
    s.dispatch("open:Inventory");
    s.dispatch("bagpage:1");

    let inv = s.view().inventory.unwrap();
    assert_eq!(inv.bag_page, 1);
    assert_eq!(inv.bag[0].index, 40);
    assert_eq!(inv.bag[5].index, 45);
    assert_eq!(inv.bag[5].item.as_ref().unwrap().name, "跨页验证物品");
    assert!(s.actions_sent().is_empty(), "兼容命令不发服务器");
}

#[test]
fn pages_cover_all_product_slots_without_overlap() {
    let mut s = sim();
    s.dispatch("open:Inventory");
    let first = s.view().inventory.unwrap().bag;
    assert_eq!(first[0].item.as_ref().unwrap().name, "强化宝石");
    assert!(first.iter().all(|cell| (0..40).contains(&cell.index)));
    for page in 0..25 {
        s.dispatch(&format!("bagpage:{page}"));
        let bag = s.view().inventory.unwrap().bag;
        assert_eq!(bag.len(), 40);
        for (offset, cell) in bag.iter().enumerate() {
            assert_eq!(cell.index, page * 40 + offset as i64);
        }
    }
}

#[test]
fn out_of_range_page_is_rejected_without_changing_state() {
    let mut s = sim();
    s.dispatch("open:Inventory");
    s.dispatch("bagpage:3");
    s.dispatch("bagpage:25");
    assert_eq!(s.view().inventory.unwrap().bag_page, 3);
    assert!(s.actions_sent().is_empty());
}
