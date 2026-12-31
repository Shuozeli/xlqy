//! Nothing is ever unidentified in 3.0 (owner, 2026-12-26). Saves written
//! before that still hold the flag.

use xlqy3_shared::models::ItemSlot;
use xlqy3_shared::v3::equipment::V3EquipmentItem;

#[test]
fn a_save_with_an_unidentified_item_loads_and_forgets_the_flag() {
    // Arrange
    let mut old = serde_json::to_value(ItemSlot {
        name: "金鳞刀".into(),
        quantity: 1,
        wear: 40,
        wear_max: 100,
        ..Default::default()
    })
    .unwrap();
    old["identified"] = false.into();

    // Act
    let item: ItemSlot = serde_json::from_value(old).expect("an old item loads");

    // Assert
    assert_eq!((item.name.as_str(), item.wear), ("金鳞刀", 40));
    assert!(serde_json::to_value(&item).unwrap().get("identified").is_none());
}

#[test]
fn a_save_with_3_0_equipment_from_before_loads() {
    // Arrange
    let old = r#"{"item_uid":7,"name":"金鳞刀","slot_kind":0,"tier":"mortal","level":30,
        "enhance_stars":0,"identified":true,"affixes":[],"temp_enchant":null}"#;

    // Act
    let piece: V3EquipmentItem = serde_json::from_str(old).expect("an old piece loads");

    // Assert
    assert_eq!((piece.item_uid, piece.level), (7, 30));
}
