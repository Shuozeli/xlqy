//! The stones of the life skill 炼丹: three recipes take others than the
//! source, and every alchemy stone can be mined.
#![cfg(test)]
use super::*;
use xlqy3_shared::models::EntityInteraction;

/// The three recipes whose stones nothing in the game gives:
/// `(recipe, old stone, new stone, its amount)`.
const NEW_STONES: [(&str, &str, &str, u16); 4] = [
    ("益元丹", "玄精石", "阳起石", 1),
    ("益元丹", "银星石", "云母石", 2),
    ("七彩金丹", "金星石", "金牙石", 2),
    ("五色仙石丹", "玄精石", "阳起石", 1),
];

#[test]
fn alchemy_refuses_without_the_new_stone_and_with_the_old_one() {
    for (recipe, old, new, amount) in NEW_STONES {
        for instead in [None, Some((old, amount)), Some((new, amount - 1))] {
            // Arrange
            let (action, _, skill, level, materials) = *FIXED
                .iter()
                .find(|(_, name, ..)| *name == recipe)
                .expect("a fixed recipe");
            let mut box_items: Vec<_> = materials
                .iter()
                .copied()
                .filter(|(name, _)| *name != new)
                .collect();
            box_items.extend(instead.filter(|(_, amount)| *amount > 0));
            let mut player = crafter(skill, level, &box_items);
            let mut rng = StdRng::seed_from_u64(7);
            // Act
            let outcome = execute(
                action,
                recipe,
                &mut player,
                crafting(),
                items(),
                20_000,
                &mut rng,
            );
            // Assert
            assert!(!outcome.ok, "{recipe} with {instead:?}");
            assert_eq!(outcome.reason, format!("missing-material:{new}"));
            assert!(player.inventory.cursor.is_none(), "{recipe}");
        }
    }
}

#[test]
fn every_alchemy_stone_can_be_mined_by_the_time_its_recipe_is_learned() {
    // Arrange: the nodes that stand somewhere, not only the declared ones.
    let nodes =
        crate::gathering::SourceGatheringCatalogue::load(&data_dir(), items()).expect("gathering");
    let placed = std::fs::read_to_string(data_dir().join("monsters/population_by_map.json"))
        .expect("read the population");
    // Act
    let missing: Vec<_> = crafting()
        .recipe_definitions()
        .iter()
        .filter(|recipe| recipe.action == 8)
        .flat_map(|recipe| {
            let level = recipe.required_skill_level;
            recipe
                .ingredients
                .iter()
                .map(move |row| (recipe.recipe.clone(), row.item_name.clone(), level))
        })
        .filter(|(_, stone, level)| {
            !nodes
                .resource_names(EntityInteraction::Dig)
                .iter()
                .any(|node| {
                    let rule = nodes.rule(EntityInteraction::Dig, node).expect("a node");
                    rule.required_level <= *level
                        && nodes.may_yield(EntityInteraction::Dig, node, stone)
                        && placed.contains(&format!("\"name\":\"{node}\""))
                })
        })
        .collect();
    // Assert
    assert!(missing.is_empty(), "{missing:?}");
}

#[test]
fn no_two_alchemy_recipes_ask_for_the_same_materials() {
    // Arrange
    let definitions = crafting().recipe_definitions();
    let mut seen: HashMap<Vec<(String, u16)>, String> = HashMap::new();
    for recipe in definitions.iter().filter(|recipe| recipe.action == 8) {
        // Act
        let mut materials: Vec<_> = recipe
            .ingredients
            .iter()
            .map(|row| (row.item_name.clone(), row.quantity))
            .collect();
        materials.sort();
        // Assert
        if let Some(other) = seen.insert(materials, recipe.recipe.clone()) {
            panic!("{other} and {} ask for the same", recipe.recipe);
        }
    }
    assert_eq!(seen.len(), 11);
}

#[test]
fn a_replaced_stone_keeps_the_other_materials_and_amounts() {
    // Arrange
    let mut declaration = declaration();
    declaration["fixes"][8]["ingredients"][0]["quantity"] = 6.into();
    // Act
    let error = rejects(declaration);
    // Assert
    assert!(error.contains("does not show the declared"), "{error}");
}
