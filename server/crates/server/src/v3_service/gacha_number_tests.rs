//! The number of a pull (`gacha_pull_seq`): a client that is open shows every
//! new result of 万兽仙坛 once, and no old one again.

use super::*;
use rand::rngs::SmallRng;
use rand::SeedableRng;

const START_MS: u64 = 1_780_729_200_000;
const TOKEN: &str = "天兽令";

/// What the released clients do with a state
/// (`GachaWheelState::sync_server_state`).
#[derive(Default)]
struct OpenClient {
    initialized: bool,
    waiting: bool,
    last_seen: u64,
    /// How many prizes each result had that it showed.
    shown: Vec<usize>,
}

impl OpenClient {
    fn receive(&mut self, state: &V3StateWire) {
        if !self.initialized {
            self.initialized = true;
            if !self.waiting {
                self.last_seen = state.gacha_pull_seq;
                return;
            }
        }
        if state.gacha_pull_seq > self.last_seen && !state.gacha_batch_results.is_empty() {
            self.last_seen = state.gacha_pull_seq;
            self.shown.push(state.gacha_batch_results.len());
        }
        self.waiting = false;
    }
}

struct Run {
    service: V3RuntimeService,
    players: std::collections::BTreeMap<String, PlayerState>,
    now_ms: u64,
}

fn test_items() -> &'static crate::items::ItemCatalogue {
    crate::pet_mount::test_items()
}

impl Run {
    fn started_at(now_ms: u64) -> Self {
        Self {
            service: V3RuntimeService::without_storage(),
            players: std::collections::BTreeMap::new(),
            now_ms,
        }
    }

    fn give_tokens(&mut self, name: &str, count: u64) {
        let player = self
            .players
            .entry(name.to_owned())
            .or_insert_with(|| hero(name));
        assert_eq!(
            world_bag::add_stack_to_bag_or_store(
                &mut player.inventory,
                test_items(),
                TOKEN,
                count,
                false,
            ),
            0
        );
    }

    /// The character does `action`; its client gets the answer.
    fn act(&mut self, name: &str, client: &mut OpenClient, action: V3ActionKind) -> V3StateWire {
        client.waiting = action != V3ActionKind::Status;
        let player = self
            .players
            .entry(name.to_owned())
            .or_insert_with(|| hero(name));
        let mut rng = SmallRng::seed_from_u64(7);
        let (state, _) = self.service.handle_session_action(
            player,
            test_items(),
            self.now_ms,
            action,
            "",
            0,
            0,
            0,
            0,
            &mut rng,
        );
        client.receive(&state);
        state
    }
}

fn hero(name: &str) -> PlayerState {
    PlayerState {
        name: name.into(),
        ..PlayerState::default()
    }
}

#[test]
fn a_client_open_over_a_restart_shows_the_next_pull() {
    // Arrange: it has seen some results, the last ones in the same instant.
    let mut client = OpenClient::default();
    let mut before = Run::started_at(START_MS);
    before.give_tokens("甲", 5);
    before.act("甲", &mut client, V3ActionKind::Status);
    for _ in 0..5 {
        before.act("甲", &mut client, V3ActionKind::GachaPull);
    }
    let mut after = Run::started_at(START_MS + 1_000);
    after.give_tokens("甲", 11);

    // Act
    let restarted = after.act("甲", &mut client, V3ActionKind::Status);
    let shown_by_the_restart = client.shown.len();
    after.act("甲", &mut client, V3ActionKind::GachaPull);
    after.act("甲", &mut client, V3ActionKind::GachaPull10);

    // Assert
    assert_eq!(restarted.gacha_pull_seq, 0);
    assert!(restarted.gacha_batch_results.is_empty());
    assert_eq!(shown_by_the_restart, 5);
    assert_eq!(client.shown, [1, 1, 1, 1, 1, 1, 10]);
}

#[test]
fn a_client_shows_the_pulls_of_every_character_it_changes_to_once() {
    // Arrange
    let mut client = OpenClient::default();
    let mut run = Run::started_at(START_MS);
    run.give_tokens("甲", 3);
    run.give_tokens("乙", 10);
    run.act("甲", &mut client, V3ActionKind::Status);
    for _ in 0..3 {
        run.act("甲", &mut client, V3ActionKind::GachaPull);
    }

    // Act
    run.act("乙", &mut client, V3ActionKind::Status);
    run.act("乙", &mut client, V3ActionKind::GachaPull10);
    run.act("甲", &mut client, V3ActionKind::Status);
    run.act("乙", &mut client, V3ActionKind::Status);

    // Assert
    assert_eq!(client.shown, [1, 1, 1, 10]);
}

#[test]
fn a_fresh_client_does_not_show_an_old_pull_and_shows_the_next() {
    // Arrange
    let mut run = Run::started_at(START_MS);
    run.give_tokens("甲", 2);
    run.act("甲", &mut OpenClient::default(), V3ActionKind::GachaPull);
    let mut client = OpenClient::default();

    // Act
    run.act("甲", &mut client, V3ActionKind::Status);
    let shown_at_the_start = client.shown.len();
    run.act("甲", &mut client, V3ActionKind::GachaPull);

    // Assert
    assert_eq!(shown_at_the_start, 0);
    assert_eq!(client.shown, [1]);
}

#[test]
fn a_refused_pull_keeps_the_number_and_shows_nothing() {
    // Arrange: refused before the first pull of this run, and after it.
    let mut client = OpenClient::default();
    client.last_seen = START_MS - 1;
    client.initialized = true;
    let mut run = Run::started_at(START_MS);

    // Act
    let first = run.act("甲", &mut client, V3ActionKind::GachaPull);
    run.give_tokens("甲", 1);
    let pulled = run.act("甲", &mut client, V3ActionKind::GachaPull);
    let second = run.act("甲", &mut client, V3ActionKind::GachaPull10);

    // Assert
    assert_eq!((first.ok, pulled.ok, second.ok), (false, true, false));
    assert_eq!(first.gacha_pull_seq, 0);
    assert_eq!(second.gacha_pull_seq, pulled.gacha_pull_seq);
    assert_eq!(client.shown, [1]);
}

#[test]
fn no_number_comes_twice_when_the_clock_is_set_back() {
    // Arrange
    let mut client = OpenClient::default();
    let mut run = Run::started_at(START_MS);
    run.give_tokens("甲", 3);

    // Act
    let numbers = [START_MS, START_MS - 60_000, START_MS + 1].map(|now_ms| {
        run.now_ms = now_ms;
        let state = run.act("甲", &mut client, V3ActionKind::GachaPull);
        state.gacha_pull_seq
    });

    // Assert
    assert_eq!(numbers, [START_MS, START_MS + 1, START_MS + 2]);
}
