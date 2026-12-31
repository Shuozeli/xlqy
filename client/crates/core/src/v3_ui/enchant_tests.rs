use super::*;

#[test]
fn the_enchantments_are_the_servers() {
    // Arrange
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../data/v3/equipment_rules.json"
    );
    let rules = std::fs::read_to_string(path).expect("the rules");
    let rules: serde_json::Value = serde_json::from_str(&rules).expect("JSON");
    let rules = &rules["temporary_enchant"];

    // Act
    let shown: Vec<_> = enchants()
        .iter()
        .map(|enchant| {
            serde_json::json!([enchant.id, enchant.title, enchant.materials, enchant.values])
        })
        .collect();
    let tiers = ["mortal", "spirit", "treasure", "immortal", "divine"];
    let costs = tiers.map(|tier| {
        let cost = &rules["tier_costs"][tier];
        let count = |name: &str| cost[name].as_u64().expect("a number");
        let counts = [count("mob_material_count"), count("gather_material_count")];
        (counts, count("money_cost"))
    });

    // Assert
    let directions = rules["directions"].as_array().expect("a list");
    let expected: Vec<_> = directions
        .iter()
        .map(|d| {
            let materials = [&d["mob_material"], &d["gather_material"]];
            serde_json::json!([d["id"], d["label"], materials, d["tier_values"]])
        })
        .collect();
    assert_eq!(shown, expected);
    assert_eq!(costs, ENCHANT_COSTS);
}
