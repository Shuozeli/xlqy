use xlqy_wire::proto::wrapper::xlqy3::proto as p;

use crate::testing::{login_ok, placed_world, Placed, MAP};
use crate::{WebClient, WebUiEvent};

mod afk_tests;
mod assistant_config_tests;
mod assistant_pages_tests;
mod celebration_tests;
mod dialogue_tests;
mod equipment_tests;
mod extras_tests;
mod firework_tests;
mod i18n_tests;
mod inventory_tests;
mod items_tests;
mod log_tests;
mod mailbox_tests;
mod map_guide_tests;
mod navigation_tests;
mod routes_tests;
mod shop_quantity_tests;
mod social_tests;
mod task_marks_tests;
mod team_guild_trade_tests;
mod welfare_shortcut_tests;

pub(super) const NPC: Placed = Placed {
    id: "npc-1",
    name: "药店老板",
    x: 1_400,
    y: 1_000,
};

pub(super) const PORTAL: Placed = Placed {
    id: "",
    name: "苏州",
    x: 1_064,
    y: 1_000,
};

/// A web client in the world at (1000, 1000) on 杭州城.
pub(super) fn in_world(npcs: &[Placed], portals: &[Placed]) -> WebClient {
    let mut client = WebClient::new(None);
    client.dispatch(WebUiEvent::EditAccount("webplayer".into()));
    client.dispatch(WebUiEvent::EditPassword("secret".into()));
    client.dispatch(WebUiEvent::SubmitLogin);
    client.on_open();
    client.on_message(&login_ok(&["网页角色"]));
    client.dispatch(WebUiEvent::EnterGame);
    client.on_message(&placed_world(MAP, (1_000, 1_000), npcs, portals));
    client.tick(0);
    drain(&mut client);
    client
}

pub(super) fn drain(client: &mut WebClient) -> Vec<Vec<u8>> {
    std::iter::from_fn(|| client.next_outgoing()).collect()
}

pub(super) fn kinds(frames: &[Vec<u8>]) -> Vec<p::AnyC2s> {
    frames
        .iter()
        .map(|frame| {
            flatbuffers::size_prefixed_root::<p::C2sWrapper>(frame)
                .expect("c2s frame")
                .msg_type()
        })
        .collect()
}

pub(super) fn game(client: &mut WebClient, event: crate::GameEvent) {
    client.dispatch(WebUiEvent::Game(event));
}

pub(super) fn notices(client: &WebClient) -> Vec<String> {
    client.game().notices().map(str::to_owned).collect()
}
