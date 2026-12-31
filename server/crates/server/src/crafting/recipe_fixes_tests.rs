#![cfg(test)]
use super::super::{execute, CraftingCatalogue};
use super::*;
use rand::{rngs::StdRng, SeedableRng};
use std::path::PathBuf;
use std::sync::OnceLock;
use xlqy3_shared::models::{PlayerState, SkillEntry};

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

fn items() -> &'static ItemCatalogue {
    static ITEMS: OnceLock<ItemCatalogue> = OnceLock::new();
    ITEMS.get_or_init(|| ItemCatalogue::load(&data_dir()).expect("source items"))
}

fn crafting() -> &'static CraftingCatalogue {
    static CRAFTING: OnceLock<CraftingCatalogue> = OnceLock::new();
    CRAFTING.get_or_init(|| CraftingCatalogue::load(&data_dir(), items()).expect("crafting"))
}

/// The source recipes before any fix, keyed like the catalogue.
fn source_recipes() -> Recipes {
    let raw = std::fs::read(data_dir().join("items/crafting.json")).expect("read crafting");
    let source: super::super::SourceCraftingFile =
        serde_json::from_slice(&raw).expect("parse crafting");
    source
        .recipes
        .into_iter()
        .map(|recipe| ((recipe.action, recipe.source_section.clone()), recipe))
        .collect()
}

fn declaration() -> serde_json::Value {
    let raw = std::fs::read_to_string(data_dir().join(PATH)).expect("read fixes");
    serde_json::from_str(&raw).expect("parse fixes")
}

fn rejects(declaration: serde_json::Value) -> String {
    let mut recipes = source_recipes();
    let error = apply(&declaration.to_string(), &mut recipes, items())
        .expect_err("declaration must be rejected");
    format!("{error:#}")
}

fn crafter(skill: &str, level: u8, materials: &[(&str, u16)]) -> PlayerState {
    let mut player = PlayerState {
        level: 120,
        ..PlayerState::default()
    };
    player.skills.push(SkillEntry {
        skill_id: String::new(),
        name: skill.to_string(),
        level,
        exp: 0,
        cooldown_ticks: 0,
    });
    for (index, (name, quantity)) in materials.iter().enumerate() {
        player.inventory.craft[index] = Some(items().new_slot(name, *quantity).unwrap());
    }
    player
}

const FIXED: [(u8, &str, &str, u8, &[(&str, u16)]); 9] = [
    (
        7,
        "天王保命丹",
        "制药",
        9,
        &[("冬虫夏草", 1), ("王不留行", 1), ("止血草", 2)],
    ),
    (
        7,
        "生生造化丹",
        "制药",
        10,
        &[("蒴翟叶", 1), ("黄芩", 1), ("仙鹤草", 2)],
    ),
    (
        6,
        "参灵兽王酒",
        "酿酒",
        9,
        &[
            ("三界水", 1),
            ("高粱", 1),
            ("何首乌", 1),
            ("熊胆", 1),
            ("鹿茸", 1),
        ],
    ),
    (
        6,
        "龙虎宝酒",
        "酿酒",
        9,
        &[
            ("三界水", 1),
            ("糯米", 1),
            ("何首乌", 1),
            ("熊胆", 1),
            ("牛黄", 1),
        ],
    ),
    (
        6,
        "仙缘酒",
        "酿酒",
        10,
        &[
            ("三界水", 1),
            ("高粱", 1),
            ("何首乌", 1),
            ("熊胆", 1),
            ("犀角", 1),
        ],
    ),
    (
        6,
        "四相酒",
        "酿酒",
        10,
        &[
            ("三界水", 1),
            ("糯米", 1),
            ("何首乌", 1),
            ("熊胆", 1),
            ("冬虫夏草", 1),
        ],
    ),
    (
        8,
        "益元丹",
        "炼丹",
        8,
        &[
            ("硝石", 4),
            ("阳起石", 1),
            ("云母石", 2),
            ("雄黄", 1),
            ("金牙石", 1),
            ("炭石", 2),
        ],
    ),
    (
        8,
        "七彩金丹",
        "炼丹",
        9,
        &[
            ("硝石", 4),
            ("土灵石", 1),
            ("火灵石", 2),
            ("水灵石", 1),
            ("木灵石", 1),
            ("金牙石", 2),
        ],
    ),
    (
        8,
        "五色仙石丹",
        "炼丹",
        10,
        &[
            ("硝石", 5),
            ("土灵石", 2),
            ("水灵石", 1),
            ("木灵石", 1),
            ("火灵石", 1),
            ("金灵石", 2),
            ("阳起石", 1),
        ],
    ),
];

#[path = "recipe_stone_tests.rs"]
mod stones;

#[test]
fn every_fixed_recipe_crafts_with_the_proposed_inputs() {
    for (action, recipe, skill, level, materials) in FIXED {
        // Arrange
        let mut player = crafter(skill, level, materials);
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
        assert!(outcome.ok, "{recipe}: {}", outcome.reason);
        assert_eq!(outcome.output, recipe);
        assert_eq!(player.inventory.cursor.as_ref().unwrap().name, recipe);
        assert!(
            player.inventory.craft.iter().all(Option::is_none),
            "{recipe}"
        );
    }
}

#[test]
fn fixed_recipe_keeps_the_source_skill_level() {
    // Arrange: 生生造化丹 stays at 制药 10.
    let (action, recipe, skill, _, materials) = FIXED[1];
    let mut player = crafter(skill, 9, materials);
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
    assert_eq!(outcome.reason, "medicine-skill-level-too-low");
}

#[test]
fn every_source_recipe_is_available_after_the_fixes() {
    // Arrange
    let definitions = crafting().recipe_definitions();
    // Act
    let unavailable: Vec<_> = definitions.iter().filter(|row| !row.available).collect();
    // Assert
    assert_eq!(definitions.len(), 375);
    assert!(unavailable.is_empty(), "{unavailable:?}");
    assert!(definitions
        .iter()
        .any(|row| row.recipe == "七彩金丹" && row.output_item_name == "七彩金丹"));
    assert!(!definitions.iter().any(|row| row.recipe == "七彩仙丹"));
}

#[test]
fn renamed_recipe_is_not_reachable_by_its_source_name() {
    // Arrange
    let (action, _, skill, level, materials) = FIXED[7];
    let mut player = crafter(skill, level, materials);
    let mut rng = StdRng::seed_from_u64(7);
    // Act
    let outcome = execute(
        action,
        "七彩仙丹",
        &mut player,
        crafting(),
        items(),
        20_000,
        &mut rng,
    );
    // Assert
    assert_eq!(outcome.reason, "unknown-recipe");
}

#[test]
fn unknown_schema_version_is_rejected() {
    // Arrange
    let mut declaration = declaration();
    declaration["schema_version"] = 2.into();
    // Act
    let error = rejects(declaration);
    // Assert
    assert!(
        error.contains("unsupported recipe fix declaration"),
        "{error}"
    );
}

#[test]
fn unknown_field_is_rejected() {
    // Arrange
    let mut declaration = declaration();
    declaration["fixes"][0]["skill_level"] = 8.into();
    // Act
    let error = rejects(declaration);
    // Assert
    assert!(error.contains("unknown field"), "{error}");
}

#[test]
fn unknown_recipe_is_rejected() {
    // Arrange
    let mut declaration = declaration();
    declaration["fixes"][0]["source_section"] = "不存在丹".into();
    // Act
    let error = rejects(declaration);
    // Assert
    assert!(error.contains("unknown recipe"), "{error}");
}

#[test]
fn fixing_a_working_recipe_is_rejected() {
    // Arrange: 天香玉露丸 (制药 8) already has its materials.
    let mut declaration = declaration();
    let fix = &mut declaration["fixes"][0];
    fix["source_section"] = "天香玉露丸".into();
    fix["source_line"] = 81.into();
    // Act
    let error = rejects(declaration);
    // Assert
    assert!(
        error.contains("source line") || error.contains("already available"),
        "{error}"
    );
}

#[test]
fn stale_source_defect_is_rejected() {
    // Arrange
    let mut declaration = declaration();
    declaration["fixes"][6]["source_ingredients"][4] = "金牙石".into();
    // Act
    let error = rejects(declaration);
    // Assert
    assert!(error.contains("no longer matches"), "{error}");
}

#[test]
fn wrong_defect_kind_is_rejected() {
    // Arrange
    let mut declaration = declaration();
    declaration["fixes"][0]["defect"] = "duplicate_material_key".into();
    // Act
    let error = rejects(declaration);
    // Assert
    assert!(error.contains("does not show the declared"), "{error}");
}

#[test]
fn unknown_ingredient_is_rejected() {
    // Arrange
    let mut declaration = declaration();
    declaration["fixes"][0]["ingredients"][0]["item"] = "冬虫夏草王".into();
    // Act
    let error = rejects(declaration);
    // Assert
    assert!(error.contains("not in the item catalogue"), "{error}");
}

#[test]
fn zero_quantity_is_rejected() {
    // Arrange
    let mut declaration = declaration();
    declaration["fixes"][0]["ingredients"][0]["quantity"] = 0.into();
    // Act
    let error = rejects(declaration);
    // Assert
    assert!(error.contains("bad quantity"), "{error}");
}

#[test]
fn renaming_a_recipe_without_a_missing_output_is_rejected() {
    // Arrange
    let mut declaration = declaration();
    declaration["fixes"][0]["output"] = "生生造化丹".into();
    // Act
    let error = rejects(declaration);
    // Assert
    assert!(error.contains("rename its output"), "{error}");
}

#[test]
fn duplicate_fix_is_rejected() {
    // Arrange
    let mut declaration = declaration();
    let first = declaration["fixes"][0].clone();
    declaration["fixes"].as_array_mut().unwrap().push(first);
    // Act
    let error = rejects(declaration);
    // Assert
    assert!(error.contains("fixed twice"), "{error}");
}
