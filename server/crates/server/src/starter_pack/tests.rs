//! XLQY 3.0 starter pack contract tests (`data/v3/economy.json`).
//!
//! Verifies:
//! - Single currency 「钱」 starter grant: `100,000` (10万钱), zero 元宝 (`item_gold == 0`)
//! - Complete Lv50 starter 8-piece equipment set (starter 法器 tier, bound, 0 stars) for all 6 profession×gender combos
//! - Starter Lv60 sect mount (starter 法器 tier, mount_tier=0, no maxed refines)
//! - Starter pet, 飞升丹 chain, 3× 经验丹, permanent `土地卷轴` & `秘境卷轴`.

use rand::rngs::SmallRng;
use rand::SeedableRng;
use xlqy3_shared::models::{Gender, PlayerState, Profession};

use super::contents::{profession_set, START_GOLD, START_ITEM_GOLD};
use super::mount::MountRules;
use super::open::{contents_for, contents_for_items};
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
fn v3_starter_pack_base_items_grant_pet_scrolls_and_pills() {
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

#[test]
fn v3_starter_pack_grants_lv50_starter_set_and_starter_mount_for_all_professions_and_genders() {
    let data = data_dir();
    let items = ItemCatalogue::load(&data).expect("items");
    let pet_mount = crate::pet_mount::test_rules_shared();
    let mut lines =
        crate::equipment_lines::EquipmentLineCatalogue::load(&data, &items).expect("lines");
    lines.install_mount_lines(pet_mount, &items).expect("mount lines");
    let refine =
        crate::equipment_progression::refine::RefineRules::load(&data, &items).expect("refine");
    let rules = MountRules {
        items: &items,
        lines: &lines,
        refine: &refine,
        pet_mount,
    };
    let mut rng = SmallRng::seed_from_u64(42);

    for profession in [Profession::Buddhist, Profession::Scholar, Profession::Taoist] {
        for gender in [Gender::Male, Gender::Female] {
            let player = PlayerState {
                name: format!("starter-{profession:?}-{gender:?}"),
                profession,
                gender,
                ..PlayerState::default()
            };
            let granted = contents_for(&player, &rules, &mut rng).expect("starter pack");
            let expected_set = profession_set(profession, gender).expect("profession set");

            // 8 Lv50 pieces + 1 starter mount + 5 base items = 14 items total
            assert_eq!(
                granted.len(),
                14,
                "expected 8 Lv50 gear + 1 mount + 5 base items for {profession:?}/{gender:?}"
            );
            for (slot_idx, expected_name) in expected_set.equipment.iter().enumerate() {
                let piece = &granted[slot_idx];
                assert_eq!(piece.name, *expected_name);
                assert_eq!(piece.item_class, 1, "starter Lv50 gear must be 法器 starter tier");
                assert_eq!(piece.enchant, 0, "starter Lv50 gear starts at +0");
                assert!(piece.bound && piece.identified);
                assert_eq!(piece.wear, piece.wear_max);
            }
            let mount = &granted[8];
            assert!(
                rules.is_sect_mount(mount, profession),
                "slot 8 must be starter sect mount for {profession:?}, got {}",
                mount.name
            );
            assert_eq!(mount.item_class, 1, "starter mount must be 法器 starter tier, not maxed 神器");
            assert_eq!(mount.mount_tier, 0, "starter mount starts at tier 0");
            assert!(mount.refine_lines.is_empty(), "starter mount has no maxed refines");
            assert!(mount.bound);
        }
    }
}
