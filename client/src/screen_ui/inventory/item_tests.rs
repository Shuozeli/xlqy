use super::*;

fn item(name: &str, equip_kind: Option<u8>) -> ItemView {
    ItemView {
        name: name.into(),
        icon: String::new(),
        qty: 1,
        enchant: 0,
        item_class: 0,
        has_v3_enchant: false,
        equip_kind,
        equippable: equip_kind.is_some(),
        usable: false,
    }
}

#[test]
fn only_equipment_without_a_picture_looks_like_equipment() {
    // Arrange
    let items = [
        item("玄铁剑", Some(6)),
        item("齐天大圣", Some(8)),
        item("追风", Some(7)),
        item("金蟾珠", None),
        item("百花玉露丸", None),
    ];

    // Act
    let drawn = items.each_ref().map(stand_in);

    // Assert
    assert_eq!(drawn, [Some(InvIcon::EqWeapon), None, None, None, None]);
}

/// Items whose picture is in no original client found so far.
const NEVER_FOUND: [&str; 7] = [
    "/item/任务/虎皮_2.img",
    "/item/任务/相思鐲_2.img",
    "/item/任务/一只女鞋_2.img",
    "/item/任务/金蟾珠_2.img",
    "/item/任务/璇玑图_2.img",
    "/item/任务/丹凤锦佩_2.img",
    "/item/其他/百花玉露丸_2.img",
];

#[test]
fn every_item_has_its_original_picture() {
    // Arrange: the icon tools list the picture of every item, found or missing.
    let mapping: serde_json::Value =
        serde_json::from_str(include_str!("../../../../tools/item-icon-mapping.json")).unwrap();
    let of = |list: &str| mapping[list].as_array().unwrap().clone();
    let pictures = [of("entries"), of("missing")].concat();

    // Act
    let bare: Vec<_> = pictures
        .iter()
        .filter(|picture| {
            crate::package_assets::registry_path(picture["id"].as_str().unwrap()).is_none()
        })
        .map(|picture| picture["virtual_path"].as_str().unwrap())
        .collect();

    // Assert
    assert_eq!(pictures.len(), 1154);
    assert_eq!(bare, NEVER_FOUND);
}
