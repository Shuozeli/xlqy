use xlqy3_shared::{
    encode::{decode_s2c, encode_s2c},
    models::S2cMsg,
};

#[test]
fn placement_direction_round_trips_all_facings_and_legacy_absence() {
    for direction in (0..8).map(Some).chain([None]) {
        // Arrange
        let message = S2cMsg::EnterMap {
            map_id: "试炼幻境".into(),
            x: 6090,
            y: 7145,
            direction,
            npcs: vec![],
            items: vec![],
            pk_mode: 1,
            portals: vec![],
        };
        // Act
        let result = decode_s2c(&encode_s2c(&message)).expect("placement round trip");
        // Assert
        let S2cMsg::EnterMap {
            direction: actual, ..
        } = result
        else {
            panic!("wrong message")
        };
        assert_eq!(actual, direction);
    }
}

#[test]
fn malformed_placement_direction_fails_closed() {
    for direction in [8, 255] {
        // Arrange
        let message = S2cMsg::EnterMap {
            map_id: "试炼幻境".into(),
            x: 6090,
            y: 7145,
            direction: Some(direction),
            npcs: vec![],
            items: vec![],
            pk_mode: 1,
            portals: vec![],
        };
        // Act
        let result = decode_s2c(&encode_s2c(&message));
        // Assert
        assert!(result.is_err());
    }
}
