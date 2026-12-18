//! XLQY 3.0 contract test: direct 神器碎片-to-神器 forging is disabled (`data/v3/equipment_rules.json`).

use rand::rngs::SmallRng;
use rand::SeedableRng;
use xlqy3_shared::models::{ItemSlot, PlayerState};

use super::*;
use crate::equipment_lines::{EquipmentLineCatalogue, UpgradeContext};
use crate::items::ItemCatalogue;

#[test]
fn v3_retires_direct_shard_forging() {
    let data = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let items = ItemCatalogue::load(&data).expect("load items");
    let crafting = crate::crafting::CraftingCatalogue::load(&data, &items).expect("load crafting");
    let lines = EquipmentLineCatalogue::load(&data, &items).expect("load lines");
    let mut player = PlayerState::default();
    player.inventory.craft[0] = Some(ItemSlot::default());
    let plan = ForgePlan {
        craft_index: 0,
        template_id: String::new(),
        name: "神器".into(),
        fragment: "神器碎片",
        fragment_index: 0,
        fragment_count: 15,
        gold: 0,
        numen: 0,
    };
    let mut rng = SmallRng::seed_from_u64(1);
    let err = apply_forge(
        UpgradeContext {
            lines: &lines,
            items: &items,
            crafting: &crafting,
            today: 20_000,
        },
        &mut player,
        &plan,
        &mut rng,
    )
    .expect_err("XLQY 3.0 must reject direct 神器碎片 forging");
    assert!(err.to_string().contains("XLQY 3.0"));
}
