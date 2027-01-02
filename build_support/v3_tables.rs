//! What the workshop windows of 3.0 show of the server's rules, as Rust
//! constants: the recipes, the repair costs, the daily caps and the gems.
//!
//! The numbers and the item names come from the files the server reads
//! (`data/v3/economy_cycle.json`, `data/v3/economy.json`,
//! `data/items/equipment_inlay.json`, `data/items/potion_scaling.json`), so a
//! window cannot ask for something else than the server does. The names of the
//! recipes and what the made items do stay in the client, where they are
//! translated; how much a medicine heals comes from here.
//!
//! A missing or unknown value stops the build.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde_json::Value;

const CYCLE: &str = "data/v3/economy_cycle.json";
const ECONOMY: &str = "data/v3/economy.json";
const INLAY: &str = "data/items/equipment_inlay.json";
const POTIONS: &str = "data/items/potion_scaling.json";
const PETS: &str = "data/pets/catalogue.json";
const PETS_GACHA: &str = "data/v3/pets_gacha.json";
const MOUNTS: &str = "data/items/mounts.json";
const WARDROBE: &str = "data/v3/wardrobe.json";

const FAMILIES: [&str; 4] = ["mining", "gathering", "peeling", "sand"];
const TRACKS: [&str; 6] =
    ["recovery", "farming", "combat_buff", "protection", "talisman_pet", "repair_kit"];
/// The classes of a piece, lowest first.
const CLASSES: [&str; 5] = ["mortal", "spirit", "treasure", "immortal", "divine"];
/// In the order the window lists them.
const CAPS: [&str; 4] = [
    "enhance_gem_field_cap",
    "beast_token_daily_cap",
    "enhance_talisman_field_cap",
    "mount_talisman_field_cap",
];

/// The attributes of the gems in the order of `InlayStat`.
const STATS: [&str; 19] = [
    "life", "thew", "mana", "strength", "agility", "constitution", "spirit",
    "fire_defense", "lightning_defense", "ice_defense",
    "restore_life", "restore_thew", "restore_mana",
    "fetch_life", "fetch_thew", "fetch_mana",
    "fire_attack", "lightning_attack", "ice_attack",
];

/// Write the constants to `OUT_DIR/<file_name>`.
pub fn compile_for_build(repo_root: &Path, file_name: &str) {
    let read = |path: &str| -> Value {
        let path = repo_root.join(path);
        println!("cargo:rerun-if-changed={}", path.display());
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        serde_json::from_str(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    };
    let mut source = render(&read(CYCLE), &read(ECONOMY), &read(INLAY), &read(POTIONS));
    render_wardrobe(&mut source, &read(PETS), &read(PETS_GACHA), &read(MOUNTS), &read(WARDROBE));
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR is required"));
    std::fs::write(out_dir.join(file_name), source).expect("write the 3.0 tables");
}

fn render_wardrobe(out: &mut String, pets: &Value, gacha: &Value, mounts: &Value, wardrobe: &Value) {
    let mythic: std::collections::HashSet<&str> = list(&gacha["gacha"], "mythic_pool")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let rare: std::collections::HashSet<&str> = list(&gacha["gacha"], "rare_pool")
        .iter()
        .filter_map(Value::as_str)
        .collect();

    let mut pet_rows: Vec<(u8, &str, &str)> = Vec::new();
    for pet in list(pets, "pets") {
        let kind_id = pet["source_item"]["kind"]["source_id"].as_u64().unwrap_or(0);
        let equip_id = pet["source_item"]["equip_id"].as_i64().unwrap_or(0);
        let has_identity = !pet["character"]["identity"].is_null();
        let Some(chr) = pet["character"]["virtual_path"].as_str() else {
            continue;
        };
        if kind_id != 8 || equip_id <= 0 || !has_identity {
            continue;
        }
        let name = text(pet, "name");
        let tier = if mythic.contains(name) {
            2
        } else if rare.contains(name) {
            1
        } else {
            0
        };
        let chr_resolved = if chr.eq_ignore_ascii_case("/char/动物/105.chr") {
            "/char/动物/110.chr"
        } else {
            chr
        };
        pet_rows.push((tier, name, chr_resolved));
    }
    pet_rows.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(b.1)));
    assert_eq!(pet_rows.len(), 138, "expected 138 valid wardrobe pets");
    out.push_str("pub static WARDROBE_PETS: &[WardrobePetDef] = &[\n");
    for (tier, name, chr) in pet_rows {
        let _ = writeln!(
            out,
            "    WardrobePetDef {{ name: {name:?}, chr_file: {chr:?}, tier: {tier} }},",
        );
    }
    out.push_str("];\n");

    let mut mount_rows: Vec<(u8, u64, &str)> = list(mounts, "mounts")
        .iter()
        .map(|m| {
            let code = match text(m, "profession") {
                "道家" => 2,
                "儒家" => 1,
                _ => 0,
            };
            (code, number(m, "mount_id"), text(m, "name"))
        })
        .collect();
    mount_rows.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    out.push_str("pub const PROF_TAOIST_NAMES: &[&str] = &[\"道家\", \"道士\", \"taoist\"];\n");
    out.push_str("pub const PROF_SCHOLAR_NAMES: &[&str] = &[\"儒家\", \"法师\", \"mage\"];\n");
    out.push_str("pub static WARDROBE_MOUNTS: &[(u8, u8, &str)] = &[\n");
    for (code, id, name) in mount_rows {
        let _ = writeln!(out, "    ({code}, {id}, {name:?}),");
    }
    out.push_str("];\n");

    let p = &wardrobe["prices"];
    let _ = writeln!(
        out,
        "pub const WARDROBE_DEFAULT_PRICES: [u64; 8] = [{}, {}, {}, {}, {}, {}, {}, {}];",
        number(p, "cloth_apply"),
        number(p, "weapon_apply"),
        number(p, "mount_apply"),
        number(p, "cloth_aura_apply"),
        number(p, "weapon_glow_apply"),
        number(p, "aura_tint_apply"),
        number(p, "pet_standard_apply"),
        number(p, "pet_mythic_apply"),
    );
}

fn render(cycle: &Value, economy: &Value, inlay: &Value, potions: &Value) -> String {
    let mut out = String::from("// Generated by build_support/v3_tables.rs; do not edit.\n");
    let filter = &cycle["filter_purify"];
    let _ = writeln!(out, "pub const CATALYST_ITEM: &str = {:?};", text(filter, "catalyst_item"));
    let chance = filter["crit_double_chance"].as_f64().expect("crit_double_chance");
    let percent = (chance * 100.0).round();
    assert!((chance * 100.0 - percent).abs() < 1e-6, "a whole percent is shown, not {chance}");
    let _ = writeln!(out, "pub const DOUBLE_CHANCE_PCT: u64 = {percent};");

    out.push_str("pub(super) static FILTER_RULES: &[FilterRecipeUi] = &[\n");
    for recipe in list(filter, "recipes") {
        let extra = match recipe["extra_combat_item"].as_str() {
            Some(item) => format!("Some(({item:?}, {}))", number(recipe, "extra_combat_count")),
            None => "None".to_owned(),
        };
        let _ = writeln!(
            out,
            "    FilterRecipeUi {{ id: {:?}, family: {}, label: \"\", input_item: {:?}, input_count: {}, \
             catalyst_count: {}, money_fee: {}, extra_item: {extra}, output_item: {:?}, \
             output_count: {}, byproduct_sand: {:?}, byproduct_count: {} }},",
            text(recipe, "id"),
            place(&FAMILIES, text(recipe, "family")),
            text(recipe, "input_item"),
            number(recipe, "input_count"),
            number(recipe, "catalyst_count"),
            recipe["money_fee"].as_u64().unwrap_or(0),
            text(recipe, "output_item"),
            number(recipe, "output_count"),
            recipe["byproduct_sand"].as_str().unwrap_or(""),
            recipe["byproduct_count"].as_u64().unwrap_or(0),
        );
    }
    out.push_str("];\npub(super) static ALCHEMY_RULES: &[AlchemyRecipeUi] = &[\n");
    let recipes = list(cycle, "alchemy_recipes");
    for recipe in recipes {
        let needs: Vec<_> = list(recipe, "ingredients")
            .iter()
            .map(|need| format!("({:?}, {})", text(need, "item"), number(need, "count")))
            .collect();
        let _ = writeln!(
            out,
            "    AlchemyRecipeUi {{ id: {:?}, track: {}, tier: {}, output_item: {:?}, \
             output_count: {}, effect: String::new(), ingredients: &[{}], money_fee: {}, npc_price: {:?} }},",
            text(recipe, "id"),
            place(&TRACKS, text(recipe, "track")),
            number(recipe, "tier"),
            text(recipe, "output_item"),
            number(recipe, "output_count"),
            needs.join(", "),
            number(recipe, "money_fee"),
            recipe["npc_reference_price"].as_u64(),
        );
    }
    out.push_str("];\n/// What the made medicines give back, by item.\n");
    out.push_str("pub(super) static HEALING: &[Healing] = &[\n");
    for potion in list(potions, "items") {
        let item = text(potion, "item_name");
        if recipes.iter().any(|recipe| recipe["output_item"] == item) {
            assert_eq!(text(potion, "resource"), "life", "{item}: the windows speak of 气血");
            let _ = writeln!(
                out,
                "    Healing {{ item: {item:?}, at_least: {}, permyriad: {}, seconds: {} }},",
                number(potion, "flat"),
                number(potion, "pct_bp"),
                number(potion, "duration_seconds"),
            );
        }
    }
    out.push_str("];\n");
    row(&mut out, "pub const REPAIR_COSTS", &economy["repair_costs_full_durability"], &CLASSES);
    row(&mut out, "pub const DAILY_CAPS", &cycle["daily_core_caps"], &CAPS);

    out.push_str("/// Name, first cost and what one layer adds, in the order of `InlayStat`.\n");
    out.push_str("pub(super) static GEM_RULES: [(&str, u32, u32); 19] = [\n");
    let gems = list(inlay, "stats");
    assert_eq!(gems.len(), STATS.len(), "the windows know {} attributes", STATS.len());
    for stat in STATS {
        let gem = gems.iter().find(|gem| gem["stat"] == stat);
        let gem = gem.unwrap_or_else(|| panic!("no gem for {stat}"));
        let _ = writeln!(
            out,
            "    ({:?}, {}, {}),",
            text(gem, "gem"),
            number(gem, "base_cost"),
            number(gem, "value_per_stack"),
        );
    }
    out.push_str("];\n");
    out
}

fn row(out: &mut String, name: &str, table: &Value, keys: &[&str]) {
    let values: Vec<_> = keys.iter().map(|key| number(table, key).to_string()).collect();
    let _ = writeln!(out, "{name}: [u64; {}] = [{}];", keys.len(), values.join(", "));
}

fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    let list = value[key].as_array().unwrap_or_else(|| panic!("no list {key}"));
    assert!(!list.is_empty(), "{key} is empty");
    list
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_else(|| panic!("no text {key} in {value}"))
}

fn number(value: &Value, key: &str) -> u64 {
    value[key].as_u64().unwrap_or_else(|| panic!("no number {key} in {value}"))
}

fn place(names: &[&str], name: &str) -> usize {
    let found = names.iter().position(|known| *known == name);
    found.unwrap_or_else(|| panic!("the windows have no place for {name}"))
}
