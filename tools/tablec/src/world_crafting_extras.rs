//! Compilers for `items/recipe_fixes.json` and `items/enhancement_rules.json`.

use crate::common::{str_vec, InputLoader};
use crate::schema::xlqy_3::world_tables as fb;
use crate::world_crafting_types::{enhance_record, EnhanceRuleJson};
use anyhow::{bail, ensure, Result};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RecipeFixesJson {
    format: String,
    schema_version: u32,
    #[serde(rename = "provenance")]
    _provenance: BTreeMap<String, String>,
    fixes: Vec<RecipeFixJson>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RecipeFixJson {
    action: u8,
    source_section: String,
    source_line: u32,
    defect: String,
    source_output: String,
    source_ingredients: Vec<String>,
    output: String,
    ingredients: Vec<RecipeFixIngJson>,
    reason: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RecipeFixIngJson {
    item: String,
    quantity: u16,
}

pub fn compile_recipe_fixes<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::RecipeFixesTable<'a>>> {
    let src: RecipeFixesJson = loader.read_json("items/recipe_fixes.json")?;
    ensure!(
        src.format == "xlqy-recipe-fixes" && src.schema_version == 1,
        "unsupported recipe_fixes format/version"
    );
    let mut offs = Vec::with_capacity(src.fixes.len());
    for f in &src.fixes {
        let defect = match f.defect.as_str() {
            "empty_materials" => fb::RecipeDefectKind::EmptyMaterials,
            "duplicate_material_key" => fb::RecipeDefectKind::DuplicateMaterialKey,
            "missing_output" => fb::RecipeDefectKind::MissingOutput,
            "unobtainable_material" => fb::RecipeDefectKind::UnobtainableMaterial,
            other => bail!("unknown recipe fix defect '{other}'"),
        };
        let source_section = Some(b.create_string(&f.source_section));
        let source_output = Some(b.create_string(&f.source_output));
        let source_ingredients = Some(str_vec(b, &f.source_ingredients));
        let output = Some(b.create_string(&f.output));
        let reason = Some(b.create_string(&f.reason));
        let ing_offs: Vec<_> = f
            .ingredients
            .iter()
            .map(|i| {
                let item = Some(b.create_string(&i.item));
                fb::RecipeFixIngredientTable::create(
                    b,
                    &fb::RecipeFixIngredientTableArgs {
                        item,
                        quantity: i.quantity,
                    },
                )
            })
            .collect();
        let ingredients = Some(b.create_vector(&ing_offs));
        offs.push(fb::RecipeFixTable::create(
            b,
            &fb::RecipeFixTableArgs {
                action: f.action,
                source_section,
                source_line: f.source_line,
                defect,
                source_output,
                source_ingredients,
                output,
                ingredients,
                reason,
            },
        ));
    }
    let format = Some(b.create_string(&src.format));
    let fixes = Some(b.create_vector(&offs));
    Ok(fb::RecipeFixesTable::create(
        b,
        &fb::RecipeFixesTableArgs {
            format,
            schema_version: src.schema_version,
            fixes,
        },
    ))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EnhancementRulesJson {
    format: String,
    schema_version: u32,
    rules_by_star: Vec<EnhanceRuleJson>,
}

pub fn compile_enhancement_rules<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::EnhancementRulesTable<'a>>> {
    let src: EnhancementRulesJson = loader.read_json("items/enhancement_rules.json")?;
    ensure!(
        src.format == "xlqy-enhancement-rules" && src.schema_version == 1,
        "unsupported enhancement_rules format/version"
    );
    let recs: Vec<_> = src.rules_by_star.iter().map(enhance_record).collect();
    let format = Some(b.create_string(&src.format));
    let rules_by_star = Some(b.create_vector(&recs));
    Ok(fb::EnhancementRulesTable::create(
        b,
        &fb::EnhancementRulesTableArgs {
            format,
            schema_version: src.schema_version,
            rules_by_star,
        },
    ))
}
