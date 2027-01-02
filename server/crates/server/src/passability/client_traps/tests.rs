#![cfg(test)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde_json::Value;
use uuid::Uuid;

use super::{decode, load, SourceTrapQuad};
use crate::passability::{load_catalogue, PassGrid, PassabilityMap, LOW_OBST, MAP_OBST};

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

fn obstacle_grids() -> &'static HashMap<String, PassGrid> {
    static GRIDS: OnceLock<HashMap<String, PassGrid>> = OnceLock::new();
    GRIDS.get_or_init(|| {
        let root = data_dir().join("maps/obstacles");
        load_catalogue(&data_dir().join("world_tables.fbs"), &root)
            .expect("selected obstacle grids")
    })
}

fn declaration() -> Value {
    let path = data_dir().join("maps/client_traps/catalogue.json");
    serde_json::from_slice(&std::fs::read(path).expect("versioned client trap declaration"))
        .expect("well-formed client trap declaration")
}

fn decode_value(value: &Value) -> anyhow::Result<HashMap<String, Vec<SourceTrapQuad>>> {
    decode(
        &serde_json::to_vec(value).expect("serializable test mutation"),
        obstacle_grids(),
    )
}

fn synthetic_map(values: Vec<u16>) -> PassabilityMap {
    let mut map = PassabilityMap::new();
    map.insert_test_map("synthetic", 8, 4, values);
    map
}

fn small_trap(x: i32, y: i32) -> SourceTrapQuad {
    SourceTrapQuad {
        vertices: [[x, y - 4], [x - 4, y], [x, y + 4], [x + 4, y]],
        script: String::new(),
    }
}

struct TemporaryData {
    root: PathBuf,
}

impl TemporaryData {
    fn new(include_corrupt_traps: bool) -> Self {
        use xlqy3_shared::world_tables_fb as fb;
        let root = std::env::temp_dir().join(format!("xlqy-client-trap-test-{}", Uuid::new_v4()));
        let obstacles = root.join("maps/obstacles");
        std::fs::create_dir_all(&obstacles).expect("temporary obstacle directory");
        std::fs::write(obstacles.join("synthetic.obs"), [0_u8; 64])
            .expect("temporary obstacle cells");

        let mut b = flatbuffers::FlatBufferBuilder::new();
        let name = Some(b.create_string("synthetic"));
        let file = Some(b.create_string("synthetic.obs"));
        let rec = fb::ObstacleMapRecordTable::create(
            &mut b,
            &fb::ObstacleMapRecordTableArgs {
                name,
                cols: 8,
                rows: 4,
                byte_length: 64,
                file,
                ..Default::default()
            },
        );
        let maps = Some(b.create_vector(&[rec]));
        let obst = fb::ObstacleCatalogueTable::create(
            &mut b,
            &fb::ObstacleCatalogueTableArgs {
                version: 2,
                map_count: 1,
                maps,
                ..Default::default()
            },
        );
        let client_traps = include_corrupt_traps.then(|| {
            fb::ClientTrapCatalogueTable::create(
                &mut b,
                &fb::ClientTrapCatalogueTableArgs {
                    version: 1,
                    source_fnv1a64: 0xDEAD_BEEF,
                    ..Default::default()
                },
            )
        });
        let wt = fb::WorldTables::create(
            &mut b,
            &fb::WorldTablesArgs {
                schema_version: fb::WORLD_TABLES_SCHEMA_VERSION,
                obstacles: Some(obst),
                client_traps,
                ..Default::default()
            },
        );
        b.finish(wt, Some("XWT1"));
        std::fs::write(root.join("world_tables.fbs"), b.finished_data())
            .expect("temporary world_tables.fbs");
        Self { root }
    }
}

impl Drop for TemporaryData {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.root).expect("remove owned temporary test data");
    }
}

#[test]
fn selected_client_geometry_matches_hangzhou_and_taihu_not_server_portals() {
    // Arrange
    let map = PassabilityMap::load(&data_dir());

    // Act
    let hangzhou = &map.client_traps["杭州城"];
    let taihu = &map.client_traps["太湖"];

    // Assert
    assert_eq!(map.client_traps.len(), 93);
    assert!(map.client_traps["灵材秘境"].is_empty());
    assert_eq!(
        hangzhou[0].vertices,
        [[386, 239], [235, 314], [384, 389], [535, 314]]
    );
    assert_eq!(taihu.len(), 1);
    assert_eq!(
        taihu[0].vertices,
        [[10063, 7949], [9884, 8038], [10073, 8133], [10252, 8044]]
    );
    assert!(taihu[0].contains(10073, 8038));
    assert!(!taihu[0].contains(25313, 18991));
}

#[test]
fn source_quad_includes_boundary_and_rejects_outside_point() {
    // Arrange
    let quad = small_trap(64, 16);

    // Act
    let centre = quad.contains(64, 16);
    let boundary = quad.contains(60, 16);
    let outside = quad.contains(59, 16);

    // Assert
    assert!(centre);
    assert!(boundary);
    assert!(!outside);
}

#[test]
fn assistant_line_rejects_a_client_trap_at_an_eight_unit_sample() {
    // Arrange
    let mut map = synthetic_map(vec![0; 32]);
    map.client_traps
        .insert("synthetic".into(), vec![small_trap(64, 16)]);

    // Act
    let clear = map.is_source_assistant_attack_line_clear("synthetic", 32, 16, 128, 16);

    // Assert
    assert!(!clear);
}

#[test]
fn source_pathfinder_does_not_treat_a_loaded_client_trap_as_an_obstacle() {
    // Arrange
    let mut map = synthetic_map(vec![0; 32]);
    map.client_traps
        .insert("synthetic".into(), vec![small_trap(96, 16)]);

    // Act
    let route = map.find_source_path("synthetic", 32, 16, 160, 16, false);

    // Assert
    let route = route.expect("obstacle-only source path");
    assert!(route.waypoints.contains(&(96, 16)));
}

#[test]
fn assistant_line_does_not_sample_the_trap_at_its_endpoint() {
    // Arrange
    let mut map = synthetic_map(vec![0; 32]);
    map.client_traps
        .insert("synthetic".into(), vec![small_trap(128, 16)]);

    // Act
    let clear = map.is_source_assistant_attack_line_clear("synthetic", 32, 16, 128, 16);

    // Assert
    assert!(clear);
}

#[test]
fn assistant_line_ignores_low_obstacle_but_rejects_map_obstacle() {
    // Arrange
    let mut low_values = vec![0; 32];
    low_values[1] = LOW_OBST;
    let low_map = synthetic_map(low_values);
    let mut blocked_values = vec![0; 32];
    blocked_values[1] = MAP_OBST;
    let blocked_map = synthetic_map(blocked_values);

    // Act
    let low_clear = low_map.is_source_assistant_attack_line_clear("synthetic", 32, 16, 128, 16);
    let blocked_clear =
        blocked_map.is_source_assistant_attack_line_clear("synthetic", 32, 16, 128, 16);

    // Assert
    assert!(low_clear);
    assert!(!blocked_clear);
}

#[test]
fn source_missing_trap_sections_retain_zero_default_origin_collision() {
    // Arrange
    let map = PassabilityMap::load(&data_dir());
    let missing = &map.client_traps["五行山山洞三"];
    let zero_defaults = map
        .client_traps
        .values()
        .flat_map(|quads| quads.iter())
        .filter(|quad| quad.vertices == [[0, 0]; 4])
        .count();

    // Act
    let origin_collides = missing.iter().any(|quad| quad.contains(0, 0));
    let neighboring_point_collides = missing.iter().any(|quad| quad.contains(1, 0));

    // Assert
    assert_eq!(missing.len(), 2);
    assert_eq!(missing[0].vertices, [[0, 0]; 4]);
    assert_eq!(missing[1].vertices, [[0, 0]; 4]);
    assert!(origin_collides);
    assert!(!neighboring_point_collides);
    assert_eq!(zero_defaults, 17);
}

#[test]
fn missing_client_catalogue_fails_attack_line_closed_without_disabling_pathfinding() {
    // Arrange
    let mut map = synthetic_map(vec![0; 32]);
    map.client_traps.remove("synthetic");

    // Act
    let line_clear = map.is_source_assistant_attack_line_clear("synthetic", 32, 16, 160, 16);
    let route = map.find_source_path("synthetic", 32, 16, 160, 16, false);

    // Assert
    assert!(!line_clear);
    assert!(route.is_some());
}

#[test]
fn absent_client_catalogue_file_is_a_load_error() {
    // Arrange
    let path = data_dir().join("maps/client_traps/not-present.json");

    // Act
    let result = load(&path, obstacle_grids());

    // Assert
    assert!(result.is_err());
}

#[test]
fn production_loader_retains_obstacle_movement_but_closes_los_if_client_catalogue_is_missing() {
    // Arrange
    let fixture = TemporaryData::new(false);

    // Act
    let map = PassabilityMap::load(&fixture.root);

    // Assert
    assert_eq!(map.map_count(), 1);
    assert!(map.is_passable("synthetic", 32, 16, false));
    assert!(!map.is_source_assistant_attack_line_clear("synthetic", 32, 16, 160, 16));
}

#[test]
fn production_loader_retains_obstacle_movement_but_closes_los_if_client_catalogue_is_corrupt() {
    // Arrange
    let fixture = TemporaryData::new(true);

    // Act
    let map = PassabilityMap::load(&fixture.root);

    // Assert
    assert_eq!(map.map_count(), 1);
    assert!(map.is_passable("synthetic", 32, 16, false));
    assert!(!map.is_source_assistant_attack_line_clear("synthetic", 32, 16, 160, 16));
}

#[test]
fn unsupported_client_catalogue_version_is_rejected() {
    // Arrange
    let mut value = declaration();
    value["version"] = 2.into();

    // Act
    let result = decode_value(&value);

    // Assert
    assert!(result.is_err());
}

#[test]
fn client_catalogue_requires_every_obstacle_map() {
    // Arrange
    let mut value = declaration();
    value["maps"].as_array_mut().unwrap().pop();

    // Act
    let result = decode_value(&value);

    // Assert
    assert!(result.is_err());
}

#[test]
fn client_catalogue_rejects_wrong_map_dimensions() {
    // Arrange
    let mut value = declaration();
    value["maps"][0]["width_px"] = 64.into();

    // Act
    let result = decode_value(&value);

    // Assert
    assert!(result.is_err());
}

#[test]
fn client_catalogue_rejects_noncontiguous_source_indices() {
    // Arrange
    let mut value = declaration();
    value["maps"][0]["traps"][0]["source_index"] = 1.into();

    // Act
    let result = decode_value(&value);

    // Assert
    assert!(result.is_err());
}

#[test]
fn client_catalogue_rejects_a_modified_missing_section_default() {
    // Arrange
    let mut value = declaration();
    let missing = value["maps"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .flat_map(|map| map["traps"].as_array_mut().unwrap())
        .find(|trap| trap["section_present"] == false)
        .expect("17 source missing sections");
    missing["quad"][0][0] = 1.into();

    // Act
    let result = decode_value(&value);

    // Assert
    assert!(result.is_err());
}

#[test]
fn client_catalogue_rejects_malformed_json() {
    // Arrange
    let raw = b"{ not JSON";

    // Act
    let result = decode(raw, obstacle_grids());

    // Assert
    assert!(result.is_err());
}

#[test]
fn runtime_loader_rejects_even_structurally_valid_geometry_changes() {
    // Arrange
    let bytes = std::fs::read(data_dir().join("world_tables.fbs")).unwrap();
    let (fnv, catalogue) =
        crate::world_tables_fbs::world_passability::decode_client_traps(&bytes).unwrap();

    // Act
    let result = super::validate_with_pin(fnv ^ 1, catalogue, obstacle_grids());

    // Assert
    let error = result.expect_err("runtime catalogue integrity check");
    assert!(format!("{error:#}").contains("fingerprint differs"));
}
