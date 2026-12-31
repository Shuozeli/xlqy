#![cfg(test)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use uuid::Uuid;

use super::{apply_patch, grid_fingerprint, load, PatchSpec, PATCHES};
use crate::passability::{load_catalogue, CollisionClass, PassGrid, PassabilityMap, MAP_OBST};

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

fn obstacle_grids() -> &'static HashMap<String, PassGrid> {
    static GRIDS: OnceLock<HashMap<String, PassGrid>> = OnceLock::new();
    GRIDS.get_or_init(|| {
        let root = data_dir().join("maps/obstacles");
        load_catalogue(&data_dir().join("world_tables.fbs"), &root)
            .expect("source server obstacles")
    })
}

#[test]
fn selected_client_obstacle_view_validates_all_maps_and_loads_nine_overrides() {
    // Arrange
    let catalogue = data_dir().join("world_tables.fbs");

    // Act
    let overrides = load(&catalogue, obstacle_grids()).expect("selected client obstacles");

    // Assert
    assert_eq!(overrides.len(), 9);
    assert_eq!(
        PATCHES
            .iter()
            .map(|patch| patch.changed_cells)
            .sum::<usize>(),
        1_588
    );
    for patch in PATCHES {
        assert_eq!(
            grid_fingerprint(&overrides[patch.name]),
            patch.client_fnv1a64
        );
    }
}

#[test]
fn assistant_line_uses_client_opening_where_server_marks_a_wall() {
    // Arrange
    let map = PassabilityMap::load(&data_dir());
    let point = (2_848, 816); // 七星洞二层 selected client cell (44,25)

    // Act
    let clear = map.is_source_assistant_attack_line_clear(
        "七星洞二层",
        point.0,
        point.1,
        point.0 + 8,
        point.1,
    );

    // Assert
    assert_eq!(
        map.collision_at("七星洞二层", point.0, point.1),
        CollisionClass::MapObstacle
    );
    assert_eq!(
        map.client_obstacle_overrides.as_ref().unwrap()["七星洞二层"]
            .collision_at(point.0, point.1),
        CollisionClass::Passable
    );
    assert!(clear);
}

#[test]
fn assistant_line_uses_client_wall_where_server_marks_passable_ground() {
    // Arrange
    let map = PassabilityMap::load(&data_dir());
    let point = (4_256, 2_416); // 桐柏山 selected client cell (66,75)

    // Act
    let clear =
        map.is_source_assistant_attack_line_clear("桐柏山", point.0, point.1, point.0 + 8, point.1);

    // Assert
    assert_eq!(
        map.collision_at("桐柏山", point.0, point.1),
        CollisionClass::Passable
    );
    assert_eq!(
        map.client_obstacle_overrides.as_ref().unwrap()["桐柏山"].collision_at(point.0, point.1),
        CollisionClass::MapObstacle
    );
    assert!(!clear);
}

#[test]
fn server_pathfinding_ignores_a_client_only_wall() {
    // Arrange
    let mut map = PassabilityMap::new();
    map.insert_test_map("synthetic", 8, 4, vec![0; 32]);
    let mut client = PassGrid::from_values(8, 4, vec![0; 32]);
    client.values[1] = MAP_OBST;
    map.client_obstacle_overrides
        .as_mut()
        .unwrap()
        .insert("synthetic".into(), client);

    // Act
    let route = map.find_source_path("synthetic", 32, 16, 160, 16, false);

    // Assert
    assert!(route
        .expect("server obstacle path")
        .waypoints
        .contains(&(96, 16)));
}

#[test]
fn missing_client_obstacle_view_closes_assistant_line_but_not_movement() {
    // Arrange
    let mut map = PassabilityMap::new();
    map.insert_test_map("synthetic", 8, 4, vec![0; 32]);
    map.client_obstacle_overrides = None;

    // Act
    let clear = map.is_source_assistant_attack_line_clear("synthetic", 32, 16, 160, 16);

    // Assert
    assert!(!clear);
    assert!(map.is_passable("synthetic", 32, 16, false));
}

#[test]
fn missing_client_obstacle_declaration_is_rejected() {
    // Arrange
    let path = data_dir().join("maps/obstacles/not-present.json");

    // Act
    let result = load(&path, obstacle_grids());

    // Assert
    assert!(result.is_err());
}

#[test]
fn changed_client_obstacle_declaration_is_rejected() {
    // Arrange: both a mutated source FNV1a-64 pin and a corrupted FlatBuffer fail closed.
    let bytes = std::fs::read(data_dir().join("world_tables.fbs")).unwrap();
    let (fnv, catalogue) =
        crate::world_tables_fbs::world_passability::decode_client_obstacles(&bytes).unwrap();

    // Act
    let result = super::validate(fnv ^ 1, catalogue, obstacle_grids());

    // Assert
    assert!(format!("{:#}", result.unwrap_err()).contains("fingerprint differs"));

    let mut corrupted = bytes;
    corrupted[0] ^= 0xff;
    let path =
        std::env::temp_dir().join(format!("xlqy-obstacle-catalogue-{}.fbs", Uuid::new_v4()));
    std::fs::write(&path, corrupted).unwrap();
    let corrupt_err = load(&path, obstacle_grids());
    std::fs::remove_file(&path).unwrap();
    assert!(corrupt_err.is_err());
}

#[test]
fn damaged_sparse_client_patch_is_rejected() {
    // Arrange
    let original = &PATCHES[0];
    let invalid = PatchSpec {
        name: original.name,
        source_archive: original.source_archive,
        archive_sha256: original.archive_sha256,
        virtual_path: original.virtual_path,
        server_sha256: original.server_sha256,
        client_sha256: original.client_sha256,
        server_fnv1a64: original.server_fnv1a64,
        client_fnv1a64: original.client_fnv1a64,
        changed_cells: original.changed_cells,
        packed: "not valid base64",
    };

    // Act
    let result = apply_patch(&obstacle_grids()[original.name], &invalid);

    // Assert
    assert!(result.is_err());
}

#[test]
fn taishan_archive_provenance_records_patch_winner_with_identical_base_bytes() {
    // Arrange
    let patch = PATCHES.iter().find(|patch| patch.name == "泰山").unwrap();

    // Act
    let selected = patch.source_archive;

    // Assert
    assert_eq!(selected, "map1.big");
    assert_eq!(
        patch.client_sha256,
        "5a2fe2af5cfe0fa6c5907d03ecfaf416e590703110743530c8074c6b26191ec1"
    );
}
