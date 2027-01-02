//! 挂机: requests out and status frames in through the facade.

use super::*;
use crate::game::AfkIntent;
use crate::GameEvent;

fn status(message: &str) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let message = b.create_string(message);
    let body = p::S2cAfkStatus::create(
        &mut b,
        &p::S2cAfkStatusArgs {
            result: p::AfkResult::Ok,
            message: Some(message),
            offline_enabled: true,
            cycle_done_today: 4,
            cycle_max: 10,
            ..Default::default()
        },
    );
    crate::testing::finish(b, p::AnyS2c::S2cAfkStatus, body.as_union_value())
}

fn afk_request(frame: &[u8]) -> (p::AfkAction, bool) {
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(frame).unwrap();
    let r = wrapper.msg_as_c2s_afk_request().expect("afk request");
    (r.action(), r.offline_enabled())
}

#[test]
fn opening_the_page_requests_the_status() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    game(&mut client, GameEvent::Afk(AfkIntent::Open));

    // Assert
    let frames = drain(&mut client);
    assert_eq!(frames.len(), 1);
    assert_eq!(afk_request(&frames[0]).0, p::AfkAction::Status);
    assert!(client.game().afk().pending());
}

#[test]
fn offline_switch_carries_the_new_value() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    game(&mut client, GameEvent::Afk(AfkIntent::Offline(true)));

    // Assert
    let frames = drain(&mut client);
    assert_eq!(afk_request(&frames[0]), (p::AfkAction::SetOffline, true));
}

#[test]
fn a_second_change_waits_for_the_answer() {
    // Arrange
    let mut client = in_world(&[], &[]);
    game(&mut client, GameEvent::Afk(AfkIntent::Offline(true)));

    // Act
    game(&mut client, GameEvent::Afk(AfkIntent::Offline(false)));

    // Assert
    let frames = drain(&mut client);
    assert_eq!(frames.len(), 1);
    assert_eq!(afk_request(&frames[0]), (p::AfkAction::SetOffline, true));
}

#[test]
fn a_status_frame_is_kept_and_its_message_noticed() {
    // Arrange
    let mut client = in_world(&[], &[]);
    game(&mut client, GameEvent::Afk(AfkIntent::Offline(true)));
    drain(&mut client);

    // Act
    client.on_message(&status("已开启离线挂机"));

    // Assert
    let afk = client.game().afk();
    assert!(!afk.pending());
    let status = afk.status().expect("status");
    assert!(status.offline_enabled);
    assert_eq!((status.cycle_done_today, status.cycle_max), (4, 10));
    assert!(notices(&client).iter().any(|n| n == "已开启离线挂机"));
}

#[test]
fn after_an_answer_the_next_change_is_sent() {
    // Arrange
    let mut client = in_world(&[], &[]);
    game(&mut client, GameEvent::Afk(AfkIntent::Offline(true)));
    client.on_message(&status(""));
    drain(&mut client);

    // Act
    game(&mut client, GameEvent::Afk(AfkIntent::Offline(false)));

    // Assert
    assert_eq!(
        afk_request(&drain(&mut client)[0]),
        (p::AfkAction::SetOffline, false)
    );
}

#[test]
fn delivery_and_old_gather_are_distinct() {
    use crate::game::AfkState;
    use xlqy_core::afk::{AfkCommission, AfkStatus, DailyTask, DailyTasks};
    let mut state = AfkState {
        status: Some(AfkStatus {
            commissions: vec![AfkCommission {
                kind: 1,
                ..Default::default()
            }],
            ..Default::default()
        }),
        pending: false,
    };
    assert_eq!(crate::projection::project_afk(&state).commission_kinds, [1]);
    state.status.as_mut().unwrap().daily = Some(DailyTasks {
        picks: 1,
        tasks: vec![DailyTask {
            deliver: true,
            ..Default::default()
        }],
        ..Default::default()
    });
    assert_eq!(crate::projection::project_afk(&state).commission_kinds, [2]);
}
