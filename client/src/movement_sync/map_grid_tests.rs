use super::MapGrid;

#[test]
fn new_authoritative_map_clears_the_previous_visuals_before_fetch() {
    // Arrange
    let mut grid = MapGrid {
        loaded_for: "试炼幻境".into(),
        img: "old-background".into(),
        world_w: 12_800.0,
        tile_names: vec!["old-tile".into()],
        tile_indices: vec![1],
        fetching: false,
        ..Default::default()
    };
    grid.blocked.insert((1, 2));

    // Act
    let should_fetch = grid.begin_fetch("杭州城");

    // Assert
    assert!(should_fetch);
    assert!(grid.fetching);
    assert!(grid.loaded_for.is_empty());
    assert!(grid.img.is_empty());
    assert_eq!(grid.world_w, 0.0);
    assert!(grid.tile_names.is_empty());
    assert!(grid.tile_indices.is_empty());
    assert!(grid.blocked.is_empty());
}
