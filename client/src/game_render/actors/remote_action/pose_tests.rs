use super::clips::OneShotClips;
use super::pose::{apply_outcome, pose};
use crate::ui::{Entity, Sprite, SpriteAction};

const LOCAL: &str = "entity/player/少侠";

fn sprite() -> Sprite {
    let clip = |name: &str, frames: i64| SpriteAction {
        name: name.into(),
        frames,
        frame_ms: 100,
        ..Default::default()
    };
    Sprite {
        frames: 4,
        frame_ms: 100,
        actions: vec![clip("攻击", 10), clip("攻01", 10), clip("站立", 4)],
        ..Default::default()
    }
}

fn actor(kind: &str, state: i64) -> Entity {
    Entity {
        id: format!("entity/{kind}/1"),
        kind: kind.into(),
        hp: 10,
        state,
        sprite: Some(sprite()),
        ..Default::default()
    }
}

fn outcome(actor_id: &str, result: u8, ability: &str) -> xlqy_wire::ActionOutcome {
    xlqy_wire::ActionOutcome {
        kind: 1,
        result,
        actor_id: actor_id.into(),
        target_id: LOCAL.into(),
        ability: ability.into(),
        item_name: String::new(),
        quantity: 0,
        skill_id: String::new(),
        client_action_id: 0,
        target_x: 0,
        target_y: 0,
        direction: 0,
        target_life: 1,
        target_life_max: 1,
        critical: false,
        reason: String::new(),
    }
}

#[test]
fn monster_attack_restarts_at_frame_zero_on_entering_the_state() {
    // Arrange
    let monster = actor("enemy", 7);
    let mut clips = OneShotClips::default();

    // Act: the state was entered 0 ms and 350 ms before, on a 5 s wall clock.
    let entered = pose(&monster, 0, &mut clips, 5_000);
    let later = pose(&monster, 350, &mut clips, 5_350);

    // Assert
    assert_eq!(entered, (Some("攻击"), Some(0)));
    assert_eq!(later, (Some("攻击"), Some(3)));
}

#[test]
fn monster_attack_plays_once_then_stands_while_the_state_lasts() {
    // Arrange
    let monster = actor("enemy", 7);
    let mut clips = OneShotClips::default();
    pose(&monster, 0, &mut clips, 5_000);

    // Act
    let last = pose(&monster, 999, &mut clips, 5_999);
    let after = pose(&monster, 1_100, &mut clips, 6_100);

    // Assert
    assert_eq!(last, (Some("攻击"), Some(9)));
    assert_eq!(after, (None, Some(3)));
}

#[test]
fn a_server_hit_aligns_the_running_attack_on_its_third_last_frame() {
    // Arrange
    let monster = actor("enemy", 7);
    let mut clips = OneShotClips::default();
    pose(&monster, 0, &mut clips, 5_000);
    apply_outcome(&mut clips, LOCAL, &outcome(&monster.id, 3, "攻击"), 5_500);

    // Act
    let aligned = pose(&monster, 500, &mut clips, 5_500);

    // Assert
    assert_eq!(aligned, (Some("攻击"), Some(7)));
}

#[test]
fn a_server_hit_after_the_swing_ended_starts_a_new_swing() {
    // Arrange
    let monster = actor("enemy", 7);
    let mut clips = OneShotClips::default();
    pose(&monster, 0, &mut clips, 5_000);
    pose(&monster, 1_500, &mut clips, 6_500);
    apply_outcome(&mut clips, LOCAL, &outcome(&monster.id, 3, "攻击"), 8_000);

    // Act
    let swing = pose(&monster, 3_000, &mut clips, 8_000);

    // Assert
    assert_eq!(swing, (Some("攻击"), Some(0)));
}

#[test]
fn a_peer_accepted_attack_replays_once_then_returns_to_stand() {
    // Arrange
    let peer = actor("player", 1);
    let mut clips = OneShotClips::default();
    apply_outcome(&mut clips, LOCAL, &outcome(&peer.id, 1, "攻01"), 1_000);

    // Act
    let swinging = pose(&peer, 9_000, &mut clips, 1_450);
    let done = pose(&peer, 9_000, &mut clips, 2_000);

    // Assert
    assert_eq!(swinging, (Some("攻01"), Some(4)));
    assert_eq!(done.0, None);
}

#[test]
fn local_and_rejected_outcomes_start_no_remote_clip() {
    // Arrange
    let peer = actor("player", 1);
    let mut clips = OneShotClips::default();

    // Act
    apply_outcome(&mut clips, LOCAL, &outcome(LOCAL, 1, "攻01"), 1_000);
    apply_outcome(&mut clips, LOCAL, &outcome(&peer.id, 2, "攻01"), 1_000);

    // Assert
    assert_eq!(pose(&peer, 0, &mut clips, 1_100).0, None);
}

#[test]
fn running_cancels_a_peer_swing() {
    // Arrange
    let mut peer = actor("player", 1);
    let mut clips = OneShotClips::default();
    apply_outcome(&mut clips, LOCAL, &outcome(&peer.id, 1, "攻02"), 1_000);
    peer.state = 2;

    // Act
    let running = pose(&peer, 0, &mut clips, 1_100);

    // Assert
    assert_eq!(running.0, Some("跑步"));
}
