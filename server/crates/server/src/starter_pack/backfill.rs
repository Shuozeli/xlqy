//! One-time backfill of the maxed starter mount for existing characters
//! (user decision 2026-11-22; `xlqy3-server --backfill-starter-mount
//! [--dry-run]`, run against a stopped server's local SQLite file; see
//! docs/new-character-starter-pack.md).
//!
//! For every active character:
//!
//! * a character that already owns a maxed mount of its sect's line, at any
//!   level, is left alone, so a re-run changes nothing;
//! * otherwise the first mount of its sect's 坐骑升级 line it owns (equipped,
//!   then bag, then storage, then the quick/craft/sale bars and the cursor) is
//!   maxed in place at its own level and model
//!   ([`super::mount::MountRules::maxed`]: a level is never lowered; same
//!   instance, binding, stars and gems);
//! * a character without one gets a new bound level-60 maxed mount in the bag,
//!   else in storage; with both full it is reported as skipped.
//!
//! `--give-starter-mount` is the 3.0 twin: a character made before the pack
//! held the level-50 宝器 mount gets that same mount in the bag, else in
//! storage. Nothing it owns is changed. It is skipped when it still has the
//! unopened pack, or already owns a mount of its sect's line that is at least
//! a 宝器 with every 附加属性, so a re-run gives nothing twice.
//!
//! Saves are decoded through the durable save codec (migrating older
//! versions), changed through the typed models and written back at the
//! current save version in one SQLite transaction. A dry run reports the
//! same summary and writes nothing.

use std::fmt::Write as _;
use std::path::Path;

use anyhow::{Context, Result};
use xlqy3_shared::models::{ItemContainer, ItemSlot, PlayerState, Profession};

use super::mount::MountRules;
use crate::{
    equipment_lines::EquipmentLineCatalogue, equipment_progression::refine::RefineRules,
    items::ItemCatalogue, pet_mount::PetMountRules,
};

/// Which mount a run gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Gift {
    /// `--backfill-starter-mount`: the maxed 神器 of the 2.0 pack.
    Maxed,
    /// `--give-starter-mount`: the level-50 宝器 of the 3.0 pack.
    Starter,
}

/// What the backfill did (or would do) to one character.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// Already owns the maxed mount.
    Already,
    /// Upgraded an owned sect mount in `container`, from `from`.
    Upgraded {
        container: ItemContainer,
        from: String,
    },
    /// Added a new maxed mount to `container` (bag or storage).
    Granted { container: ItemContainer },
    /// Nothing done, with the reason.
    Skipped(&'static str),
}

impl Outcome {
    fn changed(&self) -> bool {
        matches!(self, Self::Upgraded { .. } | Self::Granted { .. })
    }
}

/// Totals and one line per changed or skipped character.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Summary {
    pub(crate) dry_run: bool,
    pub(crate) scanned: usize,
    pub(crate) upgraded: usize,
    pub(crate) granted_bag: usize,
    pub(crate) granted_storage: usize,
    pub(crate) already: usize,
    pub(crate) skipped: usize,
    pub(crate) lines: Vec<String>,
}

impl Summary {
    pub(crate) fn render(&self) -> String {
        let mut out = String::new();
        let mode = if self.dry_run {
            "DRY RUN (nothing written)"
        } else {
            "APPLIED"
        };
        let _ = writeln!(out, "starter mount backfill: {mode}");
        for line in &self.lines {
            let _ = writeln!(out, "  {line}");
        }
        let _ = writeln!(
            out,
            "characters scanned={} upgraded={} granted={} (bag={} storage={}) already_maxed={} skipped={}",
            self.scanned,
            self.upgraded,
            self.granted_bag + self.granted_storage,
            self.granted_bag,
            self.granted_storage,
            self.already,
            self.skipped
        );
        out
    }

    fn record(&mut self, account: &str, player: &PlayerState, outcome: &Outcome, mount: &str) {
        self.scanned += 1;
        let who = format!("{account}/{}", player.name);
        match outcome {
            Outcome::Already => self.already += 1,
            Outcome::Upgraded { container, from } => {
                self.upgraded += 1;
                self.lines
                    .push(format!("upgraded {who}: {from} ({container:?}) maxed"));
            }
            Outcome::Granted { container } => {
                match container {
                    ItemContainer::Store => self.granted_storage += 1,
                    _ => self.granted_bag += 1,
                }
                self.lines
                    .push(format!("granted {who}: {mount} ({container:?})"));
            }
            Outcome::Skipped(reason) => {
                self.skipped += 1;
                self.lines.push(format!("skipped {who}: {reason}"));
            }
        }
    }
}

/// Owned item slots in backfill priority order.
fn owned_slots(player: &mut PlayerState) -> Vec<(ItemContainer, &mut Option<ItemSlot>)> {
    let inventory = &mut player.inventory;
    let mut slots = Vec::new();
    slots.extend(
        inventory
            .equip
            .matching_mut(|_| true)
            .map(|slot| (ItemContainer::Equip, slot)),
    );
    slots.extend(
        inventory
            .bag
            .matching_mut(|_| true)
            .map(|slot| (ItemContainer::Bag, slot)),
    );
    slots.extend(
        inventory
            .store
            .matching_mut(|_| true)
            .map(|slot| (ItemContainer::Store, slot)),
    );
    slots.extend(
        inventory
            .quick
            .matching_mut(|_| true)
            .map(|slot| (ItemContainer::Quick, slot)),
    );
    slots.extend(
        inventory
            .craft
            .matching_mut(|_| true)
            .map(|slot| (ItemContainer::Craft, slot)),
    );
    slots.extend(
        inventory
            .sale
            .matching_mut(|_| true)
            .map(|slot| (ItemContainer::Sale, slot)),
    );
    slots.push((ItemContainer::Cursor, &mut inventory.cursor));
    slots
}

/// Put `item` in the first empty storage slot.
fn add_to_storage(player: &mut PlayerState, items: &ItemCatalogue, mut item: ItemSlot) -> bool {
    if items.validate_slot(&item).is_err() {
        return false;
    }
    let inventory = &mut player.inventory;
    let Some(index) = inventory.store.iter().position(Option::is_none) else {
        return false;
    };
    inventory.prepare_source_item_for_insert(&mut item);
    let id = item.source_instance_id;
    inventory.store[index] = Some(item);
    inventory.note_source_item_appended(ItemContainer::Store, id);
    true
}

/// Give `player` its maxed sect mount (see the module docs).
pub(crate) fn backfill_player(rules: &MountRules<'_>, player: &mut PlayerState) -> Result<Outcome> {
    let profession = player.profession;
    if profession == Profession::None {
        return Ok(Outcome::Skipped("no playable profession"));
    }
    if owned_slots(player).iter().any(|(_, slot)| {
        slot.as_ref()
            .is_some_and(|item| rules.is_maxed(item, profession))
    }) {
        return Ok(Outcome::Already);
    }
    let name = player.name.clone();
    for (container, slot) in owned_slots(player) {
        let Some(item) = slot
            .as_ref()
            .filter(|item| rules.is_sect_mount(item, profession))
        else {
            continue;
        };
        let from = item.name.clone();
        let maxed = rules
            .maxed(item, profession)
            .with_context(|| format!("upgrade {from} of {name}"))?;
        *slot = Some(maxed);
        return Ok(Outcome::Upgraded { container, from });
    }
    add_new(rules, player, rules.new_maxed(profession)?)
}

/// Put a new mount in the bag, else in storage.
fn add_new(rules: &MountRules<'_>, player: &mut PlayerState, mount: ItemSlot) -> Result<Outcome> {
    match crate::inventory::add_to_bag(&mut player.inventory, rules.items, mount.clone()) {
        Ok(_) => {
            return Ok(Outcome::Granted {
                container: ItemContainer::Bag,
            })
        }
        Err(error) if error.0 == "inventory-full" => {}
        Err(error) => anyhow::bail!("mount rejected for {}: {}", player.name, error.0),
    }
    if add_to_storage(player, rules.items, mount) {
        return Ok(Outcome::Granted {
            container: ItemContainer::Store,
        });
    }
    Ok(Outcome::Skipped("bag and storage are full"))
}

/// Give `player` the mount of today's starter pack (see the module docs).
pub(crate) fn give_starter(rules: &MountRules<'_>, player: &mut PlayerState) -> Result<Outcome> {
    let profession = player.profession;
    if profession == Profession::None {
        return Ok(Outcome::Skipped("no playable profession"));
    }
    let owned = owned_slots(player);
    let owns = |wanted: &dyn Fn(&ItemSlot) -> bool| {
        owned.iter().any(|(_, slot)| slot.as_ref().is_some_and(wanted))
    };
    if owns(&|item| rules.is_starter_or_better(item, profession)) {
        return Ok(Outcome::Already);
    }
    if owns(&|item| item.name == super::PACK_ITEM) {
        return Ok(Outcome::Skipped("the starter pack is not opened yet"));
    }
    add_new(rules, player, rules.new_starter(profession)?)
}

/// Run the backfill over every active character of `storage_url`.
pub(crate) fn run(storage_url: &str, data: &Path, gift: Gift, dry_run: bool) -> Result<Summary> {
    crate::v3_config::init_global(data.join("v3")).map_err(anyhow::Error::msg)?;
    let items = ItemCatalogue::load(data)?;
    let pet_mount = PetMountRules::load(data, &items)?;
    let mut lines = EquipmentLineCatalogue::load(data, &items)?;
    lines.install_mount_lines(&pet_mount, &items)?;
    let refine = RefineRules::load(data, &items)?;
    let rules = MountRules {
        items: &items,
        lines: &lines,
        refine: &refine,
        pet_mount: &pet_mount,
    };
    run_with(&rules, storage_url, gift, dry_run)
}

pub(crate) fn run_with(
    rules: &MountRules<'_>,
    storage_url: &str,
    gift: Gift,
    dry_run: bool,
) -> Result<Summary> {
    let records = crate::db::active_player_records(storage_url)?;
    let mut summary = Summary {
        dry_run,
        ..Summary::default()
    };
    let mut changed = Vec::new();
    for (account, loaded) in records {
        let mut player = loaded.player;
        let (outcome, tier) = match gift {
            Gift::Maxed => (backfill_player(rules, &mut player)?, 60),
            Gift::Starter => (give_starter(rules, &mut player)?, 50),
        };
        let mount = rules
            .sect_mount_name(player.profession, tier)
            .unwrap_or_default()
            .to_owned();
        summary.record(&account, &player, &outcome, &mount);
        if outcome.changed() {
            changed.push((account, loaded.revision, player));
        }
    }
    if !dry_run && !changed.is_empty() {
        let rows = changed
            .iter()
            .map(|(account, revision, player)| (account.as_str(), *revision, player))
            .collect::<Vec<_>>();
        crate::db::save_players_if_revisions(storage_url, &rows)
            .context("write the backfilled characters")?;
    }
    Ok(summary)
}

#[cfg(test)]
#[path = "backfill_tests.rs"]
mod tests;
