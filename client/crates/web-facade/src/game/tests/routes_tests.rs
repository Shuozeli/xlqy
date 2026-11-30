//! 传送点 from the static trap table and cross-map 前往 (real source data:
//! 杭州城 → 天目山 → 花雨洞).

use xlqy_wire::proto::wrapper::xlqy3::proto as p;

use super::*;
use crate::testing::{map_digest, placed_world};
use crate::GameEvent;

const CAVE: &str = "花雨洞";
const CAVE_NPC: Placed = Placed {
    id: "",
    name: "洞中隐士",
    x: 900,
    y: 700,
};

fn path_end(frame: &[u8]) -> (String, i32, i32) {
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(frame).unwrap();
    let request = wrapper.msg_as_c2s_path_request().expect("path request");
    let end = request.end().unwrap();
    (
        request.map().unwrap_or_default().to_owned(),
        end.x(),
        end.y(),
    )
}

fn browsing_cave() -> WebClient {
    let mut client = in_world(&[], &[]);
    game(&mut client, GameEvent::BrowseMap { name: CAVE.into() });
    client.on_map_digest(&map_digest(CAVE, &[CAVE_NPC]));
    client
}

#[test]
fn portals_come_from_the_source_trap_table_when_the_snapshot_has_none() {
    // Arrange
    let client = in_world(&[], &[]);

    // Act
    let view = crate::projection::project_app(&client).play.unwrap();

    // Assert
    let names: Vec<&str> = view
        .navigation
        .portals
        .iter()
        .map(|row| row.name.as_str())
        .collect();
    assert_eq!(names, ["天目山", "仙霞岭", "天台山"]);
    assert!(view.navigation.maps.iter().any(|map| map == CAVE));
}

#[test]
fn browsing_another_map_fetches_its_npc_table() {
    // Arrange
    let mut client = in_world(&[], &[]);
    client.on_map_digest(&map_digest(MAP, &[]));

    // Act
    game(&mut client, GameEvent::BrowseMap { name: CAVE.into() });
    let wanted = crate::projection::project_app(&client)
        .play
        .unwrap()
        .map_asset;
    client.on_map_digest(&map_digest(CAVE, &[CAVE_NPC]));

    // Assert
    let view = crate::projection::project_app(&client).play.unwrap();
    assert_eq!(Some(wanted.as_str()), crate::game::map_asset_path(CAVE));
    assert_eq!(view.navigation.browse_map, CAVE);
    assert!(view.navigation.browse_loaded);
    assert_eq!(view.navigation.browse_npcs[0].name, "洞中隐士");
    assert_eq!(view.map_asset, "");
}

#[test]
fn cross_map_travel_walks_to_the_first_portal() {
    // Arrange
    let mut client = browsing_cave();

    // Act
    game(
        &mut client,
        GameEvent::TravelToBrowseNpc {
            index: 0,
            talk: true,
        },
    );
    let frames = drain(&mut client);

    // Assert
    assert_eq!(path_end(&frames[0]), (MAP.to_owned(), 385, 314));
    let view = crate::projection::project_app(&client).play.unwrap();
    assert_eq!(view.navigation.route, ["天目山", CAVE]);
    assert_eq!(notices(&client), ["正在前往 传送点·天目山（寻路中）…"]);
}

#[test]
fn each_map_change_continues_with_the_next_portal() {
    // Arrange
    let mut client = browsing_cave();
    game(
        &mut client,
        GameEvent::TravelToBrowseNpc {
            index: 0,
            talk: true,
        },
    );
    drain(&mut client);

    // Act
    client.on_message(&placed_world("天目山", (25_182, 18_916), &[], &[]));
    let frames = drain(&mut client);

    // Assert
    let (map, ..) = path_end(&frames[0]);
    assert_eq!(map, "天目山");
    assert_eq!(client.game().route().map(|r| r.map.as_str()), Some(CAVE));
    assert_eq!(
        notices(&client).last().map(String::as_str),
        Some("正在前往 传送点·花雨洞（寻路中）…")
    );
}

#[test]
fn arriving_on_the_destination_map_walks_to_the_npc() {
    // Arrange
    let mut client = browsing_cave();
    game(
        &mut client,
        GameEvent::TravelToBrowseNpc {
            index: 0,
            talk: true,
        },
    );
    client.on_message(&placed_world("天目山", (25_182, 18_916), &[], &[]));
    drain(&mut client);

    // Act
    client.on_message(&placed_world(CAVE, (100, 100), &[], &[]));
    let frames = drain(&mut client);

    // Assert
    assert_eq!(path_end(&frames[0]), (CAVE.to_owned(), 900, 700));
    assert!(client.game().route().is_none());
    assert_eq!(
        notices(&client).last().map(String::as_str),
        Some("正在前往 洞中隐士（寻路中）…")
    );
}

#[test]
fn stop_ends_the_cross_map_route() {
    // Arrange
    let mut client = browsing_cave();
    game(
        &mut client,
        GameEvent::TravelToBrowseNpc {
            index: 0,
            talk: false,
        },
    );
    drain(&mut client);

    // Act
    game(&mut client, GameEvent::StopTravel);
    client.on_message(&placed_world("天目山", (25_182, 18_916), &[], &[]));
    let frames = drain(&mut client);

    // Assert
    assert!(client.game().route().is_none());
    assert!(!kinds(&frames).contains(&p::AnyC2s::C2sPathRequest));
}

#[test]
fn an_unreachable_map_is_reported() {
    // Arrange
    let mut client = in_world(&[], &[]);
    game(
        &mut client,
        GameEvent::BrowseMap {
            name: "不存在".into(),
        },
    );
    client.on_map_digest(&map_digest("不存在", &[CAVE_NPC]));

    // Act
    game(
        &mut client,
        GameEvent::TravelToBrowseNpc {
            index: 0,
            talk: false,
        },
    );

    // Assert
    assert!(drain(&mut client).is_empty());
    assert_eq!(notices(&client), ["没有通往不存在的路线"]);
}

#[test]
fn browsing_the_same_map_again_keeps_its_loaded_table() {
    // Arrange
    let mut client = browsing_cave();

    // Act
    game(&mut client, GameEvent::BrowseMap { name: CAVE.into() });

    // Assert
    let view = crate::projection::project_app(&client).play.unwrap();
    assert!(view.navigation.browse_loaded);
    assert_eq!(view.navigation.browse_npcs.len(), 1);
}

#[test]
fn server_portal_markers_keep_the_trap_tables_condition_note() {
    // Arrange
    let mut client = in_world(&[], &[]);
    let gated = crate::testing::Placed {
        id: "",
        name: "朱火二层",
        x: 994,
        y: 538,
    };

    // Act
    client.on_message(&crate::testing::placed_world(
        "朱火一层",
        (900, 500),
        &[],
        &[gated],
    ));

    // Assert
    let view = crate::projection::project_app(&client).play.unwrap();
    assert_eq!(view.navigation.portals[0].name, "朱火二层（需条件）");
}
