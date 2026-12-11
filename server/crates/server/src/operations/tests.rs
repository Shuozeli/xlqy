//! Ledger revocation and GM grant parsing.

use xlqy3_shared::models::{ItemSlot, PlayerState};

use super::*;

const DAY: i32 = 20_776;

fn entry(source: &str) -> RewardLedgerEntry {
    RewardLedgerEntry {
        id: 42,
        at_unix_ms: 1,
        account: "acct".into(),
        character: "角色".into(),
        source: source.into(),
        day: DAY,
        gold: 0,
        numen: 0,
        item_gold: 0,
        items: Vec::new(),
    }
}

fn stack(name: &str, quantity: u16) -> Option<ItemSlot> {
    Some(ItemSlot {
        name: name.into(),
        quantity,
        ..ItemSlot::default()
    })
}

#[test]
fn revoke_takes_back_currency_and_items_and_records_a_reversal() {
    // Arrange
    let mut player = PlayerState::default();
    player.wallet.gold = 50_000;
    player.progress.numen = 300;
    player.wallet.item_gold = 40;
    player.inventory.bag[0] = stack("强化宝石", 2);
    player.inventory.bag[3] = stack("强化宝石", 1);
    let mut row = entry("activity_chest:80");
    row.gold = 20_000;
    row.numen = 100;
    row.item_gold = 20;
    row.items = vec![("强化宝石".into(), 3)];

    // Act
    let revoked = revoke(&mut player, &row, DAY);

    // Assert
    assert_eq!(
        (
            player.wallet.gold,
            player.progress.numen,
            player.wallet.item_gold
        ),
        (30_000, 200, 20)
    );
    assert!(player
        .inventory
        .bag
        .iter()
        .flatten()
        .all(|item| item.name != "强化宝石"));
    assert!(revoked.shortfall.is_empty());
    assert_eq!(revoked.reversal.source, "revoke:42");
    assert_eq!(
        (
            revoked.reversal.gold,
            revoked.reversal.numen,
            revoked.reversal.item_gold
        ),
        (-20_000, -100, -20)
    );
    assert_eq!(player.welfare.pending_grants, [revoked.reversal.clone()]);
}

#[test]
fn revoke_takes_what_is_left_and_reports_the_shortfall() {
    // Arrange
    let mut player = PlayerState::default();
    player.progress.numen = 30;
    player.inventory.bag[0] = stack("洗练石", 1);
    let mut row = entry("weekly_activity:week=1 points=300");
    row.numen = 100;
    row.items = vec![("洗练石".into(), 3)];

    // Act
    let revoked = revoke(&mut player, &row, DAY);

    // Assert
    assert_eq!(player.progress.numen, 0);
    assert_eq!(revoked.reversal.items, [("洗练石".to_owned(), 1)]);
    assert_eq!(revoked.shortfall, ["元神×70", "洗练石×2"]);
    assert!(revoked.describe().contains("未收回"));
}

#[test]
fn revoking_a_title_row_removes_the_title() {
    // Arrange
    let mut player = PlayerState::default();
    player.tower.titles = vec!["斩鬼英雄".into(), "通天塔·十层".into()];
    let row = entry("achievement.title:斩鬼英雄");

    // Act
    let revoked = revoke(&mut player, &row, DAY);

    // Assert
    assert_eq!(player.tower.titles, ["通天塔·十层"]);
    assert_eq!(revoked.title_removed.as_deref(), Some("斩鬼英雄"));
}

#[test]
fn spend_and_reversal_rows_are_not_revocable() {
    // Arrange
    let mut spend = entry("forge_artifact:神器");
    spend.gold = -100;
    let reversal = entry("revoke:7");
    let empty = entry("refine_keep:武器");

    // Act
    let results = [revocable(&spend), revocable(&reversal), revocable(&empty)];

    // Assert
    assert!(results.iter().all(Result::is_err));
    let mut grant = entry("sign_in");
    grant.gold = 10_000;
    assert!(revocable(&grant).is_ok());
}

#[test]
fn grant_arguments_parse_into_reward_entries() {
    // Arrange
    let cases: [&[&str]; 4] = [
        &["元神", "100"],
        &["铜钱", "5000"],
        &["物品", "强化宝石", "2"],
        &["元宝", "0"],
    ];

    // Act
    let parsed: Vec<_> = cases.iter().map(|args| parse_grant(args)).collect();

    // Assert
    assert_eq!(parsed[0], Ok(RewardEntry::Numen { amount: 100 }));
    assert_eq!(parsed[1], Ok(RewardEntry::Gold { amount: 5_000 }));
    assert_eq!(
        parsed[2],
        Ok(RewardEntry::Item {
            name: "强化宝石".into(),
            count: 2
        })
    );
    assert!(parsed[3].is_err());
}
