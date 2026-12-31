//! Several requests at the same time (`crate::world::open_requests`): the
//! second one does not push the first away, each ends by itself, and a trade
//! opens with exactly the player whose request was answered.

use std::collections::HashSet;
use std::time::Duration;

use tokio::sync::mpsc::Receiver;
use xlqy3_shared::models::TradeCommand;

use super::*;
use crate::world::World;

const MAP: &str = "杭州城";

struct Scene {
    world: SharedWorld,
    clock: engine_clock::SharedSimulationClock,
}

/// `队长` leads a team; everybody is connected and stands on one spot.
async fn scene(others: &[&str]) -> (Scene, Vec<Receiver<S2cMsg>>) {
    let clock = engine_clock::controlled_clock_start_paused(Some(1_800_000_000_000));
    let mut world = World::new(
        HashMap::new(),
        Default::default(),
        crate::passability::PassabilityMap::new(),
        Default::default(),
    );
    world.trading.unlock_daily_days = 0;
    world.set_simulation_clock(clock.clone());
    let world = crate::world::share(world);
    let mut lanes = Vec::new();
    for name in std::iter::once(&"队长").chain(others) {
        register_online_player(&world, name, &player(name))
            .await
            .unwrap();
        lanes.push(world.open().mailboxes.messages.take_receiver(name).unwrap());
    }
    world.open().parties.create(&player("队长"));
    for lane in &mut lanes {
        received(lane);
    }
    (Scene { world, clock }, lanes)
}

fn player(name: &str) -> PlayerState {
    PlayerState {
        name: name.into(),
        map: MAP.into(),
        level: 60,
        life: 100,
        life_max: 100,
        ..PlayerState::default()
    }
}

fn received(lane: &mut Receiver<S2cMsg>) -> Vec<S2cMsg> {
    std::iter::from_fn(|| lane.try_recv().ok()).collect()
}

/// What a lane says about team applications: `+` asked, `-` over.
fn applications(messages: &[S2cMsg]) -> Vec<String> {
    messages
        .iter()
        .filter_map(|message| match message {
            S2cMsg::TeamApplication { applicant, active } => {
                Some(format!("{}{applicant}", if *active { "+" } else { "-" }))
            }
            _ => None,
        })
        .collect()
}

/// The same for trades: `+` asked, `=` open, `-` over with its reason.
fn trades(messages: &[S2cMsg]) -> Vec<String> {
    messages
        .iter()
        .filter_map(|message| match message {
            S2cMsg::TradeInvitation { requester_name, .. } => Some(format!("+{requester_name}")),
            S2cMsg::TradeState {
                active: true,
                partner_name,
                ..
            } => Some(format!("={partner_name}")),
            S2cMsg::TradeState {
                partner_name,
                reason,
                ..
            } => Some(format!("-{partner_name} {reason}")),
            _ => None,
        })
        .collect()
}

fn texts(messages: &[S2cMsg]) -> Vec<&str> {
    messages
        .iter()
        .filter_map(|message| match message {
            S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

impl Scene {
    async fn send(&self, name: &str, message: C2sMsg) -> Vec<S2cMsg> {
        let mut player = self.world.open().online[name].clone();
        let mut out = Out::new();
        let mut visibility = SessionVisibility::new(name, MAP, player.x, player.y, &[]);
        handle_msg_inner(
            message,
            CommandOrigin::Client,
            &mut player,
            &self.world,
            &mut out,
            &mut None,
            &mut visibility,
            &mut Vec::new(),
            &mut Vec::new(),
            &mut Vec::new(),
            &mut Vec::new(),
            &mut Vec::new(),
            &mut Vec::new(),
            &mut Vec::new(),
            &HashMap::new(),
            &HashSet::new(),
            &mut Vec::new(),
        )
        .await
        .unwrap();
        crate::session::outgoing::game_messages(&out)
    }

    async fn team(&self, name: &str, kind: TeamControlKind, target: &str) -> Vec<S2cMsg> {
        self.send(
            name,
            C2sMsg::TeamControl {
                kind,
                target: target.into(),
                mode: 0,
            },
        )
        .await
    }

    async fn trade(&self, name: &str, command: TradeCommand, partner: &str) -> Vec<S2cMsg> {
        let mut player = self.world.open().online[name].clone();
        let mut out = Out::new();
        handle_direct_trade_command(
            "account",
            &mut 1,
            &mut player,
            &self.world,
            &mut out,
            command,
            String::new(),
            partner.into(),
            0,
            0,
            0,
        )
        .await
        .unwrap();
        crate::session::outgoing::game_messages(&out)
    }

    fn seconds_pass(&self, seconds: u64) {
        self.clock.advance(Duration::from_secs(seconds)).unwrap();
        self.world.open().expire_open_requests();
    }
}

#[tokio::test]
async fn a_leader_answers_two_applications_one_after_the_other() {
    // Arrange
    let (scene, mut lanes) = scene(&["甲", "乙"]).await;
    scene.team("甲", TeamControlKind::Apply, "队长").await;
    scene.team("乙", TeamControlKind::Apply, "队长").await;
    assert_eq!(applications(&received(&mut lanes[0])), ["+甲", "+乙"]);

    // Act: an older client shows 乙 only, and 甲 after the answer.
    let first = scene
        .team("队长", TeamControlKind::AcceptApplication, "乙")
        .await;
    let shown_next = applications(&received(&mut lanes[0]));
    let second = scene
        .team("队长", TeamControlKind::AcceptApplication, "甲")
        .await;

    // Assert
    assert_eq!(applications(&first), ["-乙"]);
    assert_eq!(shown_next, ["+甲"]);
    assert_eq!(applications(&second), ["-甲"]);
    let world = scene.world.open();
    let team = world.parties.find_by_leader("队长").unwrap();
    assert_eq!(team.present_ids(), ["队长", "乙", "甲"]);
    assert!(world.pending_party_applications.is_empty());
}

#[tokio::test]
async fn every_application_ends_at_its_own_time() {
    // Arrange
    let (scene, mut lanes) = scene(&["甲", "乙"]).await;
    scene.team("甲", TeamControlKind::Apply, "队长").await;
    scene.seconds_pass(40);
    scene.team("乙", TeamControlKind::Apply, "队长").await;
    received(&mut lanes[0]);

    // Act
    scene.seconds_pass(20);
    let after_a_minute = applications(&received(&mut lanes[0]));
    scene.seconds_pass(40);
    let after_forty_more = applications(&received(&mut lanes[0]));

    // Assert
    assert_eq!(after_a_minute, ["-甲", "+乙"]);
    assert_eq!(after_forty_more, ["-乙"]);
}

#[tokio::test]
async fn an_application_that_cannot_be_accepted_is_closed_and_the_next_one_shown() {
    // Arrange: 甲 joined another team while it waited.
    let (scene, mut lanes) = scene(&["甲", "乙"]).await;
    scene.team("甲", TeamControlKind::Apply, "队长").await;
    scene.team("乙", TeamControlKind::Apply, "队长").await;
    scene.world.open().parties.create(&player("甲"));
    received(&mut lanes[0]);

    // Act
    let answer = scene
        .team("队长", TeamControlKind::AcceptApplication, "甲")
        .await;

    // Assert
    assert_eq!(applications(&answer), ["-甲"]);
    assert_eq!(texts(&answer), ["对方已经组队了"]);
    assert_eq!(applications(&received(&mut lanes[0])), ["+乙"]);
}

#[tokio::test]
async fn an_applicant_on_the_black_list_leaves_no_request_and_no_hint() {
    // Arrange
    let (scene, mut lanes) = scene(&["甲"]).await;
    scene
        .world
        .open()
        .online
        .get_mut("队长")
        .unwrap()
        .blocked
        .push("甲".into());

    // Act
    let answer = scene.team("甲", TeamControlKind::Apply, "队长").await;

    // Assert
    assert!(answer.is_empty());
    assert!(received(&mut lanes[0]).is_empty());
    assert!(scene.world.open().pending_party_applications.is_empty());
}

#[tokio::test]
async fn the_black_list_ends_what_its_new_entry_asks() {
    // Arrange
    let (scene, mut lanes) = scene(&["甲", "乙"]).await;
    for name in ["甲", "乙"] {
        scene.team(name, TeamControlKind::Apply, "队长").await;
        scene.trade(name, TradeCommand::Request, "队长").await;
    }
    received(&mut lanes[0]);

    // Act
    let block = C2sMsg::FriendRelationSet {
        name: "甲".into(),
        kind: xlqy3_shared::models::FriendRelationKind::Blocked,
        present: true,
    };
    scene.send("队长", block).await;

    // Assert
    let left = received(&mut lanes[0]);
    assert_eq!(applications(&left), ["-甲", "+乙"]);
    assert_eq!(trades(&left), ["-甲 trade-invitation-missing", "+乙"]);
    assert!(received(&mut lanes[1]).is_empty());
}

#[tokio::test]
async fn a_sixth_applicant_is_asked_to_come_back_later() {
    // Arrange
    let others = ["甲", "乙", "丙", "丁", "戊", "己"];
    let (scene, mut lanes) = scene(&others).await;
    for name in &others[..5] {
        scene.team(name, TeamControlKind::Apply, "队长").await;
    }
    received(&mut lanes[0]);

    // Act
    let answer = scene.team("己", TeamControlKind::Apply, "队长").await;

    // Assert
    assert_eq!(texts(&answer), ["对方还有很多请求没有处理，请稍后再试"]);
    assert!(received(&mut lanes[0]).is_empty());
}

#[tokio::test]
async fn a_refused_invitation_shows_the_other_one_again() {
    // Arrange
    let (scene, mut lanes) = scene(&["甲", "乙"]).await;
    scene.world.open().parties.create(&player("甲"));
    for leader in ["队长", "甲"] {
        let target = C2sMsg::TeamInvite {
            target: "乙".into(),
        };
        scene.send(leader, target).await;
    }
    received(&mut lanes[2]);

    // Act
    scene.team("乙", TeamControlKind::RejectInvite, "甲").await;

    // Assert
    let next = received(&mut lanes[2]);
    assert!(
        matches!(next.as_slice(), [S2cMsg::TeamInvitation { leader, active: true }] if leader == "队长"),
        "{next:?}"
    );
}

#[tokio::test]
async fn a_friend_request_waits_behind_another_one() {
    // Arrange
    let (scene, mut lanes) = scene(&["甲", "乙"]).await;
    for name in ["甲", "乙"] {
        let target = C2sMsg::FriendAdd {
            name: "队长".into(),
        };
        scene.send(name, target).await;
    }
    received(&mut lanes[0]);

    // Act
    let decision = C2sMsg::FriendDecision {
        requester: "乙".into(),
        accept: true,
    };
    scene.send("队长", decision).await;

    // Assert
    let next = received(&mut lanes[0]);
    assert!(
        next.iter().any(|message| matches!(
            message,
            S2cMsg::FriendInvitation { requester, active: true } if requester == "甲"
        )),
        "{next:?}"
    );
    let world = scene.world.open();
    assert_eq!(world.online["队长"].friends, ["乙"]);
    assert!(world.online["甲"].friends.is_empty());
}

#[tokio::test]
async fn a_trade_opens_with_exactly_the_player_whose_request_is_accepted() {
    // Arrange: 乙 asked later, but 甲 is the one shown and accepted.
    let (scene, mut lanes) = scene(&["甲", "乙"]).await;
    scene.trade("甲", TradeCommand::Request, "队长").await;
    scene.trade("乙", TradeCommand::Request, "队长").await;
    assert_eq!(trades(&received(&mut lanes[0])), ["+甲", "+乙"]);

    // Act
    let answer = scene.trade("队长", TradeCommand::Accept, "甲").await;

    // Assert
    assert_eq!(trades(&answer), ["=甲"]);
    assert_eq!(trades(&received(&mut lanes[1])), ["=队长"]);
    assert_eq!(
        trades(&received(&mut lanes[2])),
        ["-队长 trade-player-busy"]
    );
    let world = scene.world.open();
    assert!(!world.direct_trades.is_in_trade(&"乙".to_string()));
    assert!(world.pending_trade_requests.is_empty());
}

#[tokio::test]
async fn accepting_a_trade_request_that_is_over_never_opens_the_other_one() {
    // Arrange: 甲's time runs out while the leader's hand is on the button.
    let (scene, mut lanes) = scene(&["甲", "乙"]).await;
    scene.trade("甲", TradeCommand::Request, "队长").await;
    scene.seconds_pass(30);
    scene.trade("乙", TradeCommand::Request, "队长").await;
    scene.seconds_pass(30);
    assert_eq!(
        trades(&received(&mut lanes[0])),
        ["+甲", "+乙", "-甲 trade-invitation-missing", "+乙"]
    );

    // Act
    let late = scene.trade("队长", TradeCommand::Accept, "甲").await;
    let nameless = scene.trade("队长", TradeCommand::Accept, "").await;

    // Assert
    assert_eq!(trades(&late), ["-甲 trade-invitation-missing"]);
    assert_eq!(trades(&nameless), ["- trade-invitation-missing"]);
    let world = scene.world.open();
    assert!(!world.direct_trades.is_in_trade(&"队长".to_string()));
    assert_eq!(world.pending_trade_requests.senders("队长"), ["乙"]);
}

#[tokio::test]
async fn one_player_asks_one_other_for_a_trade_at_a_time() {
    // Arrange
    let (scene, mut lanes) = scene(&["甲", "乙"]).await;
    scene.trade("甲", TradeCommand::Request, "队长").await;

    // Act
    let second = scene.trade("甲", TradeCommand::Request, "乙").await;

    // Assert
    assert_eq!(trades(&second), ["-乙 trade-request-pending"]);
    assert!(received(&mut lanes[2]).is_empty());
}

#[tokio::test]
async fn a_requester_who_starts_another_trade_takes_the_request_back() {
    // Arrange: 甲 asked the leader and is asked by 乙 itself.
    let (scene, mut lanes) = scene(&["甲", "乙"]).await;
    scene.trade("甲", TradeCommand::Request, "队长").await;
    scene.trade("乙", TradeCommand::Request, "甲").await;
    received(&mut lanes[0]);

    // Act
    scene.trade("甲", TradeCommand::Accept, "乙").await;
    let late = scene.trade("队长", TradeCommand::Accept, "甲").await;

    // Assert
    assert_eq!(trades(&received(&mut lanes[0])), ["-甲 trade-player-busy"]);
    assert_eq!(trades(&late), ["-甲 trade-invitation-missing"]);
    let world = scene.world.open();
    assert!(!world.direct_trades.is_in_trade(&"队长".to_string()));
}

#[tokio::test]
async fn declining_one_trade_request_leaves_the_other() {
    // Arrange
    let (scene, mut lanes) = scene(&["甲", "乙"]).await;
    scene.trade("甲", TradeCommand::Request, "队长").await;
    scene.trade("乙", TradeCommand::Request, "队长").await;
    received(&mut lanes[0]);

    // Act
    let answer = scene.trade("队长", TradeCommand::Decline, "乙").await;

    // Assert
    assert_eq!(trades(&answer), ["-乙 invitation-declined"]);
    assert_eq!(trades(&received(&mut lanes[0])), ["+甲"]);
    assert_eq!(trades(&received(&mut lanes[2])), ["-队长 declined"]);
}

#[tokio::test]
async fn a_player_who_leaves_takes_the_trade_request_along() {
    // Arrange
    let (scene, mut lanes) = scene(&["甲", "乙"]).await;
    scene.trade("甲", TradeCommand::Request, "队长").await;
    scene.trade("乙", TradeCommand::Request, "队长").await;
    received(&mut lanes[0]);

    // Act
    crate::direct_trade::cancel_for(&mut scene.world.open(), "甲", "partner-disconnected");

    // Assert
    assert_eq!(
        trades(&received(&mut lanes[0])),
        ["-甲 partner-disconnected", "+乙"]
    );
}
