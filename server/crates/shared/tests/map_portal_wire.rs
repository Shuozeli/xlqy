//! `S2cEnterMap.portals` (appended): the map-exit markers of the new map.

use xlqy3_shared::encode::{decode_s2c, encode_s2c};
use xlqy3_shared::models::{MapPortalView, S2cMsg};

fn enter_map(portals: Vec<MapPortalView>) -> S2cMsg {
    S2cMsg::EnterMap {
        map_id: "杭州城".into(),
        x: 600,
        y: 330,
        direction: Some(2),
        npcs: vec![],
        items: vec![],
        pk_mode: 1,
        portals,
    }
}

#[test]
fn enter_map_carries_the_portal_markers() {
    // Arrange
    let portal = MapPortalView {
        x: 612,
        y: 318,
        to: "天目山".into(),
    };

    // Act
    let decoded = decode_s2c(&encode_s2c(&enter_map(vec![portal.clone()]))).expect("decode");

    // Assert
    let S2cMsg::EnterMap { portals, .. } = decoded else {
        panic!("wrong message");
    };
    assert_eq!(portals, [portal]);
}

#[test]
fn enter_map_without_markers_decodes_an_empty_list() {
    // Arrange
    let message = enter_map(vec![]);

    // Act
    let decoded = decode_s2c(&encode_s2c(&message)).expect("decode");

    // Assert
    let S2cMsg::EnterMap { portals, .. } = decoded else {
        panic!("wrong message");
    };
    assert!(portals.is_empty());
}
