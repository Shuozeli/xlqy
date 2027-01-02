use super::*;
use rand::{rngs::StdRng, SeedableRng};
use std::path::Path;
use std::sync::OnceLock;

struct Fixtures {
    items: ItemCatalogue,
    crafting: CraftingCatalogue,
}

fn fixtures() -> &'static Fixtures {
    static FIXTURES: OnceLock<Fixtures> = OnceLock::new();
    FIXTURES.get_or_init(|| {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let items = ItemCatalogue::load(&data).expect("items");
        let crafting = CraftingCatalogue::load(&data, &items).expect("crafting");
        Fixtures { items, crafting }
    })
}

fn ctx() -> DecomposeContext<'static> {
    DecomposeContext {
        crafting: &fixtures().crafting,
        items: &fixtures().items,
        today: 20_800,
    }
}

/// 金鳞刀: 分解.txt rolls 孔雀石 (5%) else 兔毛 (always).
fn blade(class: i32) -> ItemSlot {
    let mut item = fixtures().items.new_source_slot("金鳞刀", 1).unwrap();
    item.item_class = class;
    item.bound = false;
    item
}

fn player_with(items: Vec<ItemSlot>) -> PlayerState {
    let mut player = PlayerState {
        level: 60,
        ..PlayerState::default()
    };
    for (index, item) in items.into_iter().enumerate() {
        player.inventory.bag[index] = Some(item);
    }
    player.inventory.normalize_source_item_order();
    player
}

fn count(player: &PlayerState, name: &str) -> u32 {
    player
        .inventory
        .bag
        .iter()
        .flatten()
        .filter(|item| item.name == name)
        .map(|item| u32::from(item.quantity))
        .sum()
}

#[test]
fn decompose_all_turns_eligible_bag_equipment_into_its_source_materials() {
    // Arrange
    let mut player = player_with(vec![blade(0), blade(1)]);
    let mut rng = StdRng::seed_from_u64(7);

    // Act
    let outcome = decompose_all(ctx(), &mut player, &mut rng);

    // Assert
    assert_eq!(outcome.decomposed, 2);
    assert_eq!(count(&player, "金鳞刀"), 0);
    let gained: u32 = outcome.materials.iter().map(|(_, n)| n).sum();
    assert_eq!(gained, count(&player, "兔毛") + count(&player, "孔雀石"));
    assert_eq!(gained, 2, "兔毛 always wins when 孔雀石 misses");
    assert!(outcome.message.starts_with("已分解 2 件装备，获得材料："), "{}", outcome.message);
}

#[test]
fn batch_decomposition_keeps_class_and_groups_material_quality() {
    let mut item = blade(1);
    item.quality = 3;
    let mut player = player_with(vec![item]);
    let result = decompose_all(ctx(), &mut player, &mut StdRng::seed_from_u64(7));
    assert_eq!(result.decomposed, 1);
    let output = player.inventory.bag.iter().flatten().next().unwrap();
    assert_eq!((output.kind, output.item_class, output.quality), (10, 1, 2));
}

#[test]
fn protected_artifact_and_underlevel_equipment_is_kept() {
    // Arrange
    let mut bound = blade(1);
    bound.bound = true;
    let mut enhanced = blade(1);
    enhanced.enchant = 1;
    let artifact = blade(4);
    let mut player = player_with(vec![bound, enhanced, artifact, blade(3)]);
    player.level = 39; // 仙器 needs (3 + 1) * 10

    // Act
    let outcome = decompose_all(ctx(), &mut player, &mut StdRng::seed_from_u64(1));

    // Assert
    assert_eq!(outcome.decomposed, 0);
    assert_eq!(count(&player, "金鳞刀"), 4);
}

#[test]
fn auto_recycle_takes_only_matching_equipment_received_after_enabling() {
    // Arrange: one blade already in the bag when 自动回收 is switched on.
    let mut player = player_with(vec![blade(1)]);
    set_auto(
        &mut player,
        AutoRecycleRequest {
            enabled: true,
            max_level: 0,
            class_mask: 0b0010, // 法器 only
        },
    );
    let catalogue = &fixtures().items;
    crate::inventory::receive_source_item_to_bag(&mut player.inventory, catalogue, blade(1)).unwrap();
    crate::inventory::receive_source_item_to_bag(&mut player.inventory, catalogue, blade(2)).unwrap();

    // Act
    let outcome = auto_recycle_new_items(ctx(), &mut player, &mut StdRng::seed_from_u64(3))
        .expect("the new 法器 is decomposed");
    let again = auto_recycle_new_items(ctx(), &mut player, &mut StdRng::seed_from_u64(3));

    // Assert: the old 法器 and the new 宝器 stay.
    assert_eq!(outcome.decomposed, 1);
    assert!(outcome.message.starts_with("自动回收："), "{}", outcome.message);
    assert_eq!(count(&player, "金鳞刀"), 2);
    assert!(again.is_none());
}

#[test]
fn an_unknown_saved_version_reads_as_disabled() {
    // Arrange
    let mut player = player_with(Vec::new());
    set_auto(
        &mut player,
        AutoRecycleRequest {
            enabled: true,
            max_level: 0,
            class_mask: 0b1111,
        },
    );
    player.equipment_progress.auto_recycle.version = 99;
    player.equipment_progress.auto_recycle.seen_instance_id = 0;
    crate::inventory::receive_source_item_to_bag(&mut player.inventory, &fixtures().items, blade(1))
        .unwrap();

    // Act
    let outcome = auto_recycle_new_items(ctx(), &mut player, &mut StdRng::seed_from_u64(3));

    // Assert
    assert!(outcome.is_none());
    assert!(!auto_request(&player).enabled);
    assert_eq!(count(&player, "金鳞刀"), 1);
}

#[test]
fn the_level_and_class_filter_keep_what_it_excludes() {
    // Arrange
    let filter = DecomposeFilter {
        max_level: 40,
        class_mask: 0b0010, // 法器 only
    };
    let any_level = DecomposeFilter {
        max_level: 0,
        class_mask: 0b0010,
    };

    // Act
    let taken = [
        filter.takes(&blade(1), 40),
        filter.takes(&blade(1), 41),
        filter.takes(&blade(0), 10),
        any_level.takes(&blade(1), 90),
        DecomposeFilter::ALL.takes(&blade(4), 10),
    ];

    // Assert
    assert_eq!(taken, [true, false, false, true, false]);
}

#[test]
fn auto_recycle_settings_round_trip_through_the_versioned_save() {
    // Arrange
    let mut player = player_with(Vec::new());
    set_auto(
        &mut player,
        AutoRecycleRequest {
            enabled: true,
            max_level: 50,
            class_mask: 0b0011,
        },
    );

    // Act
    let saved = serde_json::to_string(&player.equipment_progress).unwrap();
    let loaded: xlqy3_shared::equipment_progression::EquipmentProgress =
        serde_json::from_str(&saved).unwrap();

    // Assert
    assert!(saved.contains("\"auto_recycle\""), "{saved}");
    assert_eq!(loaded.auto_recycle.version, AUTO_RECYCLE_VERSION);
    assert_eq!(
        auto_request(&PlayerState {
            equipment_progress: loaded.into(),
            ..PlayerState::default()
        }),
        AutoRecycleRequest {
            enabled: true,
            max_level: 50,
            class_mask: 0b0011,
        }
    );
}
