//! 批量使用 (owner request 2026-12-14): use many of one stack in one command.
//!
//! The batch is the ordinary single use repeated inside the command's
//! transaction: every requirement, script, roll and refusal is the single
//! use's own, and a failed command restores the whole stack. Only items whose
//! effect lands on the actor may batch (`task_ir::batch_use`, food and pet
//! food). It stops early when the item is refused or kept (level cap, no bag
//! room) and before anything would pile up behind a full bag.
//!
//! The client gets one result with the number used, and the last state of
//! everything that each use would have sent again.

use super::*;
use xlqy3_shared::models::{Inventory, ItemSlot};

/// The most uses one command runs; a longer stack takes another command.
pub(crate) const MAX_USES: u16 = 999;

/// Uses per world job; about 10 ms, so the world keeps its own pace.
const USES_PER_STEP: u16 = 20;

/// Source item kinds 食物 and 宠物食物.
const FOOD_KINDS: [u8; 2] = [11, 12];
const SCRIPT_KINDS: [u8; 2] = [14, 15];

/// What one command's uses stage for after the save.
#[derive(Default)]
struct Staged {
    teleports: Vec<TeleportPublication>,
    session_teleports: Vec<SessionTeleportPublication>,
    player_states: Vec<PlayerStatePublication>,
    dialogues: Vec<TaskDialoguePublication>,
    worlds: Vec<TaskWorldPublication>,
    database: Vec<crate::task_ir::TaskDatabaseAction>,
}

/// One 批量使用 command. The session runs [`Self::step_in`] as separate world
/// jobs of [`USES_PER_STEP`] uses, so a long batch never holds the world, then
/// [`Self::finish_in`] once. All of it stays inside the command's transaction.
pub(super) struct ItemBatch {
    container: ItemContainer,
    slot: u8,
    quantity: u16,
    /// The stack as the first step found it, and how many uses to run.
    started: Option<(ItemSlot, u16)>,
    used: u16,
    sent: Out,
    staged: Staged,
    last_receipt_before: u64,
    bag_full: bool,
}

/// What a step found.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Step {
    More,
    Done,
}

impl ItemBatch {
    pub(super) fn new(container: ItemContainer, slot: u8, quantity: u16) -> Self {
        Self {
            container,
            slot,
            quantity,
            started: None,
            used: 0,
            sent: Out::new(),
            staged: Staged::default(),
            last_receipt_before: 0,
            bag_full: false,
        }
    }

    fn stack<'a>(&self, player: &'a PlayerState) -> Option<&'a ItemSlot> {
        stack(player, self.container, self.slot)
    }

    fn refuse(&mut self, player: &PlayerState, item_name: &str, reason: &str) -> Step {
        self.sent
            .push(Outgoing::Message(refused(player, item_name, reason)));
        Step::Done
    }

    /// Check the command, then run up to [`USES_PER_STEP`] uses.
    pub(super) fn step_in(
        &mut self,
        player: &mut PlayerState,
        world: &mut crate::world::World,
        visibility: &SessionVisibility,
        deleted_character_counts: &HashMap<String, u32>,
        active_character_names: &HashSet<String>,
    ) -> Result<Step> {
        if self.started.is_none() {
            let Some(selected) = self.stack(player).cloned() else {
                return Ok(self.refuse(player, "", "empty-source-slot"));
            };
            if world.task_dialogues.contains_key(&player.name) {
                return Ok(self.refuse(player, &selected.name, "script-running"));
            }
            if !allows_batch(world, &selected) {
                return Ok(self.refuse(player, &selected.name, "item-not-batchable"));
            }
            self.last_receipt_before = player
                .inventory
                .source_item_receipts
                .iter()
                .map(|receipt| receipt.id)
                .max()
                .unwrap_or(0);
            let wanted = self.quantity.min(selected.quantity).min(MAX_USES);
            self.started = Some((selected, wanted));
        }
        let (selected, wanted) = self.started.clone().expect("set above");
        let step_end = wanted.min(self.used + USES_PER_STEP);
        while self.used < step_end {
            let Some(left_before) = self
                .stack(player)
                .filter(|item| item.name == selected.name)
                .map(|item| item.quantity)
            else {
                return Ok(Step::Done);
            };
            if self.used > 0 {
                // One command, one shared 一秒 timer: it restarts with the last use.
                player.effects.item_use_cooldown = 0;
            }
            let (container, slot) = (self.container, self.slot);
            let outcome = world_job::run_in(world, player, |world, job_player| {
                world_job::with_player(world, job_player, |world, player| {
                    crate::inventory::use_item(
                        player,
                        &world.data.items,
                        container,
                        slot,
                        crate::inventory::source_local_day(),
                    )
                })
            });
            let intent = match outcome {
                Ok(outcome) => outcome.script,
                Err(error) if self.used == 0 => {
                    return Ok(self.refuse(player, &selected.name, error.0));
                }
                Err(_) => return Ok(Step::Done),
            };
            let Some(intent) = intent else {
                self.used += 1;
                continue;
            };
            execute_source_item_use_in(
                intent,
                player,
                world,
                &mut self.sent,
                visibility,
                &mut self.staged.teleports,
                &mut self.staged.session_teleports,
                &mut self.staged.player_states,
                &mut self.staged.dialogues,
                &mut self.staged.worlds,
                deleted_character_counts,
                active_character_names,
                &mut self.staged.database,
            )?;
            self.staged.keep_last_states();
            let left = self
                .stack(player)
                .filter(|item| item.name == selected.name)
                .map_or(0, |item| item.quantity);
            if left >= left_before {
                // Refused or kept (level cap, 物品栏空间不足): its line says why.
                return Ok(Step::Done);
            }
            self.used += 1;
            if self.staged.needs_the_player_now() {
                return Ok(Step::Done);
            }
            let held = &player.inventory;
            if held.cursor.is_some() || !held.pending_pick_items.is_empty() {
                self.bag_full = self.used < wanted;
                return Ok(Step::Done);
            }
        }
        Ok(if self.used < wanted {
            Step::More
        } else {
            Step::Done
        })
    }

    /// Answer the client once for the whole batch and hand over what the uses
    /// staged for after the save.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn finish_in(
        mut self,
        player: &mut PlayerState,
        writer: &mut Out,
        teleport_publications: &mut Vec<TeleportPublication>,
        session_teleport_publications: &mut Vec<SessionTeleportPublication>,
        player_state_publications: &mut Vec<PlayerStatePublication>,
        task_dialogue_publications: &mut Vec<TaskDialoguePublication>,
        task_world_publications: &mut Vec<TaskWorldPublication>,
        task_database_actions: &mut Vec<crate::task_ir::TaskDatabaseAction>,
    ) {
        match &self.started {
            Some((selected, _)) if self.used > 0 => {
                merge_receipts(&mut player.inventory, self.last_receipt_before);
                writer.push(Outgoing::Message(player_action_result(
                    player,
                    ActionKind::ItemUse,
                    ActionResultKind::Accepted,
                    "",
                    "",
                    0,
                    0,
                    &selected.name,
                    u32::from(self.used),
                    &player.map,
                    "",
                )));
                writer.push(Outgoing::Message(system_line(xlqy3_shared::tr!(
                    "批量使用了{}个{}",
                    self.used,
                    selected.name
                ))));
                for outgoing in last_of_each(self.sent.take()) {
                    writer.push(outgoing);
                }
                if self.bag_full {
                    writer.push(Outgoing::Message(system_line(
                        xlqy3_shared::tr!("背包已满，批量使用已停止").into(),
                    )));
                }
                writer.push(Outgoing::Message(inventory_update(player)));
                self.staged.keep_one_of_each_presentation();
                // A script stages the player as its own use left them; what the
                // world gets is the player after the last use.
                for publication in &mut self.staged.player_states {
                    publication.player = player.clone();
                }
            }
            // Nothing used: the one refusal (or kept item) speaks for itself.
            _ => writer.append(&mut self.sent),
        }
        teleport_publications.extend(self.staged.teleports);
        session_teleport_publications.extend(self.staged.session_teleports);
        player_state_publications.extend(self.staged.player_states);
        task_dialogue_publications.extend(self.staged.dialogues);
        task_world_publications.extend(self.staged.worlds);
        task_database_actions.extend(self.staged.database);
    }
}

fn stack(player: &PlayerState, container: ItemContainer, slot: u8) -> Option<&ItemSlot> {
    match container {
        ItemContainer::Bag => &player.inventory.bag,
        ItemContainer::Quick => &player.inventory.quick,
        _ => return None,
    }
    .get(usize::from(slot))?
    .as_ref()
}

fn allows_batch(world: &crate::world::World, item: &ItemSlot) -> bool {
    if FOOD_KINDS.contains(&item.kind) {
        return true;
    }
    // A 符 has its own four-second 准备使用 for every use.
    if !SCRIPT_KINDS.contains(&item.kind) || item.name.contains('符') {
        return false;
    }
    let script = world
        .data
        .items
        .definition(&item.name)
        .and_then(|definition| definition.behavior.script_file.as_deref());
    match (script, world.data.task_ir.as_ref()) {
        (Some(script), Some(ir)) => ir.item_script_allows_batch(script),
        _ => false,
    }
}

fn refused(player: &PlayerState, item_name: &str, reason: &str) -> S2cMsg {
    player_action_result(
        player,
        ActionKind::ItemUse,
        ActionResultKind::Rejected,
        "",
        "",
        0,
        0,
        item_name,
        0,
        &player.map,
        reason,
    )
}

fn system_line(text: String) -> S2cMsg {
    S2cMsg::Chat {
        channel: xlqy3_shared::chat_channel::SYSTEM,
        from: String::new(),
        to: String::new(),
        text,
    }
}

/// Item receipts become one line per item name instead of one per use.
fn merge_receipts(inventory: &mut Inventory, last_before: u64) {
    let mut merged: Vec<xlqy3_shared::models::SourceItemReceipt> = Vec::new();
    for receipt in std::mem::take(&mut inventory.source_item_receipts) {
        match merged
            .iter_mut()
            .find(|kept| kept.id > last_before && kept.name == receipt.name)
        {
            Some(kept) if receipt.id > last_before => kept.quantity += receipt.quantity,
            _ => merged.push(receipt),
        }
    }
    inventory.source_item_receipts = merged;
}

/// The uses' replies without their repeats: every distinct chat line once and
/// the last message of each other kind. Those carry absolute state, so the
/// last one is the state after the whole batch. The per-use results are
/// dropped; the batch sends its own.
fn last_of_each(messages: Vec<Outgoing>) -> Vec<Outgoing> {
    let mut lines = HashSet::new();
    let mut kinds = HashSet::new();
    let mut kept = Vec::new();
    for outgoing in messages.into_iter().rev() {
        let keep = match &outgoing {
            Outgoing::Message(S2cMsg::ActionResult { .. } | S2cMsg::Inventory { .. }) => false,
            Outgoing::Message(S2cMsg::Chat { channel, text, .. }) => {
                lines.insert((*channel, text.clone()))
            }
            Outgoing::Message(message) => kinds.insert(std::mem::discriminant(message)),
            Outgoing::Encoded(_) | Outgoing::Batch(_) => true,
        };
        if keep {
            kept.push(outgoing);
        }
    }
    kept.reverse();
    kept
}

impl Staged {
    /// Other players see one effect and each announcement once. Item and
    /// audit actions all stay.
    fn keep_one_of_each_presentation(&mut self) {
        use crate::task_ir::TaskWorldAction;
        let mut announced = HashSet::new();
        let mut effect_seen = false;
        for publication in self.worlds.iter_mut().rev() {
            let mut kept: Vec<_> = std::mem::take(&mut publication.actions)
                .into_iter()
                .rev()
                .filter(|action| match action {
                    TaskWorldAction::WorldMessage { text } => announced.insert(text.clone()),
                    TaskWorldAction::ActorEffect(_) => !std::mem::replace(&mut effect_seen, true),
                    _ => true,
                })
                .collect();
            kept.reverse();
            publication.actions = kept;
        }
        self.worlds
            .retain(|publication| !publication.actions.is_empty());
    }

    /// Each of these holds a whole player or connection; only the last is the
    /// state the command commits.
    fn keep_last_states(&mut self) {
        self.player_states
            .drain(..self.player_states.len().saturating_sub(1));
        self.dialogues
            .drain(..self.dialogues.len().saturating_sub(1));
    }

    /// A script that moved the player or waits for an answer ends the batch.
    fn needs_the_player_now(&self) -> bool {
        !self.teleports.is_empty()
            || !self.session_teleports.is_empty()
            || self
                .dialogues
                .last()
                .is_some_and(|dialogue| dialogue.after.is_some())
    }
}

#[cfg(test)]
mod tests;
