//! 3.0's state on its way to one client.
//!
//! The state is large: it lists every piece in 3.0's own bag, which has no
//! limit. Handlers therefore only say that it is wanted or has changed
//! ([`V3State`]); the link builds and sends it once, at the end of the turn
//! ([`StateLink::settle`]), after every answer of that turn.
//!
//! What goes out when:
//! - The answer to an action of the player: at once.
//! - A change that came by itself (loot, the 仙侣助手): not at all while the
//!   client already shows it, else at most [`BYTES_PER_SECOND`] on average,
//!   and not while [`Backlog`] knows of messages that still wait: on a slow
//!   link everything after them would be late. The pace is what holds the
//!   traffic down; the backlog sees only a part of what waits.
//!   The state is built when it is sent, so a client never gets an older one
//!   after a newer one.
//! - A change that waits is sent at once when the player works with items, or
//!   when the client shows a stack that has moved into the ordinary bag.
//!
//! Two messages that timers repeat go the same way: the ordinary bag, and what
//! the 仙侣助手 is doing, ten times a second. The client gets them when they
//! say something new.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::{Duration, Instant};

use xlqy3_shared::encode::encode_s2c;
use xlqy3_shared::models::{C2sMsg, PlayerState, S2cMsg};
use xlqy3_shared::v3::codec::{encode_state_frame, V3StateWire};

use super::assistant_told::{small, AssistantTold, News};
use super::{Out, Outgoing};
use crate::v3_service::{piece_stamp, wire_piece};
use crate::world::SharedWorld;
use crate::ws::backlog::Backlog;

/// What changes by themselves may take of the link on average, before the
/// frames are compressed (about to a third).
const BYTES_PER_SECOND: u64 = 8 * 1024;
/// A larger state holds up a slow link for more than a second. By itself it
/// comes only every [`LARGE_WAIT`]; the pages that show it ask for it.
const LARGE: u64 = 192 * 1024;
const LARGE_WAIT: Duration = Duration::from_secs(300);
/// They are at least this far apart.
const SHORTEST_WAIT: Duration = Duration::from_secs(1);

/// What a handler queues in the place of the state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum V3State {
    /// The player did something and waits for the state with the result.
    Answer(V3Answer),
    /// Something in it may have changed by itself.
    Changed,
    /// The same, and the player has to see it now.
    ChangedNow,
}

/// What the state says about the action that it answers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct V3Answer {
    pub ok: bool,
    pub message: String,
    /// The window that opens with it (`V3StateWire::open_sheet`).
    pub open_sheet: u8,
}

impl V3Answer {
    /// Both answers in one: a turn sends the state once. Of two texts the
    /// later one stays, as on a client that got both.
    fn and(self, later: Self) -> Self {
        let told = if later.message.is_empty() && later.ok {
            (self.ok, self.message)
        } else {
            (later.ok, later.message)
        };
        Self {
            ok: told.0,
            message: told.1,
            open_sheet: later.open_sheet.max(self.open_sheet),
        }
    }
}

impl Outgoing {
    /// The state as it is after an action that is answered by other messages:
    /// the client gets it if anything in it is different.
    pub(crate) fn v3_state() -> Self {
        Self::V3State(V3State::ChangedNow)
    }

    /// The state as the answer to an action.
    pub(crate) fn v3_answer(ok: bool, message: String) -> Self {
        Self::V3State(V3State::Answer(V3Answer {
            ok,
            message,
            open_sheet: 0,
        }))
    }

    /// The state with the window `sheet` opened by it.
    pub(crate) fn v3_sheet(sheet: u8) -> Self {
        Self::V3State(V3State::Answer(V3Answer {
            ok: true,
            message: String::new(),
            open_sheet: sheet,
        }))
    }
}

/// What the turn that ends was, as far as the link cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Turn {
    /// The player works with items: a change that waits goes out now.
    Items,
    /// The game went on by itself. The client did nothing, so a bag that is
    /// the same as before tells it nothing.
    ByItself,
    Other,
}

impl Turn {
    pub(crate) fn of_message(message: &C2sMsg) -> Self {
        match message {
            C2sMsg::MoveItem { .. }
            | C2sMsg::SortBag
            | C2sMsg::SplitItem { .. }
            | C2sMsg::Equip { .. }
            | C2sMsg::Unequip { .. }
            | C2sMsg::ItemService { .. }
            | C2sMsg::ItemCommand { .. }
            | C2sMsg::Craft { .. }
            | C2sMsg::EquipmentUpgrade { .. }
            | C2sMsg::EquipmentRefine { .. }
            | C2sMsg::EquipmentInlay { .. }
            | C2sMsg::EquipmentRecycle { .. }
            | C2sMsg::VendingCommand { .. }
            | C2sMsg::TradeCommand { .. }
            | C2sMsg::MailboxRequest { .. } => Self::Items,
            _ => Self::Other,
        }
    }
}

/// What the client of one link was sent last.
#[derive(Default)]
pub(crate) struct StateLink {
    sent: Option<Sent>,
    /// A change waits for its time.
    held: bool,
    /// The player has to see it as soon as the link is free.
    urgent: bool,
    /// The ordinary bag, as a hash of its frame.
    bag: Option<u64>,
    assistant: AssistantTold,
    backlog: Backlog,
}

struct Sent {
    /// Everything but the pieces and the countdowns.
    summary: V3StateWire,
    /// Uid and stamp of every piece, in their order.
    pieces: Vec<(u64, u64)>,
    at: Instant,
    bytes: usize,
}

/// What the messages of a turn want.
#[derive(Default)]
struct Wanted {
    answer: Option<V3Answer>,
    changed: bool,
    now: bool,
}

impl StateLink {
    /// Of a client that is on the connection of `backlog`.
    pub(crate) fn to(backlog: Backlog) -> Self {
        Self {
            backlog,
            ..Self::default()
        }
    }

    /// The client's language changed: what it holds is in the old one.
    pub(crate) fn start_over(&mut self) {
        self.held |= self.sent.take().is_some();
        self.bag = None;
    }

    /// The end of a turn: `out` keeps its answers and gets the state behind
    /// them if it is due.
    pub(crate) fn settle(
        &mut self,
        world: &SharedWorld,
        player: &PlayerState,
        turn: Turn,
        now: Instant,
        out: &mut Out,
    ) {
        let mut wanted = Wanted::default();
        for outgoing in out.take() {
            if let Some(kept) = self.sort_out(outgoing, world, turn, now, &mut wanted) {
                out.push(kept);
            }
        }
        self.held |= wanted.changed;
        self.urgent |= wanted.now || (wanted.changed && self.shows_a_moved_stack(world, player));
        if wanted.answer.is_none() && !(self.held && self.is_due(turn, wanted.now, now)) {
            return;
        }
        (self.held, self.urgent) = (false, false);
        if let Some(frame) = self.state(world, player, wanted.answer, now) {
            out.push(Outgoing::Encoded(frame));
        }
    }

    /// `outgoing` without the state's places in it; `None` when nothing is
    /// left to send.
    fn sort_out(
        &mut self,
        outgoing: Outgoing,
        world: &SharedWorld,
        turn: Turn,
        now: Instant,
        wanted: &mut Wanted,
    ) -> Option<Outgoing> {
        match outgoing {
            Outgoing::V3State(state) => {
                match state {
                    V3State::Answer(answer) => {
                        wanted.answer = Some(match wanted.answer.take() {
                            Some(earlier) => earlier.and(answer),
                            None => answer,
                        });
                    }
                    V3State::Changed => wanted.changed = true,
                    V3State::ChangedNow => (wanted.changed, wanted.now) = (true, true),
                }
                None
            }
            Outgoing::Batch(parts) => {
                let parts: Vec<_> = parts
                    .into_iter()
                    .filter_map(|part| self.sort_out(part, world, turn, now, wanted))
                    .collect();
                (!parts.is_empty()).then_some(Outgoing::Batch(parts))
            }
            Outgoing::Message(message @ S2cMsg::Inventory { .. }) => {
                let frame = encode_s2c(&message);
                let mut hasher = DefaultHasher::new();
                frame.hash(&mut hasher);
                let same = self.bag.replace(hasher.finish()) == Some(hasher.finish());
                (!same || turn != Turn::ByItself).then_some(Outgoing::Encoded(frame))
            }
            Outgoing::Message(message @ S2cMsg::AssistantSnapshot { .. }) => {
                if turn != Turn::ByItself {
                    self.assistant.forget();
                }
                match self.assistant.news(&message, now) {
                    News::Nothing => None,
                    News::Small => {
                        let now_ms = world.open().simulation_clock.unix_time_ms();
                        Some(Outgoing::Message(small(message, now_ms)))
                    }
                    News::Whole => Some(Outgoing::Message(message)),
                }
            }
            Outgoing::Message(message) => {
                self.assistant.sent(&message);
                Some(Outgoing::Message(message))
            }
            other => Some(other),
        }
    }

    /// Whether a change may go out in this turn.
    fn is_due(&self, turn: Turn, at_once: bool, now: Instant) -> bool {
        match turn {
            Turn::Items => true,
            Turn::Other if at_once => true,
            _ => (self.urgent || self.waited_enough(now)) && !self.backlog.is_behind(),
        }
    }

    /// Whether the client still shows a stack in 3.0's own bag that has moved
    /// on into the ordinary one: it would see it in both.
    fn shows_a_moved_stack(&self, world: &SharedWorld, player: &PlayerState) -> bool {
        let Some(sent) = self
            .sent
            .as_ref()
            .filter(|sent| !sent.summary.items.is_empty())
        else {
            return false;
        };
        let world = world.open();
        let stacks = world.v3.stacks(&player.name);
        sent.summary.items.iter().any(|shown| {
            let mut left = stacks
                .iter()
                .filter(|stack| stack.item_uid == shown.item_uid);
            left.next()
                .is_none_or(|stack| stack.quantity < shown.quantity)
        })
    }

    fn waited_enough(&self, now: Instant) -> bool {
        self.sent.as_ref().is_none_or(|sent| {
            let bytes = u64::try_from(sent.bytes).unwrap_or(u64::MAX);
            let wait = if bytes > LARGE {
                LARGE_WAIT
            } else {
                Duration::from_millis(bytes * 1_000 / BYTES_PER_SECOND).max(SHORTEST_WAIT)
            };
            now.saturating_duration_since(sent.at) >= wait
        })
    }

    /// The state's frame; `None` when nobody asked for it and the client has
    /// everything in it already.
    fn state(
        &mut self,
        world: &SharedWorld,
        player: &PlayerState,
        answer: Option<V3Answer>,
        now: Instant,
    ) -> Option<Vec<u8>> {
        let mut world = world.open();
        let now_ms = world.simulation_clock.unix_time_ms();
        let v3 = &mut world.v3;
        let mut state = v3.build_wire_summary(player, now_ms, true, String::new());
        let own = v3.pieces(&player.name);
        let pieces: Vec<(u64, u64)> = own
            .iter()
            .map(|piece| (piece.item_uid, piece_stamp(piece, now_ms)))
            .collect();
        let summary = without_countdowns(&state);
        let known = self
            .sent
            .as_ref()
            .is_some_and(|sent| sent.pieces == pieces && sent.summary == summary);
        if known && answer.is_none() {
            return None;
        }
        if let Some(answer) = answer {
            state.ok = answer.ok;
            state.message = answer.message;
            state.open_sheet = answer.open_sheet;
        }
        state.equips = own.iter().map(|piece| wire_piece(piece, now_ms)).collect();
        let frame = encode_state_frame(&state);
        self.sent = Some(Sent {
            summary,
            pieces,
            at: now,
            bytes: frame.len(),
        });
        Some(frame)
    }
}

/// The countdowns are different every second. The client asks for the state
/// when a page that shows them opens; what happens at their end is a change of
/// its own.
fn without_countdowns(state: &V3StateWire) -> V3StateWire {
    let mut summary = state.clone();
    summary.next_rotation_secs = 0;
    for title in &mut summary.titles {
        title.expires_remaining_secs = 0;
    }
    summary
}

#[cfg(test)]
#[path = "v3_state_tests.rs"]
mod tests;
