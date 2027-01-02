//! What a character owns after each step of the game, and why that changed.
//!
//! The server's item ledger (docs/design/item-ledger.md) is not told what
//! changes: it compares. A character carries its [`Trail`], the state after
//! each step ([`Holdings`]) with the [`Cause`] of the step. What it owns is
//! in [`Shared`] parts, so a step costs a few reference counts, and nothing
//! at all when nothing was written.
//!
//! A copy of the character carries its own trail: a transaction that is
//! dropped drops its steps too.

use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::models::{Inventory, ItemSlot, PlayerState};
use crate::shared_part::Shared;
use crate::v3::bag::V3InfiniteBag;

/// Why something changed. The numbers are stored: never use one again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Kind {
    /// Nobody said why. The ledger notes what the game last did.
    Unknown = 0,
    /// The character enters the world: the ledger compares with what it knew.
    Opening = 1,
    /// The save had something the ledger never heard of.
    Gap = 2,
    /// The first time the ledger sees this character.
    FirstSeen = 3,
    NewCharacter = 4,
    Login = 5,
    Admin = 6,
    Kill = 10,
    Pickup = 11,
    Gather = 12,
    Fight = 13,
    Death = 14,
    Robbed = 15,
    WorldBoss = 16,
    Dungeon = 17,
    Tower = 18,
    Script = 20,
    Quest = 21,
    Reward = 22,
    Mail = 23,
    GiftCode = 24,
    Welfare = 25,
    Commission = 26,
    ShopBuy = 30,
    ShopSell = 31,
    ItemService = 32,
    Trade = 33,
    Stall = 34,
    StallFee = 35,
    Warehouse = 36,
    Travel = 37,
    Chat = 38,
    Craft = 40,
    Forge = 41,
    Refine = 42,
    Inlay = 43,
    Enchant = 44,
    Recycle = 45,
    Pet = 46,
    Gacha = 47,
    Skill = 48,
    Points = 49,
    UseItem = 50,
    Discard = 51,
    Expired = 52,
    Arrange = 53,
    Revive = 54,
    Guild = 60,
    Social = 61,
    Team = 62,
    Settings = 70,
    Timer = 71,
}

impl Kind {
    pub const ALL: [Self; 52] = [
        Self::Unknown,
        Self::Opening,
        Self::Gap,
        Self::FirstSeen,
        Self::NewCharacter,
        Self::Login,
        Self::Admin,
        Self::Kill,
        Self::Pickup,
        Self::Gather,
        Self::Fight,
        Self::Death,
        Self::Robbed,
        Self::WorldBoss,
        Self::Dungeon,
        Self::Tower,
        Self::Script,
        Self::Quest,
        Self::Reward,
        Self::Mail,
        Self::GiftCode,
        Self::Welfare,
        Self::Commission,
        Self::ShopBuy,
        Self::ShopSell,
        Self::ItemService,
        Self::Trade,
        Self::Stall,
        Self::StallFee,
        Self::Warehouse,
        Self::Travel,
        Self::Chat,
        Self::Craft,
        Self::Forge,
        Self::Refine,
        Self::Inlay,
        Self::Enchant,
        Self::Recycle,
        Self::Pet,
        Self::Gacha,
        Self::Skill,
        Self::Points,
        Self::UseItem,
        Self::Discard,
        Self::Expired,
        Self::Arrange,
        Self::Revive,
        Self::Guild,
        Self::Social,
        Self::Team,
        Self::Settings,
        Self::Timer,
    ];

    pub fn numbered(number: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| *kind as u8 == number)
    }
}

/// Why, with as much detail as there is: a monster and its map, a script and
/// its NPC, the title of a mail.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Cause {
    pub kind: Kind,
    /// The character's assistant did it.
    pub assistant: bool,
    pub detail: Option<Arc<str>>,
    /// Another character that has to do with it.
    pub other: Option<Arc<str>>,
}

impl Cause {
    pub const fn new(kind: Kind) -> Self {
        Self {
            kind,
            assistant: false,
            detail: None,
            other: None,
        }
    }

    pub fn of(kind: Kind, detail: impl AsRef<str>) -> Self {
        let detail = detail.as_ref();
        Self {
            detail: (!detail.is_empty()).then(|| detail.into()),
            ..Self::new(kind)
        }
    }

    pub fn with(kind: Kind, other: impl AsRef<str>) -> Self {
        Self::new(kind).and(other)
    }

    /// The same, as another kind.
    pub fn as_kind(mut self, kind: Kind) -> Self {
        self.kind = kind;
        self
    }

    /// The same, and `script` gave or took it.
    pub fn by_script(mut self, script: &str) -> Self {
        let script = script.trim_matches(['\\', '/']);
        if !script.is_empty() {
            let detail = self.detail.as_deref().unwrap_or("");
            self.detail = Some(format!("{detail} | {script}").into());
        }
        self
    }

    pub fn and(mut self, other: impl AsRef<str>) -> Self {
        let other = other.as_ref();
        self.other = (!other.is_empty()).then(|| other.into());
        self
    }
}

impl From<Kind> for Cause {
    fn from(kind: Kind) -> Self {
        Self::new(kind)
    }
}

/// What the game thread does right now.
#[derive(Debug, Default)]
struct Now {
    /// Which piece of work it is; changes of one belong together.
    work: u64,
    cause: Option<Cause>,
    /// Whose session is having its turn.
    actor: Option<Arc<str>>,
    /// The cause before, for a change nobody explains.
    last: Option<Cause>,
}

thread_local! {
    static NOW: RefCell<Now> = const {
        RefCell::new(Now { work: 0, cause: None, actor: None, last: None })
    };
}

static WORKS: AtomicU64 = AtomicU64::new(0);
static STEPS: AtomicU64 = AtomicU64::new(0);

/// A turn of `actor`'s session starts. Until [`work_is_done`], what changes
/// is due to `cause`, unless something says better.
pub fn work_starts(actor: &str, cause: Cause) {
    NOW.with_borrow_mut(|now| {
        now.work = WORKS.fetch_add(1, Ordering::Relaxed) + 1;
        now.actor = (!actor.is_empty()).then(|| actor.into());
        now.cause = Some(cause);
    });
}

/// Whatever changes after this has no cause, until somebody gives one.
pub fn work_is_done() {
    NOW.with_borrow_mut(|now| {
        now.work = 0;
        now.actor = None;
        if let Some(cause) = now.cause.take() {
            now.last = Some(cause);
        }
    });
}

/// From now on `cause` is why things change. Returns the one before, for
/// [`resume`]. Something the assistant does stays its doing.
pub fn now_because(cause: impl Into<Cause>) -> Option<Cause> {
    let mut cause = cause.into();
    NOW.with_borrow_mut(|now| {
        cause.assistant |= now.cause.as_ref().is_some_and(|before| before.assistant);
        now.cause.replace(cause)
    })
}

/// [`now_because`] for a script. When it only carries out what was asked
/// for, such as using an item, it stays that.
pub fn now_by_script(script: impl AsRef<str>) -> Option<Cause> {
    let kind = NOW.with_borrow(|now| now.cause.as_ref().map(|cause| cause.kind));
    let kind = match kind {
        Some(kind @ (Kind::Forge | Kind::UseItem | Kind::Gather | Kind::Kill | Kind::Login)) => {
            kind
        }
        _ => Kind::Script,
    };
    now_because(Cause::of(kind, script))
}

pub fn resume(before: Option<Cause>) {
    NOW.with_borrow_mut(|now| {
        let ended = std::mem::replace(&mut now.cause, before);
        if ended.is_some() {
            now.last = ended;
        }
    });
}

/// Why something changes now, for what belongs to no character in the world.
pub fn cause() -> Cause {
    why("").0
}

/// The cause of a step that ends here, and its piece of work.
fn why(name: &str) -> (Cause, u64) {
    NOW.with_borrow_mut(|now| {
        if now.work == 0 {
            now.work = WORKS.fetch_add(1, Ordering::Relaxed) + 1;
        }
        let mut cause = now.cause.clone().unwrap_or_else(|| {
            let last = now.last.as_ref();
            let last = last.map_or_else(String::new, |last| {
                let detail = last.detail.as_deref().unwrap_or("");
                format!("{}:{detail}", last.kind as u8)
            });
            Cause::of(Kind::Unknown, last)
        });
        // Somebody else's turn changed this character.
        if let Some(actor) = now.actor.as_deref().filter(|actor| *actor != name) {
            cause.assistant = false;
            if cause.other.as_deref().is_none_or(|other| other == name) {
                cause.other = Some(actor.into());
            }
        }
        (cause, now.work)
    })
}

/// Money and points: everything a character can spend that is no item.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Money {
    pub gold: u64,
    /// In the inn. Moving it there and back is no gain.
    pub store_gold: u64,
    pub item_gold: u64,
    pub numen: i32,
    pub fame: i32,
    pub treasure_points: i32,
    pub quest_points: i32,
}

impl Money {
    fn of(player: &PlayerState) -> Self {
        Self {
            gold: player.gold,
            store_gold: player.store_gold,
            item_gold: player.item_gold,
            numen: player.numen,
            fame: player.fame,
            treasure_points: player.treasure_points,
            quest_points: player.quest_points,
        }
    }
}

type Slots = Shared<crate::slot_pages::SlotPages>;

/// Everything a character owns, at one moment. Unclaimed mail is not owned.
#[derive(Clone)]
pub struct Holdings {
    pub money: Money,
    pub carried: [Slots; 6],
    pub store: Slots,
    pub pending: Shared<Vec<ItemSlot>>,
    pub cursor: Option<ItemSlot>,
    /// The 3.0 bag; `None` when it was not at hand.
    pub v3: Option<Shared<V3InfiniteBag>>,
}

fn carried(inventory: &Inventory) -> [&Slots; 6] {
    [
        &inventory.bag,
        &inventory.equip,
        &inventory.quick,
        &inventory.craft,
        &inventory.sale,
        &inventory.trade,
    ]
}

impl Holdings {
    pub fn of(player: &PlayerState, v3: Option<&Shared<V3InfiniteBag>>) -> Self {
        let inventory = &player.inventory;
        Self {
            money: Money::of(player),
            carried: carried(inventory).map(Clone::clone),
            store: inventory.store.clone(),
            pending: inventory.pending_pick_items.clone(),
            cursor: inventory.cursor.clone(),
            v3: v3.cloned(),
        }
    }

    /// Whether `player` still has these very parts.
    fn still(&self, player: &PlayerState, v3: Option<&Shared<V3InfiniteBag>>) -> bool {
        let inventory = &player.inventory;
        self.money == Money::of(player)
            && std::iter::zip(&self.carried, carried(inventory)).all(|(a, b)| a.is_same(b))
            && self.store.is_same(&inventory.store)
            && self.pending.is_same(&inventory.pending_pick_items)
            && self.cursor == inventory.cursor
            && match (&self.v3, v3) {
                (Some(before), Some(now)) => before.is_same(now),
                (None, Some(_)) => false,
                (_, None) => true,
            }
    }
}

/// What a character owned when a step ended.
#[derive(Clone)]
pub struct Step {
    /// Grows with every step of the server, never used twice.
    pub number: u64,
    /// The piece of work it belongs to. A trade is one piece of work.
    pub work: u64,
    pub at_ms: u64,
    pub cause: Cause,
    pub holdings: Holdings,
}

impl std::fmt::Debug for Step {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Step({} {:?})", self.number, self.cause)
    }
}

#[derive(Clone)]
struct Steps {
    last: Holdings,
    waiting: Vec<Step>,
    /// The last step that was handed to the saver, by any copy.
    taken: Arc<AtomicU64>,
}

/// The steps of a character that the ledger has not got yet.
#[derive(Clone, Default)]
pub struct Trail(Option<Arc<Steps>>);

impl std::fmt::Debug for Trail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let waiting = self.0.as_ref().map_or(0, |steps| steps.waiting.len());
        write!(f, "Trail({waiting} steps)")
    }
}

/// More than this many steps wait only while nothing is saved. Older ones
/// go: the next one then shows their changes too.
const MOST_WAITING: usize = 128;

fn wall_ms() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| u64::try_from(since.as_millis()).unwrap_or(0))
}

impl PlayerState {
    /// End a step: if the character owns something else than at the end of
    /// the last one, that is due to the cause of now. `v3` is its 3.0 bag, if
    /// it is at hand. Whether there was anything to note.
    pub fn end_step(&mut self, v3: Option<&Shared<V3InfiniteBag>>) -> bool {
        if let Some(steps) = &self.trail.0 {
            if steps.last.still(self, v3) {
                return false;
            }
            // The first carried container is the ordinary bag (see carried).
            self.inventory.bag.reclaim_since(&steps.last.carried[0]);
            self.inventory.store.reclaim_since(&steps.last.store);
        }
        let (cause, work) = why(&self.name);
        let mut holdings = Holdings::of(self, v3);
        let mut step = Step {
            number: STEPS.fetch_add(1, Ordering::Relaxed) + 1,
            work,
            at_ms: wall_ms(),
            cause,
            holdings: holdings.clone(),
        };
        let Some(steps) = &mut self.trail.0 else {
            step.cause = Kind::Opening.into();
            self.trail.0 = Some(Arc::new(Steps {
                last: holdings,
                waiting: vec![step],
                taken: Arc::default(),
            }));
            return true;
        };
        let steps = Arc::make_mut(steps);
        if holdings.v3.is_none() {
            holdings.v3 = steps.last.v3.clone();
            step.holdings.v3.clone_from(&holdings.v3);
        }
        steps.last = holdings;
        let taken = steps.taken.load(Ordering::Relaxed);
        steps.waiting.retain(|step| step.number > taken);
        match steps.waiting.last_mut() {
            Some(last) if last.cause == step.cause && last.work == step.work => *last = step,
            _ => steps.waiting.push(step),
        }
        if steps.waiting.len() > MOST_WAITING {
            steps.waiting.remove(0);
        }
        true
    }

    /// The 3.0 bag as it was at the end of the last step, if it was at hand.
    pub fn v3_bag(&self) -> Option<&V3InfiniteBag> {
        self.trail.0.as_ref()?.last.v3.as_deref()
    }

    /// Everything since the last step is due to `cause`; what comes next is
    /// not.
    pub fn end_step_because(
        &mut self,
        v3: Option<&Shared<V3InfiniteBag>>,
        cause: impl Into<Cause>,
    ) {
        let before = now_because(cause);
        self.end_step(v3);
        resume(before);
    }

    /// End the step and hand over all steps that wait. For the copy that is
    /// saved: the trail stays behind here, and the live character forgets
    /// what was taken at its next step.
    pub fn take_steps(&mut self, v3: Option<&Shared<V3InfiniteBag>>) -> Vec<Step> {
        self.end_step(v3);
        let Some(steps) = self.trail.0.take() else {
            return Vec::new();
        };
        let taken = steps.taken.load(Ordering::Relaxed);
        let mut waiting = Arc::unwrap_or_clone(steps);
        waiting.waiting.retain(|step| step.number > taken);
        if let Some(last) = waiting.waiting.last() {
            waiting.taken.fetch_max(last.number, Ordering::Relaxed);
        }
        waiting.waiting
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player() -> PlayerState {
        let mut player = PlayerState {
            name: "甲".into(),
            ..PlayerState::default()
        };
        player.end_step(None);
        player
    }

    fn kinds(steps: &[Step]) -> Vec<Kind> {
        steps.iter().map(|step| step.cause.kind).collect()
    }

    #[test]
    fn a_step_without_a_change_is_none() {
        // Arrange
        let mut player = player();
        work_starts("甲", Kind::Fight.into());
        player.life += 5;

        // Act
        let noted = player.end_step(None);

        // Assert
        assert!(!noted);
        assert_eq!(kinds(&player.take_steps(None)), [Kind::Opening]);
        work_is_done();
    }

    #[test]
    fn each_change_keeps_the_cause_it_had() {
        // Arrange
        let mut player = player();
        work_starts("甲", Kind::Fight.into());

        // Act
        player.gold += 5;
        player.end_step_because(None, Cause::of(Kind::Kill, "山贼"));
        player.gold -= 1;
        let steps = player.take_steps(None);
        work_is_done();

        // Assert
        assert_eq!(kinds(&steps), [Kind::Opening, Kind::Kill, Kind::Fight]);
        assert_eq!(steps[1].holdings.money.gold, player.gold + 1);
        assert_eq!(steps[1].cause.detail.as_deref(), Some("山贼"));
    }

    #[test]
    fn a_change_that_nobody_explains_names_what_came_before() {
        // Arrange
        let mut player = player();
        work_starts("甲", Cause::of(Kind::ShopBuy, "杂货"));
        work_is_done();

        // Act
        player.gold += 5;
        let steps = player.take_steps(None);

        // Assert
        let cause = &steps[1].cause;
        assert_eq!(cause.kind, Kind::Unknown);
        assert_eq!(
            cause.detail.as_deref(),
            Some(&*format!("{}:杂货", Kind::ShopBuy as u8))
        );
    }

    #[test]
    fn a_change_in_somebody_elses_turn_names_them() {
        // Arrange
        let mut player = player();
        work_starts("乙", Kind::Trade.into());

        // Act
        player.gold += 5;
        let steps = player.take_steps(None);
        work_is_done();

        // Assert
        assert_eq!(steps[1].cause.other.as_deref(), Some("乙"));
    }

    #[test]
    fn steps_that_were_taken_are_not_handed_over_again() {
        // Arrange
        let mut player = player();
        work_starts("甲", Kind::Fight.into());
        player.gold += 5;
        player.end_step(None);
        let first = player.clone().take_steps(None);

        // Act
        player.gold += 1;
        let second = player.clone().take_steps(None);
        work_is_done();

        // Assert
        assert_eq!(kinds(&first), [Kind::Opening, Kind::Fight]);
        assert_eq!(kinds(&second), [Kind::Fight]);
        assert!(second[0].number > first[1].number);
    }

    #[test]
    fn a_dropped_transaction_leaves_no_step() {
        // Arrange
        let mut player = player();
        work_starts("甲", Kind::Craft.into());
        let mut working = player.clone();
        working.gold += 5;
        working.end_step(None);
        drop(working);

        // Act
        let steps = player.take_steps(None);
        work_is_done();

        // Assert
        assert_eq!(kinds(&steps), [Kind::Opening]);
    }
}
