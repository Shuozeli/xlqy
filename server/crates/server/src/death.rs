//! Source-faithful player death, punishment, and revival primitives.
//!
//! The selected Windows server keeps death as `NPC_DIE`, independently from
//! current life. The source city and weak on-site revivals return to Stand
//! without restoring life, which left a living 0-life character whose attacks
//! `NpcBeAttackBySpc` drops. User decision 2026-11-23: that source bug is not
//! copied. Every revival leaves at least [`revive_life_floor`] life, and a
//! path that already restores more keeps doing so.

use xlqy3_shared::models::{EntityState, ItemSlot, PlayerState};

pub const ITEM_TASK: u8 = 14;
pub const IMMORTALITY_TOKEN: &str = "免死金牌";
pub const SUBSTITUTE_TOKEN: &str = "替身符";
pub const REVIVAL_PILL: &str = "还魂丹";

pub const REVIVE_RETURN_CITY: u8 = 0;
pub const REVIVE_ONSITE_WEAK: u8 = 1;
pub const REVIVE_ONSITE_FULL: u8 = 2;
pub const REVIVE_OTHER_PLAYER: u8 = 3;
/// Typed browser intent for the source death-dialogue choice that runs
/// `\Task\特殊道具\还魂丹.txt` authoritatively on the server.
pub const REVIVE_PILL: u8 = 4;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeathPenalty {
    pub protected: bool,
    pub exp_lost: i64,
    pub numen_lost: i32,
    pub gold_lost: u64,
    pub wear_percent: i32,
    pub worn_items: usize,
    pub dropped: Vec<ItemSlot>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviveFailure {
    NotDead,
    InvalidMethod,
    NotEnoughGold,
    MissingPill,
    ArenaLimit,
    OtherPlayerOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReviveSuccess {
    pub method: u8,
    pub gold_spent: u64,
    pub consumed_pill: bool,
}

fn find_bag_item(player: &PlayerState, name: &str) -> bool {
    player
        .inventory
        .bag
        .iter()
        .flatten()
        .any(|slot| slot.name == name && slot.quantity > 0)
}

pub fn consume_bag_item(player: &mut PlayerState, name: &str, quantity: u16) -> bool {
    player.inventory.normalize_source_item_order();
    let Some(index) = player
        .inventory
        .source_ordered_bag_indices()
        .into_iter()
        .find(|index| {
            player.inventory.bag[*index]
                .as_ref()
                .is_some_and(|slot| slot.name == name && slot.quantity >= quantity)
        })
    else {
        return false;
    };
    let slot = player.inventory.bag[index]
        .as_mut()
        .expect("located occupied item slot");
    slot.quantity -= quantity;
    if slot.quantity == 0 {
        let source_instance_id = slot.source_instance_id;
        player.inventory.bag[index] = None;
        player
            .inventory
            .note_source_item_removed(source_instance_id);
    }
    true
}

/// `SubAllItemWear`: equipment and carried items only, identified and durable.
pub fn subtract_all_item_wear(player: &mut PlayerState, percent: i32) -> usize {
    let percent = percent.max(0);
    let mut changed = 0;
    for slot in player
        .inventory
        .equip
        .iter_mut()
        .chain(player.inventory.bag.iter_mut())
        .flatten()
    {
        if slot.wear <= 0 || !slot.identified {
            continue;
        }
        let loss = slot.wear_max.saturating_mul(percent) / 100;
        let next = slot.wear.saturating_sub(loss).max(0);
        if next != slot.wear {
            slot.wear = next;
            changed += 1;
        }
    }
    changed
}

pub fn enter_death_state(player: &mut PlayerState) {
    player.pools.life = 0;
    player.actor.dead = true;
    player.actor.entity_state = EntityState::Dead;
    player.mount_active = false;
    player.vending.on_sale = false;
    crate::movement::reset_run(player);
    crate::effects::clear_player_effects_on_death(player);
}

/// Complete the NPC-kill branch after damage reached zero life.
///
/// The source token is checked after HP reaches zero and is not consumed. In
/// that quirk state the player is not `NPC_DIE` and therefore receives neither
/// the twenty-percent wear penalty nor the death script. The source also left
/// life at 0; the token now leaves the revival floor instead.
pub fn finish_npc_death(player: &mut PlayerState, token_allowed: bool) -> bool {
    if token_allowed && find_bag_item(player, IMMORTALITY_TOKEN) {
        player.actor.dead = false;
        let life_max = player.derived.life_max;
        ensure_revive_life(player, life_max);
        return false;
    }
    subtract_all_item_wear(player, 20);
    enter_death_state(player);
    true
}

fn penalty_values(player: &PlayerState) -> (i64, i32, u64, i32, usize) {
    let exp = player.progress.exp.max(0);
    let numen = player.progress.numen.max(0);
    let gold = player.wallet.gold;
    if player.standing.honor < 3 {
        (
            (exp / 1_000).min(10_000),
            (numen / 100).min(200),
            (gold / 100).min(10_000),
            20,
            usize::from(player.standing.honor > 0),
        )
    } else if player.standing.honor < 10 {
        (
            (exp / 100).min(50_000),
            (numen.saturating_mul(2) / 100).min(1_000),
            (gold.saturating_mul(10) / 100).min(50_000),
            50,
            5,
        )
    } else if player.standing.honor < 20 {
        (
            (exp.saturating_mul(2) / 100).min(100_000),
            (numen.saturating_mul(3) / 100).min(3_000),
            (gold.saturating_mul(20) / 100).min(100_000),
            70,
            7,
        )
    } else {
        (
            (exp.saturating_mul(3) / 100).min(500_000),
            (numen.saturating_mul(4) / 100).min(5_000),
            (gold.saturating_mul(50) / 100).min(500_000),
            100,
            10,
        )
    }
}

fn take_first_droppable(slots: &mut [Option<ItemSlot>]) -> Option<ItemSlot> {
    slots
        .iter_mut()
        .find(|slot| {
            slot.as_ref()
                .is_some_and(|item| !item.bound && item.kind != ITEM_TASK && item.quantity > 0)
        })
        .and_then(Option::take)
}

/// `SpcDropItem` (GameMain.cpp:6461-6506).
///
/// The source chooses one of five containers for each attempt — equipment,
/// carry, trade (`m_TradeItem`), sale (`m_SaleItem`), combining
/// (`m_CombItem`) — and scans the selected list from its head for the first
/// unbound non-task item. A caller supplies the inclusive `GmRandom(0,4)`
/// result to keep fixtures deterministic.
pub fn drop_source_items(
    player: &mut PlayerState,
    requested: usize,
    mut container_roll: impl FnMut() -> u8,
) -> Vec<ItemSlot> {
    let mut remaining = requested;
    let mut attempts = 0;
    let mut dropped = Vec::new();
    while remaining > 0 {
        if attempts > 100 {
            break;
        }
        attempts += 1;
        let container = container_roll().min(4);
        let item = match container {
            0 => {
                let Some(index) = player.inventory.equip.iter().position(|slot| {
                    slot.as_ref().is_some_and(|item| {
                        !item.bound && item.kind != ITEM_TASK && item.quantity > 0
                    })
                }) else {
                    continue;
                };
                player.inventory.equip[index]
                    .take()
                    .expect("located occupied equipment slot")
            }
            1 => {
                player.inventory.normalize_source_item_order();
                let Some(index) = player
                    .inventory
                    .source_ordered_bag_indices()
                    .into_iter()
                    .find(|index| {
                        player.inventory.bag[*index].as_ref().is_some_and(|item| {
                            !item.bound && item.kind != ITEM_TASK && item.quantity > 0
                        })
                    })
                else {
                    continue;
                };
                let item = player.inventory.bag[index]
                    .take()
                    .expect("located occupied carry slot");
                player
                    .inventory
                    .note_source_item_removed(item.source_instance_id);
                item
            }
            2 => match take_first_droppable(&mut player.inventory.trade) {
                Some(item) => item,
                None => continue,
            },
            3 => match take_first_droppable(&mut player.inventory.sale) {
                // A dropped stall listing is no longer priced on the floor.
                Some(mut item) => {
                    item.sale_price = 0;
                    item
                }
                None => continue,
            },
            _ => match take_first_droppable(&mut player.inventory.craft) {
                Some(item) => item,
                None => continue,
            },
        };
        dropped.push(item);
        remaining -= 1;
    }
    dropped
}

/// Exact `SpcDiePunish` numeric table. PK eligibility is decided by the caller
/// (COMBAT-006); this function owns only the punishment mutation.
pub fn apply_pvp_death_penalty(
    player: &mut PlayerState,
    allow_pk: bool,
    pk_mode: u8,
    container_roll: impl FnMut() -> u8,
) -> DeathPenalty {
    if !allow_pk || pk_mode > 2 {
        return DeathPenalty::default();
    }
    if consume_bag_item(player, SUBSTITUTE_TOKEN, 1) {
        return DeathPenalty {
            protected: true,
            ..DeathPenalty::default()
        };
    }
    let (exp, numen, gold, wear, drops) = penalty_values(player);
    player.progress.exp = player.progress.exp.saturating_sub(exp);
    player.progress.numen = player.progress.numen.saturating_sub(numen);
    player.wallet.gold = player.wallet.gold.saturating_sub(gold);
    let worn_items = subtract_all_item_wear(player, wear);
    let dropped = drop_source_items(player, drops, container_roll);
    DeathPenalty {
        protected: false,
        exp_lost: exp,
        numen_lost: numen,
        gold_lost: gold,
        wear_percent: wear,
        worn_items,
        dropped,
    }
}

pub fn revive_cost(player: &PlayerState, method: u8) -> Option<u64> {
    let rate = match method {
        REVIVE_ONSITE_WEAK => 100_u64,
        REVIVE_ONSITE_FULL => 150_u64,
        _ => return None,
    };
    Some(
        rate.saturating_mul(u64::from(player.progress.level))
            .saturating_mul(u64::from(player.profile.asc_class as u8) + 1),
    )
}

#[cfg(test)]
pub fn revive_on_site(
    player: &mut PlayerState,
    method: u8,
    pk_mode: u8,
    allow_other_player_method: bool,
) -> Result<ReviveSuccess, ReviveFailure> {
    revive_on_site_with_life_max(
        player,
        method,
        pk_mode,
        allow_other_player_method,
        player.derived.life_max,
    )
}

pub fn revive_on_site_with_life_max(
    player: &mut PlayerState,
    method: u8,
    pk_mode: u8,
    allow_other_player_method: bool,
    life_max: i32,
) -> Result<ReviveSuccess, ReviveFailure> {
    if !player.actor.dead {
        return Err(ReviveFailure::NotDead);
    }
    if method != REVIVE_RETURN_CITY && pk_mode == 4 && player.actor.relive_count >= 3 {
        return Err(ReviveFailure::ArenaLimit);
    }

    let mut success = ReviveSuccess {
        method,
        gold_spent: 0,
        consumed_pill: false,
    };
    match method {
        REVIVE_ONSITE_WEAK | REVIVE_ONSITE_FULL => {
            let cost = revive_cost(player, method).expect("paid revive method");
            if player.wallet.gold < cost {
                return Err(ReviveFailure::NotEnoughGold);
            }
            player.wallet.gold -= cost;
            success.gold_spent = cost;
            if method == REVIVE_ONSITE_FULL {
                player.pools.life = life_max.max(0);
            }
        }
        REVIVE_OTHER_PLAYER => {
            if !allow_other_player_method {
                return Err(ReviveFailure::OtherPlayerOnly);
            }
            player.pools.life = player
                .pools
                .life
                .saturating_add(life_max / 10)
                .min(life_max);
        }
        REVIVE_RETURN_CITY => return Err(ReviveFailure::InvalidMethod),
        _ => return Err(ReviveFailure::InvalidMethod),
    }
    ensure_revive_life(player, life_max);
    player.actor.dead = false;
    player.actor.entity_state = EntityState::Stand;
    if pk_mode == 4 {
        player.actor.relive_count = player.actor.relive_count.saturating_add(1);
    }
    Ok(success)
}

/// `GmFuncReliveSpc`: the task host is distinct from the ordinary paid,
/// arena-counted `SpcRelive` command. It changes only a dead character to
/// Stand, sends the private revive command, and adds one full maximum-life
/// amount through `AddSpcLife`, which leaves the final pool at its maximum.
///
/// The private command makes the Windows client stop its death dialogue and
/// stand. The web transport expresses that through the post-commit revive
/// action and state update; resetting the authoritative run state is the
/// server-side counterpart of `KmSpc::DoStand`.
#[cfg(test)]
pub fn revive_from_source_script(player: &mut PlayerState) -> bool {
    revive_from_source_script_with_life_max(player, player.derived.life_max)
}

pub fn revive_from_source_script_with_life_max(player: &mut PlayerState, life_max: i32) -> bool {
    if !player.actor.dead {
        return false;
    }
    player.actor.dead = false;
    player.actor.entity_state = EntityState::Stand;
    player.pools.life = life_max.max(0);
    ensure_revive_life(player, life_max);
    crate::movement::reset_run(player);
    true
}

/// Minimum life every revival leaves (user decision 2026-11-23): a tenth of
/// the effective maximum, and never 0.
pub fn revive_life_floor(life_max: i32) -> i32 {
    (life_max / 10).max(1)
}

/// Raise `player.life` to the revival floor; more life is kept.
fn ensure_revive_life(player: &mut PlayerState, life_max: i32) {
    player.pools.life = player.pools.life.max(revive_life_floor(life_max));
}

/// `SpcRelive(..., 0)` 回城复活 state change. The caller relocates the
/// character; the source restored no life, this restores the floor.
pub fn revive_returning_to_city(player: &mut PlayerState, life_max: i32) {
    player.actor.dead = false;
    player.actor.entity_state = EntityState::Stand;
    player.mount_active = false;
    ensure_revive_life(player, life_max);
}

/// Login repair for saves written while a living character had 0 life (the
/// source return-to-city quirk). Dead characters are left to the revive menu.
pub fn repair_living_zero_life(player: &mut PlayerState, life_max: i32) {
    if !player.actor.dead && player.pools.life <= 0 {
        ensure_revive_life(player, life_max);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str, kind: u8, wear: i32, wear_max: i32) -> ItemSlot {
        ItemSlot {
            name: name.into(),
            quantity: 1,
            kind,
            wear,
            wear_max,
            identified: true,
            ..ItemSlot::default()
        }
    }

    #[test]
    fn npc_death_loses_twenty_percent_wear_but_keeps_dander() {
        let mut player = PlayerState::default();
        player.pools.life = 0;
        player.pools.dander = 77;
        player.vending.on_sale = true;
        player.inventory.equip[0] = Some(item("甲", 1, 80, 100));
        assert!(finish_npc_death(&mut player, true));
        assert!(player.actor.dead);
        assert!(!player.vending.on_sale);
        assert_eq!(player.inventory.equip[0].as_ref().unwrap().wear, 60);
        assert_eq!(player.pools.dander, 77);
    }

    #[test]
    fn immortality_token_keeps_the_player_alive_with_usable_life() {
        let mut player = PlayerState::default();
        player.pools.life = 0;
        player.inventory.equip[0] = Some(item("甲", 1, 80, 100));
        player.inventory.bag[0] = Some(ItemSlot {
            name: IMMORTALITY_TOKEN.into(),
            quantity: 1,
            ..ItemSlot::default()
        });
        assert!(!finish_npc_death(&mut player, true));
        assert!(!player.actor.dead);
        // User decision 2026-11-23: the token keeps the character alive, so it
        // must also leave a usable life value (the source left 0).
        assert_eq!(
            player.pools.life,
            revive_life_floor(player.derived.life_max)
        );
        assert!(player.pools.life > 0);
        assert_eq!(player.inventory.equip[0].as_ref().unwrap().wear, 80);
    }

    #[test]
    fn pvp_penalty_tables_and_drop_eligibility_match_source_order() {
        let mut player = PlayerState::default();
        player.standing.honor = 12;
        player.progress.exp = 10_000_000;
        player.progress.numen = 200_000;
        player.wallet.gold = 2_000_000;
        player.inventory.equip[0] = Some(item("绑定甲", 1, 100, 100));
        player.inventory.equip[0].as_mut().unwrap().bound = true;
        player.inventory.equip[1] = Some(item("任务物", ITEM_TASK, 100, 100));
        player.inventory.bag[0] = Some(item("可掉一", 15, 100, 100));
        player.inventory.bag[1] = Some(item("可掉二", 15, 100, 100));
        let mut rolls = [0, 1, 1, 2, 3, 4, 1, 1].into_iter().cycle();
        let result = apply_pvp_death_penalty(&mut player, true, 1, || rolls.next().unwrap());
        assert_eq!(
            (result.exp_lost, result.numen_lost, result.gold_lost),
            (100_000, 3_000, 100_000)
        );
        assert_eq!(result.wear_percent, 70);
        assert_eq!(
            result
                .dropped
                .iter()
                .map(|item| item.name.as_str())
                .collect::<Vec<_>>(),
            vec!["可掉一", "可掉二"]
        );
        assert_eq!(player.inventory.equip[0].as_ref().unwrap().wear, 30);
        assert_eq!(player.inventory.equip[1].as_ref().unwrap().wear, 30);
    }

    #[test]
    fn pk_death_drop_rolls_reach_trade_sale_and_craft_containers() {
        // Arrange
        let mut player = PlayerState::default();
        player.inventory.trade[0] = Some(item("交易物", 15, 0, 0));
        player.inventory.sale[0] = Some(ItemSlot {
            sale_price: 500,
            ..item("摆摊物", 15, 0, 0)
        });
        player.inventory.craft[0] = Some(ItemSlot {
            bound: true,
            ..item("绑定材料", 15, 0, 0)
        });
        player.inventory.craft[1] = Some(item("合成材料", 15, 0, 0));
        let mut rolls = [2_u8, 3, 4].into_iter();

        // Act
        let dropped = drop_source_items(&mut player, 3, || rolls.next().unwrap_or(0));

        // Assert
        assert_eq!(
            dropped
                .iter()
                .map(|item| item.name.as_str())
                .collect::<Vec<_>>(),
            vec!["交易物", "摆摊物", "合成材料"]
        );
        assert_eq!(dropped[1].sale_price, 0);
        assert!(player.inventory.trade[0].is_none());
        assert!(player.inventory.sale[0].is_none());
        assert!(player.inventory.craft[0].is_some(), "bound item stays");
        assert!(player.inventory.craft[1].is_none());
    }

    #[test]
    fn substitute_token_consumes_one_and_prevents_every_penalty() {
        let mut player = PlayerState::default();
        player.standing.honor = 30;
        player.progress.exp = 50_000;
        player.inventory.bag[0] = Some(ItemSlot {
            name: SUBSTITUTE_TOKEN.into(),
            quantity: 2,
            ..ItemSlot::default()
        });
        let result = apply_pvp_death_penalty(&mut player, true, 1, || 0);
        assert!(result.protected);
        assert_eq!(player.progress.exp, 50_000);
        assert_eq!(player.inventory.bag[0].as_ref().unwrap().quantity, 1);
    }

    #[test]
    fn paid_and_other_player_revives_preserve_distinct_restoration() {
        let mut weak = PlayerState::default();
        weak.actor.dead = true;
        weak.pools.life = 0;
        weak.progress.level = 10;
        weak.profile.asc_class = xlqy3_shared::models::AscClass::Second;
        weak.wallet.gold = 10_000;
        let result = revive_on_site(&mut weak, REVIVE_ONSITE_WEAK, 1, false).unwrap();
        assert_eq!(result.gold_spent, 3_000);
        assert_eq!(weak.pools.life, revive_life_floor(weak.derived.life_max));
        assert!(!weak.actor.dead);

        let mut full = weak.clone();
        full.actor.dead = true;
        full.wallet.gold = 10_000;
        revive_on_site(&mut full, REVIVE_ONSITE_FULL, 1, false).unwrap();
        assert_eq!(full.pools.life, full.derived.life_max);

        let mut other = PlayerState::default();
        other.actor.dead = true;
        other.pools.life = 0;
        revive_on_site(&mut other, REVIVE_OTHER_PLAYER, 4, true).unwrap();
        assert_eq!(other.pools.life, other.derived.life_max / 10);
        assert_eq!(other.actor.relive_count, 1);

        let mut skill_extended = PlayerState::default();
        skill_extended.actor.dead = true;
        skill_extended.pools.life = 0;
        skill_extended.wallet.gold = 10_000;
        revive_on_site_with_life_max(&mut skill_extended, REVIVE_ONSITE_FULL, 1, false, 250)
            .unwrap();
        assert_eq!(skill_extended.pools.life, 250);
        assert_ne!(skill_extended.pools.life, skill_extended.derived.life_max);
    }

    #[test]
    fn source_script_revive_fills_life_without_arena_counting_or_item_logic() {
        let mut dead = PlayerState::default();
        dead.actor.dead = true;
        dead.pools.life = 17;
        dead.derived.life_max = 200;
        dead.actor.relive_count = 3;
        dead.motion.move_running = true;
        assert!(revive_from_source_script(&mut dead));
        assert!(!dead.actor.dead);
        assert_eq!(dead.pools.life, 200);
        assert_eq!(dead.actor.relive_count, 3);
        assert!(!dead.motion.move_running);

        assert!(!revive_from_source_script(&mut dead));
        assert!(!dead.actor.dead);
        assert_eq!(dead.pools.life, 200);
        assert_eq!(dead.actor.relive_count, 3);
        assert!(!dead.motion.move_running);
        dead.actor.dead = true;
        assert_eq!(
            revive_on_site(&mut dead, REVIVE_PILL, 1, false),
            Err(ReviveFailure::InvalidMethod),
        );
    }

    #[test]
    fn revive_life_floor_is_a_tenth_of_max_and_never_zero() {
        // Arrange
        let cases = [(1_000, 100), (2_345, 234), (9, 1), (1, 1), (0, 1)];

        // Act / Assert
        for (life_max, floor) in cases {
            assert_eq!(revive_life_floor(life_max), floor, "life_max {life_max}");
        }
    }

    #[test]
    fn return_to_city_revival_restores_a_tenth_of_max_life() {
        // Arrange
        let mut player = PlayerState {
            mount_active: true,
            actor: xlqy3_shared::models::ActorState {
                dead: true,
                entity_state: EntityState::Dead,
                ..Default::default()
            },
            pools: xlqy3_shared::models::PlayerPools {
                life: 0,
                ..Default::default()
            },
            derived: xlqy3_shared::models::DerivedStats {
                life_max: 1_000,
                ..Default::default()
            },
            ..PlayerState::default()
        };

        // Act
        revive_returning_to_city(&mut player, 1_200);

        // Assert
        assert!(!player.actor.dead);
        assert_eq!(player.actor.entity_state, EntityState::Stand);
        assert!(!player.mount_active);
        assert_eq!(player.pools.life, 120);
    }

    #[test]
    fn return_to_city_revival_keeps_more_life_than_the_floor() {
        // Arrange
        let mut player = PlayerState {
            actor: xlqy3_shared::models::ActorState {
                dead: true,
                ..Default::default()
            },
            pools: xlqy3_shared::models::PlayerPools {
                life: 500,
                ..Default::default()
            },
            derived: xlqy3_shared::models::DerivedStats {
                life_max: 1_000,
                ..Default::default()
            },
            ..PlayerState::default()
        };

        // Act
        revive_returning_to_city(&mut player, 1_000);

        // Assert
        assert_eq!(player.pools.life, 500);
    }

    #[test]
    fn weak_onsite_revival_restores_a_tenth_of_effective_max_life() {
        // Arrange
        let mut player = PlayerState {
            actor: xlqy3_shared::models::ActorState {
                dead: true,
                ..Default::default()
            },
            pools: xlqy3_shared::models::PlayerPools {
                life: 0,
                ..Default::default()
            },
            derived: xlqy3_shared::models::DerivedStats {
                life_max: 1_000,
                ..Default::default()
            },
            progress: xlqy3_shared::models::PlayerProgress {
                level: 1,
                ..Default::default()
            },
            wallet: xlqy3_shared::models::PlayerWallet {
                gold: 1_000,
                ..Default::default()
            },
            ..PlayerState::default()
        };

        // Act
        revive_on_site_with_life_max(&mut player, REVIVE_ONSITE_WEAK, 1, false, 1_500).unwrap();

        // Assert
        assert_eq!(player.pools.life, 150);
    }

    #[test]
    fn other_player_revival_of_a_tiny_life_pool_never_leaves_zero_life() {
        // Arrange
        let mut player = PlayerState {
            actor: xlqy3_shared::models::ActorState {
                dead: true,
                ..Default::default()
            },
            pools: xlqy3_shared::models::PlayerPools {
                life: 0,
                ..Default::default()
            },
            derived: xlqy3_shared::models::DerivedStats {
                life_max: 9,
                ..Default::default()
            },
            ..PlayerState::default()
        };

        // Act
        revive_on_site_with_life_max(&mut player, REVIVE_OTHER_PLAYER, 1, true, 9).unwrap();

        // Assert
        assert!(!player.actor.dead);
        assert_eq!(player.pools.life, 1);
    }

    #[test]
    fn source_script_revival_with_an_empty_pool_never_leaves_zero_life() {
        // Arrange: dungeon/tower death exits revive through this primitive.
        let mut player = PlayerState {
            actor: xlqy3_shared::models::ActorState {
                dead: true,
                ..Default::default()
            },
            pools: xlqy3_shared::models::PlayerPools {
                life: 0,
                ..Default::default()
            },
            ..PlayerState::default()
        };

        // Act
        assert!(revive_from_source_script_with_life_max(&mut player, 0));

        // Assert
        assert!(!player.actor.dead);
        assert_eq!(player.pools.life, 1);
    }

    #[test]
    fn pk_death_then_return_to_city_leaves_usable_life() {
        // Arrange
        let mut player = PlayerState {
            pools: xlqy3_shared::models::PlayerPools {
                life: 30,
                ..Default::default()
            },
            derived: xlqy3_shared::models::DerivedStats {
                life_max: 800,
                ..Default::default()
            },
            progress: xlqy3_shared::models::PlayerProgress {
                exp: 100_000,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        enter_death_state(&mut player);
        apply_pvp_death_penalty(&mut player, true, 1, || 0);

        // Act
        let life_max = player.derived.life_max;
        revive_returning_to_city(&mut player, life_max);

        // Assert
        assert!(!player.actor.dead);
        assert_eq!(player.pools.life, 80);
    }

    #[test]
    fn living_zero_life_character_is_repaired_to_the_floor() {
        // Arrange: a save written while the source quirk left life at 0.
        let mut player = PlayerState {
            actor: xlqy3_shared::models::ActorState {
                dead: false,
                ..Default::default()
            },
            pools: xlqy3_shared::models::PlayerPools {
                life: 0,
                ..Default::default()
            },
            derived: xlqy3_shared::models::DerivedStats {
                life_max: 640,
                ..Default::default()
            },
            ..PlayerState::default()
        };

        // Act
        repair_living_zero_life(&mut player, 640);

        // Assert
        assert_eq!(player.pools.life, 64);
    }

    #[test]
    fn repair_leaves_dead_or_living_positive_life_untouched() {
        // Arrange
        let mut dead = PlayerState {
            actor: xlqy3_shared::models::ActorState {
                dead: true,
                ..Default::default()
            },
            pools: xlqy3_shared::models::PlayerPools {
                life: 0,
                ..Default::default()
            },
            derived: xlqy3_shared::models::DerivedStats {
                life_max: 640,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let mut hurt = PlayerState {
            pools: xlqy3_shared::models::PlayerPools {
                life: 3,
                ..Default::default()
            },
            derived: xlqy3_shared::models::DerivedStats {
                life_max: 640,
                ..Default::default()
            },
            ..PlayerState::default()
        };

        // Act
        repair_living_zero_life(&mut dead, 640);
        repair_living_zero_life(&mut hurt, 640);

        // Assert
        assert_eq!(dead.pools.life, 0);
        assert_eq!(hurt.pools.life, 3);
    }

    #[test]
    fn arena_allows_only_three_onsite_revives() {
        let mut player = PlayerState::default();
        player.actor.dead = true;
        player.wallet.gold = u64::MAX;
        player.actor.relive_count = 3;
        assert_eq!(
            revive_on_site(&mut player, REVIVE_ONSITE_FULL, 4, false),
            Err(ReviveFailure::ArenaLimit),
        );
    }
}
