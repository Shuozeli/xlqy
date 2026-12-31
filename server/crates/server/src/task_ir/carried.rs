//! What a character carries of one item, for every script that asks for some
//! or takes some.
//!
//! The source host looks at one stack only: `FindCarryItem(name, count)` gives
//! the first with enough. Units that differ in 认主, quality or last day never
//! share a stack, so somebody with enough could be told that he has too few.
//! Here the stacks of the backpack count together. What waits in the 百宝囊
//! does not: nothing is taken from there. Who is refused although he has
//! enough with it is told so.
//!
//! What somebody wears is not in the backpack. His equipment, mounts and pets
//! are safe behind the item lock too: while it is on, no script sees them.

use std::collections::HashMap;

use super::{IrArgument, IrInstruction, PlayerState, TaskIrCatalogue};
use crate::items::SOURCE_EQUIPMENT_KIND_MAX;
use anyhow::{ensure, Result};
use xlqy3_shared::models::ItemSlot;
use xlqy3_shared::tr;

/// Scripts that ask for exactly one of an item where they mean "has it": two
/// of them, in one stack or in two, are two now.
const HAS_ONE: [(&str, u32, &str, &str); 5] = [
    (tr!(r"talk\杭州城\情缘仙子.txt"), 6, "==", ">="),
    (tr!(r"talk\武陵源\李绅.txt"), 61, "!=", "<"),
    (tr!(r"task\江陵府\忍死须臾.txt"), 38, "!=", "<"),
    (tr!(r"task\活动\七夕玫瑰活动.txt"), 145, "==", ">="),
    (tr!(r"task\活动\七夕玫瑰活动.txt"), 165, "==", ">="),
];

/// Whether the item lock keeps `item` from everybody who asks for it.
fn is_locked(player: &PlayerState, item: &ItemSlot) -> bool {
    player.item_lock && item.kind <= SOURCE_EQUIPMENT_KIND_MAX
}

/// How many of `name` the backpack holds, and how many more are locked.
fn units(player: &PlayerState, name: &str, today: i32) -> (u64, u64) {
    let bag = player.inventory.bag.iter().flatten();
    let usable = bag.filter(|item| item.name == name && !crate::inventory::is_expired(item, today));
    usable.fold((0, 0), |(free, locked), item| {
        let units = u64::from(item.quantity);
        if is_locked(player, item) {
            (free, locked + units)
        } else {
            (free + units, locked)
        }
    })
}

/// `GetItem`: how many of `name` the backpack holds, or 0 when those are fewer
/// than `minimum`.
pub(crate) fn held(player: &PlayerState, name: &str, minimum: u64, today: i32) -> i64 {
    let (units, _) = units(player, name, today);
    if units < minimum {
        return 0;
    }
    i64::try_from(units).unwrap_or(i64::MAX)
}

/// What was put into an item, or what it dropped with. A plain one has the
/// least; the class counts most, then the stars.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Worth {
    pub(super) class: i32,
    pub(super) stars: u8,
    pub(super) gems: u32,
    /// Special attributes, 洗练 lines and the enchantment.
    pub(super) lines: usize,
    /// 资质 of a pet, or the rank of a mount.
    pub(super) rank: u8,
    pub(super) quality: i32,
    pub(super) pet_level: u8,
    pub(super) pet_exp: i64,
}

impl Worth {
    fn of(item: &ItemSlot) -> Self {
        let inlays = item.inlay_stacks.iter().map(|stack| u32::from(stack.count));
        let lines = item.innate_affixes.len() + item.refine_lines.len();
        Self {
            class: item.item_class,
            stars: item.enchant,
            gems: u32::from(item.gem_count) + inlays.sum::<u32>(),
            lines: lines + usize::from(!item.v3_enchant_id.is_empty()),
            rank: item.pet_aptitude.max(item.mount_tier),
            quality: item.quality,
            pet_level: item.pet_level,
            pet_exp: item.pet_exp,
        }
    }
}

/// A stack that units may come from.
pub(super) struct Stack<K> {
    pub(super) place: K,
    pub(super) units: u16,
    /// 0 when it lasts for ever.
    pub(super) expires_at_day: i32,
    pub(super) bound: bool,
    pub(super) worth: Worth,
}

/// How `wanted` units come out of `stacks`, from one after the other. The
/// plainest goes first. Among equals it is what expires soonest, then what is
/// 认主: what can be traded stays longest, also when one stack alone would do.
/// Nothing when all together are too few.
pub(super) fn parts<K: Copy>(mut stacks: Vec<Stack<K>>, wanted: u16) -> Vec<(K, u16)> {
    stacks.sort_by_key(|stack| {
        (
            stack.worth,
            stack.expires_at_day == 0,
            stack.expires_at_day,
            !stack.bound,
        )
    });
    let mut left = wanted;
    let mut parts = Vec::new();
    for stack in stacks {
        let part = left.min(stack.units);
        if part > 0 {
            parts.push((stack.place, part));
            left -= part;
        }
    }
    if left > 0 {
        parts.clear();
    }
    parts
}

/// Takes `wanted` of `name` out of the backpack: all of them, or none when
/// there are too few. Returns whether it did.
pub(crate) fn take(player: &mut PlayerState, name: &str, wanted: u16, today: i32) -> bool {
    player.inventory.normalize_source_item_order();
    let stacks = (player.inventory.source_ordered_bag_indices().into_iter())
        .filter_map(|place| {
            let item = player.inventory.bag[place].as_ref()?;
            let usable = item.name == name
                && !crate::inventory::is_expired(item, today)
                && !is_locked(player, item);
            usable.then(|| Stack {
                place,
                units: item.quantity,
                expires_at_day: item.expires_at_day,
                bound: item.bound,
                worth: Worth::of(item),
            })
        })
        .collect();
    let parts = parts(stacks, wanted);
    for (place, units) in &parts {
        crate::crafting::consume_bag_at(&mut player.inventory, *place, *units);
    }
    !parts.is_empty()
}

/// What a script found when it asked for an item of which there is some more,
/// in the 百宝囊 or behind the item lock.
#[derive(Debug, Clone, Copy)]
pub struct Found {
    carried: u64,
    locked: u64,
    waiting: u64,
    minimum: u64,
}

impl Found {
    pub(super) fn of(player: &PlayerState, name: &str, minimum: u64, today: i32) -> Option<Self> {
        let (carried, locked) = units(player, name, today);
        let waiting = player.v3_bag().map_or(0, |bag| bag.count_item(name));
        (locked > 0 || waiting > 0).then_some(Self {
            carried,
            locked,
            waiting,
            minimum,
        })
    }

    /// Whether the answer is refused only because of where the units are,
    /// when the script goes on with `answer operator asked`.
    fn is_enough_with_the_rest(self, operator: &str, asked: i64) -> bool {
        let asked = u64::try_from(asked).unwrap_or(0);
        let wanted = match operator {
            "<" => asked,
            "<=" => asked.saturating_add(1),
            "==" if asked == 0 => 1,
            _ => return false,
        };
        let wanted = wanted.max(self.minimum);
        let rest = self.locked.saturating_add(self.waiting);
        self.carried < wanted && self.carried.saturating_add(rest) >= wanted
    }

    /// Where the rest is.
    fn line(self) -> String {
        if self.locked > 0 {
            tr!("背包里还有 {} 个，物品锁打开后才算。", self.locked)
        } else {
            tr!("百宝囊里还有 {} 个，取到背包里才算。", self.waiting)
        }
    }
}

/// What a running script asked for, to tell somebody who is refused where the
/// rest is.
#[derive(Debug, Clone, Default)]
pub(super) struct Refusals {
    /// By the variable that holds the answer.
    found: HashMap<String, Found>,
    refused: Option<Found>,
}

impl Refusals {
    /// `line` may write its variables; `found` is what it asked for.
    pub(super) fn called(&mut self, line: &IrInstruction, found: Option<Found>) {
        if found.is_none() && self.found.is_empty() {
            return;
        }
        let written = line.arguments.iter().filter_map(IrArgument::variable);
        written.clone().for_each(|variable| self.forget(variable));
        if let (Some(found), Some(answer)) = (found, written.last()) {
            self.found.insert(answer.to_string(), found);
        }
    }

    /// `variable` holds something else now.
    pub(super) fn forget(&mut self, variable: &str) {
        self.found.remove(variable);
    }

    /// The script goes into the branch of `line`, an `If`.
    pub(super) fn branch(&mut self, line: &IrInstruction) {
        if let Some(found) = self.found.get(&line.left.name) {
            let refused = line.right.kind == "integer"
                && found.is_enough_with_the_rest(&line.operator.normalized, line.right.value);
            self.refused = refused.then_some(*found);
        }
    }

    pub(super) fn branch_ends(&mut self) {
        self.refused = None;
    }

    /// The line behind a refusal that was just told.
    pub(super) fn line(&mut self) -> Option<String> {
        Some(self.refused.take()?.line())
    }
}

impl TaskIrCatalogue {
    pub(super) fn ask_for_one_or_more(&mut self) -> Result<()> {
        for (id, number, source, ours) in HAS_ONE {
            let mut found = 0;
            let scripts = self
                .server_scripts
                .iter_mut()
                .chain(&mut self.client_scripts);
            for line in scripts
                .filter(|script| script.id == id)
                .flat_map(|script| &mut script.instructions)
                .filter(|line| line.op == "if" && line.source_line == number)
            {
                ensure!(
                    line.operator.normalized == source && line.right.value == 1,
                    "{id} asks in another way at line {number}"
                );
                line.operator.normalized = ours.into();
                found += 1;
            }
            ensure!(found == 1, "{id} has {found} questions at line {number}");
        }
        Ok(())
    }
}
