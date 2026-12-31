//! XLQY 3.0 contract test: permanent 洗练石 rerolling is disabled (`data/v3/equipment_rules.json`).

use rand::rngs::SmallRng;
use rand::SeedableRng;
use xlqy3_shared::equipment_refine::EquipmentRefineReject;
use xlqy3_shared::models::{ItemSlot, PlayerState};

use super::*;
use crate::items::ItemCatalogue;

#[test]
fn v3_retires_permanent_refine_rolls() {
    let data = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let items = ItemCatalogue::load(&data).expect("load items");
    let rules = RefineRules::load(&data, &items).expect("load refine rules");
    let mut player = PlayerState::default();
    let mut item = ItemSlot::default();
    item.name = "闪电刀".into();
    item.item_class = 3;
    item.source_instance_id = 1;
    player.inventory.craft[0] = Some(item);
    let mut rng = SmallRng::seed_from_u64(1);

    let err = roll(
        RefineContext {
            rules: &rules,
            today: 20_000,
        },
        &mut player,
        None,
        0,
        &mut rng,
    )
    .expect_err("XLQY 3.0 must reject permanent refine rolls");
    assert_eq!(err.0, EquipmentRefineReject::NotRefinable);
    assert!(err.1.contains("XLQY 3.0"));
}
