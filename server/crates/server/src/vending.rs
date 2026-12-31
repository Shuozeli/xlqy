//! Authoritative Windows-compatible player vending transactions.
//!
//! The legacy client owns panel presentation only. Every durable listing,
//! price, eligibility check, and purchase is repeated here so a web client
//! cannot mint items or gold by editing its local state or replaying a stale
//! stall view.

use std::fmt;

use xlqy3_shared::models::{EntityState, PlayerState, VendingListing, VendingWord};

use crate::inventory::{is_expired, receive_source_item_to_bag};
use crate::items::ItemCatalogue;

pub const SOURCE_TRADE_LEVEL: u8 = 20;
#[allow(dead_code)]
pub const SOURCE_RED_NAME_VALUE: i32 = 3;
#[allow(dead_code)]
pub const SOURCE_BUYER_HONOR_LIMIT: i32 = 20;
pub const SOURCE_MAX_UNIT_PRICE: u64 = crate::gold::SOURCE_MAX_GOLD;
pub const SOURCE_SALE_FEE: u64 = 2;
pub const SOURCE_SALE_FEE_SECONDS: u8 = 60;
pub const SOURCE_NEAR_NPC_X: u16 = 128;
pub const SOURCE_NEAR_NPC_Y: u16 = 64;
pub const SOURCE_VIEW_WIDTH: u16 = 1_024;
pub const SOURCE_VIEW_HEIGHT: u16 = 768;
pub const SOURCE_AD_MAX_CHARS: usize = 16;
pub const SOURCE_WORD_LIMIT: usize = 20;
/// LeaveWordLog.cpp:61 `m_WordBox.m_MaxLength`, in GBK bytes.
pub const SOURCE_WORD_MAX_BYTES: usize = 28;
pub const SOURCE_LICENSE_NAME: &str = "摆摊执照";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VendingError(pub &'static str);

impl fmt::Display for VendingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for VendingError {}

pub type VendingResult<T> = std::result::Result<T, VendingError>;

pub fn words(player: &PlayerState) -> Vec<VendingWord> {
    player.sale_words.to_vec()
}

pub fn post_word(seller: &mut PlayerState, author: &str, word: &str) -> VendingResult<VendingWord> {
    if author.trim().is_empty() {
        return Err(VendingError("missing-vending-word-author"));
    }
    if word.is_empty() {
        return Err(VendingError("empty-vending-word"));
    }
    if encoding_rs::GBK.encode(word).0.len() > SOURCE_WORD_MAX_BYTES {
        return Err(VendingError("vending-word-too-long"));
    }
    if word.chars().any(char::is_control) {
        return Err(VendingError("invalid-vending-word"));
    }
    let row = VendingWord {
        author: author.to_owned(),
        word: word.to_owned(),
    };
    seller.sale_words.push(row.clone());
    if seller.sale_words.len() > SOURCE_WORD_LIMIT {
        let overflow = seller.sale_words.len() - SOURCE_WORD_LIMIT;
        seller.sale_words.drain(..overflow);
    }
    Ok(row)
}

pub fn delete_word(seller: &mut PlayerState, index: usize) -> VendingResult<()> {
    if index >= seller.sale_words.len() {
        return Err(VendingError("vending-word-not-found"));
    }
    seller.sale_words.remove(index);
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StartProximity {
    pub near_npc: bool,
    pub near_player: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurchaseOutcome {
    pub item_name: String,
    pub quantity: u16,
    pub unit_price: u64,
    pub total_price: u64,
    /// Non-zero when the purchased stall item was an XLQY 3.0 `V3EquipmentItem`
    /// stashed in the seller's `V3InfiniteBag.stalled_equips`.
    pub purchased_item_uid: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeeOutcome {
    None,
    LicenseExempt,
    Charged(u64),
    Stopped,
}

pub fn has_valid_license(player: &PlayerState, today: i32) -> bool {
    player.inventory.bag.iter().flatten().any(|item| {
        item.name == SOURCE_LICENSE_NAME && item.quantity > 0 && !is_expired(item, today)
    })
}

/// Source `IsValidName`: ASCII letters/numbers or a Chinese ideograph. The
/// Windows build accepted only GB2312 pairs; the Unicode web transport keeps
/// the same visible character classes without accepting punctuation/control
/// characters.
fn valid_ad_character(character: char) -> bool {
    character.is_ascii_alphanumeric() || ('\u{4e00}'..='\u{9fff}').contains(&character)
}

/// Intentional divergence: the source also refused ads on its abuse list; the
/// user removed sensitive-word filtering from chat and stall text.
pub fn set_advertisement(player: &mut PlayerState, advertisement: &str) -> VendingResult<()> {
    let char_count = advertisement.chars().count();
    if char_count == 0 {
        return Err(VendingError("empty-advertisement"));
    }
    if char_count > SOURCE_AD_MAX_CHARS {
        return Err(VendingError("advertisement-too-long"));
    }
    if !advertisement.chars().all(valid_ad_character) {
        return Err(VendingError("invalid-advertisement"));
    }
    player.sale_ad = advertisement.to_owned();
    Ok(())
}

pub fn start(player: &mut PlayerState, proximity: StartProximity, today: i32) -> VendingResult<()> {
    if player.on_sale {
        return Ok(());
    }
    if player.dead {
        return Err(VendingError("dead"));
    }
    // SaleItem.cpp:38-98: without a licence the NPC and player distance
    // checks come first, then level, PK mode, red name and the mount.
    if !has_valid_license(player, today) {
        if proximity.near_npc {
            return Err(VendingError("too-close-to-npc"));
        }
        if proximity.near_player {
            return Err(VendingError("too-close-to-player"));
        }
    }
    if player.level < SOURCE_TRADE_LEVEL {
        return Err(VendingError("level-too-low"));
    }
    if player.pk != 0 {
        return Err(VendingError("pk-mode"));
    }
    if crate::social::is_red_v2(player) {
        return Err(VendingError("red-name"));
    }
    if player.is_mounted() {
        return Err(VendingError("vending-mounted"));
    }
    player.move_running = false;
    player.entity_state = EntityState::Sit;
    player.on_sale = true;
    player.sale_fee_elapsed_secs = 0;
    Ok(())
}

pub fn stop(player: &mut PlayerState) {
    let was_on_sale = player.on_sale;
    player.on_sale = false;
    if was_on_sale && player.entity_state == EntityState::Sit {
        player.entity_state = EntityState::Stand;
    }
    player.sale_fee_elapsed_secs = 0;
}

pub fn set_price(
    player: &mut PlayerState,
    slot_index: u8,
    unit_price: u64,
    catalogue: &ItemCatalogue,
) -> VendingResult<String> {
    if player.item_lock {
        return Err(VendingError("item-locked"));
    }
    if unit_price > SOURCE_MAX_UNIT_PRICE {
        return Err(VendingError("price-too-high"));
    }
    let item = player
        .inventory
        .sale
        .get_mut(usize::from(slot_index))
        .ok_or(VendingError("invalid-sale-slot"))?
        .as_mut()
        .ok_or(VendingError("empty-sale-slot"))?;
    let definition = catalogue
        .validate_slot(item)
        .map_err(|_| VendingError("invalid-source-item"))?;
    if item.bound {
        // SaleItem.cpp:205-208.
        return Err(VendingError("sale-bound-item"));
    }
    if item.kind == 14 {
        return Err(VendingError("task-item"));
    }
    if !crate::quest_ring::may_change_hands(item, definition) {
        return Err(VendingError("item-cannot-be-traded"));
    }
    let minimum = u64::try_from(definition.economy.base_price.max(0) / 2).unwrap_or(0);
    if unit_price != 0 && unit_price < minimum {
        return Err(VendingError("price-below-source-minimum"));
    }
    item.sale_price = unit_price;
    Ok(item.name.clone())
}

pub fn listings(
    seller: &PlayerState,
    catalogue: &ItemCatalogue,
    today: i32,
) -> VendingResult<Vec<VendingListing>> {
    if !seller.on_sale {
        return Err(VendingError("seller-not-vending"));
    }
    let mut result = Vec::new();
    for (index, item) in seller.inventory.sale.iter().enumerate() {
        let Some(item) = item else { continue };
        if item.sale_price == 0 || item.bound || item.kind == 14 || is_expired(item, today) {
            continue;
        }
        let Ok(definition) = catalogue.validate_slot(item) else {
            continue;
        };
        if !crate::quest_ring::may_change_hands(item, definition) {
            continue;
        }
        result.push(VendingListing {
            slot: index as u8,
            item: item.clone(),
            unit_price: item.sale_price,
        });
    }
    Ok(result)
}

pub fn purchase(
    buyer: &mut PlayerState,
    seller: &mut PlayerState,
    slot_index: u8,
    quantity: u16,
    expected_unit_price: u64,
    catalogue: &ItemCatalogue,
    today: i32,
) -> VendingResult<PurchaseOutcome> {
    if buyer.name == seller.name {
        return Err(VendingError("cannot-buy-own-item"));
    }
    if buyer.on_sale {
        return Err(VendingError("buyer-is-vending"));
    }
    if buyer.level < SOURCE_TRADE_LEVEL {
        return Err(VendingError("buyer-level-too-low"));
    }
    if seller.level < SOURCE_TRADE_LEVEL {
        return Err(VendingError("seller-level-too-low"));
    }
    if crate::social::is_red_v2(buyer) {
        return Err(VendingError("buyer-honor-too-high"));
    }
    if !seller.on_sale {
        return Err(VendingError("seller-not-vending"));
    }
    if buyer.map != seller.map
        || buyer.x.abs_diff(seller.x) >= SOURCE_VIEW_WIDTH
        || buyer.y.abs_diff(seller.y) >= SOURCE_VIEW_HEIGHT
    {
        return Err(VendingError("seller-out-of-range"));
    }
    if quantity == 0 {
        return Err(VendingError("quantity-too-small"));
    }

    let listing = seller
        .inventory
        .sale
        .get(usize::from(slot_index))
        .ok_or(VendingError("invalid-sale-slot"))?
        .as_ref()
        .ok_or(VendingError("listing-not-found"))?;
    if listing.sale_price == 0 {
        return Err(VendingError("item-has-no-price"));
    }
    if listing.sale_price != expected_unit_price {
        return Err(VendingError("price-changed"));
    }
    if listing.bound {
        return Err(VendingError("bound-item"));
    }
    if listing.kind == 14 {
        return Err(VendingError("task-item"));
    }
    if is_expired(listing, today) {
        return Err(VendingError("expired-item"));
    }
    let definition = catalogue
        .validate_slot(listing)
        .map_err(|_| VendingError("invalid-source-item"))?;
    if !crate::quest_ring::may_change_hands(listing, definition) {
        return Err(VendingError("item-cannot-be-traded"));
    }
    if quantity > listing.quantity {
        return Err(VendingError("quantity-too-large"));
    }
    let total_price = listing
        .sale_price
        .checked_mul(u64::from(quantity))
        .filter(|total| *total > 0 && *total <= crate::gold::max_money())
        .ok_or(VendingError("invalid-total-price"))?;
    if buyer.gold < total_price {
        return Err(VendingError("vending-insufficient-gold"));
    }

    let mut purchased = listing.clone();
    purchased.quantity = quantity;
    purchased.sale_price = 0;
    // GameMain.cpp:11122-11127 sets `m_IbFlag` on the listed item itself
    // before the sale, so the buyer's copy and any remainder carry it.
    catalogue.mark_source_cash_shop(&mut purchased);
    let item_name = purchased.name.clone();
    let purchased_item_uid = purchased.item_uid;
    let unit_price = listing.sale_price;
    let mut next_buyer = buyer.clone();
    let mut next_seller = seller.clone();
    let next_listing = next_seller.inventory.sale[usize::from(slot_index)]
        .as_mut()
        .expect("validated listing exists in cloned seller");
    catalogue.mark_source_cash_shop(next_listing);
    next_listing.quantity -= quantity;
    if next_listing.quantity == 0 {
        next_seller.inventory.sale[usize::from(slot_index)] = None;
    }
    receive_source_item_to_bag(&mut next_buyer.inventory, catalogue, purchased)
        .map_err(|error| VendingError(error.0))?;
    next_buyer.gold -= total_price;
    crate::gold::credit_gold(&mut next_seller.gold, total_price);
    *buyer = next_buyer;
    *seller = next_seller;

    Ok(PurchaseOutcome {
        item_name,
        quantity,
        unit_price,
        total_price,
        purchased_item_uid,
    })
}

/// The 摆摊费用 runs in the per-minute block of `SpcOnTimer`, keyed on
/// `m_OnlineTime % 60 == 0` (GameMain.cpp:12187, 12206-12219), not on when
/// the stall opened. Call it after the second's `online_time_secs` increment.
pub fn tick_fee(player: &mut PlayerState, today: i32) -> FeeOutcome {
    if !player.on_sale
        || player.online_time_secs.rem_euclid(i32::from(SOURCE_SALE_FEE_SECONDS)) != 0
    {
        return FeeOutcome::None;
    }
    if has_valid_license(player, today) {
        return FeeOutcome::LicenseExempt;
    }
    if player.gold >= SOURCE_SALE_FEE {
        player.gold -= SOURCE_SALE_FEE;
        FeeOutcome::Charged(SOURCE_SALE_FEE)
    } else {
        stop(player);
        FeeOutcome::Stopped
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use xlqy3_shared::models::ItemSlot;

    fn catalogue() -> ItemCatalogue {
        ItemCatalogue::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data"))
            .expect("source item catalogue")
    }

    fn player(name: &str) -> PlayerState {
        PlayerState {
            name: name.to_owned(),
            level: 20,
            map: "杭州城".to_owned(),
            x: 1_000,
            y: 1_000,
            gold: 10_000,
            ..PlayerState::default()
        }
    }

    fn listed_item(catalogue: &ItemCatalogue, quantity: u16, price: u64) -> ItemSlot {
        let mut item = catalogue.new_slot("金创药", quantity).expect("source item");
        item.sale_price = price;
        item
    }

    #[test]
    fn source_start_gates_and_license_proximity_exemption_are_authoritative() {
        let catalogue = catalogue();
        let mut seller = player("seller");
        assert_eq!(
            start(
                &mut seller,
                StartProximity {
                    near_npc: true,
                    near_player: false,
                },
                20_000,
            ),
            Err(VendingError("too-close-to-npc"))
        );
        seller.inventory.bag[0] = Some(catalogue.new_slot(SOURCE_LICENSE_NAME, 1).unwrap());
        start(
            &mut seller,
            StartProximity {
                near_npc: true,
                near_player: true,
            },
            20_000,
        )
        .unwrap();
        assert!(seller.on_sale);
        stop(&mut seller);
        seller.pk = 1;
        assert_eq!(
            start(&mut seller, StartProximity::default(), 20_000),
            Err(VendingError("pk-mode"))
        );
        seller.pk = 0;
        seller.honor_v2 = 1;
        assert_eq!(
            start(&mut seller, StartProximity::default(), 20_000),
            Err(VendingError("red-name"))
        );
    }

    #[test]
    fn unlicensed_start_checks_distance_before_the_level() {
        // Arrange (SHOP-18, SaleItem.cpp:38-74)
        let mut seller = player("seller");
        seller.level = 1;
        let near_npc = StartProximity {
            near_npc: true,
            near_player: false,
        };

        // Act
        let result = start(&mut seller, near_npc, 20_000);

        // Assert
        assert_eq!(result, Err(VendingError("too-close-to-npc")));
    }

    #[test]
    fn mounted_start_uses_the_vending_mount_reason() {
        // Arrange (SHOP-18, SaleItem.cpp:93-98)
        let catalogue = catalogue();
        let mut seller = player("seller");
        seller.inventory.equip[8] = Some(catalogue.new_slot("金创药", 1).unwrap());
        seller.mount_active = true;
        seller.mount_id = 1;
        assert!(seller.is_mounted());

        // Act
        let result = start(&mut seller, StartProximity::default(), 20_000);

        // Assert
        assert_eq!(result, Err(VendingError("vending-mounted")));
    }

    #[test]
    fn source_start_enters_the_authoritative_sit_state() {
        // Arrange
        let mut seller = player("seller");
        seller.entity_state = EntityState::Stand;

        // Act
        start(&mut seller, StartProximity::default(), 20_000).unwrap();

        // Assert
        assert!(seller.on_sale);
        assert!(!seller.move_running);
        assert_eq!(seller.entity_state, EntityState::Sit);
    }

    #[test]
    fn source_stop_restores_stand_from_the_vending_sit_state() {
        // Arrange
        let mut seller = player("seller");
        seller.on_sale = true;
        seller.entity_state = EntityState::Sit;

        // Act
        stop(&mut seller);

        // Assert
        assert!(!seller.on_sale);
        assert_eq!(seller.entity_state, EntityState::Stand);
        assert_eq!(seller.sale_fee_elapsed_secs, 0);
    }

    #[test]
    fn source_words_keep_the_newest_twenty_rows_in_order() {
        // Arrange
        let mut seller = player("seller");

        // Act
        for index in 0..=SOURCE_WORD_LIMIT {
            post_word(
                &mut seller,
                &format!("author-{index}"),
                &format!("word-{index}"),
            )
            .unwrap();
        }

        // Assert
        assert_eq!(seller.sale_words.len(), SOURCE_WORD_LIMIT);
        assert_eq!(seller.sale_words.first().unwrap().word, "word-1");
        assert_eq!(seller.sale_words.last().unwrap().word, "word-20");
    }

    #[test]
    fn source_word_limit_counts_gbk_bytes() {
        // Arrange
        let mut seller = player("seller");

        // Act
        let fourteen = post_word(&mut seller, "a", &"字".repeat(14));
        let fifteen = post_word(&mut seller, "b", &"字".repeat(15));
        let ascii = post_word(&mut seller, "c", &"x".repeat(28));

        // Assert
        assert!(fourteen.is_ok());
        assert_eq!(fifteen, Err(VendingError("vending-word-too-long")));
        assert!(ascii.is_ok());
    }

    #[test]
    fn source_word_validation_and_delete_are_indexed() {
        // Arrange
        let mut seller = player("seller");
        post_word(&mut seller, "first", "甲").unwrap();
        post_word(&mut seller, "second", "乙").unwrap();

        // Act
        delete_word(&mut seller, 0).unwrap();

        // Assert
        assert_eq!(
            seller.sale_words,
            vec![VendingWord {
                author: "second".into(),
                word: "乙".into(),
            }]
        );
        assert_eq!(
            post_word(
                &mut seller,
                "third",
                &"字".repeat(SOURCE_WORD_MAX_BYTES / 2 + 1),
            ),
            Err(VendingError("vending-word-too-long"))
        );
        assert_eq!(
            delete_word(&mut seller, 99),
            Err(VendingError("vending-word-not-found"))
        );
    }

    #[test]
    fn source_ad_rules_reject_invalid_and_long_text() {
        let mut seller = player("seller");
        set_advertisement(&mut seller, "物美价廉2026").unwrap();
        assert_eq!(seller.sale_ad, "物美价廉2026");
        assert_eq!(
            set_advertisement(&mut seller, "bad ad"),
            Err(VendingError("invalid-advertisement"))
        );
        assert_eq!(
            set_advertisement(&mut seller, "一二三四五六七八九十甲乙丙丁戊己庚"),
            Err(VendingError("advertisement-too-long"))
        );
    }

    #[test]
    fn advertisement_is_not_filtered_for_sensitive_words() {
        // Arrange
        let mut seller = player("seller");

        // Act
        let result = set_advertisement(&mut seller, "这里禁止外挂");

        // Assert
        assert_eq!(result, Ok(()));
        assert_eq!(seller.sale_ad, "这里禁止外挂");
    }

    #[test]
    fn price_and_view_keep_only_source_tradeable_visible_listings() {
        let catalogue = catalogue();
        let mut seller = player("seller");
        seller.inventory.sale[7] = Some(listed_item(&catalogue, 3, 0));
        let name = set_price(&mut seller, 7, 25, &catalogue).unwrap();
        assert_eq!(name, "金创药");
        seller.on_sale = true;
        let visible = listings(&seller, &catalogue, 20_000).unwrap();
        assert_eq!(visible.len(), 1);
        assert_eq!((visible[0].slot, visible[0].unit_price), (7, 25));
        seller.inventory.sale[7].as_mut().unwrap().expires_at_day = 19_999;
        assert!(listings(&seller, &catalogue, 20_000).unwrap().is_empty());
    }

    #[test]
    fn purchase_is_exact_price_partial_stack_and_conserves_gold() {
        // Arrange
        let catalogue = catalogue();
        let mut buyer = player("buyer");
        let mut seller = player("seller");
        seller.on_sale = true;
        seller.gold = 100;
        seller.inventory.sale[4] = Some(listed_item(&catalogue, 5, 40));
        let before = buyer.gold + seller.gold;

        // Act
        let outcome = purchase(&mut buyer, &mut seller, 4, 2, 40, &catalogue, 20_000).unwrap();

        // Assert
        assert_eq!(outcome.total_price, 80);
        assert_eq!(seller.inventory.sale[4].as_ref().unwrap().quantity, 3);
        assert_eq!(seller.inventory.sale[4].as_ref().unwrap().sale_price, 40);
        let purchased = buyer.inventory.bag.iter().flatten().next().unwrap();
        assert_eq!(purchased.name, "金创药");
        assert_eq!(purchased.quantity, 2);
        assert_eq!(purchased.sale_price, 0);
        assert!(buyer.inventory.cursor.is_none());
        assert_eq!(buyer.gold + seller.gold, before);
        assert_eq!(buyer.inventory.source_item_receipts.len(), 1);
        assert_eq!(buyer.inventory.source_item_receipts[0].name, "金创药");
        assert_eq!(buyer.inventory.source_item_receipts[0].quantity, 2);
        assert!(seller.inventory.source_item_receipts.is_empty());
    }

    #[test]
    fn stall_purchase_marks_cash_shop_listed_items() {
        // Arrange
        let catalogue = catalogue();
        catalogue
            .register_cash_shop_names(std::collections::HashSet::from(["金创药".to_string()]))
            .unwrap();
        let mut buyer = player("buyer");
        let mut seller = player("seller");
        seller.on_sale = true;
        seller.inventory.sale[4] = Some(listed_item(&catalogue, 5, 40));

        // Act
        purchase(&mut buyer, &mut seller, 4, 2, 40, &catalogue, 20_000).unwrap();

        // Assert
        assert!(
            buyer
                .inventory
                .bag
                .iter()
                .flatten()
                .next()
                .unwrap()
                .cash_shop
        );
        assert!(seller.inventory.sale[4].as_ref().unwrap().cash_shop);
    }

    #[test]
    fn purchase_uses_the_bag_without_disturbing_an_existing_cursor_item() {
        // Arrange
        let catalogue = catalogue();
        let mut buyer = player("buyer");
        let cursor = catalogue.new_slot("馒头", 1).unwrap();
        buyer.inventory.cursor = Some(cursor.clone());
        let mut seller = player("seller");
        seller.on_sale = true;
        seller.inventory.sale[0] = Some(listed_item(&catalogue, 2, 50));

        // Act
        purchase(&mut buyer, &mut seller, 0, 1, 50, &catalogue, 20_000).unwrap();

        // Assert
        assert_eq!(buyer.inventory.cursor.as_ref().unwrap().name, cursor.name);
        assert_eq!(buyer.inventory.cursor.as_ref().unwrap().quantity, 1);
        assert!(buyer
            .inventory
            .bag
            .iter()
            .flatten()
            .any(|item| item.name == "金创药" && item.quantity == 1));
    }

    #[test]
    fn purchase_rejects_a_full_bag_without_mutating_either_player() {
        // Arrange
        let catalogue = catalogue();
        let mut buyer = player("buyer");
        for slot in &mut buyer.inventory.bag {
            *slot = Some(catalogue.new_slot("馒头", 10_000).unwrap());
        }
        let buyer_gold = buyer.gold;
        let mut seller = player("seller");
        seller.on_sale = true;
        seller.gold = 100;
        seller.inventory.sale[0] = Some(listed_item(&catalogue, 2, 50));
        let seller_gold = seller.gold;

        // Act
        let result = purchase(&mut buyer, &mut seller, 0, 1, 50, &catalogue, 20_000);

        // Assert
        assert_eq!(result, Err(VendingError("inventory-full")));
        assert_eq!(buyer.gold, buyer_gold);
        assert_eq!(seller.gold, seller_gold);
        assert_eq!(seller.inventory.sale[0].as_ref().unwrap().quantity, 2);
        assert!(buyer
            .inventory
            .bag
            .iter()
            .flatten()
            .all(|item| item.name == "馒头" && item.quantity == 10_000));
    }

    #[test]
    fn purchase_rejects_stale_price_range_and_overflow() {
        let catalogue = catalogue();
        let mut buyer = player("buyer");
        let mut seller = player("seller");
        seller.on_sale = true;
        seller.inventory.sale[0] = Some(listed_item(&catalogue, 2, 50));
        assert_eq!(
            purchase(&mut buyer, &mut seller, 0, 1, 49, &catalogue, 20_000),
            Err(VendingError("price-changed"))
        );
        buyer.x = 3_000;
        assert_eq!(
            purchase(&mut buyer, &mut seller, 0, 1, 50, &catalogue, 20_000),
            Err(VendingError("seller-out-of-range"))
        );
        buyer.x = seller.x;
        seller.inventory.sale[0] = Some(listed_item(&catalogue, 30, SOURCE_MAX_UNIT_PRICE));
        assert_eq!(
            purchase(
                &mut buyer,
                &mut seller,
                0,
                30,
                SOURCE_MAX_UNIT_PRICE,
                &catalogue,
                20_000,
            ),
            Err(VendingError("invalid-total-price"))
        );
    }

    #[test]
    fn minute_fee_charges_or_stops_and_valid_license_is_exempt() {
        let catalogue = catalogue();
        let mut seller = player("seller");
        seller.on_sale = true;
        seller.gold = SOURCE_SALE_FEE;
        seller.online_time_secs = 120;
        assert_eq!(tick_fee(&mut seller, 20_000), FeeOutcome::Charged(2));
        assert_eq!(seller.gold, 0);
        assert_eq!(tick_fee(&mut seller, 20_000), FeeOutcome::Stopped);
        assert!(!seller.on_sale);

        seller.on_sale = true;
        seller.inventory.bag[0] = Some(catalogue.new_slot(SOURCE_LICENSE_NAME, 1).unwrap());
        assert_eq!(tick_fee(&mut seller, 20_000), FeeOutcome::LicenseExempt);
        assert!(seller.on_sale);
    }

    #[test]
    fn stall_fee_follows_the_online_minute_not_the_stall_start() {
        // Arrange: the stall opened one second before an online-minute boundary.
        let mut seller = player("seller");
        seller.on_sale = true;
        seller.gold = SOURCE_SALE_FEE * 2;
        seller.online_time_secs = 59;
        let before_boundary = tick_fee(&mut seller, 20_000);
        seller.online_time_secs = 60;

        // Act
        let at_boundary = tick_fee(&mut seller, 20_000);

        // Assert
        assert_eq!(before_boundary, FeeOutcome::None);
        assert_eq!(at_boundary, FeeOutcome::Charged(SOURCE_SALE_FEE));
        assert_eq!(seller.gold, SOURCE_SALE_FEE);
    }
}
