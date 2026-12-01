//! Test-only touch-hero clients (facade API v2): a combat baseline in the
//! world, page ticks that accept every checkpoint, and a held stick.

use xlqy_wire::proto::wrapper::xlqy3::proto as p;

use super::{combat_world, login_ok, Combat, Skill};
use crate::{WebClient, WebUiEvent};

pub(crate) fn drain(client: &mut WebClient) -> Vec<Vec<u8>> {
    std::iter::from_fn(|| client.next_outgoing()).collect()
}

pub(crate) fn kinds(frames: &[Vec<u8>]) -> Vec<p::AnyC2s> {
    frames
        .iter()
        .map(|frame| {
            flatbuffers::size_prefixed_root::<p::C2sWrapper>(frame)
                .expect("c2s frame")
                .msg_type()
        })
        .collect()
}

/// A combat baseline at (1000, 1000) with one learned skill `s1`.
pub(crate) fn combat<'a>(
    monsters: &'a [(&'static str, i32, i32)],
    quick: &'a [&'static str],
) -> Combat<'a> {
    Combat {
        at: (1_000, 1_000),
        mounted: false,
        skills: &[Skill {
            id: "s1",
            cooldown: 0,
        }],
        quick,
        monsters,
    }
}

/// A web client in the world on 杭州城 with `world` as its baseline.
pub(crate) fn hero_world(world: &Combat<'_>) -> WebClient {
    let mut client = WebClient::new(None);
    client.dispatch(WebUiEvent::EditAccount("webplayer".into()));
    client.dispatch(WebUiEvent::EditPassword("secret".into()));
    client.dispatch(WebUiEvent::SubmitLogin);
    client.on_open();
    client.on_message(&login_ok(&[xlqy_core::tr!("网页角色")]));
    client.dispatch(WebUiEvent::EnterGame);
    client.on_message(&combat_world(world));
    client.tick(0);
    drain(&mut client);
    client
}

/// Accept every checkpoint the client reported, as the server does.
pub(crate) fn accept_moves(client: &mut WebClient, frames: &[Vec<u8>]) {
    for frame in frames {
        let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(frame).unwrap();
        if let Some(step) = wrapper.msg_as_c2s_move() {
            client.on_message(&super::move_result(step.dest_x(), step.dest_y(), true));
        }
    }
}

/// Tick every 50 ms from `start` for `ms`, accepting checkpoints.
pub(crate) fn run(client: &mut WebClient, start: u64, ms: u64) -> Vec<Vec<u8>> {
    let mut all = Vec::new();
    let mut now = start;
    while now < start + ms {
        now += 50;
        client.tick(now);
        let frames = drain(client);
        accept_moves(client, &frames);
        all.extend(frames);
    }
    all
}

/// Hold the stick along `direction(ms)` for `ms`, ticking every 50 ms.
pub(crate) fn hold(
    client: &mut WebClient,
    ms: u64,
    direction: impl Fn(u64) -> (f32, f32),
) -> Vec<Vec<u8>> {
    let mut all = Vec::new();
    let mut now = 0;
    while now < ms {
        let (dx, dy) = direction(now);
        client.stick(dx, dy, now);
        now += 50;
        client.tick(now);
        let frames = drain(client);
        accept_moves(client, &frames);
        all.extend(frames);
    }
    all
}
