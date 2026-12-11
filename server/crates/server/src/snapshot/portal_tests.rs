//! The login baseline lists the map-exit markers (`SnapPortal`).

use std::path::Path;

use xlqy3_shared::models::{MapPortalView, PlayerState};
use xlqy3_shared::proto::wrapper::xlqy3::proto::S2cWrapper;

use crate::snapshot::encode_world_snapshot;

#[test]
fn the_world_snapshot_carries_the_portal_markers() {
    // Arrange
    let player = PlayerState {
        name: "传送者".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "杭州城".into(),
            ..Default::default()
        },
        ..PlayerState::default()
    };
    let items = crate::items::ItemCatalogue::load(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data"),
    )
    .expect("production item catalogue");
    let portals = [MapPortalView {
        x: 612,
        y: 318,
        to: "天目山".into(),
    }];

    // Act
    let buf = encode_world_snapshot(
        &player,
        &[],
        None,
        &crate::world::test_data_with_items(items),
        &portals,
    );

    // Assert
    let wrap = flatbuffers::size_prefixed_root::<S2cWrapper>(&buf).expect("wrapper");
    let snapshot = wrap.msg_as_s2c_world_snapshot().expect("snapshot");
    let listed = snapshot
        .portals()
        .expect("portals")
        .iter()
        .map(|portal| (portal.x(), portal.y(), portal.to().unwrap_or("").to_owned()))
        .collect::<Vec<_>>();
    assert_eq!(listed, [(612, 318, "天目山".to_owned())]);
}
