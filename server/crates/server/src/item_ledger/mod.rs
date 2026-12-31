//! The item ledger: for the staff, what every character got and lost, when
//! and why (docs/design/item-ledger.md).
//!
//! Nobody has to report a change. Each step of the game leaves what the
//! character owns after it ([`xlqy3_shared::item_ledger`]); the steps travel
//! with the save; once the save is written, a thread of its own compares
//! them with what it knows and writes the difference into a file of its own.
//!
//! Nobody waits for it either: not the game, and not the saver. What does
//! not fit into the queue is counted and left out, and the next save of that
//! character shows the gap.

mod book;
pub(crate) mod causes;
mod diff;
mod labels;
pub(crate) mod query;
mod rules;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, TrySendError};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use xlqy3_shared::item_ledger::{Cause, Step};
use xlqy3_shared::shared_part::Shared;
use xlqy3_shared::v3::bag::V3InfiniteBag;

pub(crate) use rules::LedgerRules;

use crate::storage_snapshot::SnapshotBatch;

/// Notes the thread takes into one transaction at most.
const MOST_AT_ONCE: usize = 4_096;
const TELL_EVERY: Duration = Duration::from_secs(600);

pub(crate) type Bag = Shared<V3InfiniteBag>;

/// A change of the 3.0 bag of a character that is not in the world.
#[derive(Debug, Clone)]
pub(crate) struct BagStep {
    pub(crate) at_ms: u64,
    pub(crate) cause: Cause,
}

impl BagStep {
    pub(crate) fn now(cause: Cause) -> Self {
        Self {
            at_ms: now_ms(),
            cause,
        }
    }
}

/// The steps of one character that a save has.
#[derive(Default)]
struct SavedSteps {
    name: String,
    steps: Vec<Step>,
    bag: Option<(BagStep, Bag)>,
    /// An earlier save of the character got lost on the way.
    missed: bool,
}

enum Note {
    /// All characters of one save.
    Saved(Vec<SavedSteps>),
    Renamed {
        old: String,
        new: String,
    },
    Created(String),
}

impl Note {
    fn names(&self) -> Vec<String> {
        match self {
            Self::Saved(saves) => saves.iter().map(|save| save.name.clone()).collect(),
            Self::Renamed { .. } | Self::Created(_) => Vec::new(),
        }
    }
}

enum Message {
    Note(Note),
    /// Answered when everything before it is in the file.
    Written(mpsc::SyncSender<()>),
}

/// What the senders keep. Only the saver, workers and the admin tool come
/// here, never the game thread.
#[derive(Default)]
struct Left {
    /// Characters whose last save did not fit into the queue.
    missed: HashSet<String>,
    /// Names must not get lost: they wait here for room.
    names: Vec<Note>,
}

pub(crate) struct ItemLedger {
    path: PathBuf,
    queue: mpsc::SyncSender<Message>,
    left: Mutex<Left>,
    counts: Arc<Counts>,
}

/// What the ledger did since the server started.
#[derive(Debug, Default)]
struct Counts {
    /// Saves that did not fit into the queue, or could not be written.
    lost: AtomicU64,
    written: AtomicU64,
    merged: AtomicU64,
    busy_us: AtomicU64,
}

impl Counts {
    fn get(count: &AtomicU64) -> u64 {
        count.load(Ordering::Relaxed)
    }
}

fn now_ms() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| u64::try_from(since.as_millis()).unwrap_or(0))
}

/// The ledger beside the save `storage_url`; none for a save in memory.
pub(crate) fn path_beside(storage_url: &str) -> Option<PathBuf> {
    let events = crate::player_log::sibling_event_log_path(storage_url)?;
    let name = events.file_name()?.to_str()?;
    let save = name.strip_suffix(".event_log.sqlite3")?;
    Some(events.with_file_name(format!("{save}.item_ledger.sqlite3")))
}

type Running = Mutex<HashMap<PathBuf, Weak<ItemLedger>>>;

fn running() -> MutexGuard<'static, HashMap<PathBuf, Weak<ItemLedger>>> {
    static RUNNING: OnceLock<Running> = OnceLock::new();
    let running = RUNNING.get_or_init(Running::default);
    running.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The running ledger of the save `storage_url`.
pub(crate) fn of(storage_url: &str) -> Option<Arc<ItemLedger>> {
    let path = path_beside(storage_url)?;
    running().get(&path).and_then(Weak::upgrade)
}

/// Keep a ledger beside the save as long as the result lives.
pub(crate) fn start(storage_url: &str, rules: LedgerRules) -> Result<Option<Arc<ItemLedger>>> {
    let Some(path) = path_beside(storage_url) else {
        return Ok(None);
    };
    let book = book::Book::open(&path, rules.clone())?;
    let (queue, notes) = mpsc::sync_channel(rules.waiting_saves);
    let counts = Arc::new(Counts::default());
    let ledger = Arc::new(ItemLedger {
        path: path.clone(),
        queue,
        left: Mutex::default(),
        counts: Arc::clone(&counts),
    });
    std::thread::Builder::new()
        .name("xlqy-item-ledger".into())
        .spawn(move || {
            Writer {
                book,
                rules,
                counts,
            }
            .run(&notes)
        })
        .context("start the item ledger's thread")?;
    running().insert(path, Arc::downgrade(&ledger));
    Ok(Some(ledger))
}

/// `batch` is in storage now: tell the ledger beside it.
pub(crate) fn after_save(storage_url: &str, batch: &SnapshotBatch) {
    if let Some(ledger) = of(storage_url) {
        ledger.saved(batch);
    }
}

/// A character was created.
pub(crate) fn created(storage_url: &str, name: &str) {
    if let Some(ledger) = of(storage_url) {
        ledger.name(Note::Created(name.to_owned()));
    }
}

impl ItemLedger {
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    fn left(&self) -> MutexGuard<'_, Left> {
        self.left.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn saved(&self, batch: &SnapshotBatch) {
        for renamed in &batch.renamed {
            self.name(Note::Renamed {
                old: renamed.old_name.clone(),
                new: renamed.new_name.clone(),
            });
        }
        let bags = batch.v3.bags.iter().map(|(name, step, bag)| SavedSteps {
            name: name.clone(),
            bag: Some((step.clone(), bag.clone())),
            ..Default::default()
        });
        let offline = batch.admin.iter().filter_map(|save| {
            let steps = &save.offline.as_ref()?.steps;
            save.applied.load(Ordering::Acquire).then(|| SavedSteps {
                name: save.character.clone(),
                steps: steps.clone(),
                ..Default::default()
            })
        });
        let characters = batch.characters.values().filter_map(|rows| {
            (!rows.steps.is_empty()).then(|| SavedSteps {
                name: rows.player.name.clone(),
                steps: rows.steps.clone(),
                ..Default::default()
            })
        });
        let mut saves: Vec<SavedSteps> = bags.chain(offline).chain(characters).collect();
        if saves.is_empty() {
            return;
        }
        let mut left = self.left();
        if !left.missed.is_empty() {
            for save in &mut saves {
                save.missed = left.missed.remove(&save.name);
            }
        }
        if let Err(Note::Saved(saves)) = self.send(&mut left, Note::Saved(saves)) {
            left.missed.extend(saves.into_iter().map(|save| save.name));
            let lost = self.counts.lost.fetch_add(1, Ordering::Relaxed) + 1;
            if lost.is_power_of_two() {
                tracing::warn!(lost, "the item ledger is too slow; a save is not in it");
            }
        }
    }

    fn name(&self, note: Note) {
        let mut left = self.left();
        if let Err(note) = self.send(&mut left, note) {
            left.names.push(note);
        }
    }

    /// Queue `note`, or give it back when there is no room. Never waits.
    fn send(&self, left: &mut Left, note: Note) -> std::result::Result<(), Note> {
        while !left.names.is_empty() {
            let name = left.names.remove(0);
            if let Err(name) = self.offer(name) {
                left.names.insert(0, name);
                return Err(note);
            }
        }
        self.offer(note)
    }

    fn offer(&self, note: Note) -> std::result::Result<(), Note> {
        match self.queue.try_send(Message::Note(note)) {
            Ok(()) => Ok(()),
            Err(
                TrySendError::Full(Message::Note(note))
                | TrySendError::Disconnected(Message::Note(note)),
            ) => Err(note),
            Err(_) => unreachable!("a note was sent"),
        }
    }

    /// Wait until what was saved so far is in the file, but not for long.
    pub(crate) fn written(&self, patience: Duration) -> bool {
        crate::game_thread::may_block("the item ledger");
        let (answer, done) = mpsc::sync_channel(1);
        let until = Instant::now() + patience;
        let mut message = Message::Written(answer);
        loop {
            match self.queue.try_send(message) {
                Ok(()) => break,
                Err(TrySendError::Full(back)) if Instant::now() < until => {
                    message = back;
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(_) => return false,
            }
        }
        done.recv_timeout(until.saturating_duration_since(Instant::now()))
            .is_ok()
    }

    /// Saves that are not in the ledger since the server started.
    pub(crate) fn lost(&self) -> u64 {
        Counts::get(&self.counts.lost)
    }
}

struct Writer {
    book: book::Book,
    rules: LedgerRules,
    counts: Arc<Counts>,
}

impl Writer {
    fn run(mut self, queue: &mpsc::Receiver<Message>) {
        let mut tidy_at = Instant::now() + self.rules.delete_every();
        let mut tell_at = Instant::now() + TELL_EVERY;
        loop {
            let mut notes = Vec::new();
            let mut waiting = None;
            let until = tidy_at.saturating_duration_since(Instant::now());
            let open = match queue.recv_timeout(until) {
                Ok(Message::Note(note)) => {
                    notes.push(note);
                    // Let more come, so many share one transaction.
                    self.gather(queue, &mut notes, &mut waiting);
                    true
                }
                Ok(Message::Written(answer)) => {
                    waiting = Some(answer);
                    true
                }
                Err(RecvTimeoutError::Timeout) => true,
                Err(RecvTimeoutError::Disconnected) => false,
            };
            self.write(notes);
            if let Some(answer) = waiting {
                // The server ends.
                self.tell();
                // Whoever asked may be gone.
                let _ = answer.send(());
            }
            if !open {
                return;
            }
            if Instant::now() >= tidy_at {
                self.tidy();
                tidy_at = Instant::now() + self.rules.delete_every();
            }
            if Instant::now() >= tell_at {
                self.tell();
                tell_at = Instant::now() + TELL_EVERY;
            }
        }
    }

    fn gather(
        &self,
        queue: &mpsc::Receiver<Message>,
        notes: &mut Vec<Note>,
        waiting: &mut Option<mpsc::SyncSender<()>>,
    ) {
        let until = Instant::now() + self.rules.write_every();
        while notes.len() < MOST_AT_ONCE {
            match queue.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(Message::Note(note)) => notes.push(note),
                Ok(Message::Written(answer)) => {
                    *waiting = Some(answer);
                    return;
                }
                Err(_) => return,
            }
        }
    }

    fn write(&mut self, notes: Vec<Note>) {
        if notes.is_empty() {
            return;
        }
        let (saves, started) = (notes.len() as u64, Instant::now());
        if let Err(error) = self.book.write(notes) {
            self.counts.lost.fetch_add(saves, Ordering::Relaxed);
            tracing::error!(
                saves,
                error = %format!("{error:#}"),
                "saves are not in the item ledger; the next ones show the gap"
            );
        }
        let (written, merged) = self.book.totals();
        self.counts.written.store(written, Ordering::Relaxed);
        self.counts.merged.store(merged, Ordering::Relaxed);
        let took = u64::try_from(started.elapsed().as_micros()).unwrap_or(u64::MAX);
        self.counts.busy_us.fetch_add(took, Ordering::Relaxed);
    }

    fn tidy(&mut self) {
        self.book.forget_idle();
        if let Err(error) = self.book.delete_old(now_ms()) {
            tracing::warn!(error = %format!("{error:#}"), "old item ledger entries stay");
        }
    }

    fn tell(&self) {
        let counts = &self.counts;
        tracing::info!(
            entries = Counts::get(&counts.written),
            merged = Counts::get(&counts.merged),
            lost = Counts::get(&counts.lost),
            busy_ms = Counts::get(&counts.busy_us) / 1000,
            "item ledger since the start"
        );
    }
}

#[cfg(test)]
mod tests;
