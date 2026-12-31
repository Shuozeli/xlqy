//! 3.0.8 PK / 仇杀 lockdown and anti-alt IP guard helpers.
//!
//! Kept in a small dedicated submodule so `session.rs` and `v3_service/session_action.rs`
//! stay well below the module-size ratchet ceiling while enforcing every single
//! 3.0.8 rule at a single authoritative choke point.

use xlqy3_shared::models::{ItemContainer, PlayerState};

use crate::social;
use crate::world::World;

/// Refuse using an item while inside the 24h 仇杀 lock, or if the item is a
/// retired PK-wash / wanted-exile consumable (`善缘果`, `通缉流放符`).
/// Returns `(wire_reason, user_message)`.
pub(crate) fn item_use_refusal(
    player: &PlayerState,
    item_name: &str,
) -> Option<(&'static str, String)> {
    if social::is_feud_locked(player) {
        let rem = social::format_lock_remaining(player.feud_lock_remaining_ms);
        return Some((
            "feud-locked",
            xlqy3_shared::tr!("仇杀锁定期间（剩余在线时间{}）禁止使用一切物品", rem),
        ));
    }
    match item_name {
        "善缘果" => Some((
            "item-retired",
            xlqy3_shared::tr!("善缘果已失效，红名需通过完成每日任务消除").to_string(),
        )),
        "通缉流放符" => Some((
            "item-retired",
            xlqy3_shared::tr!("通缉流放符已停用").to_string(),
        )),
        _ => None,
    }
}

/// Refuse depositing items into the warehouse (`Store`) while red (withdrawing
/// from `Store` back to `Bag` remains allowed).
pub(crate) fn move_item_refusal(
    player: &PlayerState,
    from: ItemContainer,
    to: ItemContainer,
) -> Option<(&'static str, String)> {
    if social::is_red_v2(player) && to == ItemContainer::Store && from != ItemContainer::Store {
        return Some((
            "red-locked",
            xlqy3_shared::tr!("红名期间禁止向仓库存入物品").to_string(),
        ));
    }
    None
}

/// Refuse discarding items on the ground while red.
pub(crate) fn drop_item_refusal(player: &PlayerState) -> Option<(&'static str, String)> {
    if social::is_red_v2(player) {
        return Some((
            "red-locked",
            xlqy3_shared::tr!("红名期间禁止丢弃物品").to_string(),
        ));
    }
    None
}

/// Check whether `picker` is blocked from picking up `drop_id` because it was
/// dropped by a red player whose account shares a login IP with `picker`.
pub(crate) fn same_ip_red_drop_refusal(
    world: &World,
    picker: &PlayerState,
    drop_id: &str,
) -> Option<(&'static str, String)> {
    let floor = world
        .maps
        .get(&picker.map)?
        .floor_items
        .iter()
        .find(|item| item.id == drop_id)?;
    if floor.dropped_by_account.is_empty() {
        return None;
    }
    let picker_account = world.process_player_account(&picker.name)?;
    if world.accounts_share_login_ip(picker_account, &floor.dropped_by_account) {
        tracing::warn!(
            target: "xlqy_audit",
            event = "same_ip_red_drop_pickup_blocked",
            picker = %picker.name,
            picker_account = %picker_account,
            victim_account = %floor.dropped_by_account,
            item = %floor.item.name,
            drop_id = %drop_id,
            "blocked same-IP pickup of red-player PvP drop"
        );
        return Some((
            "same-ip-pickup-blocked",
            xlqy3_shared::tr!("同IP账号禁止拾取红名掉落物品").to_string(),
        ));
    }
    None
}

/// Refuse inviting or joining a party when either side is in the 24h 仇杀 lock
/// or when the joiner shares a login IP with any member of the party.
pub(crate) fn party_join_refusal(
    world: &World,
    joiner: &PlayerState,
    peer_name: &str,
) -> Option<String> {
    if social::is_feud_locked(joiner) {
        return Some(xlqy3_shared::tr!("仇杀锁定期间禁止组队").to_string());
    }
    if world
        .online
        .get(peer_name)
        .is_some_and(social::is_feud_locked)
    {
        return Some(xlqy3_shared::tr!("对方处于仇杀锁定中，无法组队").to_string());
    }
    if world.players_share_login_ip(&joiner.name, peer_name) {
        tracing::warn!(
            target: "xlqy_audit",
            event = "same_ip_party_blocked",
            player = %joiner.name,
            peer = %peer_name,
            "blocked same-IP party join"
        );
        return Some(xlqy3_shared::tr!("同IP账号禁止互组队").to_string());
    }
    if let Some(party) = world.parties.find_by_member(peer_name) {
        for member in party.members() {
            if world.players_share_login_ip(&joiner.name, &member.id) {
                tracing::warn!(
                    target: "xlqy_audit",
                    event = "same_ip_party_blocked",
                    player = %joiner.name,
                    peer = %member.id,
                    "blocked same-IP party join against existing member"
                );
                return Some(xlqy3_shared::tr!("同IP账号禁止互组队").to_string());
            }
        }
    }
    None
}

/// Refuse V3 economy/travel actions for red or feud-locked characters.
pub(crate) fn v3_action_refusal(
    player: &PlayerState,
    action: xlqy3_shared::v3::codec::V3ActionKind,
) -> Option<String> {
    use xlqy3_shared::v3::codec::V3ActionKind;
    if social::is_feud_locked(player)
        && matches!(
            action,
            V3ActionKind::SecretRealmTravel | V3ActionKind::LandScrollTravel
        )
    {
        return Some(xlqy3_shared::tr!("仇杀锁定期间禁止使用传送卷轴").to_string());
    }
    if social::is_red_v2(player)
        && matches!(
            action,
            V3ActionKind::GachaPull
                | V3ActionKind::GachaPull10
                | V3ActionKind::OneClickRecycle
                | V3ActionKind::TempEnchant24h
                | V3ActionKind::FilterPurify
                | V3ActionKind::AlchemyCraft
        )
    {
        return Some(xlqy3_shared::tr!("红名期间禁止抽奖、回收、合成与附魔").to_string());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use xlqy3_shared::models::{FloorItem, ItemSlot};
    use xlqy3_shared::v3::codec::V3ActionKind;

    fn test_world() -> World {
        World::new(
            HashMap::new(),
            crate::skills::SkillCatalogue::default(),
            crate::passability::PassabilityMap::new(),
            crate::mounts::MountCatalogue::default(),
        )
    }

    #[test]
    fn feud_lock_blocks_all_items_and_retired_consumables_are_always_blocked() {
        let mut p = PlayerState::default();
        assert!(item_use_refusal(&p, "金创药").is_none());
        assert_eq!(item_use_refusal(&p, "善缘果").map(|r| r.0), Some("item-retired"));
        assert_eq!(item_use_refusal(&p, "通缉流放符").map(|r| r.0), Some("item-retired"));

        p.feud_locked = true;
        p.feud_lock_remaining_ms = 3_600_000;
        assert_eq!(item_use_refusal(&p, "金创药").map(|r| r.0), Some("feud-locked"));
        assert!(v3_action_refusal(&p, V3ActionKind::LandScrollTravel).is_some());
        assert!(v3_action_refusal(&p, V3ActionKind::SecretRealmTravel).is_some());
    }

    #[test]
    fn red_name_blocks_drop_warehouse_deposit_and_v3_economy_but_allows_withdraw() {
        let mut p = PlayerState::default();
        p.honor_v2 = 30;
        assert_eq!(drop_item_refusal(&p).map(|r| r.0), Some("red-locked"));
        assert_eq!(
            move_item_refusal(&p, ItemContainer::Bag, ItemContainer::Store).map(|r| r.0),
            Some("red-locked")
        );
        assert!(move_item_refusal(&p, ItemContainer::Store, ItemContainer::Bag).is_none());
        assert!(v3_action_refusal(&p, V3ActionKind::GachaPull).is_some());
        assert!(v3_action_refusal(&p, V3ActionKind::OneClickRecycle).is_some());
        assert!(v3_action_refusal(&p, V3ActionKind::AlchemyCraft).is_some());
        assert!(v3_action_refusal(&p, V3ActionKind::TempEnchant24h).is_some());
    }

    fn register_test_owner(world: &mut World, account: &str, player_name: &str) {
        let (command_tx, _command_rx) = tokio::sync::mpsc::unbounded_channel();
        world.owners.parked.insert(
            player_name.to_owned(),
            engine_session::online::Parked {
                account: account.to_owned(),
                state: crate::world::ManagedCharacterHandle {
                    actor_token: format!("test-actor-{player_name}"),
                    claim_token: None,
                    command_tx,
                },
            },
        );
    }

    #[test]
    fn same_ip_blocks_trade_party_and_red_drop_pickup() {
        let mut world = test_world();
        let mut a = PlayerState {
            name: "甲".into(),
            map: "杭州城".into(),
            ..Default::default()
        };
        let b = PlayerState {
            name: "乙".into(),
            map: "杭州城".into(),
            ..Default::default()
        };
        world.online.insert(a.name.clone(), a.clone());
        world.online.insert(b.name.clone(), b.clone());
        register_test_owner(&mut world, "acct_a", "甲");
        register_test_owner(&mut world, "acct_b", "乙");
        world.record_account_login_ips("acct_a", ["192.0.2.10".to_string()]);
        world.record_account_login_ips("acct_b", ["192.0.2.10".to_string()]);

        assert_eq!(
            crate::trading::refusal(&world, &a, Some(&b)),
            Some(crate::trading::SAME_IP_LOCKED)
        );
        assert!(party_join_refusal(&world, &a, "乙").is_some());

        let mut map = crate::world::MapInstance::new("杭州城".into());
        map.floor_items.push(FloorItem {
            id: "reddrop001".into(),
            item: ItemSlot {
                name: "玄铁剑".into(),
                quantity: 1,
                ..Default::default()
            },
            x: 100,
            y: 100,
            owner: "甲".into(),
            protect_ticks: 60,
            life_ticks: 90,
            dropped_by_account: "acct_b".into(),
        });
        world.maps.insert("杭州城".into(), map);
        assert_eq!(
            same_ip_red_drop_refusal(&world, &a, "reddrop001").map(|r| r.0),
            Some("same-ip-pickup-blocked")
        );

        // Unrelated account on a different IP is allowed to pick up.
        a.name = "丙".into();
        register_test_owner(&mut world, "acct_c", "丙");
        world.record_account_login_ips("acct_c", ["198.51.100.20".to_string()]);
        assert!(same_ip_red_drop_refusal(&world, &a, "reddrop001").is_none());
    }
}
