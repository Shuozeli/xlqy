use serde_json::json;

use super::super::rules_tests::{numbers, rules, Value};
use super::super::tables::{CATALYST_ITEM, DAILY_CAPS, DOUBLE_CHANCE_PCT};
use super::*;
use crate::i18n::{with_ui_locale, Locale};

const CYCLE: &str = "v3/economy_cycle.json";

/// A player who has what the window asks for must not be refused: 炼丹真火 was
/// missing in three recipes.
#[test]
fn the_alchemy_window_asks_for_what_the_server_takes() {
    // Arrange
    let rules = rules(CYCLE);
    let tracks =
        ["recovery", "farming", "combat_buff", "protection", "talisman_pet", "repair_kit"];

    // Act: also in another language, as the bag is searched for these names.
    let shown: Vec<Value> = with_ui_locale(Locale::En, || {
        alchemy_recipes()
            .map(|r| {
                json!([
                    r.id, tracks[usize::from(r.track)], r.tier, r.output_item, r.output_count,
                    r.ingredients, r.money_fee, r.npc_price
                ])
            })
            .collect()
    });

    // Assert
    let expected: Vec<Value> = rules["alchemy_recipes"]
        .as_array()
        .expect("a list")
        .iter()
        .map(|r| {
            let needs = r["ingredients"].as_array().expect("a list");
            let needs: Vec<_> = needs.iter().map(|n| json!([n["item"], n["count"]])).collect();
            json!([
                r["id"], r["track"], r["tier"], r["output_item"], r["output_count"], needs,
                r["money_fee"], r["npc_reference_price"]
            ])
        })
        .collect();
    assert_eq!(shown, expected);
}

#[test]
fn a_purification_shows_what_the_server_takes_and_gives() {
    // Arrange
    let rules = rules(CYCLE);
    let rules = &rules["filter_purify"];
    let families = ["mining", "gathering", "peeling", "sand"];

    // Act
    let shown: Vec<Value> = with_ui_locale(Locale::En, || {
        filter_recipes()
            .map(|r| {
                let (extra, count) = r.extra_item.unzip();
                json!([
                    r.id, families[usize::from(r.family)], r.input_item, r.input_count,
                    r.catalyst_count, r.money_fee, extra, count.unwrap_or(0), r.output_item,
                    r.output_count, r.byproduct_sand, r.byproduct_count
                ])
            })
            .collect()
    });

    // Assert
    let expected: Vec<Value> = rules["recipes"]
        .as_array()
        .expect("a list")
        .iter()
        .map(|r| {
            json!([
                r["id"], r["family"], r["input_item"], r["input_count"], r["catalyst_count"],
                r["money_fee"].as_u64().unwrap_or(0), r["extra_combat_item"],
                r["extra_combat_count"], r["output_item"], r["output_count"],
                r["byproduct_sand"], r["byproduct_count"]
            ])
        })
        .collect();
    assert_eq!(shown, expected);
    assert_eq!(rules["catalyst_item"], CATALYST_ITEM);
    assert_eq!(rules["crit_double_chance"], DOUBLE_CHANCE_PCT as f64 / 100.0);
}

#[test]
fn a_repair_and_the_daily_caps_are_the_servers() {
    // Arrange
    let costs = &rules("v3/economy.json")["repair_costs_full_durability"];
    let caps = &rules(CYCLE)["daily_core_caps"];

    // Act
    let shown = repair_tiers().map(|tier| (tier.tier, tier.full_cost));

    // Assert
    let classes = ["mortal", "spirit", "treasure", "immortal", "divine"];
    let expected: Vec<_> = (0u8..)
        .zip(classes)
        .map(|(tier, class)| (tier, costs[class].as_u64().expect("a cost")))
        .collect();
    assert_eq!(shown.to_vec(), expected);
    let expected = [
        &caps["enhance_gem_field_cap"],
        &caps["beast_token_daily_cap"],
        &caps["enhance_talisman_field_cap"],
        &caps["mount_talisman_field_cap"],
    ];
    assert_eq!(expected.map(|cap| cap.as_u64().expect("a cap")), DAILY_CAPS);
}

#[test]
fn every_recipe_of_the_rules_is_named_and_explained() {
    // Act
    let unnamed: Vec<_> = filter_recipes().filter(|r| r.label.is_empty()).map(|r| r.id).collect();
    let unexplained: Vec<_> =
        alchemy_recipes().filter(|r| r.effect.is_empty()).map(|r| r.id).collect();

    // Assert
    assert!(unnamed.is_empty(), "no name for {unnamed:?}");
    assert!(unexplained.is_empty(), "no text for {unexplained:?}");
}

/// The windows promised more speed, experience or money for medicines which
/// only heal.
#[test]
fn a_medicine_says_how_much_it_heals_on_the_server() {
    // Arrange
    let potions = rules("items/potion_scaling.json");
    let potions = potions["items"].as_array().expect("a list");

    // Act
    let shown = with_ui_locale(Locale::ZhCn, || alchemy_recipes().collect::<Vec<_>>());

    // Assert
    let mut medicines = 0;
    for recipe in shown {
        let Some(potion) = potions.iter().find(|p| p["item_name"] == recipe.output_item) else {
            assert!(!recipe.effect.contains("最大气血"), "{} heals nothing", recipe.output_item);
            continue;
        };
        medicines += 1;
        let number = |key: &str| potion[key].as_f64().expect("a number");
        let expected = [number("duration_seconds"), number("pct_bp") / 100.0, number("flat")];
        assert_eq!(numbers(&recipe.effect), expected, "{}", recipe.effect);
        assert_eq!(potion["resource"], "life");
    }
    assert_eq!(medicines, 13);
}

/// 「1小时」 of the four pills: how long the script of the item sets its flag.
#[test]
fn a_battle_pill_lasts_as_long_as_its_script_says() {
    // Arrange: each pill's `.xlqy` script lives under `data/scripts/task/物品/`.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data/scripts/task/物品");
    let flags = [("combat_def", 12), ("combat_hp", 14), ("combat_atk", 11), ("combat_leech", 13)];

    // Act
    let shown = with_ui_locale(Locale::ZhCn, || alchemy_recipes().collect::<Vec<_>>());

    // Assert
    for (pill, flag) in flags {
        let recipe = shown.iter().find(|recipe| recipe.id == pill).expect("the recipe");
        let script = std::fs::read_to_string(root.join(format!("{}.xlqy", recipe.output_item)))
            .expect("the pill script");
        let (_, call) = script.split_once("AddFlagTime(").expect("the flag");
        let (call, _) = call.split_once(')').expect("the end of the call");
        let compact: String = call.chars().filter(|c| !c.is_whitespace()).collect();
        assert_eq!(compact, format!("{flag},3600"), "{}", recipe.output_item);
        assert!(recipe.effect.starts_with("1小时内"), "{}", recipe.effect);
    }
}

#[test]
fn the_shop_price_beside_a_recipe_is_the_price_of_the_shop() {
    // Arrange
    let economy = rules("v3/economy.json");
    let goods = economy["utility_shop"]["items"].as_array().expect("a list");

    for recipe in alchemy_recipes() {
        // Act
        let good = goods.iter().find(|good| good["name"] == recipe.output_item);
        let price = good.map(|good| good["price"].as_u64().expect("a price"));

        // Assert
        assert_eq!(recipe.npc_price, price, "{}", recipe.output_item);
    }
}
