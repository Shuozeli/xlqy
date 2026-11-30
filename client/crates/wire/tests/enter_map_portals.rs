//! `S2cEnterMap.portals`: the new map's exit markers replace the old map's.

use flatbuffers::FlatBufferBuilder;
use xlqy_core::world::{Portal, WorldSnapshot};
use xlqy_wire::proto::wrapper::xlqy3::proto as p;
use xlqy_wire::{apply_s2c_to_world, decode_s2c};

fn enter_map_with_marker(to: &str) -> Vec<u8> {
    let mut builder = FlatBufferBuilder::new();
    let to = builder.create_string(to);
    let marker = p::MapPortalView::create(
        &mut builder,
        &p::MapPortalViewArgs {
            x: 612,
            y: 318,
            to: Some(to),
        },
    );
    let portals = builder.create_vector(&[marker]);
    let map_id = builder.create_string("杭州城");
    let enter = p::S2cEnterMap::create(
        &mut builder,
        &p::S2cEnterMapArgs {
            map_id: Some(map_id),
            x: 600,
            y: 330,
            portals: Some(portals),
            ..Default::default()
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cEnterMap,
            msg: Some(enter.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);
    builder.finished_data().to_vec()
}

#[test]
fn entering_a_map_shows_its_portal_markers() {
    // Arrange
    let mut world = WorldSnapshot::default();
    world.portals.push(Portal {
        x: 1,
        y: 2,
        to: "旧地图".into(),
    });
    let event = decode_s2c(&enter_map_with_marker("天目山"));

    // Act
    let applied = apply_s2c_to_world(&mut world, &event);

    // Assert
    assert!(applied);
    assert_eq!(
        world.portals,
        [Portal {
            x: 612,
            y: 318,
            to: "天目山".into(),
        }]
    );
}
