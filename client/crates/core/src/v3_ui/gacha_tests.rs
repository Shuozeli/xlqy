use super::super::rules_tests::{numbers, rules, Value};
use super::*;
use crate::i18n::{with_ui_locale, Locale};

/// Every prize of the server's rules, with its tier.
fn prizes() -> Vec<(String, u8)> {
    let rules = rules("v3/pets_gacha.json");
    let gacha = &rules["gacha"];
    let list = |key: &str| gacha[key].as_array().expect("a list").clone();
    let name = |v: &Value| v.as_str().expect("a name").to_owned();
    let mut out: Vec<_> = list("growth_rewards")
        .iter()
        .map(|v| (name(&v["item_name"]), 0))
        .collect();
    out.extend(list("rare_pool").iter().map(|v| (name(v), 1)));
    out.extend(list("mythic_pool").iter().map(|v| (name(v), 2)));
    out
}

#[test]
fn a_prize_stops_at_the_same_slot_in_every_language() {
    // Arrange
    let prizes = prizes();
    let slots = || -> Vec<_> {
        prizes
            .iter()
            .map(|(name, tier)| resolve_slot_for_outcome(name, *tier))
            .collect()
    };

    // Act
    let chinese = with_ui_locale(Locale::ZhCn, slots);
    let english = with_ui_locale(Locale::En, slots);

    // Assert
    assert_eq!(english, chinese);
}

#[test]
fn every_slot_of_the_ring_is_a_prize_of_the_rules() {
    // Arrange
    let prizes = prizes();

    // Act
    let slots = with_ui_locale(Locale::En, wheel_slots);

    // Assert
    for slot in slots {
        let known = prizes.iter().any(|(name, tier)| {
            name == slot.canonical_item && GachaTier::from_u8(*tier) == slot.tier
        });
        assert!(known, "{} is no prize", slot.canonical_item);
    }
}

/// The share, the size of the pool and the pull that always gives one.
#[test]
fn the_rates_page_and_the_hint_say_what_the_rules_say() {
    // Arrange
    let rules = rules("v3/pets_gacha.json");
    let gacha = &rules["gacha"];
    let chance = |key: &str| gacha[key].as_f64().expect("a chance") * 100.0;
    let size = |key: &str| gacha[key].as_array().expect("a pool").len() as f64;
    let pity = |key: &str| gacha[key].as_f64().expect("a number");
    let (mythic, rare) = (chance("mythic_chance"), chance("rare_chance"));

    // Act
    let shown = with_ui_locale(Locale::ZhCn, gacha_rates);
    let shares = shown.map(|(_, share, _)| share);
    let texts = shown.map(|(_, _, text)| numbers(text));
    let hint = with_ui_locale(Locale::ZhCn, || numbers(gacha_hint()));

    // Assert
    let expected = [mythic, rare, 100.0 - mythic - rare].map(|share| format!("{share:.1}%"));
    assert_eq!(shares.map(str::to_owned), expected);
    let pities = [pity("mythic_hard_pity"), pity("rare_hard_pity")];
    assert_eq!(
        texts,
        [vec![size("mythic_pool"), pities[0]], vec![size("rare_pool"), pities[1]], vec![]]
    );
    assert_eq!(hint, pities);
}

/// Every number of the 被动 of a 传世神兽.
fn passive_numbers(rules: &Value, pet: &str) -> Vec<f64> {
    let passive = rules["mythic_passives"][pet].as_object().expect("a passive");
    let mut out: Vec<f64> = passive
        .iter()
        .map(|(key, value)| {
            let value = value.as_f64().expect("a number");
            if key.ends_with("_chance") { (value * 100.0).round() } else { value }
        })
        .collect();
    out.sort_by(f64::total_cmp);
    out
}

#[test]
fn a_mythic_pet_does_what_its_text_says() {
    // Arrange
    let rules = rules("v3/pets_gacha.json");
    let pets = rules["mythic_passives"].as_object().expect("the passives").keys();

    for pet in pets {
        // Act
        let mut shown = with_ui_locale(Locale::ZhCn, || numbers(passive_for_item(pet, 2)));
        shown.sort_by(f64::total_cmp);

        // Assert
        assert_eq!(shown, passive_numbers(&rules, pet), "{pet}");
    }
}

/// A row stands for one pet or for two, as 「高乐/极品」 for 高乐 and 极品高乐.
#[test]
fn the_rows_of_the_rates_page_name_numbers_of_their_pets() {
    // Arrange
    let rules = rules("v3/pets_gacha.json");
    let pets = |row: &str| -> Vec<String> {
        let (first, second) = row.split_once('/').unwrap_or((row, ""));
        match second {
            "" => vec![first.to_owned()],
            "极品" => vec![first.to_owned(), format!("极品{first}")],
            kind => vec![first.to_owned(), first.replace("仙子", kind)],
        }
    };

    // Act
    let rows = with_ui_locale(Locale::ZhCn, mythic_passive_rows);

    // Assert
    let mut seen = 0;
    for (row, text) in rows {
        let pets = pets(row);
        seen += pets.len();
        let known: Vec<f64> = pets.iter().flat_map(|pet| passive_numbers(&rules, pet)).collect();
        for number in numbers(text) {
            assert!(known.contains(&number), "{row}: {number} is not in the rules");
        }
    }
    assert_eq!(seen, rules["mythic_passives"].as_object().expect("the passives").len());
}

#[test]
fn a_growth_prize_of_the_ring_shows_how_many_it_gives() {
    // Arrange
    let rules = rules("v3/pets_gacha.json");
    let rewards = rules["gacha"]["growth_rewards"].as_array().expect("a list");

    // Act
    let slots = with_ui_locale(Locale::ZhCn, wheel_slots);

    // Assert
    for slot in slots.iter().filter(|slot| slot.tier == GachaTier::Growth) {
        let reward = rewards.iter().find(|r| r["item_name"] == slot.canonical_item);
        assert_eq!(reward.expect("a prize")["count"], slot.count, "{}", slot.canonical_item);
        if slot.count > 1 {
            assert!(slot.short_label.ends_with(&format!("×{}", slot.count)));
        }
    }
}
