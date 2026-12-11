use super::*;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};
use xlqy3_shared::models::{PlayerState, S2cMsg};

fn world_with(players: &[(&str, &str, u16, u16)]) -> (World, Vec<UnboundedReceiver<S2cMsg>>) {
    let mut world = World::new(
        Default::default(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    let mut receivers = Vec::new();
    for (name, map, x, y) in players {
        world.online.insert(
            (*name).into(),
            PlayerState {
                name: (*name).into(),
                location: xlqy3_shared::models::PlayerLocation {
                    map: (*map).into(),
                    x: *x,
                    y: *y,
                    ..Default::default()
                },
                ..PlayerState::default()
            },
        );
        let (sender, receiver) = unbounded_channel();
        world.mailboxes.messages.attach((*name).into(), sender);
        receivers.push(receiver);
    }
    (world, receivers)
}

#[test]
fn near_notice_reaches_the_actor_and_players_inside_the_source_rectangle_only() {
    // Arrange
    let (world, mut receivers) = world_with(&[
        ("本人", "杭州城", 1_000, 1_000),
        ("近处", "杭州城", 2_279, 1_959),
        ("远处", "杭州城", 2_280, 1_000),
        ("他图", "苏州城", 1_000, 1_000),
    ]);

    // Act
    world.send_system_near("杭州城", 1_000, 1_000, "通知");

    // Assert
    let got: Vec<bool> = receivers
        .iter_mut()
        .map(|receiver| {
            matches!(receiver.try_recv(), Ok(S2cMsg::Chat { channel, ref from, ref text, .. })
                if channel == xlqy3_shared::chat_channel::SYSTEM && from.is_empty() && text == "通知")
        })
        .collect();
    assert_eq!(got, vec![true, true, false, false]);
}
