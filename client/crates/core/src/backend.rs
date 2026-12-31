//! A minimal, test-only mirror of the authoritative server: it holds a typed
//! [`WorldSnapshot`] and applies [`ServerAction`]s back onto it, just enough to
//! verify the client round-trip (加点 → str/base_pts; equip → item moves bag↔equip;
//! upskill/cast/use → level/mana/qty). NOT the real server — no formulas.
use std::collections::HashSet;

use super::event::ServerAction;
use super::model::EquipSlot;
use super::world::{ItemInstance, SkillEntry, UserData, WorldSnapshot};

pub struct FakeBackend {
    /// the current server state (same shape the wire fills)
    pub world: WorldSnapshot,
    /// The player whose data the server gives when he is asked for.
    profile: UserData,
}

impl FakeBackend {
    pub fn new(world: WorldSnapshot) -> Self {
        let profile = world.userdata.clone();
        FakeBackend { world, profile }
    }

    /// Apply one action, mutating the world the way the real server would.
    /// Unhandled verbs are intentional no-ops (still visible via `actions_sent`).
    pub fn apply(&mut self, action: &ServerAction) {
        match action {
            ServerAction::InventoryItem {
                operation: crate::assistant::items::ItemOperation::Use,
                bag_slot,
                ..
            } => {
                self.use_bag_item(i64::from(*bag_slot));
                return;
            }
            ServerAction::MoveItem { from, to } => {
                self.move_item(*from, *to);
                return;
            }
            ServerAction::TransferStoreGold { amount } => {
                if *amount > 0 {
                    let value = (*amount).min(self.world.char.gold.max(0));
                    self.world.char.gold -= value;
                    self.world.store_gold += value;
                } else {
                    let value = amount.saturating_abs().min(self.world.store_gold.max(0));
                    self.world.store_gold -= value;
                    self.world.char.gold += value;
                }
                return;
            }
            _ => {}
        }
        let ServerAction::Act { verb, arg, idx } = action else {
            return;
        };
        match verb.as_str() {
            "alloc" => self.alloc(arg, *idx as i64),
            "equip" => self.equip(*idx as i64),
            "unequip" => self.unequip(*idx as i64),
            "movebag" => self.movebag(arg.parse().unwrap_or(0), *idx as i64),
            "sortbag" => self.sortbag(),
            "upskill" => self.upskill(arg),
            "cast" => self.cast(arg),
            "use" => self.use_bag_item(*idx as i64),
            "seefriend" if *arg == self.profile.name => self.world.userdata = self.profile.clone(),
            "portrait" => self.world.char.portrait = *idx as i64,
            _ => {}
        }
    }

    fn move_item(&mut self, from: super::model::SlotRef, to: super::model::SlotRef) {
        use super::model::SlotRef;
        fn take_slot(world: &mut WorldSnapshot, slot: SlotRef) -> Option<ItemInstance> {
            match slot {
                SlotRef::Bag(index) => take(&mut world.bag, i64::from(index)),
                SlotRef::Storage(index) => take(&mut world.store, i64::from(index)),
                SlotRef::LifeSkill(index) => take(&mut world.craft, i64::from(index)),
                _ => None,
            }
        }
        fn put_slot(world: &mut WorldSnapshot, slot: SlotRef, mut item: ItemInstance) -> bool {
            let (list, index) = match slot {
                SlotRef::Bag(index) => (&mut world.bag, i64::from(index)),
                SlotRef::Storage(index) => (&mut world.store, i64::from(index)),
                SlotRef::LifeSkill(index) => (&mut world.craft, i64::from(index)),
                _ => return false,
            };
            item.i = index;
            list.push(item);
            true
        }
        if from == to {
            return;
        }
        let Some(item) = take_slot(&mut self.world, from) else {
            return;
        };
        let displaced = take_slot(&mut self.world, to);
        if !put_slot(&mut self.world, to, item.clone()) {
            let _ = put_slot(&mut self.world, from, item);
            return;
        }
        if let Some(displaced) = displaced {
            let _ = put_slot(&mut self.world, from, displaced);
        }
    }

    // 加点: str/cel/body/soul += n; potential -= n.
    fn alloc(&mut self, field: &str, n: i64) {
        let ch = &mut self.world.char;
        match field {
            "strength" => ch.str_ += n,
            "celerity" => ch.cel += n,
            "body" => ch.body += n,
            "soul" => ch.soul += n,
            _ => return,
        }
        ch.base_pts = (ch.base_pts - n).max(0);
    }

    // 装备: bag item at `bag_idx` → its equip slot (swap old back to bag if occupied).
    fn equip(&mut self, bag_idx: i64) {
        let Some(item) = take(&mut self.world.bag, bag_idx) else {
            return;
        };
        let kind = item.equip_slot.max(0) as u8;
        let slot = if kind == 2 {
            [2_i64, 3_i64]
                .into_iter()
                .find(|slot| !self.world.equip.iter().any(|item| item.i == *slot))
                .unwrap_or(2)
        } else {
            EquipSlot::first_for_kind(kind)
                .map(|slot| i64::from(slot.to_idx()))
                .unwrap_or(0)
        };
        if let Some(old) = take(&mut self.world.equip, slot) {
            put_first_empty(&mut self.world.bag, old);
        }
        let mut placed = item;
        placed.i = slot;
        self.world.equip.push(placed);
    }

    // 卸下: equip slot `slot_idx` → first empty bag cell.
    fn unequip(&mut self, slot_idx: i64) {
        if let Some(item) = take(&mut self.world.equip, slot_idx) {
            put_first_empty(&mut self.world.bag, item);
        }
    }

    // 背包换位: move/swap items at bag `from` and `to`.
    fn movebag(&mut self, from: i64, to: i64) {
        if from == to {
            return;
        }
        let a = take(&mut self.world.bag, from);
        let b = take(&mut self.world.bag, to);
        if let Some(mut it) = a {
            it.i = to;
            self.world.bag.push(it);
        }
        if let Some(mut it) = b {
            it.i = from;
            self.world.bag.push(it);
        }
    }

    // 整理: compact items to the lowest indices, preserving current order.
    fn sortbag(&mut self) {
        self.world.bag.sort_by_key(|it| it.i);
        for (n, it) in self.world.bag.iter_mut().enumerate() {
            it.i = n as i64;
        }
    }

    // 学习/升级技能: learned → level+1; unlearned → add at level 1. Deduct the step cost.
    fn upskill(&mut self, sid: &str) {
        let Some(def) = self
            .world
            .skill_defs
            .iter()
            .find(|d| d.skill_id == sid)
            .cloned()
        else {
            return;
        };
        let is_life = def.func == "live";
        let level = self
            .world
            .skills
            .iter()
            .find(|e| e.skill_id == sid)
            .map_or(-1, |e| e.level); // -1 = not learned
        let cur = level.max(0);
        if cur >= def.max_level {
            return;
        }
        let cost = def
            .levels
            .get(cur as usize)
            .map_or(0, |l| l.fight_point_cost);
        let pool = if is_life {
            &mut self.world.char.live_pts
        } else {
            &mut self.world.char.fight_pts
        };
        *pool = (*pool - cost).max(0);
        if level < 0 {
            self.world.skills.push(SkillEntry {
                skill_id: sid.to_string(),
                name: def.name.clone(),
                level: 1,
                cooldown: 0,
                exp: 0,
            });
        } else if let Some(e) = self.world.skills.iter_mut().find(|e| e.skill_id == sid) {
            e.level += 1;
        }
    }

    // 施放: deduct current-level mana/thew, put the skill on cooldown.
    fn cast(&mut self, sid: &str) {
        let level = self
            .world
            .skills
            .iter()
            .find(|e| e.skill_id == sid)
            .map_or(0, |e| e.level);
        if level < 1 {
            return;
        }
        let (mana, thew) = self
            .world
            .skill_defs
            .iter()
            .find(|d| d.skill_id == sid)
            .and_then(|d| d.levels.get((level - 1) as usize))
            .map_or((0, 0), |l| (l.mana, l.thew));
        self.world.char.mana[0] = (self.world.char.mana[0] - mana).max(0);
        self.world.char.thew[0] = (self.world.char.thew[0] - thew).max(0);
        if let Some(e) = self.world.skills.iter_mut().find(|e| e.skill_id == sid) {
            e.cooldown = 50;
        }
    }

    // 使用物品: consume one from bag slot `idx` (remove when the stack empties).
    fn use_bag_item(&mut self, idx: i64) {
        if let Some(pos) = self.world.bag.iter().position(|it| it.i == idx) {
            if self.world.bag[pos].qty > 1 {
                self.world.bag[pos].qty -= 1;
            } else {
                self.world.bag.remove(pos);
            }
        }
    }
}

// ── sparse-list helpers (each item carries its own `i`) ──
fn take(list: &mut Vec<ItemInstance>, idx: i64) -> Option<ItemInstance> {
    list.iter()
        .position(|it| it.i == idx)
        .map(|p| list.remove(p))
}
fn put_first_empty(list: &mut Vec<ItemInstance>, mut item: ItemInstance) {
    let used: HashSet<i64> = list.iter().map(|it| it.i).collect();
    item.i = (0..i64::from(super::model::BAG_SLOT_COUNT))
        .find(|i| !used.contains(i))
        .unwrap_or(0);
    list.push(item);
}
