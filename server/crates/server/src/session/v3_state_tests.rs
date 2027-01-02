use super::*;
use crate::dungeon::tests as fixture;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use xlqy3_shared::v3::codec::decode_state_frame;

const NAME: &str = "甲";

struct Rig {
    world: SharedWorld,
    player: PlayerState,
    link: StateLink,
    start: Instant,
    /// Earlier messages still wait for the client.
    behind: Arc<AtomicBool>,
}

fn rig(pity: u32) -> Rig {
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
    rig.set_pity(pity);
    rig
}

impl Rig {
    fn set_pity(&self, pity: u32) {
        let mut world = self.world.open();
        let record = world.v3.ensure_player_record(&self.player);
        record.gacha_pity.mythic_pity = pity;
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
    let mut rig = rig(3);
    let first = rig.turn(Turn::ByItself, 0, changed());
    let second = rig.turn(Turn::ByItself, 60_000, changed());
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].mythic_pity, 3);
    assert!(second.is_empty());
}

#[test]
fn a_change_waits_until_the_client_has_what_was_sent_before() {
    let mut rig = rig(3);
    rig.turn(Turn::ByItself, 0, changed());
    rig.set_pity(4);
    rig.behind.store(true, Ordering::Relaxed);

    let behind = rig.turn(Turn::ByItself, 600_000, changed());
    let full = vec![Outgoing::V3State(V3State::ChangedNow)];
    let full_while_behind = rig.turn(Turn::ByItself, 600_100, full);
    rig.behind.store(false, Ordering::Relaxed);
    let after = rig.turn(Turn::ByItself, 600_200, Vec::new());

    assert!(behind.is_empty());
    assert!(full_while_behind.is_empty());
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].mythic_pity, 4);
}

#[test]
fn a_client_that_is_behind_still_gets_its_answers() {
    let mut rig = rig(3);
    rig.turn(Turn::ByItself, 0, changed());
    rig.behind.store(true, Ordering::Relaxed);

    let answer = rig.turn(
        Turn::Other,
        10,
        vec![Outgoing::v3_answer(true, String::new())],
    );
    rig.set_pity(4);
    let bought = rig.turn(Turn::Items, 20, changed());

    assert_eq!(answer.len(), 1);
    assert_eq!(bought.len(), 1);
}

#[test]
fn an_action_of_the_player_is_answered_at_once_with_the_newest_state() {
    let mut rig = rig(5);
    rig.turn(Turn::ByItself, 0, changed());
    rig.set_pity(6);
    let held = rig.turn(Turn::ByItself, 100, changed());

    let answer = vec![Outgoing::v3_answer(false, "未找到".into())];
    let sent = rig.turn(Turn::Other, 200, answer);
    let later = rig.turn(Turn::ByItself, 60_000, Vec::new());

    assert!(held.is_empty());
    assert_eq!(sent.len(), 1);
    assert_eq!((sent[0].ok, sent[0].message.as_str()), (false, "未找到"));
    assert_eq!(sent[0].mythic_pity, 6);
    assert!(later.is_empty(), "nothing waits any more");
}

#[test]
fn a_status_request_is_answered_even_when_nothing_changed() {
    let mut rig = rig(1);
    rig.turn(Turn::ByItself, 0, changed());

    let status = vec![Outgoing::v3_answer(true, String::new())];
    let sent = rig.turn(Turn::Other, 10, status);

    assert_eq!(sent.len(), 1);
}

#[test]
fn working_with_items_brings_the_change_that_waits() {
    let mut rig = rig(5);
    rig.turn(Turn::ByItself, 0, changed());
    rig.set_pity(6);
    rig.turn(Turn::ByItself, 100, changed());

    let sent = rig.turn(Turn::Items, 200, vec![chat("已移动")]);

    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].mythic_pity, 6);
}

#[test]
fn a_full_bag_is_told_at_once() {
    let mut rig = rig(5);
    rig.turn(Turn::ByItself, 0, changed());
    rig.set_pity(6);

    let full = vec![Outgoing::V3State(V3State::ChangedNow)];
    let sent = rig.turn(Turn::ByItself, 100, full);

    assert_eq!(sent.len(), 1);
}

#[test]
fn the_state_goes_out_once_and_behind_the_answers() {
    let mut rig = rig(1);
    let answer = |text: &str| Outgoing::v3_answer(true, text.into());
    let queued = vec![
        Outgoing::Batch(vec![answer("一"), chat("甲"), answer("")]),
        Outgoing::Batch(vec![Outgoing::v3_sheet(2)]),
        chat("乙"),
    ];

    let sent = rig.frames(Turn::Other, 0, queued);

    assert_eq!(sent.len(), 3, "{sent:?}");
    assert!(matches!(&sent[0], Outgoing::Batch(parts) if parts.len() == 1));
    assert!(matches!(&sent[1], Outgoing::Message(_)));
    let state = &states(&sent)[0];
    assert_eq!((state.message.as_str(), state.open_sheet), ("一", 2));
}

#[test]
fn a_refusal_stays_when_a_silent_answer_follows() {
    let told = |ok, message: &str| V3Answer {
        ok,
        message: message.into(),
        open_sheet: 0,
    };

    let both = told(false, "未找到").and(told(true, ""));

    assert_eq!(both, told(false, "未找到"));
}

#[test]
fn the_same_bag_is_sent_again_only_as_an_answer() {
    let mut rig = rig(0);
    let bag = Outgoing::Message(crate::session::inventory_update(&rig.player));
    let first = rig.frames(Turn::ByItself, 0, vec![bag.clone()]);

    let by_itself = rig.frames(Turn::ByItself, 1_000, vec![bag.clone()]);
    let answer = rig.frames(Turn::Other, 2_000, vec![bag]);

    assert_eq!(first.len(), 1);
    assert!(by_itself.is_empty());
    assert_eq!(answer.len(), 1);
}

#[test]
fn a_new_language_sends_the_state_again() {
    let mut rig = rig(5);
    rig.turn(Turn::ByItself, 0, changed());

    rig.link.start_over();
    let sent = rig.turn(Turn::Other, 1, Vec::new());

    assert_eq!(sent.len(), 1);
}
