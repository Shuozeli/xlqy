use super::*;

fn placement(name: &str, x: i32, y: i32) -> Placement {
    Placement {
        name: name.to_owned(),
        x,
        y,
        behavior: 0,
    }
}

fn repository() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

#[test]
fn a_declared_rename_replaces_only_the_name_and_keeps_the_overlay() {
    // Arrange
    let current = [
        placement("铁铺掌柜", 1, 2),
        placement("游戏推广员", 3, 4),
        Placement {
            behavior: 2,
            ..placement("三叶花魔", 5, 6)
        },
    ];
    let declared = [placement("铁铺掌柜", 1, 2), placement("活动大使", 3, 4)];

    // Act
    let wanted = renamed(&current, &declared).unwrap();

    // Assert
    let names: Vec<&str> = wanted.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["铁铺掌柜", "活动大使", "三叶花魔"]);
    assert_eq!((wanted[1].x, wanted[1].y), (3, 4));
}

#[test]
fn matching_names_need_no_rewrite() {
    // Arrange
    let current = [placement("活动大使", 3, 4)];

    // Act
    let wanted = renamed(&current, &current);

    // Assert
    assert!(wanted.is_none());
}

#[test]
fn a_placement_at_another_position_is_not_renamed() {
    // Arrange: count/position drift is not a rename; only aligned rows are.
    let current = [placement("游戏推广员", 3, 4), placement("渡者", 7, 8)];
    let declared = [
        placement("活动大使", 3, 5),
        placement("渡者", 7, 8),
        placement("玲珑宝盒", 9, 9),
    ];

    // Act
    let wanted = renamed(&current, &declared);

    // Assert
    assert!(wanted.is_none());
}

#[test]
fn production_typed_maps_carry_the_declared_npc_names() {
    // Arrange
    let root = repository();

    // Act
    let drift = mismatches(
        &root.join("assets"),
        &root.join("data/monsters/by_map.json"),
    )
    .expect("compare typed maps with by_map.json");

    // Assert: e.g. 杭州城 must list 活动大使, not the source 游戏推广员.
    assert!(drift.is_empty(), "{drift:#?}");
}
