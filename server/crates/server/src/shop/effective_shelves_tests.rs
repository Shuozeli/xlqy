//! What every shelf really sells, good by good, after `shop_changes.json` is
//! applied to the original shops. A change to the shops shows up here as a
//! changed line of `effective_shelves.tsv`, so no good can come on sale (or
//! change its price) unnoticed, as 强化宝石 did until 2026-12-16.
//!
//! After an intended change:
//! `XLQY_SHELVES_BLESS=1 cargo test --release -p xlqy3-server effective_shelves`
//! rewrites the file; review its diff.

use std::fmt::Write as _;
use std::path::Path;

use rand::{rngs::StdRng, SeedableRng};
use xlqy3_shared::models::PlayerState;

use crate::{items::ItemCatalogue, shop::ShopCatalogue};

const RECORD: &str = "src/shop/effective_shelves.tsv";
const TODAY: i32 = 20_000;
const HEADER: &str = "shop\titem\titem_id\tcurrency\tprice\tcharged\tavailable\tstock\tcell\t\
quantity\tclass\tquality\twu_xing\tbound\tflags\texpires_in_days\twear_max\n";

/// Every shelf row as the client gets it, with what one purchase charges and
/// delivers.
fn effective_shelves(shops: &ShopCatalogue, items: &ItemCatalogue) -> String {
    let mut out = String::from(HEADER);
    for shop in &shops.shops {
        writeln!(
            out,
            "# {} {:?} name={} area={} global={} keepers={}",
            shop.id,
            shop.kind,
            shop.name,
            shop.area,
            shop.global_access,
            shop.bindings
                .iter()
                .map(|binding| format!("{}/{}", binding.map, binding.npc_name))
                .collect::<Vec<_>>()
                .join(",")
        )
        .unwrap();
        for row in shops.list(shop, items, TODAY) {
            let mut player = PlayerState {
                gold: 2_000_000_000,
                item_gold: 2_000_000_000,
                ..PlayerState::default()
            };
            let mut rng = StdRng::seed_from_u64(7);
            let bought = shops.buy(&mut player, shop, &row.item_name, 1, items, TODAY, &mut rng);
            let (charged, wear_max) = match &bought {
                Ok(sale) => {
                    let slot = player
                        .inventory
                        .bag
                        .iter()
                        .flatten()
                        .next()
                        .expect("delivered");
                    (sale.total_price.to_string(), slot.wear_max.to_string())
                }
                Err(refusal) => (refusal.0.to_string(), "-".into()),
            };
            writeln!(
                out,
                "{}\t{}\t{}\t{:?}\t{}\t{charged}\t{}\t{}\t{},{}\t{}\t{}\t{}\t{:?}\t{}\t{}\t{}\t{wear_max}",
                shop.id,
                row.item_name,
                row.item_id,
                row.currency,
                row.unit_price,
                row.available,
                row.stock,
                row.hud_x,
                row.hud_y,
                row.configured_quantity,
                row.item_class,
                row.quality,
                row.wu_xing,
                row.bound,
                row.appearance_flags,
                if row.expires_at_day == 0 { 0 } else { row.expires_at_day - TODAY },
            )
            .unwrap();
        }
    }
    out
}

#[test]
fn every_shelf_sells_exactly_the_recorded_goods() {
    // Arrange
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let items = ItemCatalogue::load(&data).expect("items");
    let shops = ShopCatalogue::load(&data, &items).expect("shops");
    let record = Path::new(env!("CARGO_MANIFEST_DIR")).join(RECORD);

    // Act
    let effective = effective_shelves(&shops, &items);

    // Assert
    if std::env::var("XLQY_SHELVES_BLESS").as_deref() == Ok("1") {
        std::fs::write(&record, &effective).expect("write the shelf record");
    }
    let recorded = std::fs::read_to_string(&record).expect("shelf record");
    let changed: Vec<_> = recorded
        .lines()
        .filter(|line| !effective.lines().any(|now| now == *line))
        .map(|line| format!("- {line}"))
        .chain(
            effective
                .lines()
                .filter(|line| !recorded.lines().any(|was| was == *line))
                .map(|line| format!("+ {line}")),
        )
        .collect();
    assert!(
        changed.is_empty() && recorded == effective,
        "the shelves changed; review, then bless (see the module docs):\n{}",
        changed.join("\n")
    );
}
