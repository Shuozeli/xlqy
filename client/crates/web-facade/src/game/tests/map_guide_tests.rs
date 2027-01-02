use super::*;
use crate::GameEvent;

fn guide(name: &str, allowed: bool) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let name = b.create_string(name);
    let row = p::V3MapRec::create(
        &mut b,
        &p::V3MapRecArgs {
            map_name: Some(name),
            track_code: 1,
            status_code: 1,
            land_scroll_selectable: allowed,
            recommended_cp_min: 23000,
            recommended_cp_optimal: 27000,
            ..Default::default()
        },
    );
    let maps = b.create_vector(&[row]);
    let state = p::S2cV3State::create(
        &mut b,
        &p::S2cV3StateArgs {
            map_recommendations: Some(maps),
            ..Default::default()
        },
    );
    crate::testing::finish(b, p::AnyS2c::S2cV3State, state.as_union_value())
}

#[test]
fn land_scroll_reads_the_server_list_and_sends_the_original_map_key() {
    let mut client = in_world(&[], &[]);
    game(&mut client, GameEvent::RefreshGuide);
    let frames = drain(&mut client);
    let status = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frames[0]).unwrap();
    assert_eq!(
        status.msg_as_c2s_v3_action().unwrap().action(),
        p::V3ActionKind::Status
    );
    client.on_message(&guide("五行山东", true));
    let view = crate::projection::project_play(&client, client.world().unwrap());
    assert_eq!(view.navigation.guide[0].range, "2万3千–2万7千");
    assert!(view.navigation.guide[0].selectable);
    game(&mut client, GameEvent::LandTravel("五行山东".into()));
    let frames = drain(&mut client);
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(frames.last().unwrap()).unwrap();
    let request = wrapper.msg_as_c2s_v3_action().unwrap();
    assert_eq!(request.action(), p::V3ActionKind::LandScrollTravel);
    assert_eq!(request.param_str(), Some("五行山东"));
}

#[test]
fn restricted_stale_or_corrupt_guide_cannot_trigger_a_teleport() {
    let mut client = in_world(&[], &[]);
    client.on_message(&guide("五行山东", true));
    client.on_message(&guide("秘境", false));
    for name in ["五行山东", "秘境", ""] {
        game(&mut client, GameEvent::LandTravel(name.into()));
        assert!(drain(&mut client).is_empty());
    }
    client.on_message(&guide("五行山东", true));
    client.receive_guide_frame(&[0, 1, 2]);
    game(&mut client, GameEvent::LandTravel("五行山东".into()));
    assert!(drain(&mut client).is_empty());
    assert_eq!(client.rejected_frames(), 1);
}
