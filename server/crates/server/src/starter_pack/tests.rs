//! XLQY 3.0 starter pack contract tests (`data/v3/economy.json`).
//!
//! Verifies:
//! - Single currency 「钱」 starter grant: `100,000` (10万钱), zero 元宝 (`item_gold == 0`)
//! - Starter pet, 飞升丹 chain, 3× 经验丹, permanent `土地卷轴` & `秘境卷轴`
//! - Zero free legacy 50-tier 仙器 set and zero free maxed 60-tier mount.

use super::contents::{START_GOLD, START_ITEM_GOLD};
use super::open::contents_for_items;
use crate::items::ItemCatalogue;

fn data_dir() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

#[test]
fn v3_starter_money_is_100k_with_zero_yuanbao() {
    assert_eq!(START_GOLD, 100_000);
    assert_eq!(START_ITEM_GOLD, 0);
}

#[test]
fn v3_starter_pack_grants_pet_scrolls_and_pills_with_no_legacy_gear_or_mount() {
    let items = ItemCatalogue::load(&data_dir()).expect("items");
    let granted = contents_for_items(&items).expect("starter pack contents");
    let names: Vec<&str> = granted.iter().map(|i| i.name.as_str()).collect();
    assert!(names.contains(&"一次飞升丹"), "missing ascension pill");
    assert!(names.contains(&"经验丹"), "missing exp pills");
    assert!(names.contains(&"土地卷轴"), "missing 土地卷轴");
    assert!(names.contains(&"秘境卷轴"), "missing 秘境卷轴");
    assert_eq!(
        granted
            .iter()
            .find(|i| i.name == "经验丹")
            .unwrap()
            .quantity,
        3
    );
    assert_eq!(granted.len(), 5, "expected pet + ascension + 2 scrolls + exp pills");
    assert!(granted.iter().all(|i| i.bound), "starter pack items must be bound");
}
