use xlqy_core::{ItemDef, UiEvent, WindowId, WorldSnapshot};

use crate::client::*;

#[test]
fn server_world_replacement_preserves_local_ui_state_and_catalogue() {
    let mut state = ClientState::default();
    update(
        &mut state,
        ClientEvent::Ui(UiEvent::OpenWindow(WindowId::Inventory)),
    );
    update(
        &mut state,
        ClientEvent::Server(ServerEvent::Catalogue {
            item_defs: vec![ItemDef {
                name: "药草".into(),
                ..Default::default()
            }],
            skill_defs: Vec::new(),
        }),
    );
    update(
        &mut state,
        ClientEvent::Server(ServerEvent::ReplaceWorld(
            Box::new(WorldSnapshot::default()),
        )),
    );

    assert_eq!(state.world().item_defs[0].name, "药草");
    assert_eq!(project(&state).view.windows_open, [WindowId::Inventory]);
}

#[test]
fn heartbeat_and_connection_update_only_session_metadata() {
    let mut world = WorldSnapshot::default();
    world.char.x = 100;
    world.char.y = 200;
    let mut state = ClientState::with_world(world);

    update(
        &mut state,
        ClientEvent::Server(ServerEvent::Heartbeat { server_time_ms: 42 }),
    );
    update(&mut state, ClientEvent::Connection(ConnectionState::Live));

    assert_eq!((state.world().char.x, state.world().char.y), (100, 200));
    assert_eq!(state.last_heartbeat_ms(), Some(42));
    assert_eq!(state.connection(), ConnectionState::Live);
    assert_eq!(project(&state).connection, ConnectionState::Live);
}
