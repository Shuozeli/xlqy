use super::*;
use std::path::Path;
use xlqy3_shared::models::ItemSlot;

fn catalogue() -> ItemCatalogue {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    ItemCatalogue::load(&data).expect("selected items")
}

fn source_pet(items: &ItemCatalogue) -> ItemSlot {
    let name = items
        .definitions()
        .find(|definition| definition.kind.source_id == PET_KIND)
        .expect("source pet")
        .name
        .clone();
    items.new_slot(&name, 1).expect("pet item")
}

fn scroll(items: &ItemCatalogue) -> ItemSlot {
    items
        .new_slot(AUTO_REVIVE_SCROLL, 1)
        .expect("auto-revive scroll")
}

/// An equipped pet that has just been killed (life 0) at `faith`.
fn killed_pet_owner(items: &ItemCatalogue, faith: i32) -> PlayerState {
    let mut player = PlayerState::default();
    let mut pet = source_pet(items);
    pet.pet_faith = faith;
    pet.pet_life = 0;
    player.inventory.equip[9] = Some(pet);
    player
}

fn full_life(items: &ItemCatalogue, pet: &ItemSlot) -> i32 {
    let definition = items.definition(&pet.name).unwrap();
    crate::crafting::source_pet_life_max(pet, definition, items.pet_mount_rules())
}

#[test]
fn pet_death_costs_one_faith_and_stays_dead_without_a_carried_scroll() {
    // Arrange
    let items = catalogue();
    let mut player = killed_pet_owner(&items, 60);

    // Act
    let outcome = apply_pet_death(&mut player, &items, 20_000);

    // Assert
    assert_eq!(
        outcome,
        PetDeathOutcome {
            faith_lost: true,
            revived: false
        }
    );
    let pet = player.inventory.equip[9].as_ref().unwrap();
    assert_eq!((pet.pet_faith, pet.pet_life), (59, 0));
}

#[test]
fn carried_auto_revive_scroll_keeps_faith_and_revives_at_full_life() {
    // Arrange
    let items = catalogue();
    let mut player = killed_pet_owner(&items, 60);
    player.inventory.bag[3] = Some(scroll(&items));

    // Act
    let outcome = apply_pet_death(&mut player, &items, 20_000);

    // Assert
    assert_eq!(
        outcome,
        PetDeathOutcome {
            faith_lost: false,
            revived: true
        }
    );
    let pet = player.inventory.equip[9].as_ref().unwrap();
    assert_eq!(pet.pet_faith, 60);
    assert!(pet.pet_life > 0);
    assert_eq!(pet.pet_life, full_life(&items, pet));
}

#[test]
fn auto_revive_scroll_is_not_consumed() {
    // Arrange
    let items = catalogue();
    let mut player = killed_pet_owner(&items, 60);
    player.inventory.bag[3] = Some(scroll(&items));

    // Act
    apply_pet_death(&mut player, &items, 20_000);

    // Assert
    let carried = player.inventory.bag[3].as_ref().unwrap();
    assert_eq!(
        (carried.name.as_str(), carried.quantity),
        (AUTO_REVIVE_SCROLL, 1)
    );
}

#[test]
fn an_expired_auto_revive_scroll_gives_the_ordinary_death() {
    // Arrange
    let items = catalogue();
    let mut player = killed_pet_owner(&items, 60);
    let mut expired = scroll(&items);
    expired.expires_at_day = 19_999;
    player.inventory.bag[3] = Some(expired);

    // Act
    let outcome = apply_pet_death(&mut player, &items, 20_000);

    // Assert
    assert!(outcome.faith_lost && !outcome.revived);
    let pet = player.inventory.equip[9].as_ref().unwrap();
    assert_eq!((pet.pet_faith, pet.pet_life), (59, 0));
}

#[test]
fn an_auto_revive_scroll_in_the_warehouse_does_not_protect() {
    // Arrange: only the backpack counts (`FindCarryItem`).
    let items = catalogue();
    let mut player = killed_pet_owner(&items, 60);
    player.inventory.store[0] = Some(scroll(&items));

    // Act
    let outcome = apply_pet_death(&mut player, &items, 20_000);

    // Assert
    assert!(!outcome.revived);
    assert_eq!(player.inventory.equip[9].as_ref().unwrap().pet_life, 0);
}

#[test]
fn death_faith_loss_clamps_at_zero() {
    // Arrange
    let items = catalogue();
    let mut player = killed_pet_owner(&items, 0);

    // Act
    let outcome = apply_pet_death(&mut player, &items, 20_000);

    // Assert
    assert_eq!(outcome, PetDeathOutcome::default());
    assert_eq!(player.inventory.equip[9].as_ref().unwrap().pet_faith, 0);
}

#[test]
fn the_auto_revive_scroll_reuses_the_retired_scroll_art_and_rules() {
    // Arrange
    let items = catalogue();

    // Act
    let new = items.definition(AUTO_REVIVE_SCROLL).expect("new scroll");
    let old = items.definition(LEGACY_FAITH_SCROLL).expect("retired scroll");

    // Assert
    assert_eq!(new.visual_asset_id, old.visual_asset_id);
    assert_eq!(new.kind, old.kind);
    assert_eq!(new.behavior.stack, old.behavior.stack);
    assert_eq!(new.economy.base_price, old.economy.base_price);
    assert!(new.description.contains("复活"));
}

/// Every place a character keeps items, each holding the retired scroll.
fn legacy_scroll_everywhere() -> PlayerState {
    let legacy = |id: u64, quantity: u16, expires_at_day: i32| ItemSlot {
        source_instance_id: id,
        name: LEGACY_FAITH_SCROLL.into(),
        quantity,
        expires_at_day,
        ..ItemSlot::default()
    };
    let mut player = PlayerState::default();
    player.inventory.equip[0] = Some(legacy(1, 1, 20_030));
    player.inventory.bag[2] = Some(legacy(2, 3, 0));
    player.inventory.quick[0] = Some(legacy(3, 1, 20_010));
    player.inventory.craft[0] = Some(legacy(4, 2, 0));
    player.inventory.sale[0] = Some(legacy(5, 4, 20_020));
    player.inventory.store[7] = Some(legacy(6, 5, 20_040));
    player.inventory.trade[0] = Some(legacy(7, 1, 0));
    player.inventory.cursor = Some(legacy(8, 2, 20_050));
    player.inventory.pending_pick_items.push(legacy(9, 1, 0));
    player.mailbox.deliver(
        xlqy3_shared::mailbox::NewMail {
            title: "奖励".into(),
            body: String::new(),
            sender: "活动大使".into(),
            source: "test".into(),
            attachments: vec![xlqy3_shared::mailbox::MailAttachment::Item {
                name: LEGACY_FAITH_SCROLL.into(),
                count: 6,
            }],
        },
        1,
    );
    player
}

fn owned_items(player: &PlayerState) -> Vec<&ItemSlot> {
    let inventory = &player.inventory;
    inventory
        .equip
        .iter()
        .chain(&inventory.bag)
        .chain(&inventory.quick)
        .chain(&inventory.craft)
        .chain(&inventory.sale)
        .chain(&inventory.store)
        .chain(&inventory.trade)
        .chain(std::iter::once(&inventory.cursor))
        .flatten()
        .chain(inventory.pending_pick_items.iter())
        .collect()
}

#[test]
fn legacy_faith_scrolls_become_auto_revive_scrolls_in_every_storage() {
    // Arrange
    let mut player = legacy_scroll_everywhere();
    let before: Vec<(u64, u16, i32)> = owned_items(&player)
        .iter()
        .map(|item| (item.source_instance_id, item.quantity, item.expires_at_day))
        .collect();

    // Act
    let changed = migrate_legacy_faith_scrolls(&mut player);

    // Assert
    assert!(changed);
    let after = owned_items(&player);
    assert_eq!(after.len(), 9);
    assert!(after.iter().all(|item| item.name == AUTO_REVIVE_SCROLL));
    let kept: Vec<(u64, u16, i32)> = after
        .iter()
        .map(|item| (item.source_instance_id, item.quantity, item.expires_at_day))
        .collect();
    assert_eq!(kept, before);
    assert_eq!(
        player.mailbox.mails[0].attachments,
        vec![xlqy3_shared::mailbox::MailAttachment::Item {
            name: AUTO_REVIVE_SCROLL.into(),
            count: 6
        }]
    );
}

#[test]
fn legacy_faith_scroll_migration_is_idempotent() {
    // Arrange
    let mut player = legacy_scroll_everywhere();
    migrate_legacy_faith_scrolls(&mut player);

    // Act
    let changed = migrate_legacy_faith_scrolls(&mut player);

    // Assert
    assert!(!changed);
}

#[test]
fn merchant_relive_revives_every_affordable_dead_carried_pet() {
    // Arrange: level 3, quality 2, class 1 -> 3 * (1 + 2 + 5) = 24 gold;
    // the second, pricier pet is skipped without stopping the walk.
    let items = catalogue();
    let mut cheap = source_pet(&items);
    (cheap.pet_level, cheap.quality, cheap.item_class, cheap.pet_life) = (3, 2, 1, 0);
    let mut dear = cheap.clone();
    dear.pet_level = 100;
    let mut live = cheap.clone();
    live.pet_life = 5;
    let mut player = PlayerState {
        gold: 30,
        ..PlayerState::default()
    };
    player.inventory.bag[0] = Some(dear);
    player.inventory.bag[1] = Some(cheap);
    player.inventory.bag[2] = Some(live);

    // Act
    let outcome = relive_carried_pets(&mut player, Some(&items)).expect("relive");

    // Assert
    assert_eq!(outcome.gold_spent, 24);
    assert_eq!(outcome.messages, vec!["宠物已经复活"]);
    assert_eq!(player.gold, 6);
    assert_eq!(player.inventory.bag[0].as_ref().unwrap().pet_life, 0);
    let revived = player.inventory.bag[1].as_ref().unwrap();
    let definition = items.definition(&revived.name).unwrap();
    assert_eq!(
        revived.pet_life,
        crate::crafting::source_pet_life_max(
            revived,
            definition,
            Some(crate::pet_mount::test_rules_shared())
        )
    );
    assert_eq!(player.inventory.bag[2].as_ref().unwrap().pet_life, 5);
}

#[test]
fn merchant_tame_raises_each_carried_pet_once_and_stops_when_gold_runs_out() {
    // Arrange: faith 50 costs 100, faith 60 costs 1000.
    let items = catalogue();
    let mut low = source_pet(&items);
    low.pet_faith = 50;
    let mut high = low.clone();
    high.pet_faith = 60;
    let mut done = low.clone();
    done.pet_faith = 100;
    let mut player = PlayerState {
        gold: 150,
        ..PlayerState::default()
    };
    player.inventory.bag[0] = Some(done);
    player.inventory.bag[1] = Some(low);
    player.inventory.bag[2] = Some(high);

    // Act
    let outcome = tame_carried_pets(&mut player);

    // Assert
    assert_eq!(outcome.gold_spent, 100);
    assert_eq!(outcome.messages, vec!["金钱不足"]);
    assert_eq!(player.gold, 50);
    let faith: Vec<_> = (0..3)
        .map(|index| player.inventory.bag[index].as_ref().unwrap().pet_faith)
        .collect();
    assert_eq!(faith, vec![100, 51, 60]);
}

#[test]
fn pet_equip_requirement_follows_pet_level_and_faith_not_stars() {
    // Arrange: the requirement is the pet's own level discounted by faith
    // above 150; stars add nothing (XLQY2 rule, owner 2026-12-07; the
    // original SpcCanEquipItem added two levels per star).
    let items = catalogue();
    let mut pet = source_pet(&items);
    (pet.pet_level, pet.pet_faith, pet.enchant, pet.pet_life) = (40, 50, 0, 1);
    let player = PlayerState {
        level: 39,
        ..PlayerState::default()
    };

    // Act
    let too_strong = crate::equipment::validate_equippable(&player, &items, &pet, 9, 20_000);
    pet.pet_faith = 151;
    let discounted = crate::equipment::validate_equippable(&player, &items, &pet, 9, 20_000);
    pet.enchant = 1;
    let starred = crate::equipment::validate_equippable(&player, &items, &pet, 9, 20_000);

    // Assert
    assert_eq!(
        too_strong,
        Err(crate::equipment::EquipmentError("level-requirement"))
    );
    assert_eq!(discounted, Ok(()));
    assert_eq!(starred, Ok(()));
}

#[test]
fn pet_item_level_never_drops_below_one() {
    // Arrange
    let pet = ItemSlot {
        pet_level: 5,
        pet_faith: 220,
        ..ItemSlot::default()
    };

    // Act
    let level = crate::pets::source_item_level(&pet);

    // Assert
    assert_eq!(level, 1);
}

#[test]
fn the_scroll_page_sells_the_auto_revive_scroll_at_the_retired_price() {
    // Arrange
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let items = catalogue();

    // Act
    let shops = crate::shop::ShopCatalogue::load(&data, &items).expect("shops");

    // Assert
    let page = shops
        .shop("cash/藏珍阁/卷轴")
        .expect("卷轴 page");
    let entry = page
        .entries
        .iter()
        .find(|entry| entry.item_name == AUTO_REVIVE_SCROLL)
        .expect("scroll page sells the auto-revive scroll");
    assert_eq!(entry.unit_price, 2_000);
    assert!(entry.available);
    assert!(items.is_source_cash_shop_item(AUTO_REVIVE_SCROLL));
    assert!(page.entries.iter().all(|entry| entry.item_name != LEGACY_FAITH_SCROLL));
}
