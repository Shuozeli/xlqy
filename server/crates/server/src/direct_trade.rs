//! Authoritative selected-Windows direct player trade.
//!
//! Offers are snapshots keyed by durable source instance id. As in the source
//! `m_TradeItem` list, a staged offer (`stage_offer`) leaves the bag for the
//! persisted `inventory.trade` container so it cannot be moved, used or sold
//! meanwhile; `restore_staged_offers` returns it on cancel. Both complete
//! character rows are exchanged and committed atomically on confirmation.

use std::{
    collections::{HashMap, HashSet},
    fmt,
};

use xlqy3_shared::models::{ItemSlot, PlayerState, S2cMsg, TradeOfferItem};
use xlqy3_shared::player_log::PlayerLogEntry;

use crate::{
    inventory::{add_to_bag, is_expired, InventoryError},
    items::ItemCatalogue,
};

pub const SOURCE_TRADE_SLOTS: usize = 24;
pub const SOURCE_TRADE_MIN_LEVEL: u8 = 20;
pub const SOURCE_TRADE_GOLD_MAX: u64 = 99_999_999;
/// `RecvTradeOk` refuses either side whose PK value (`m_Honor`) exceeds 20.
pub const SOURCE_TRADE_HONOR_LIMIT: i32 = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DirectTradeError(pub &'static str);

impl fmt::Display for DirectTradeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}

impl std::error::Error for DirectTradeError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectTradeSide {
    pub name: String,
    pub offers: Vec<Option<ItemSlot>>,
    pub gold: u64,
    pub locked: bool,
    pub confirmed: bool,
}

impl DirectTradeSide {
    pub fn new(name: String) -> Self {
        Self {
            name,
            offers: vec![None; SOURCE_TRADE_SLOTS],
            gold: 0,
            locked: false,
            confirmed: false,
        }
    }

    pub fn offer_items(&self) -> Vec<TradeOfferItem> {
        self.offers
            .iter()
            .enumerate()
            .filter_map(|(slot, item)| {
                item.clone().map(|item| TradeOfferItem {
                    slot: slot as u8,
                    item,
                })
            })
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectTradeSession {
    pub id: String,
    pub left: DirectTradeSide,
    pub right: DirectTradeSide,
    pub committing: bool,
}

impl DirectTradeSession {
    pub fn new(id: String, left: String, right: String) -> Self {
        Self {
            id,
            left: DirectTradeSide::new(left),
            right: DirectTradeSide::new(right),
            committing: false,
        }
    }

    pub fn contains(&self, name: &str) -> bool {
        self.left.name == name || self.right.name == name
    }

    pub fn sides(&self, name: &str) -> Option<(&DirectTradeSide, &DirectTradeSide)> {
        if self.left.name == name {
            Some((&self.left, &self.right))
        } else if self.right.name == name {
            Some((&self.right, &self.left))
        } else {
            None
        }
    }

    pub fn sides_mut(
        &mut self,
        name: &str,
    ) -> Option<(&mut DirectTradeSide, &mut DirectTradeSide)> {
        if self.left.name == name {
            Some((&mut self.left, &mut self.right))
        } else if self.right.name == name {
            Some((&mut self.right, &mut self.left))
        } else {
            None
        }
    }
}

pub fn state_message(session: &DirectTradeSession, viewer: &str, reason: &str) -> Option<S2cMsg> {
    let (own, partner) = session.sides(viewer)?;
    Some(S2cMsg::TradeState {
        active: true,
        completed: false,
        session_id: session.id.clone(),
        partner_name: partner.name.clone(),
        self_items: own.offer_items(),
        partner_items: partner.offer_items(),
        self_gold: own.gold,
        partner_gold: partner.gold,
        self_locked: own.locked,
        partner_locked: partner.locked,
        self_confirmed: own.confirmed,
        partner_confirmed: partner.confirmed,
        reason: reason.to_string(),
    })
}

pub fn terminal_message(partner_name: &str, completed: bool, reason: &str) -> S2cMsg {
    S2cMsg::TradeState {
        active: false,
        completed,
        session_id: String::new(),
        partner_name: partner_name.to_string(),
        self_items: Vec::new(),
        partner_items: Vec::new(),
        self_gold: 0,
        partner_gold: 0,
        self_locked: false,
        partner_locked: false,
        self_confirmed: false,
        partner_confirmed: false,
        reason: reason.to_string(),
    }
}

pub fn remove_session(
    world: &mut crate::world::World,
    session_id: &str,
) -> Option<DirectTradeSession> {
    let session = world.direct_trades.remove(session_id)?;
    world.direct_trade_by_player.remove(&session.left.name);
    world.direct_trade_by_player.remove(&session.right.name);
    Some(session)
}

pub fn drain_pending_invitations_for(
    pending: &mut HashMap<String, String>,
    name: &str,
) -> Vec<(String, String)> {
    let invitations = pending
        .iter()
        .filter(|(target, requester)| target.as_str() == name || requester.as_str() == name)
        .map(|(target, requester)| (target.clone(), requester.clone()))
        .collect::<Vec<_>>();
    for (target, _) in &invitations {
        pending.remove(target);
    }
    invitations
}

pub fn cancel_for(world: &mut crate::world::World, name: &str, reason: &str) {
    for (target, requester) in drain_pending_invitations_for(&mut world.pending_trade_invites, name)
    {
        for (viewer, partner) in [(&target, &requester), (&requester, &target)] {
            world
                .mailboxes
                .messages
                .post(viewer, terminal_message(partner, false, reason));
        }
    }

    let Some(session_id) = world.direct_trade_by_player.get(name).cloned() else {
        return;
    };
    let Some(session) = remove_session(world, &session_id) else {
        return;
    };
    for (viewer, partner) in [
        (&session.left.name, &session.right.name),
        (&session.right.name, &session.left.name),
    ] {
        world
            .mailboxes
            .messages
            .post(viewer, terminal_message(partner, false, reason));
    }
}

pub fn validate_offer_item(
    item: &ItemSlot,
    catalogue: &ItemCatalogue,
    today: i32,
) -> Result<(), DirectTradeError> {
    let definition = catalogue
        .validate_slot(item)
        .map_err(|_| DirectTradeError("invalid-source-item"))?;
    if item.bound {
        return Err(DirectTradeError("bound-item"));
    }
    if item.kind == 14 {
        return Err(DirectTradeError("task-item"));
    }
    if !definition.behavior.can_trade {
        return Err(DirectTradeError("item-cannot-be-traded"));
    }
    if is_expired(item, today) {
        return Err(DirectTradeError("expired-item"));
    }
    Ok(())
}

fn offer_matches(candidate: &ItemSlot, offered: &ItemSlot) -> bool {
    candidate == offered
        && (offered.source_instance_id == 0
            || candidate.source_instance_id == offered.source_instance_id)
}

fn remove_offers(
    player: &mut PlayerState,
    offers: &[Option<ItemSlot>],
    catalogue: &ItemCatalogue,
    today: i32,
) -> Result<Vec<ItemSlot>, DirectTradeError> {
    let mut removed = Vec::new();
    let mut seen = HashSet::new();
    for offered in offers.iter().flatten() {
        validate_offer_item(offered, catalogue, today)?;
        if offered.source_instance_id != 0 && !seen.insert(offered.source_instance_id) {
            return Err(DirectTradeError("duplicate-offer-item"));
        }
        // A staged offer already lives in `m_TradeItem`; an unstaged snapshot
        // is still taken from the bag.
        if let Some(index) = player.inventory.trade.iter().position(|candidate| {
            candidate
                .as_ref()
                .is_some_and(|candidate| offer_matches(candidate, offered))
        }) {
            removed.push(
                player.inventory.trade[index]
                    .take()
                    .expect("located staged offer"),
            );
            continue;
        }
        let index = player
            .inventory
            .bag
            .iter()
            .position(|candidate| {
                candidate
                    .as_ref()
                    .is_some_and(|candidate| offer_matches(candidate, offered))
            })
            .ok_or(DirectTradeError("offered-item-changed"))?;
        let item = player.inventory.bag[index]
            .take()
            .expect("located offered item");
        player
            .inventory
            .note_source_item_removed(item.source_instance_id);
        removed.push(item);
    }
    Ok(removed)
}

/// Move one bag item into `m_TradeItem[offer_slot]` as a staged offer and
/// return the snapshot to record in the session.
pub fn stage_offer(
    player: &mut PlayerState,
    bag_slot: u8,
    offer_slot: u8,
    catalogue: &ItemCatalogue,
    today: i32,
) -> Result<ItemSlot, DirectTradeError> {
    let offer_index = usize::from(offer_slot);
    if offer_index >= SOURCE_TRADE_SLOTS || offer_index >= player.inventory.trade.len() {
        return Err(DirectTradeError("trade-offer-slot-out-of-range"));
    }
    if player.inventory.trade[offer_index].is_some() {
        return Err(DirectTradeError("trade-offer-slot-occupied"));
    }
    let item = player
        .inventory
        .bag
        .get(usize::from(bag_slot))
        .and_then(Clone::clone)
        .ok_or(DirectTradeError("trade-bag-slot-empty"))?;
    validate_offer_item(&item, catalogue, today)?;
    player.inventory.bag[usize::from(bag_slot)] = None;
    player
        .inventory
        .note_source_item_removed(item.source_instance_id);
    player.inventory.trade[offer_index] = Some(item.clone());
    Ok(item)
}

/// Return the staged offer in `m_TradeItem[offer_slot]` to the bag. With a
/// full bag it stays in the trade list, from which it remains retrievable.
pub fn unstage_offer(
    player: &mut PlayerState,
    offer_slot: u8,
    catalogue: &ItemCatalogue,
) -> Result<(), DirectTradeError> {
    let index = usize::from(offer_slot);
    let item = player
        .inventory
        .trade
        .get(index)
        .and_then(Clone::clone)
        .ok_or(DirectTradeError("trade-offer-slot-empty"))?;
    if add_to_bag(&mut player.inventory, catalogue, item).is_ok() {
        player.inventory.trade[index] = None;
    }
    Ok(())
}

/// Cancel/decline/disconnect: return every `m_TradeItem` entry that fits to
/// the bag. Items that do not fit stay retrievable in the trade list.
/// Returns how many items moved.
pub fn restore_staged_offers(player: &mut PlayerState, catalogue: &ItemCatalogue) -> usize {
    let mut moved = 0;
    for index in 0..player.inventory.trade.len() {
        let Some(item) = player.inventory.trade[index].clone() else {
            continue;
        };
        if add_to_bag(&mut player.inventory, catalogue, item).is_ok() {
            player.inventory.trade[index] = None;
            moved += 1;
        }
    }
    moved
}

/// Restore staged offers only while `player` has no live trade session.
///
/// A trade that ended other than by completion leaves offers in
/// `m_TradeItem`: source `RecvTradeCancel` (GameMain.cpp:4214-4231) clears
/// only `m_TradeName`/`m_TradeLock`/`m_TradeGold`, never the item list. This
/// port returns them on the owner's next client command, which must include
/// trade commands: otherwise `Cancel → Request → Accept → AddItem` reuses an
/// offer slot whose stale item is not part of the new session.
pub fn restore_staged_offers_when_idle(
    player: &mut PlayerState,
    catalogue: &ItemCatalogue,
    direct_trade_by_player: &HashMap<String, String>,
) -> usize {
    if direct_trade_by_player.contains_key(&player.name)
        || player.inventory.trade.iter().all(Option::is_none)
    {
        return 0;
    }
    restore_staged_offers(player, catalogue)
}

/// `RecvTradeOk` delivery. The source appends received items to the
/// receiver's `m_TradeItem` list, so a trade never fails for lack of bag
/// space: the item goes to the bag when it fits, otherwise to the 24-slot
/// trade list, from which the player takes it later.
fn deliver_trade_item(
    player: &mut PlayerState,
    catalogue: &ItemCatalogue,
    mut item: ItemSlot,
) -> Result<(), DirectTradeError> {
    catalogue.mark_source_cash_shop(&mut item);
    match add_to_bag(&mut player.inventory, catalogue, item.clone()) {
        Ok(_) => Ok(()),
        Err(InventoryError("inventory-full")) => {
            player.inventory.prepare_source_item_for_insert(&mut item);
            let slot = player
                .inventory
                .trade
                .iter_mut()
                .find(|slot| slot.is_none())
                .ok_or(DirectTradeError("trade-list-full"))?;
            *slot = Some(item);
            Ok(())
        }
        Err(error) => Err(DirectTradeError(error.0)),
    }
}

/// `AddSpcGold` (GameMain.cpp:6407-6418), called only for a nonzero trade
/// amount: clamp at zero and `MAX_GOLD` instead of failing.
fn source_trade_gold(current: u64, paid: u64, received: u64) -> u64 {
    let mut gold = current;
    if paid > 0 {
        crate::gold::add_gold(&mut gold, -i128::from(paid));
    }
    if received > 0 {
        crate::gold::credit_gold(&mut gold, received);
    }
    gold
}

/// Apply both sides to clones and commit only when every validation and bag
/// insertion succeeds.
pub fn exchange(
    left: &mut PlayerState,
    right: &mut PlayerState,
    session: &DirectTradeSession,
    catalogue: &ItemCatalogue,
    today: i32,
) -> Result<(), DirectTradeError> {
    if session.left.name != left.name || session.right.name != right.name {
        return Err(DirectTradeError("trade-identity-mismatch"));
    }
    // RecvTradeOk only requires one map: `地图不同无法交易` (GameMain.cpp:4095-4099).
    if !players_share_map(left, right) {
        return Err(DirectTradeError("trade-map-different"));
    }
    if !session.left.locked
        || !session.right.locked
        || !session.left.confirmed
        || !session.right.confirmed
    {
        return Err(DirectTradeError("trade-not-confirmed"));
    }
    if left.standing.honor > SOURCE_TRADE_HONOR_LIMIT {
        return Err(DirectTradeError("trade-honor-too-high"));
    }
    if right.standing.honor > SOURCE_TRADE_HONOR_LIMIT {
        return Err(DirectTradeError("partner-honor-too-high"));
    }
    if left.item_guard.item_lock || right.item_guard.item_lock {
        return Err(DirectTradeError("item-lock-active"));
    }
    if session.left.gold > left.wallet.gold || session.right.gold > right.wallet.gold {
        return Err(DirectTradeError("insufficient-trade-gold"));
    }

    let mut next_left = left.clone();
    let mut next_right = right.clone();
    let left_items = remove_offers(&mut next_left, &session.left.offers, catalogue, today)?;
    let right_items = remove_offers(&mut next_right, &session.right.offers, catalogue, today)?;

    next_left.wallet.gold =
        source_trade_gold(next_left.wallet.gold, session.left.gold, session.right.gold);
    next_right.wallet.gold = source_trade_gold(
        next_right.wallet.gold,
        session.right.gold,
        session.left.gold,
    );

    log_trade(&mut next_left, &right.name, &left_items, &right_items);
    log_trade(&mut next_right, &left.name, &right_items, &left_items);
    let gold_delta = |own: &PlayerState, next: &PlayerState| {
        i64::try_from(i128::from(next.wallet.gold) - i128::from(own.wallet.gold)).unwrap_or(0)
    };
    let (left_gold, right_gold) = (gold_delta(left, &next_left), gold_delta(right, &next_right));
    for (next, partner, delta) in [
        (&mut next_left, &right.name, left_gold),
        (&mut next_right, &left.name, right_gold),
    ] {
        if delta != 0 {
            crate::player_log::record(next, PlayerLogEntry::trade_gold(partner, delta));
        }
    }

    // Original RecvTradeOk sends NM_SPC_TRADE_ITEM (GameMain.cpp:4203),
    // not NM_SPC_GET_ITEM. Transfers therefore do not enter assistant item stats.
    for item in right_items {
        deliver_trade_item(&mut next_left, catalogue, item)?;
    }
    for item in left_items {
        deliver_trade_item(&mut next_right, catalogue, item)
            .map_err(|_| DirectTradeError("partner-inventory-full"))?;
    }

    *left = next_left;
    *right = next_right;
    Ok(())
}

/// 日志 entries of one side: what it gave and what it received.
fn log_trade(player: &mut PlayerState, partner: &str, given: &[ItemSlot], received: &[ItemSlot]) {
    for (got, items) in [(false, given), (true, received)] {
        for item in items {
            let quantity = u64::from(item.quantity);
            let entry = PlayerLogEntry::trade_item(got, &item.name, "", quantity, partner);
            crate::player_log::record(player, entry);
        }
    }
}

pub fn players_share_map(left: &PlayerState, right: &PlayerState) -> bool {
    left.location.map == right.location.map
}

/// The trade request targets a player the requester can see on screen.
pub fn players_are_near(left: &PlayerState, right: &PlayerState) -> bool {
    left.location.map == right.location.map
        && left.location.x.abs_diff(right.location.x) < crate::vending::SOURCE_VIEW_WIDTH
        && left.location.y.abs_diff(right.location.y) < crate::vending::SOURCE_VIEW_HEIGHT
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn catalogue() -> ItemCatalogue {
        ItemCatalogue::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data"))
            .expect("source items")
    }

    #[test]
    fn confirmed_exchange_moves_items_and_gold_atomically() {
        let catalogue = catalogue();
        let mut left = PlayerState {
            name: "left".into(),
            wallet: xlqy3_shared::models::PlayerWallet {
                gold: 1_000,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let mut right = PlayerState {
            name: "right".into(),
            wallet: xlqy3_shared::models::PlayerWallet {
                gold: 500,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        left.inventory.bag[0] = Some(catalogue.new_slot("小还丹", 5).unwrap());
        right.inventory.bag[0] = Some(catalogue.new_slot("暗龙冠", 1).unwrap());
        let mut session =
            DirectTradeSession::new("trade/test".into(), "left".into(), "right".into());
        session.left.offers[0] = left.inventory.bag[0].clone();
        session.right.offers[23] = right.inventory.bag[0].clone();
        session.left.gold = 200;
        session.right.gold = 50;
        session.left.locked = true;
        session.right.locked = true;
        session.left.confirmed = true;
        session.right.confirmed = true;

        exchange(&mut left, &mut right, &session, &catalogue, 20_000).unwrap();
        assert_eq!((left.wallet.gold, right.wallet.gold), (850, 650));
        assert!(left.inventory.source_item_receipts.is_empty());
        assert!(right.inventory.source_item_receipts.is_empty());
        assert!(left
            .inventory
            .bag
            .iter()
            .flatten()
            .any(|item| item.name == "暗龙冠"));
        assert!(right
            .inventory
            .bag
            .iter()
            .flatten()
            .any(|item| item.name == "小还丹"));
    }

    #[test]
    fn changed_offer_or_full_receiver_rolls_both_players_back() {
        let catalogue = catalogue();
        let mut left = PlayerState {
            name: "left".into(),
            ..PlayerState::default()
        };
        let mut right = PlayerState {
            name: "right".into(),
            ..PlayerState::default()
        };
        left.inventory.bag[0] = Some(catalogue.new_slot("小还丹", 5).unwrap());
        let mut session =
            DirectTradeSession::new("trade/test".into(), "left".into(), "right".into());
        session.left.offers[0] = left.inventory.bag[0].clone();
        session.left.locked = true;
        session.right.locked = true;
        session.left.confirmed = true;
        session.right.confirmed = true;
        left.inventory.bag[0].as_mut().unwrap().quantity = 4;
        let before_left = left.clone();
        let before_right = right.clone();

        assert_eq!(
            exchange(&mut left, &mut right, &session, &catalogue, 20_000),
            Err(DirectTradeError("offered-item-changed")),
        );
        assert_eq!(left.inventory.bag, before_left.inventory.bag);
        assert_eq!(right.inventory.bag, before_right.inventory.bag);
        assert_eq!(left.wallet.gold, before_left.wallet.gold);
        assert_eq!(right.wallet.gold, before_right.wallet.gold);
    }

    #[test]
    fn withdrawing_pending_request_removes_both_directions_only_for_that_player() {
        let mut pending = HashMap::from([
            ("target-a".to_string(), "requester-a".to_string()),
            ("target-b".to_string(), "requester-b".to_string()),
            ("target-c".to_string(), "requester-c".to_string()),
        ]);

        let mut removed = drain_pending_invitations_for(&mut pending, "requester-a");
        removed.extend(drain_pending_invitations_for(&mut pending, "target-b"));
        removed.sort();

        assert_eq!(
            removed,
            vec![
                ("target-a".to_string(), "requester-a".to_string()),
                ("target-b".to_string(), "requester-b".to_string()),
            ]
        );
        assert_eq!(
            pending,
            HashMap::from([("target-c".to_string(), "requester-c".to_string())])
        );
    }

    #[test]
    fn exchange_across_maps_rejects_before_mutating_either_player() {
        let catalogue = catalogue();
        let mut left = PlayerState {
            name: "left".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "杭州城".into(),
                x: 100,
                y: 100,
                ..Default::default()
            },
            wallet: xlqy3_shared::models::PlayerWallet {
                gold: 1_000,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let mut right = PlayerState {
            name: "right".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "苏州城".into(),
                x: left.location.x,
                y: left.location.y,
                ..Default::default()
            },
            wallet: xlqy3_shared::models::PlayerWallet {
                gold: 500,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let mut session =
            DirectTradeSession::new("trade/far".into(), left.name.clone(), right.name.clone());
        session.left.gold = 200;
        session.right.gold = 50;
        session.left.locked = true;
        session.right.locked = true;
        session.left.confirmed = true;
        session.right.confirmed = true;
        let before_left = left.clone();
        let before_right = right.clone();

        assert_eq!(
            exchange(&mut left, &mut right, &session, &catalogue, 20_000),
            Err(DirectTradeError("trade-map-different")),
        );
        assert_eq!(
            (left.location.x, left.location.y, left.wallet.gold),
            (
                before_left.location.x,
                before_left.location.y,
                before_left.wallet.gold
            )
        );
        assert_eq!(
            (right.location.x, right.location.y, right.wallet.gold),
            (
                before_right.location.x,
                before_right.location.y,
                before_right.wallet.gold
            ),
        );
        assert_eq!(left.inventory.bag, before_left.inventory.bag);
        assert_eq!(right.inventory.bag, before_right.inventory.bag);
    }

    fn confirmed_session(left: &PlayerState, right: &PlayerState) -> DirectTradeSession {
        let mut session =
            DirectTradeSession::new("trade/test".into(), left.name.clone(), right.name.clone());
        session.left.locked = true;
        session.right.locked = true;
        session.left.confirmed = true;
        session.right.confirmed = true;
        session
    }

    fn named(name: &str) -> PlayerState {
        PlayerState {
            name: name.into(),
            ..PlayerState::default()
        }
    }

    #[test]
    fn trade_is_refused_when_either_side_pk_value_exceeds_twenty() {
        // Arrange
        let catalogue = catalogue();
        let mut left = named("left");
        let mut right = PlayerState {
            standing: xlqy3_shared::models::PlayerStanding {
                honor: SOURCE_TRADE_HONOR_LIMIT + 1,
                ..named("right").standing
            },
            ..named("right")
        };
        let session = confirmed_session(&left, &right);

        // Act
        let result = exchange(&mut left, &mut right, &session, &catalogue, 20_000);

        // Assert
        assert_eq!(result, Err(DirectTradeError("partner-honor-too-high")));
    }

    #[test]
    fn full_receiver_bag_overflows_into_the_trade_list_instead_of_failing() {
        // Arrange
        let catalogue = catalogue();
        let mut left = named("left");
        let mut right = named("right");
        left.inventory.bag[0] = Some(catalogue.new_slot("暗龙冠", 1).unwrap());
        for slot in &mut right.inventory.bag {
            *slot = Some(catalogue.new_slot("暗龙冠", 1).unwrap());
        }
        let mut session = confirmed_session(&left, &right);
        session.left.offers[0] = left.inventory.bag[0].clone();

        // Act
        let result = exchange(&mut left, &mut right, &session, &catalogue, 20_000);

        // Assert
        assert_eq!(result, Ok(()));
        assert!(left.inventory.bag[0].is_none());
        assert_eq!(
            right
                .inventory
                .trade
                .iter()
                .flatten()
                .map(|item| item.name.as_str())
                .collect::<Vec<_>>(),
            vec!["暗龙冠"]
        );
    }

    #[test]
    fn received_trade_gold_is_capped_at_source_max_gold() {
        // Arrange
        let catalogue = catalogue();
        let mut left = PlayerState {
            wallet: xlqy3_shared::models::PlayerWallet {
                gold: 1_000,
                ..named("left").wallet
            },
            ..named("left")
        };
        let mut right = PlayerState {
            wallet: xlqy3_shared::models::PlayerWallet {
                gold: crate::shop::SOURCE_MAX_GOLD - 10,
                ..named("right").wallet
            },
            ..named("right")
        };
        let mut session = confirmed_session(&left, &right);
        session.left.gold = 500;

        // Act
        exchange(&mut left, &mut right, &session, &catalogue, 20_000).unwrap();

        // Assert
        assert_eq!(
            (left.wallet.gold, right.wallet.gold),
            (500, crate::shop::SOURCE_MAX_GOLD)
        );
    }

    #[test]
    fn traded_items_on_the_cash_shop_list_are_marked_cash_shop() {
        // Arrange
        let catalogue = catalogue();
        catalogue
            .register_cash_shop_names(HashSet::from(["小还丹".to_string()]))
            .unwrap();
        let mut left = named("left");
        let mut right = named("right");
        left.inventory.bag[0] = Some(catalogue.new_slot("小还丹", 5).unwrap());
        let mut session = confirmed_session(&left, &right);
        session.left.offers[0] = left.inventory.bag[0].clone();

        // Act
        exchange(&mut left, &mut right, &session, &catalogue, 20_000).unwrap();

        // Assert
        let received = right.inventory.bag.iter().flatten().next().unwrap();
        assert_eq!(received.name, "小还丹");
        assert!(received.cash_shop);
    }

    #[test]
    fn staged_offer_leaves_the_bag_until_cancel_restores_it() {
        // Arrange
        let catalogue = catalogue();
        let mut player = named("left");
        player.inventory.bag[3] = Some(catalogue.new_slot("小还丹", 5).unwrap());

        // Act
        let staged = stage_offer(&mut player, 3, 7, &catalogue, 20_000).unwrap();
        let bag_while_staged = player.inventory.bag[3].clone();
        let restored = restore_staged_offers(&mut player, &catalogue);

        // Assert
        assert_eq!(staged.name, "小还丹");
        assert!(
            bag_while_staged.is_none(),
            "an offered item cannot be used or moved"
        );
        assert_eq!(restored, 1);
        assert!(player.inventory.trade.iter().all(Option::is_none));
        assert!(player
            .inventory
            .bag
            .iter()
            .flatten()
            .any(|item| item.name == "小还丹"));
    }

    #[test]
    fn staged_offer_is_exchanged_from_the_trade_list() {
        // Arrange
        let catalogue = catalogue();
        let mut left = named("left");
        let mut right = named("right");
        left.inventory.bag[0] = Some(catalogue.new_slot("小还丹", 5).unwrap());
        let staged = stage_offer(&mut left, 0, 0, &catalogue, 20_000).unwrap();
        let mut session = confirmed_session(&left, &right);
        session.left.offers[0] = Some(staged);

        // Act
        exchange(&mut left, &mut right, &session, &catalogue, 20_000).unwrap();

        // Assert
        assert!(left.inventory.trade.iter().all(Option::is_none));
        assert!(right
            .inventory
            .bag
            .iter()
            .flatten()
            .any(|item| item.name == "小还丹"));
    }

    #[test]
    fn cancelled_offer_slot_is_free_again_once_the_owner_is_idle() {
        // Arrange
        let catalogue = catalogue();
        let mut player = named("left");
        player.inventory.bag[0] = Some(catalogue.new_slot("小还丹", 5).unwrap());
        stage_offer(&mut player, 0, 5, &catalogue, 20_000).unwrap();
        let no_sessions = HashMap::new();

        // Act
        let restored = restore_staged_offers_when_idle(&mut player, &catalogue, &no_sessions);

        // Assert
        assert_eq!(restored, 1);
        assert_eq!(
            stage_offer(&mut player, 0, 5, &catalogue, 20_000).map(|item| item.name),
            Ok("小还丹".to_string()),
            "a new trade can offer into the slot the cancelled trade used"
        );
    }

    #[test]
    fn staged_offers_stay_in_the_trade_list_during_a_live_session() {
        // Arrange
        let catalogue = catalogue();
        let mut player = named("left");
        player.inventory.bag[0] = Some(catalogue.new_slot("小还丹", 5).unwrap());
        stage_offer(&mut player, 0, 5, &catalogue, 20_000).unwrap();
        let sessions = HashMap::from([("left".to_string(), "trade/live".to_string())]);

        // Act
        let restored = restore_staged_offers_when_idle(&mut player, &catalogue, &sessions);

        // Assert
        assert_eq!(restored, 0);
        assert!(player.inventory.trade[5].is_some());
        assert!(player.inventory.bag[0].is_none());
    }
}
