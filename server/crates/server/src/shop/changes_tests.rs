//! `data/items/shop_changes.json`: the live declaration holds, and a wrong
//! one stops the server. What the shelves sell in the end is recorded by
//! `effective_shelves_tests`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use rand::{rngs::StdRng, SeedableRng};
use xlqy3_shared::models::{ItemSlot, PlayerState, ShopKind};

use super::changes::{ShopChanges, PATH};
use crate::{
    items::ItemCatalogue,
    shop::{ShopCatalogue, ShopError},
    task_ir::TaskIrCatalogue,
};

const TODAY: i32 = 20_000;
const TALISMANS: &str = "normal/杭州城/符纸";

fn data_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

fn items() -> ItemCatalogue {
    ItemCatalogue::load(&data_root()).expect("items")
}

fn live() -> ShopChanges {
    ShopChanges::load(&data_root()).expect("live shop changes")
}

/// The live declaration with `from` (found exactly once) replaced by `to`.
fn edited(from: &str, to: &str) -> String {
    let raw = std::fs::read_to_string(data_root().join(PATH)).expect("read shop changes");
    assert_eq!(raw.matches(from).count(), 1, "{from}");
    raw.replace(from, to)
}

/// The live declaration with one more added good.
fn with_added(shop: &str, item: &str, price: i32, currency: &str) -> String {
    edited(
        "\"added\": [",
        &format!(
            r#""added": [{{"shop":"{shop}","item":"{item}","price":{price},"currency":"{currency}","reason":"t"}},"#
        ),
    )
}

fn with_price(item: &str, currency: &str, original: i32, price: i32) -> String {
    edited(
        "\"prices\": []",
        &format!(
            r#""prices": [{{"item":"{item}","currency":"{currency}","original":{original},"price":{price},"reason":"t"}}]"#
        ),
    )
}

fn load(raw: &str, items: &ItemCatalogue) -> anyhow::Result<ShopCatalogue> {
    ShopCatalogue::load_with(&data_root(), items, &ShopChanges::parse(raw.as_bytes())?)
}

/// Why the server would refuse to start with this declaration.
fn refusal(raw: &str) -> String {
    match load(raw, &items()) {
        Ok(_) => panic!("the declaration was accepted"),
        Err(error) => format!("{error:#}"),
    }
}

fn buy(
    shops: &ShopCatalogue,
    items: &ItemCatalogue,
    shop: &str,
    item: &str,
) -> (Result<u64, ShopError>, PlayerState) {
    let mut player = PlayerState {
        gold: 1_000_000,
        item_gold: 1_000_000,
        ..PlayerState::default()
    };
    let mut rng = StdRng::seed_from_u64(7);
    let shop = shops.shop(shop).expect("shop");
    let sale = shops
        .buy(&mut player, shop, item, 1, items, TODAY, &mut rng)
        .map(|sale| sale.total_price);
    (sale, player)
}

fn delivered(player: &PlayerState) -> &ItemSlot {
    player
        .inventory
        .bag
        .iter()
        .flatten()
        .next()
        .expect("delivered item")
}

#[test]
fn a_never_sell_item_added_to_any_kind_of_shop_stops_the_server() {
    for (shop, currency) in [(TALISMANS, "仙币"), ("cash/藏珍阁/其他", "元宝")] {
        // Arrange: how 强化宝石 came on sale for 160 仙币 in 2026-11.
        let raw = with_added(shop, "强化宝石", 160, currency);

        // Act
        let reason = refusal(&raw);

        // Assert
        assert!(
            reason.contains("强化宝石 is on the never_sell list") && reason.contains(shop),
            "{reason}"
        );
    }
}

#[test]
fn an_original_good_put_on_the_never_sell_list_stops_the_server() {
    // Arrange
    let raw = edited(
        "\"洗练石\", \"灵泉露\"",
        "\"洗练石\", \"修理符\", \"灵泉露\"",
    );

    // Act
    let reason = refusal(&raw);

    // Assert
    assert!(
        reason.contains("修理符 is on the never_sell list") && reason.contains("符纸"),
        "{reason}"
    );
}

#[test]
fn a_never_sell_item_that_is_no_longer_removed_stops_the_server() {
    // Arrange: 声望丹 would return to the original 丹药 page.
    let item =
        "\"声望丹\", \"元神丹\", \"大元神丹\", \"四飞促销礼包\", \"庆公测礼包\", \"六一大礼包\"";
    let raw = std::fs::read_to_string(data_root().join(PATH)).expect("read shop changes");
    let last = raw.rfind(item).expect("removed group");
    let raw = format!(
        "{}{}",
        &raw[..last],
        raw[last..].replacen("\"声望丹\", ", "", 1)
    );

    // Act
    let reason = refusal(&raw);

    // Assert
    assert!(
        reason.contains("声望丹 is on the never_sell list") && reason.contains("丹药"),
        "{reason}"
    );
}

#[test]
fn a_declaration_that_does_not_fit_stops_the_server() {
    for (case, raw, expected) in [
        (
            "unknown field",
            edited("\"prices\": []", "\"prices\": [], \"discounts\": []"),
            "unknown field",
        ),
        (
            "unknown version",
            edited("\"schema_version\": 1", "\"schema_version\": 2"),
            "unsupported",
        ),
        (
            "unknown never-sell item",
            edited("\"洗练石\", \"灵泉露\"", "\"没有这件\", \"灵泉露\""),
            "unknown item 没有这件",
        ),
        (
            "unknown item",
            with_added(TALISMANS, "没有这件", 10, "仙币"),
            "unknown item 没有这件",
        ),
        (
            "unknown shop",
            with_added("normal/没有/符纸", "馒头", 10, "仙币"),
            "unknown shop",
        ),
        (
            "wrong currency",
            with_added(TALISMANS, "馒头", 8, "元宝"),
            "the currency declared",
        ),
        (
            "already sold",
            with_added(TALISMANS, "修理符", 10, "仙币"),
            "already sells",
        ),
        (
            "cash good for 仙币",
            with_added(TALISMANS, "冥心丹", 10, "仙币"),
            "is a cash good",
        ),
        (
            "no price",
            with_added(TALISMANS, "馒头", 0, "仙币"),
            "price above 0",
        ),
        (
            "two prices",
            with_added("cash/藏珍阁/其他", "冥心丹", 11, "元宝"),
            "would cost",
        ),
        (
            "stale original price",
            with_price("修理符", "仙币", 11, 20),
            "not the declared original",
        ),
        (
            "price of nothing",
            with_price("强化宝石", "仙币", 160, 200),
            "on no shelf",
        ),
        (
            "below the buy-back price",
            with_price("比翼双飞符", "仙币", 200, 99),
            "cheaper than",
        ),
        (
            "removed but not sold",
            edited("\"极品卷轴\", \"七宝卷轴\"", "\"馒头\", \"七宝卷轴\""),
            "does not sell 馒头",
        ),
        (
            "removed from one of its two pages",
            edited("\"极品卷轴\", \"七宝卷轴\"", "\"雪刃虎卷轴\", \"七宝卷轴\""),
            "still sells it",
        ),
        (
            "empty reason",
            with_price("修理符", "仙币", 10, 20).replace("\"reason\":\"t\"", "\"reason\":\" \""),
            "needs a reason",
        ),
    ] {
        // Act
        let reason = refusal(&raw);

        // Assert
        assert!(reason.contains(expected), "{case}: {reason}");
    }
}

#[test]
fn a_changed_price_is_shown_and_charged_in_every_shop() {
    for (item, currency, original, price, pages) in [
        ("修理符", "仙币", 10, 25, [TALISMANS, "normal/江陵府/符纸"]),
        (
            "易名丹",
            "元宝",
            5000,
            3000,
            ["cash/藏珍阁/丹药", "cash/藏珍阁/最新"],
        ),
    ] {
        // Arrange
        let items = items();
        let shops = load(&with_price(item, currency, original, price), &items).expect("shops");

        for page in pages {
            // Act
            let (charged, _) = buy(&shops, &items, page, item);

            // Assert
            let shown = shops
                .list(shops.shop(page).unwrap(), &items, TODAY)
                .into_iter()
                .find(|row| row.item_name == item)
                .expect("row");
            assert_eq!(
                (shown.unit_price, charged),
                (price as u64, Ok(price as u64))
            );
        }
    }
}

#[test]
fn an_added_gold_good_takes_the_next_cell_and_sells_at_its_declared_price() {
    // Arrange
    let items = items();
    let raw = with_added(TALISMANS, "破碎升级宝石", 500, "仙币");

    // Act
    let shops = load(&raw, &items).expect("shops");
    let (charged, player) = buy(&shops, &items, TALISMANS, "破碎升级宝石");

    // Assert: 逆回城符 is the last original row, at (118, 77).
    let row = shops.shop(TALISMANS).unwrap().entries.last().unwrap();
    assert_eq!(
        (row.item_name.as_str(), row.hud_x, row.hud_y),
        ("破碎升级宝石", 155, 77)
    );
    assert_eq!(charged, Ok(500));
    assert_eq!(player.gold, 1_000_000 - 500);
    assert!(!delivered(&player).bound);
}

#[test]
fn an_added_cash_good_unknown_to_the_original_price_list_is_plain_and_bound() {
    // Arrange: as 经验丹 was from 2026-11-29 to 2026-12-14.
    let items = items();
    let page = "cash/藏珍阁/丹药";

    // Act
    let shops = load(&with_added(page, "止血草", 30, "元宝"), &items);
    let sold_for_gold = shops.map(|_| ()).expect_err("杂货 sells it for 仙币");
    let shops = load(&with_added(page, "破碎升级宝石", 30, "元宝"), &items).expect("shops");
    let (charged, player) = buy(&shops, &items, page, "破碎升级宝石");

    // Assert: not on ShopItem.txt, so one earned in play is not marked 商城.
    assert!(format!("{sold_for_gold:#}").contains("cannot be a cash good"));
    let item = delivered(&player);
    assert_eq!(charged, Ok(30));
    assert!(item.bound && item.cash_shop && item.expires_at_day == 0);
    assert!(!items.is_source_cash_shop_item("破碎升级宝石"));
}

#[test]
fn without_the_bound_rule_the_original_flag_decides() {
    // Arrange: every ShopItem.txt row says 认主=0.
    let items = items();
    let raw = edited("\"value\": true", "\"value\": false");

    // Act
    let shops = load(&raw, &items).expect("shops");
    let (_, player) = buy(&shops, &items, "cash/藏珍阁/坐骑", "灵风");

    // Assert
    assert!(!delivered(&player).bound);
}

#[test]
fn an_old_client_cannot_buy_what_the_shops_no_longer_sell() {
    let items = items();
    let shops = ShopCatalogue::load(&data_root(), &items).expect("shops");
    for (shop, item) in [
        (TALISMANS, "强化宝石"),
        ("normal/江陵府/符纸", "强化宝石"),
        ("cash/藏珍阁/丹药", "声望丹"),
        ("cash/藏珍阁/卷轴", "增强电攻卷轴"),
    ] {
        // Act
        let (sale, player) = buy(&shops, &items, shop, item);

        // Assert
        assert_eq!(sale, Err(ShopError("item-not-in-shop")), "{shop} {item}");
        assert_eq!((player.gold, player.item_gold), (1_000_000, 1_000_000));
        assert!(player.inventory.bag.iter().flatten().next().is_none());
    }
    assert!(shops.shop("cash/藏珍阁/钥匙").is_none());
}

#[test]
fn removed_goods_keep_their_definition_and_their_cash_mark() {
    // Arrange
    let items = items();
    let _shops = ShopCatalogue::load(&data_root(), &items).expect("shops");

    // Act
    let changed: Vec<_> = live()
        .removed_goods()
        .into_iter()
        .map(str::to_string)
        .filter(|name| items.definition(name).is_none() || !items.is_source_cash_shop_item(name))
        .collect();

    // Assert: owned ones stay usable, and traded ones stay marked 商城.
    assert!(changed.is_empty(), "{changed:?}");
}

#[test]
fn cash_pages_have_no_gaps_or_overlaps() {
    // Arrange
    let items = items();
    let shops = ShopCatalogue::load(&data_root(), &items).expect("shops");

    for shop in shops
        .shops
        .iter()
        .filter(|shop| shop.kind == ShopKind::Cash)
    {
        // Act
        let cells: Vec<_> = shop
            .entries
            .iter()
            .map(|entry| (entry.hud_x, entry.hud_y))
            .collect();

        // Assert
        let grid: Vec<_> = (0..cells.len() as i32)
            .map(|index| (7 + index % 8 * 37, 40 + index / 8 * 37))
            .collect();
        assert_eq!(cells, grid, "{}", shop.id);
    }
}

/// Scripts of sold goods that can give a never-sell item, and why that is
/// safe today. 答题纸 answers the 元宵灯谜, which only an original script that
/// nothing runs can open (`$元宵灯谜` stays 0); opening it would sell
/// 强化宝石 and 神器碎片 for the price of the paper.
const REVIEWED_GIVERS: [&str; 1] = ["答题纸"];

#[test]
fn no_good_on_sale_gives_a_never_sell_item_when_used() {
    // Arrange
    let items = items();
    let shops = ShopCatalogue::load(&data_root(), &items).expect("shops");
    let scripts = TaskIrCatalogue::load(&data_root()).expect("task IR");
    let changes = live();
    let never: HashSet<&str> = changes.never_sold().into_iter().collect();
    let on_sale: HashSet<&str> = shops
        .shops
        .iter()
        .flat_map(|shop| &shop.entries)
        .filter(|entry| entry.available)
        .map(|entry| entry.item_name.as_str())
        .collect();

    // Act: follow the use script and every script it starts.
    let mut givers: HashMap<&str, Vec<String>> = HashMap::new();
    let mut followed = 0;
    for name in on_sale {
        let definition = items.definition(name).expect("item");
        let mut pending: Vec<String> = definition.behavior.script_file.iter().cloned().collect();
        let mut seen = HashSet::new();
        while let Some(script) = pending.pop().and_then(|id| scripts.script(&id)) {
            if !seen.insert(script.id.clone()) {
                continue;
            }
            followed += 1;
            for instruction in &script.instructions {
                let argument = instruction
                    .arguments
                    .first()
                    .and_then(|argument| argument.string())
                    .unwrap_or_default();
                if matches!(instruction.host_name.as_str(), "RunScript" | "RunTask") {
                    pending.push(argument.to_string());
                } else if instruction.host_name.starts_with("Give") && never.contains(argument) {
                    givers.entry(name).or_default().push(argument.to_string());
                }
            }
        }
    }

    // Assert
    assert!(followed > 20, "followed only {followed} scripts");
    let mut names: Vec<_> = givers.keys().copied().collect();
    names.sort_unstable();
    assert_eq!(names, REVIEWED_GIVERS, "{givers:?}");
}
