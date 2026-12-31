//! Versioned repairs of broken source recipes (docs/potion-scaling-design.md §4).
//!
//! `data/items/crafting.json` stays a faithful projection of the selected
//! `Usr/GameServer/Item/*.txt` files. `data/items/recipe_fixes.json` names
//! each broken recipe, pins the defect it observed in that projection and
//! declares the replacement. A recipe may also be complete but ask for a
//! material that nothing gives. Every fix is validated fail-closed: the target
//! must exist and still be broken exactly as declared, and every replacement
//! item must resolve in the item catalogue.
use std::collections::{HashMap, HashSet};
use std::path::Path;

use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;

use super::{CraftRecipe, ItemReference, QuantityReference};
use crate::items::ItemCatalogue;

#[cfg(test)]
pub(super) const PATH: &str = "items/recipe_fixes.json";
const FORMAT: &str = "xlqy-recipe-fixes";
const SCHEMA_VERSION: u32 = 1;
/// The selected client crafting window shows at most seven material rows.
const MAX_INGREDIENTS: usize = 7;
const MAX_QUANTITY: u16 = 99;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Declaration {
    pub(crate) format: String,
    pub(crate) schema_version: u32,
    #[allow(dead_code)] // provenance for audits; never interpreted
    pub(crate) provenance: HashMap<String, String>,
    pub(crate) fixes: Vec<FixDecl>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Defect {
    /// Every `材料N=` row is empty.
    EmptyMaterials,
    /// A repeated `材料N` key left one material row empty.
    DuplicateMaterialKey,
    /// The output name is not in the item catalogue.
    MissingOutput,
    /// The recipe is complete, but nothing in the game gives one material.
    UnobtainableMaterial,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FixDecl {
    pub(crate) action: u8,
    pub(crate) source_section: String,
    pub(crate) source_line: usize,
    pub(crate) defect: Defect,
    pub(crate) source_output: String,
    pub(crate) source_ingredients: Vec<String>,
    pub(crate) output: String,
    pub(crate) ingredients: Vec<IngredientDecl>,
    #[allow(dead_code)] // documentation only
    pub(crate) reason: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct IngredientDecl {
    pub(crate) item: String,
    pub(crate) quantity: u16,
}

pub(super) type Recipes = HashMap<(u8, String), CraftRecipe>;

pub(super) fn load(
    data_root: &Path,
    recipes: &mut Recipes,
    items: &ItemCatalogue,
) -> Result<usize> {
    let path = data_root.join(crate::world_tables_fbs::WORLD_TABLES_FILE);
    let raw = std::fs::read(&path)
        .with_context(|| format!("read recipe fixes {}", path.display()))?;
    let declaration = crate::world_tables_fbs::crafting::decode_recipe_fixes(&raw)
        .with_context(|| format!("decode recipe fixes {}", path.display()))?;
    apply_declaration(&declaration, recipes, items)
        .with_context(|| format!("validate recipe fixes {}", path.display()))
}

/// Apply every declared fix; returns how many recipes were repaired.
#[cfg(test)]
pub(super) fn apply(raw: &str, recipes: &mut Recipes, items: &ItemCatalogue) -> Result<usize> {
    let declaration: Declaration = serde_json::from_str(raw)?;
    apply_declaration(&declaration, recipes, items)
}

fn apply_declaration(
    declaration: &Declaration,
    recipes: &mut Recipes,
    items: &ItemCatalogue,
) -> Result<usize> {
    ensure!(
        declaration.format == FORMAT && declaration.schema_version == SCHEMA_VERSION,
        "unsupported recipe fix declaration {} v{}",
        declaration.format,
        declaration.schema_version
    );
    let mut seen = HashSet::new();
    for fix in &declaration.fixes {
        let key = (fix.action, fix.source_section.clone());
        ensure!(
            seen.insert(key.clone()),
            "recipe {} is fixed twice",
            fix.source_section
        );
        let Some(recipe) = recipes.remove(&key) else {
            bail!(
                "recipe fix names unknown recipe {} (action {})",
                fix.source_section,
                fix.action
            );
        };
        let fixed = fixed_recipe(fix, recipe, items)?;
        let renamed = (fix.action, fix.output.clone());
        ensure!(
            !recipes.contains_key(&renamed),
            "recipe fix output {} collides with an existing recipe",
            fix.output
        );
        recipes.insert(renamed, fixed);
    }
    Ok(declaration.fixes.len())
}

fn fixed_recipe(
    fix: &FixDecl,
    mut recipe: CraftRecipe,
    items: &ItemCatalogue,
) -> Result<CraftRecipe> {
    let name = &fix.source_section;
    ensure!(
        recipe.source_line == fix.source_line,
        "recipe {name} is at source line {}, not {}",
        recipe.source_line,
        fix.source_line
    );
    ensure!(
        recipe.available == (fix.defect == Defect::UnobtainableMaterial),
        "recipe {name} is {}",
        if recipe.available {
            "already available; drop its fix"
        } else {
            "incomplete, which its fix does not say"
        }
    );
    let observed: Vec<&str> = recipe
        .ingredients
        .iter()
        .map(|row| row.item.item_name.as_str())
        .collect();
    ensure!(
        recipe.output.item.item_name == fix.source_output && observed == fix.source_ingredients,
        "recipe {name} no longer matches the declared source defect"
    );
    let defect_seen = match fix.defect {
        Defect::EmptyMaterials => observed.iter().all(|material| material.is_empty()),
        Defect::DuplicateMaterialKey => {
            recipe.output.item.available && observed.iter().filter(|m| m.is_empty()).count() == 1
        }
        Defect::MissingOutput => {
            !recipe.output.item.available && recipe.ingredients.iter().all(|row| row.item.available)
        }
        // Another material in the same place, everything else as it was.
        Defect::UnobtainableMaterial => {
            recipe.ingredients.len() == fix.ingredients.len()
                && recipe
                    .ingredients
                    .iter()
                    .zip(&fix.ingredients)
                    .all(|(source, fixed)| source.quantity == fixed.quantity)
                && fix
                    .ingredients
                    .iter()
                    .any(|row| !observed.contains(&row.item.as_str()))
        }
    };
    ensure!(
        defect_seen,
        "recipe {name} does not show the declared {:?}",
        fix.defect
    );

    // Only a missing output may be renamed; every other fix keeps its output.
    ensure!(
        (fix.defect == Defect::MissingOutput) == (fix.output != fix.source_output),
        "recipe {name} may rename its output only for a missing output"
    );
    let output = reference(items, &fix.output)?;
    ensure!(
        !fix.ingredients.is_empty() && fix.ingredients.len() <= MAX_INGREDIENTS,
        "recipe {name} needs 1..={MAX_INGREDIENTS} ingredients"
    );
    let mut names = HashSet::new();
    let mut ingredients = Vec::with_capacity(fix.ingredients.len());
    for row in &fix.ingredients {
        ensure!(
            (1..=MAX_QUANTITY).contains(&row.quantity) && names.insert(row.item.as_str()),
            "recipe {name} ingredient {} has a bad quantity or repeats",
            row.item
        );
        ensure!(
            row.item != fix.output,
            "recipe {name} consumes its own output"
        );
        ingredients.push(QuantityReference {
            item: reference(items, &row.item)?,
            quantity: row.quantity,
        });
    }
    recipe.output.item = output;
    recipe.ingredients = ingredients;
    recipe.available = true;
    Ok(recipe)
}

fn reference(items: &ItemCatalogue, name: &str) -> Result<ItemReference> {
    let Some(definition) = items.definition(name) else {
        bail!("recipe fix item {name:?} is not in the item catalogue");
    };
    ensure!(
        !definition.kind.equipment,
        "recipe fix item {name} is equipment"
    );
    Ok(ItemReference {
        item_name: definition.name.clone(),
        item_id: definition.id.clone(),
        available: true,
    })
}

#[cfg(test)]
#[path = "recipe_fixes_tests.rs"]
mod tests;
