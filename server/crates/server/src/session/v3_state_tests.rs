use super::*;
use crate::dungeon::tests as fixture;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use xlqy3_shared::v3::codec::decode_state_frame;
use xlqy3_shared::v3::config::EquipTier;
use xlqy3_shared::v3::equipment::{V3Affix, V3EquipmentItem};

const NAME: &str = "甲";

/// A link to a client whose character has `pieces` pieces in 3.0's own bag.
struct Rig {
    world: SharedWorld,
    player: PlayerState,
    link: StateLink,
    start: Instant,
    /// Earlier messages still wait for the client.
    behind: Arc<AtomicBool>,
}

fn rig(pieces: u64) -> Rig {
    let mut world = fixture::world();
    let _inbox = fixture::join(&mut world, NAME, "杭州城");
    let player = world.online[NAME].clone();
    let behind = Arc::new(AtomicBool::new(false));
    let rig = Rig {
        world: crate::world::share(world),
        player,
        link: StateLink::to(Backlog::pretend(&behind)),
        start: Instant::now(),
        behind,
    };
    for uid in 1..=pieces {
        rig.loot(uid);
    }
    rig
}

impl Rig {
    fn loot(&self, uid: u64) {
        let affix = |id: &str| V3Affix {
            id: id.into(),
            label: "攻击".into(),
            value: 12,
            unit: "%".into(),
            is_gold: false,
        };
        let mut world = self.world.open();
        let record = world.v3.ensure_player_record(&self.player);
        record.bag.equip_bag.push(V3EquipmentItem {
            item_uid: uid,
            name: "青锋剑".into(),
            slot_kind: 0,
            tier: EquipTier::Spirit,
            level: 60,
            enhance_stars: 0,
            affixes: vec![affix("attack_pct"), affix("crit_rate")],
            temp_enchant: None,
        });
    }

    /// The states sent at the end of a turn that queued `queued`.
    fn turn(&mut self, turn: Turn, after: u64, queued: Vec<Outgoing>) -> Vec<V3StateWire> {
        states(&self.frames(turn, after, queued))
    }

    fn frames(&mut self, turn: Turn, after: u64, queued: Vec<Outgoing>) -> Vec<Outgoing> {
        let mut out = Out::new();
        queued.into_iter().for_each(|message| out.push(message));
        let now = self.start + Duration::from_millis(after);
        self.link
            .settle(&self.world, &self.player, turn, now, &mut out);
        out.take()
    }
}

fn states(sent: &[Outgoing]) -> Vec<V3StateWire> {
    let frames = sent.iter().filter_map(|outgoing| match outgoing {
        Outgoing::Encoded(frame) => decode_state_frame(frame),
        _ => None,
    });
    frames.collect()
}

fn changed() -> Vec<Outgoing> {
    vec![Outgoing::V3State(V3State::Changed)]
}

fn chat(text: &str) -> Outgoing {
    Outgoing::Message(S2cMsg::Chat {
        channel: xlqy3_shared::chat_channel::SYSTEM,
        from: String::new(),
        to: String::new(),
        text: text.into(),
    })
}

#[test]
fn a_change_that_the_client_already_shows_is_not_sent() {
    // Arrange
    let mut rig = rig(3);
    let first = rig.turn(Turn::ByItself, 0, changed());

    // Act
    let second = rig.turn(Turn::ByItself, 60_000, changed());

    // Assert
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].equips.len(), 3);
    assert!(second.is_empty());
}

#[test]
fn loot_waits_longer_the_larger_the_bag_is() {
    // Arrange
    let mut rig = rig(500);
    let whole = rig.frames(Turn::ByItself, 0, changed());
    let bytes = whole.iter().map(|sent| match sent {
        Outgoing::Encoded(frame) => frame.len() as u64,
        _ => 0,
    });
    let wait = bytes.sum::<u64>() * 1_000 / BYTES_PER_SECOND;
    rig.loot(501);

    // Act
    let early = rig.turn(Turn::ByItself, wait - 1, changed());
    let on_time = rig.turn(Turn::ByItself, wait, Vec::new());

    // Assert
    assert!(wait > 2_000, "{wait} ms");
    assert!(early.is_empty());
    assert_eq!(on_time.len(), 1);
    assert_eq!(on_time[0].equips.len(), 501);
}

#[test]
fn loot_of_a_very_large_bag_waits_for_the_player_or_minutes() {
    // Arrange
    let mut rig = rig(4_000);
    rig.turn(Turn::ByItself, 0, changed());
    rig.loot(4_001);

    // Act
    let after_a_minute = rig.turn(Turn::ByItself, 60_000, changed());
    let bag_sorted = rig.turn(Turn::Items, 60_100, Vec::new());
    rig.loot(4_002);
    let after_minutes = rig.turn(Turn::ByItself, 360_100, changed());

    // Assert
    assert!(after_a_minute.is_empty());
    assert_eq!(bag_sorted.len(), 1);
    assert_eq!(after_minutes.len(), 1);
}

#[test]
fn a_change_waits_until_the_client_has_what_was_sent_before() {
    // Arrange
    let mut rig = rig(3);
    rig.turn(Turn::ByItself, 0, changed());
    rig.loot(4);
    rig.behind.store(true, Ordering::Relaxed);

    // Act
    let behind = rig.turn(Turn::ByItself, 600_000, changed());
    let full = vec![Outgoing::V3State(V3State::ChangedNow)];
    let full_while_behind = rig.turn(Turn::ByItself, 600_100, full);
    rig.behind.store(false, Ordering::Relaxed);
    let after = rig.turn(Turn::ByItself, 600_200, Vec::new());

    // Assert
    assert!(behind.is_empty());
    assert!(full_while_behind.is_empty());
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].equips.len(), 4);
}

#[test]
fn a_client_that_is_behind_still_gets_its_answers() {
    // Arrange
    let mut rig = rig(3);
    rig.turn(Turn::ByItself, 0, changed());
    rig.behind.store(true, Ordering::Relaxed);

    // Act
    let answer = rig.turn(
        Turn::Other,
        10,
        vec![Outgoing::v3_answer(true, String::new())],
    );
    rig.loot(4);
    let bought = rig.turn(Turn::Items, 20, changed());

    // Assert
    assert_eq!(answer.len(), 1);
    assert_eq!(bought.len(), 1);
}

#[test]
fn an_action_of_the_player_is_answered_at_once_with_the_newest_state() {
    // Arrange
    let mut rig = rig(500);
    rig.turn(Turn::ByItself, 0, changed());
    rig.loot(501);
    let held = rig.turn(Turn::ByItself, 100, changed());

    // Act
    let answer = vec![Outgoing::v3_answer(false, "未找到".into())];
    let sent = rig.turn(Turn::Other, 200, answer);
    let later = rig.turn(Turn::ByItself, 60_000, Vec::new());

    // Assert
    assert!(held.is_empty());
    assert_eq!(sent.len(), 1);
    assert_eq!((sent[0].ok, sent[0].message.as_str()), (false, "未找到"));
    assert_eq!(sent[0].equips.len(), 501);
    assert!(later.is_empty(), "nothing waits any more");
}

#[test]
fn a_status_request_is_answered_even_when_nothing_changed() {
    // Arrange
    let mut rig = rig(1);
    rig.turn(Turn::ByItself, 0, changed());

    // Act
    let status = vec![Outgoing::v3_answer(true, String::new())];
    let sent = rig.turn(Turn::Other, 10, status);

    // Assert
    assert_eq!(sent.len(), 1);
}

#[test]
fn working_with_items_brings_the_change_that_waits() {
    // Arrange
    let mut rig = rig(500);
    rig.turn(Turn::ByItself, 0, changed());
    rig.loot(501);
    rig.turn(Turn::ByItself, 100, changed());

    // Act
    let sent = rig.turn(Turn::Items, 200, vec![chat("已移动")]);

    // Assert
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].equips.len(), 501);
}

#[test]
fn a_full_bag_is_told_at_once() {
    // Arrange
    let mut rig = rig(500);
    rig.turn(Turn::ByItself, 0, changed());
    rig.loot(501);

    // Act
    let full = vec![Outgoing::V3State(V3State::ChangedNow)];
    let sent = rig.turn(Turn::ByItself, 100, full);

    // Assert
    assert_eq!(sent.len(), 1);
}

#[test]
fn the_state_goes_out_once_and_behind_the_answers() {
    // Arrange
    let mut rig = rig(1);
    let answer = |text: &str| Outgoing::v3_answer(true, text.into());
    let queued = vec![
        Outgoing::Batch(vec![answer("一"), chat("甲"), answer("")]),
        Outgoing::Batch(vec![Outgoing::v3_sheet(2)]),
        chat("乙"),
    ];

    // Act
    let sent = rig.frames(Turn::Other, 0, queued);

    // Assert
    assert_eq!(sent.len(), 3, "{sent:?}");
    assert!(matches!(&sent[0], Outgoing::Batch(parts) if parts.len() == 1));
    assert!(matches!(&sent[1], Outgoing::Message(_)));
    let state = &states(&sent)[0];
    assert_eq!((state.message.as_str(), state.open_sheet), ("一", 2));
}

#[test]
fn a_refusal_stays_when_a_silent_answer_follows() {
    // Arrange
    let told = |ok, message: &str| V3Answer {
        ok,
        message: message.into(),
        open_sheet: 0,
    };

    // Act
    let both = told(false, "未找到").and(told(true, ""));

    // Assert
    assert_eq!(both, told(false, "未找到"));
}

#[test]
fn the_same_bag_is_sent_again_only_as_an_answer() {
    // Arrange
    let mut rig = rig(0);
    let bag = Outgoing::Message(crate::session::inventory_update(&rig.player));
    let first = rig.frames(Turn::ByItself, 0, vec![bag.clone()]);

    // Act
    let by_itself = rig.frames(Turn::ByItself, 1_000, vec![bag.clone()]);
    let answer = rig.frames(Turn::Other, 2_000, vec![bag]);

    // Assert
    assert_eq!(first.len(), 1);
    assert!(by_itself.is_empty());
    assert_eq!(answer.len(), 1);
}

#[test]
fn a_new_language_sends_the_state_again() {
    // Arrange
    let mut rig = rig(500);
    rig.turn(Turn::ByItself, 0, changed());

    // Act
    rig.link.start_over();
    let sent = rig.turn(Turn::Other, 1, Vec::new());

    // Assert
    assert_eq!(sent.len(), 1);
}

#[path = "v3_state_stack_tests.rs"]
mod stacks;
