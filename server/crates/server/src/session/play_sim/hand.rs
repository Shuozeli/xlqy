//! Playing by hand: what somebody at the keyboard does on a map where the
//! assistant may not be used.
//!
//! Three times a second he looks at his screen, picks the spot with the most
//! monsters, flies or runs there, gets off the bird and casts his area
//! skills into the crowd as fast as they are ready; he drinks when he is
//! low and picks up what lies in reach. He plays without mistakes and never
//! tires, so this is the best a hand can do, not the average.
#![cfg(test)]

use super::player::Sim;
use anyhow::Result;
use std::collections::{HashMap, VecDeque};
use std::fmt::Write;
use xlqy3_shared::models::EntityInteraction::{ActiveAttack, PassiveAttack};
use xlqy3_shared::models::{
    ActionResultKind, C2sMsg, FloorItem, ItemContainer, NpcInstance, S2cMsg,
};

/// So long he leaves somebody alone whom he could not get at.
const SHUN_MS: u64 = 60_000;
/// Blows that do no harm for so long are in vain.
const IN_VAIN_MS: u64 = 15_000;
/// Between two looks at the screen.
const REACTION_MS: u64 = 300;
/// Half the screen.
const SIGHT: (i32, i32) = (960, 540);
/// Half the crowd one area skill covers.
const CROWD: (i32, i32) = (260, 130);
const CAST_RANGE: (i32, i32) = (360, 180);
/// Farther than this he takes the bird.
const WORTH_FLYING: i32 = 1_100;
/// A client walks three quarters of what the server would accept.
const STRIDE: f64 = 0.75;
const CAREFUL_AFTER: u32 = 3;
const DRINK_BELOW: i32 = 50;
/// Fills life, stamina and mana.
const MEDICINE: &str = "九转金丹";

#[derive(Default)]
pub(super) struct Hand {
    path: VecDeque<(u16, u16)>,
    strides: f64,
    next_look_ms: u64,
    next_drink_ms: u64,
    next_skill: usize,
    /// Monsters he could not get to, and until when he leaves them alone.
    shunned: HashMap<String, u64>,
    actions: u64,
    /// After some deaths here he takes ordinary monsters that stand alone.
    deaths: u32,
    dead: bool,
    /// Whom he strikes, the life it had, and since when it has that.
    foe: (String, i32, u64),
    /// He came for the world boss.
    boss: bool,
    /// He wants these monsters only.
    pub only: Vec<String>,
    /// He is on his way there and fights nobody.
    pub errand: Option<(u16, u16)>,
    /// What he did last, for `XLQY_PLAY_DIARY=1`.
    pub last: String,
}

impl Hand {
    pub(super) fn after(boss: bool) -> Self {
        Self {
            boss,
            ..Self::default()
        }
    }

    pub(super) fn is_walking(&self) -> bool {
        !self.path.is_empty()
    }

    fn careful(&self) -> bool {
        !self.boss && self.deaths >= CAREFUL_AFTER
    }
}

fn far(from: (u16, u16), to: (u16, u16)) -> (i32, i32) {
    (
        (i32::from(from.0) - i32::from(to.0)).abs(),
        (i32::from(from.1) - i32::from(to.1)).abs(),
    )
}

pub(super) fn within(from: (u16, u16), to: (u16, u16), reach: (i32, i32)) -> bool {
    let (x, y) = far(from, to);
    x <= reach.0 && y <= reach.1
}

/// Cells of 64 x 32 between two points of a path.
fn cells(from: (u16, u16), to: (u16, u16)) -> f64 {
    let (x, y) = far(from, to);
    (f64::from(x) / 64.0).max(f64::from(y) / 32.0)
}

pub(super) fn fights(npc: &NpcInstance) -> bool {
    npc.hp > 0 && matches!(npc.interaction, PassiveAttack | ActiveAttack)
}

pub(super) fn is_world_boss(npc: &NpcInstance) -> bool {
    npc.id.starts_with("v3_boss_")
}

impl Sim {
    /// One simulation step of `ms` milliseconds.
    pub(super) async fn hand(&mut self, hand: &mut Hand, now_ms: u64, ms: u64) -> Result<()> {
        if self.hero.player.dead {
            hand.deaths += u32::from(!hand.dead);
            hand.dead = true;
            hand.path.clear();
            return Ok(());
        }
        hand.dead = false;
        self.stride(hand, ms).await?;
        if now_ms < hand.next_look_ms {
            return Ok(());
        }
        hand.next_look_ms = now_ms + REACTION_MS;
        hand.shunned.retain(|_, until| *until > now_ms);
        self.drink(hand, now_ms).await?;
        self.pick_up().await?;
        if let Some(place) = hand.errand {
            if hand.path.is_empty() {
                self.set_out(hand, "", place).await?;
            }
            return Ok(());
        }
        if let Some(place) = self.quest_item_in_sight(hand).await {
            if hand.path.is_empty() {
                self.set_out(hand, "", place).await?;
            }
            return Ok(());
        }
        let Some((id, spot)) = self.best_crowd(hand).await else {
            hand.last = format!("sees nobody, leaves {} alone", hand.shunned.len());
            return Ok(());
        };
        let here = (self.hero.player.x, self.hero.player.y);
        if within(here, spot, CAST_RANGE) && self.in_the_open(here, spot).await {
            if self.is_in_vain(hand, &id, now_ms).await {
                hand.shunned.insert(id, now_ms + SHUN_MS);
                return Ok(());
            }
            return self.strike(hand, &id, spot).await;
        }
        if hand.path.is_empty() {
            self.set_out(hand, &id, spot).await?;
        }
        Ok(())
    }

    /// Whether the life of `id` stands still for a while. It may stand where nothing
    /// that he throws arrives.
    async fn is_in_vain(&self, hand: &mut Hand, id: &str, now_ms: u64) -> bool {
        let world = self.world.lease().await;
        let npcs = &world.maps[&self.hero.player.map].npcs;
        let life = (npcs.iter().find(|npc| npc.id == id)).map_or(0, |npc| npc.hp);
        if hand.foe.0 != id || life != hand.foe.1 {
            hand.foe = (id.to_string(), life, now_ms);
        }
        now_ms - hand.foe.2 > IN_VAIN_MS
    }

    /// No rock between them: a pet may hold a monster behind one, where no
    /// projectile of its owner arrives.
    async fn in_the_open(&self, (x, y): (u16, u16), to: (u16, u16)) -> bool {
        let world = self.world.lease().await;
        let (passable, map) = (&world.data.passability, &self.hero.player.map);
        passable.is_segment_passable(map, x, y, to.0, to.1, false)
    }

    /// The monster with the most others around it; on an empty screen the
    /// nearest one of the map.
    async fn best_crowd(&self, hand: &Hand) -> Option<(String, (u16, u16))> {
        let careful = hand.careful();
        let player = &self.hero.player;
        let here = (player.x, player.y);
        let world = self.world.lease().await;
        let all: Vec<&NpcInstance> = (world.maps.get(&player.map)?.npcs.iter())
            .filter(|npc| {
                fights(npc) && npc.owner_name.is_empty() && !hand.shunned.contains_key(&npc.id)
            })
            .filter(|npc| !careful || npc.template.source_class == 0)
            .filter(|npc| !hand.boss || is_world_boss(npc))
            .filter(|npc| hand.only.is_empty() || hand.only.contains(&npc.template.name))
            .collect();
        let seen: Vec<&&NpcInstance> = (all.iter())
            .filter(|npc| within(here, (npc.x, npc.y), SIGHT))
            .collect();
        let score = |npc: &NpcInstance| {
            let at = (npc.x, npc.y);
            let crowd = seen
                .iter()
                .filter(|other| within(at, (other.x, other.y), CROWD));
            let (x, y) = far(here, at);
            crowd.count() as i32 * if careful { -300 } else { 300 } - x.max(y * 2)
        };
        let best = seen.iter().max_by_key(|npc| score(npc)).map(|npc| **npc);
        let nearest = || {
            all.iter().copied().min_by_key(|npc| {
                let (x, y) = far(here, (npc.x, npc.y));
                x.max(y * 2)
            })
        };
        best.or_else(nearest)
            .map(|npc| (npc.id.clone(), (npc.x, npc.y)))
    }

    async fn strike(&mut self, hand: &mut Hand, target: &str, at: (u16, u16)) -> Result<()> {
        if self.hero.player.is_mounted() {
            self.stand().await?;
            self.send(C2sMsg::SetMount { mounted: false }).await?;
            if self.hero.player.is_mounted() {
                // Above a rock nobody gets off: on, to the monster itself.
                match hand.path.is_empty() {
                    true => self.set_out(hand, target, at).await?,
                    false => self.go_on(hand).await?,
                }
                return Ok(());
            }
            hand.path.clear();
        } else if !hand.path.is_empty() {
            hand.path.clear();
            self.stand().await?;
        }
        let bar = self.attack_keys().await;
        let mut said = format!("strikes {target}");
        for turn in 0..bar.len() {
            let key = (hand.next_skill + turn) % bar.len();
            let (skill, payable) = &bar[key];
            // The client does not send what he cannot pay for; the server
            // would count it as one of the two casts of this second.
            if !payable {
                let _ = write!(said, ", {skill} too dear");
                continue;
            }
            hand.actions += 1;
            let command = C2sMsg::UseSkill {
                skill_id: skill.clone(),
                skill_name: String::new(),
                target_type: 1,
                target_id: target.to_string(),
                target_x: at.0,
                target_y: at.1,
                client_action_id: hand.actions,
            };
            let replies = self.send(command).await?;
            let refusal = replies.iter().find_map(|reply| match reply {
                S2cMsg::ActionResult {
                    result: ActionResultKind::Rejected,
                    reason,
                    ..
                } => Some(reason.as_str()),
                _ => None,
            });
            let _ = write!(said, ", {skill} {refusal:?}");
            if turn > 0 || refusal != Some("cast-rate-limited") {
                hand.last.clone_from(&said);
            }
            match refusal {
                None => {
                    hand.next_skill = key + 1;
                    return Ok(());
                }
                // The last one is still going off.
                Some("cast-rate-limited" | "already-casting" | "invalid-state") => return Ok(()),
                Some("out-of-range") if hand.path.is_empty() => {
                    return self.set_out(hand, target, at).await;
                }
                Some(_) => {}
            }
        }
        // Nothing is ready: the weapon.
        let target_id = target.to_string();
        self.send(C2sMsg::Attack { target_id }).await?;
        Ok(())
    }

    /// The offensive skills on the F keys, and whether he can pay for each.
    async fn attack_keys(&self) -> Vec<(String, bool)> {
        let player = &self.hero.player;
        let world = self.world.lease().await;
        let skills = &world.data.skills;
        let known = |id: &String| {
            let entry = player.skills.iter().find(|entry| entry.skill_id == *id)?;
            let template = skills.template_for_entry(entry)?;
            let offensive = crate::skills::source_skill_function(template)?.is_offensive();
            let level = crate::skills::runtime_level_for_entry(template, entry)?;
            let payable = crate::skills::source_cast_resources_available(player, &level);
            (offensive && !id.starts_with("生活")).then(|| (id.clone(), payable))
        };
        player.quick_skill_ids.iter().filter_map(known).collect()
    }

    /// On foot or on the bird; whoever cannot be reached is left alone.
    pub(super) async fn set_out(
        &mut self,
        hand: &mut Hand,
        id: &str,
        to: (u16, u16),
    ) -> Result<()> {
        let here = (self.hero.player.x, self.hero.player.y);
        let (x, y) = far(here, to);
        let mut route = None;
        let arrives = |end| within(end, to, (200, 100));
        // One route is not enough across a whole map: he flies on from there.
        let nearer = |end| {
            let (left_x, left_y) = far(end, to);
            hand.boss && left_x.max(left_y * 2) + SIGHT.0 < x.max(y * 2)
        };
        let careful = hand.careful();
        for flying in [careful || x.max(y * 2) > WORTH_FLYING, true] {
            let world = self.world.lease().await;
            let (passable, map) = (&world.data.passability, &self.hero.player.map);
            let found = passable.find_source_path(map, here.0, here.1, to.0, to.1, flying);
            drop(world);
            // The last cell may be beside a rock the monster stands behind.
            route = found
                .map(|found| found.waypoints)
                .filter(|way| way.last().is_some_and(|end| arrives(*end) || nearer(*end)))
                .filter(|way| way.last() != Some(&here));
            if route.is_some() {
                if flying && !self.hero.player.is_mounted() {
                    self.send(C2sMsg::SetMount { mounted: true }).await?;
                }
                break;
            }
        }
        if route.is_none() && (hand.errand.is_some() || !hand.only.is_empty()) {
            route = self.across_the_map(to).await;
            if route.is_some() && !self.hero.player.is_mounted() {
                self.send(C2sMsg::SetMount { mounted: true }).await?;
            }
        }
        hand.last = format!("from {here:?} to {id} at {to:?}: {route:?}");
        let Some(route) = route else {
            hand.shunned
                .insert(id.to_string(), hand.next_look_ms + SHUN_MS);
            return Ok(());
        };
        hand.path = route.into();
        hand.strides = 0.0;
        self.go_on(hand).await
    }

    /// The first part of the shortest flight to `to`, or to the place nearest
    /// to it, however far: he knows the map and flies around the mountains.
    async fn across_the_map(&self, to: (u16, u16)) -> Option<Vec<(u16, u16)>> {
        const AT_ONCE: usize = 24;
        let world = self.world.lease().await;
        let (passable, map) = (&world.data.passability, &self.hero.player.map);
        let cell = |x: u16, y: u16| (i32::from(x) / 64, i32::from(y) / 32);
        let centre = |(x, y): (i32, i32)| {
            let x = u16::try_from(x * 64 + 32).ok()?;
            Some((x, u16::try_from(y * 32 + 16).ok()?))
        };
        let start = cell(self.hero.player.x, self.hero.player.y);
        let goal = cell(to.0, to.1);
        let left = |(x, y): (i32, i32)| (x - goal.0).abs().max((y - goal.1).abs());
        let mut from = HashMap::from([(start, start)]);
        let mut open = VecDeque::from([start]);
        let mut end = start;
        while let Some(here) = open.pop_front() {
            if left(here) < left(end) {
                end = here;
            }
            if end == goal {
                break;
            }
            let (x, y) = centre(here)?;
            for (east, south) in [
                (0, 1),
                (0, -1),
                (1, 0),
                (-1, 0),
                (1, 1),
                (1, -1),
                (-1, 1),
                (-1, -1),
            ] {
                let next = (here.0 + east, here.1 + south);
                let Some((to_x, to_y)) = centre(next) else {
                    continue;
                };
                if !from.contains_key(&next)
                    && passable.is_passable(map, to_x, to_y, true)
                    && passable.is_segment_passable(map, x, y, to_x, to_y, true)
                {
                    from.insert(next, here);
                    open.push_back(next);
                }
            }
        }
        let mut way = Vec::new();
        while end != start {
            way.push(centre(end)?);
            end = from[&end];
        }
        way.reverse();
        way.truncate(AT_ONCE);
        (!way.is_empty()).then_some(way)
    }

    /// Run along the path, from where he stands.
    async fn go_on(&mut self, hand: &mut Hand) -> Result<()> {
        let Some(&(dest_x, dest_y)) = hand.path.back() else {
            return Ok(());
        };
        let player = &self.hero.player;
        let run = C2sMsg::Run {
            x: player.x,
            y: player.y,
            dest_x,
            dest_y,
            speed: crate::movement::authoritative_speed(player),
        };
        self.send(run).await?;
        if !self.hero.player.move_running {
            hand.path.clear();
        }
        Ok(())
    }

    async fn stride(&mut self, hand: &mut Hand, ms: u64) -> Result<()> {
        if hand.path.is_empty() {
            return Ok(());
        }
        let speed = crate::movement::authoritative_speed(&self.hero.player);
        hand.strides += f64::from(speed) * STRIDE * ms as f64 / 1_000.0;
        while let Some(&next) = hand.path.front() {
            let here = (self.hero.player.x, self.hero.player.y);
            let step = cells(here, next);
            if step > hand.strides {
                return Ok(());
            }
            hand.strides -= step;
            hand.path.pop_front();
            let (dest_x, dest_y) = next;
            self.send(C2sMsg::Move { dest_x, dest_y }).await?;
            if (self.hero.player.x, self.hero.player.y) != next {
                hand.path.clear();
            }
        }
        self.stand().await
    }

    async fn stand(&mut self) -> Result<()> {
        let player = &self.hero.player;
        let command = C2sMsg::Stand {
            x: player.x,
            y: player.y,
            direction: player.move_direction,
            appearance_action: 0,
            contact_name: String::new(),
        };
        self.send(command).await?;
        Ok(())
    }

    async fn drink(&mut self, hand: &mut Hand, now_ms: u64) -> Result<()> {
        let low = {
            let world = self.world.lease().await;
            let player = &self.hero.player;
            let most = crate::effects::effective_player_stats(player, &world.data.skills);
            let low = |now: i32, most: i32| now < most / 100 * DRINK_BELOW;
            low(player.life, most.life_max)
                || low(player.thew, most.thew_max)
                || low(player.mana, most.mana_max)
        };
        if !low || now_ms < hand.next_drink_ms {
            return Ok(());
        }
        if let Some(slot) = self.slot(MEDICINE) {
            let container = ItemContainer::Bag;
            self.send(C2sMsg::UseItem { container, slot }).await?;
            hand.next_drink_ms = now_ms + 1_000;
        }
        Ok(())
    }

    /// Who hunts for a quest fetches what fell out of his reach.
    async fn quest_item_in_sight(&self, hand: &Hand) -> Option<(u16, u16)> {
        if hand.only.is_empty() {
            return None;
        }
        let player = &self.hero.player;
        let world = self.world.lease().await;
        let lying = &world.maps.get(&player.map)?.floor_items;
        let mine = lying.iter().find(|item| {
            item.owner == player.name && within((player.x, player.y), (item.x, item.y), SIGHT)
        });
        mine.map(|item| (item.x, item.y))
    }

    async fn pick_up(&mut self) -> Result<()> {
        let player = &self.hero.player;
        let here = (player.x, player.y);
        let mine = |item: &&FloorItem| {
            (item.owner.is_empty() || item.owner == player.name)
                && within(here, (item.x, item.y), (128, 64))
        };
        let world = self.world.lease().await;
        let lying = world.maps[&player.map].floor_items.iter().find(mine);
        let drop_id = lying.map(|item| item.id.clone());
        drop(world);
        if let Some(drop_id) = drop_id {
            self.send(C2sMsg::Pickup { drop_id }).await?;
        }
        Ok(())
    }
}
