//! Looking at characters and changing them while people play.
//!
//! The game thread owns every character in the world, the storage writer
//! every save. So an online character is changed on the game thread, in one
//! piece of work with its save. An offline one is changed in a worker, from
//! its stored save, and written only over that very save; the login of that
//! moment reads it again ([`crate::session::offline_edits`]). Whoever comes
//! or goes meanwhile is tried again on the other side.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use futures_util::StreamExt;
use xlqy3_shared::item_ledger::{self, Cause, Kind};

use super::edit::Outcome;
use super::places::{Character, Kept, Place};
use crate::db::admin_log::{AdminSave, OfflineSave};
use crate::db::stored::{self, Stored};
use crate::game_thread::GameHandle;
use crate::runtime::storage_blocking;
use crate::session::outside_change::{self, Changed};
use crate::storage_snapshot::Saved;
use crate::world::{GameData, SharedWorld, World};

mod looking;
pub(super) use looking::{Looked, Seen};

/// Workers that read, and characters that are changed, at the same time.
const AT_ONCE: usize = 4;
/// A character that is just coming or going: how often and how fast it is
/// tried again (10 s in all).
const TRIES: usize = 400;
const PAUSE: Duration = Duration::from_millis(25);

/// What a command does to one character. It runs on the game thread for an
/// online character, so it only computes.
pub(super) type Work = Arc<dyn Fn(&mut Character, &Rules) -> Outcome + Send + Sync>;

pub(super) struct Rules {
    pub data: Arc<GameData>,
    pub now_ms: u64,
}

/// Account and name. The account only tells characters apart; it is never
/// shown.
pub(super) type Who = (String, String);

pub(super) enum Applied {
    Done {
        online: bool,
        outcome: Outcome,
    },
    /// Deleted or renamed meanwhile.
    Gone,
}

enum OnlineTry {
    Done(Outcome, Option<Saved>),
    /// Logging in: its session has not taken over yet.
    Entering,
    Offline,
    Gone,
}

enum OfflineTry {
    Done(Outcome),
    /// It logged in, or was saved, meanwhile.
    Again,
    Gone,
}

#[derive(Clone)]
pub(crate) struct Engine {
    world: SharedWorld,
    game: GameHandle,
    pub(super) storage_url: String,
    pub(super) data: Arc<GameData>,
    /// The longest piece of work on the game thread, in microseconds.
    longest: Arc<AtomicU64>,
}

impl Engine {
    pub(crate) async fn new(
        world: SharedWorld,
        game: GameHandle,
        storage_url: String,
    ) -> Result<Self> {
        let of = world.clone();
        let data = game.run(async move { of.data().await }).await?;
        Ok(Self {
            world,
            game,
            storage_url,
            data,
            longest: Arc::default(),
        })
    }

    /// The longest this command held the game thread at a stretch. Starts
    /// anew.
    pub(super) fn take_longest(&self) -> Duration {
        Duration::from_micros(self.longest.swap(0, Ordering::Relaxed))
    }

    /// One piece of work on the game thread.
    pub(super) async fn on_game<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut World) -> T + Send + 'static,
    ) -> Result<T> {
        let (world, longest) = (self.world.clone(), Arc::clone(&self.longest));
        let job = async move {
            let started = Instant::now();
            // Closing the world delivers and saves: that is part of it.
            let result = work(&mut world.open());
            let took = u64::try_from(started.elapsed().as_micros()).unwrap_or(u64::MAX);
            longest.fetch_max(took, Ordering::Relaxed);
            result
        };
        self.game
            .run(job)
            .await
            .context("the work on the game thread broke off")
    }

    pub(super) async fn storage<T: Send + 'static>(
        &self,
        work: impl FnOnce(&str) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let storage_url = self.storage_url.clone();
        storage_blocking(move || work(&storage_url)).await
    }

    /// Wait until storage has everything the game has saved so far.
    pub(super) async fn saves_written(&self) -> Result<()> {
        let world = self.world.clone();
        self.game
            .run(async move { world.saves_written().await })
            .await?
    }

    fn rules(&self) -> Rules {
        Rules {
            data: Arc::clone(&self.data),
            now_ms: self.world.simulation_clock().unix_time_ms(),
        }
    }

    pub(super) async fn everybody(&self) -> Result<Vec<Who>> {
        self.saves_written().await?;
        self.storage(stored::characters).await
    }

    /// The character `name`, if there is one.
    pub(super) async fn named(&self, name: &str) -> Result<Option<Who>> {
        let everybody = self.everybody().await?;
        Ok(everybody.into_iter().find(|(_, other)| other == name))
    }

    /// Do `work` to many characters. The answers come in no order.
    pub(super) async fn change_all(
        &self,
        change: i64,
        targets: Vec<(Who, Work)>,
    ) -> Vec<(String, Result<Applied>)> {
        let jobs: Vec<_> = targets
            .into_iter()
            .map(|(who, work)| async move {
                let applied = self.change(change, &who, &work).await;
                (who.1, applied)
            })
            .collect();
        futures_util::stream::iter(jobs)
            .buffer_unordered(AT_ONCE)
            .collect()
            .await
    }

    /// Do `work` to one character, exactly once, wherever it is. When this
    /// returns, the change and its log rows are in storage.
    pub(super) async fn change(&self, change: i64, who: &Who, work: &Work) -> Result<Applied> {
        for _ in 0..TRIES {
            match self.change_online(change, who, work).await? {
                OnlineTry::Done(outcome, saved) => {
                    if let Some(saved) = saved {
                        saved.await.context("the change could not be saved")?;
                    }
                    let online = true;
                    return Ok(Applied::Done { online, outcome });
                }
                OnlineTry::Gone => return Ok(Applied::Gone),
                OnlineTry::Entering => {
                    tokio::time::sleep(PAUSE).await;
                    continue;
                }
                OnlineTry::Offline => {}
            }
            match self.change_offline(change, who, work).await? {
                OfflineTry::Done(outcome) => {
                    let online = false;
                    return Ok(Applied::Done { online, outcome });
                }
                OfflineTry::Gone => return Ok(Applied::Gone),
                OfflineTry::Again => tokio::time::sleep(PAUSE).await,
            }
        }
        bail!(xlqy3_shared::tr!(
            "这个角色一直在上线或下线，没有改到，请再试一次"
        ))
    }

    async fn change_online(&self, change: i64, who: &Who, work: &Work) -> Result<OnlineTry> {
        let (who, work, rules) = (who.clone(), Arc::clone(work), self.rules());
        self.on_game(move |world| change_online(world, change, &who, &work, &rules))
            .await
    }

    async fn change_offline(&self, change: i64, who: &Who, work: &Work) -> Result<OfflineTry> {
        self.saves_written().await?;
        let ((account, name), work, rules) = (who.clone(), Arc::clone(work), self.rules());
        let prepared = self
            .storage(move |storage_url| {
                stored::load(storage_url, &account, &name)?
                    .map(|stored| prepare(change, (account, name), stored, &work, &rules))
                    .transpose()
            })
            .await?;
        let Some((outcome, save)) = prepared else {
            return Ok(OfflineTry::Gone);
        };
        let Some(save) = save else {
            return Ok(OfflineTry::Done(outcome));
        };
        let applied = Arc::clone(&save.applied);
        let queued = self
            .on_game(move |world| save_if_offline(world, save))
            .await?;
        let Some(saved) = queued else {
            return Ok(OfflineTry::Again);
        };
        saved.await.context("the change could not be saved")?;
        Ok(if applied.load(Ordering::Acquire) {
            OfflineTry::Done(outcome)
        } else {
            OfflineTry::Again
        })
    }
}

/// Change a character in the world. The game goes on when a piece of work
/// panics, so all that computes works on copies, and the world gets the
/// result with its save and its log in one go. Only telling the clients
/// comes after that.
fn change_online(
    world: &mut World,
    change: i64,
    (account, name): &Who,
    work: &Work,
    rules: &Rules,
) -> OnlineTry {
    let Some(before) = world.online.get(name).cloned() else {
        return OnlineTry::Offline;
    };
    match world.process_player_account(name) {
        Some(owner) if owner != account => return OnlineTry::Gone,
        Some(_) if world.storage_revisions.contains_key(name) => {}
        _ => return OnlineTry::Entering,
    }
    let mut character = Character {
        player: before.clone(),
        record: world.v3.players.get(name).cloned(),
    };
    let outcome = work(&mut character, rules);
    if !outcome.changed() {
        return OnlineTry::Done(outcome, None);
    }
    let changed = changed(&outcome);
    outside_change::settle(world, &before, &mut character.player, changed);
    let log = admin_save(change, account, name, &outcome, None);

    world.begin_turn();
    item_ledger::work_starts("", by_admin(change));
    if let Some(record) = character.record.filter(|_| changed.record) {
        world.v3.players.insert(name.clone(), record);
    }
    world.online.insert(name.clone(), character.player);
    let rows = world.changed_rows(name).into_iter().collect();
    world.save_together(rows);
    world.save_admin_change(log);
    if outcome.parts.iter().any(|part| part.place == Place::Trade) {
        crate::direct_trade::cancel_for(world, name, "partner-unavailable");
    }
    outside_change::publish(world, &before, changed);
    world.end_turn();
    let saved = world.snapshot_sink().map(|sink| sink.saved());
    OnlineTry::Done(outcome, saved)
}

/// Queue the save of a character who is still not in the world. Broken off
/// before the save is queued, this only makes the next login read the
/// unchanged save again.
fn save_if_offline(world: &mut World, save: AdminSave) -> Option<Saved> {
    let name = &save.character;
    if world.online.contains_key(name) || world.v3.unsaved.players.contains(name) {
        return None;
    }
    let offline = save.offline.as_ref()?;
    world.note_offline_edit(name, offline.revision);
    if offline.record_json != offline.old_record_json {
        // The next login reads it anew.
        world.v3.forget_player(name);
    }
    world.begin_turn();
    world.save_admin_change(save);
    world.end_turn();
    world.snapshot_sink().map(|sink| sink.saved())
}

fn prepare(
    change: i64,
    (account, name): Who,
    stored: Stored,
    work: &Work,
    rules: &Rules,
) -> Result<(Outcome, Option<AdminSave>)> {
    let mut character = Character {
        player: stored.player,
        record: stored.record,
    };
    let no_bag = Default::default();
    let bag = character.record.as_ref().map_or(&no_bag, |it| &it.bag);
    character.player.end_step(Some(bag));
    let outcome = work(&mut character, rules);
    if !outcome.changed() {
        return Ok((outcome, None));
    }
    let before = item_ledger::now_because(by_admin(change));
    let bag = character.record.as_ref().map_or(&no_bag, |it| &it.bag);
    let steps = character.player.take_steps(Some(bag));
    item_ledger::resume(before);
    let record_json = match &character.record {
        Some(record) if changed(&outcome).record => {
            Some(crate::v3_store::encode(record).map_err(anyhow::Error::msg)?)
        }
        _ => stored.record_json.clone(),
    };
    let offline = OfflineSave {
        revision: stored.revision,
        player_json: stored::encode(&character.player)?,
        record_json,
        old_record_json: stored.record_json,
        steps,
    };
    let save = admin_save(change, &account, &name, &outcome, Some(offline));
    Ok((outcome, Some(save)))
}

/// Why something changes, for the item ledger.
fn by_admin(change: i64) -> Cause {
    Cause::of(Kind::Admin, change.to_string())
}

fn admin_save(
    change_id: i64,
    account: &str,
    name: &str,
    outcome: &Outcome,
    offline: Option<OfflineSave>,
) -> AdminSave {
    AdminSave {
        change_id,
        account: account.to_owned(),
        character: name.to_owned(),
        before: outcome.before,
        after: outcome.after,
        short: outcome.short,
        parts: outcome.parts.clone(),
        undone: outcome.undone.clone(),
        offline,
        applied: Arc::new(AtomicBool::new(false)),
    }
}

/// Which parts of a character are different now.
fn changed(outcome: &Outcome) -> Changed {
    let mut changed = Changed::default();
    for part in &outcome.parts {
        match part.place {
            Place::Mail => changed.mailbox = true,
            Place::Stacks | Place::Pieces => changed.record = true,
            Place::Equip => changed.equipment = true,
            _ => changed.inventory = true,
        }
        changed.record |= matches!(part.kept, Kept::OnSale { .. });
    }
    changed
}
