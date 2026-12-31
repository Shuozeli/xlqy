//! FlatBuffers decoders for recipe fixes and enhancement rules.

use std::collections::HashMap;

use anyhow::{anyhow, bail, Result};
use xlqy3_shared::world_tables_fb as fb;

use super::crafting::decode_enh_rule;
use super::{opt_str, str_vec, verify};
use crate::crafting::enhancement_rules::EnhancementRulesFile;
use crate::crafting::recipe_fixes::{
    Declaration as RecipeFixesDecl, Defect, FixDecl, IngredientDecl,
};

pub(crate) fn decode_recipe_fixes(bytes: &[u8]) -> Result<RecipeFixesDecl> {
    let root = verify(bytes)?;
    let t = root
        .recipe_fixes()
        .ok_or_else(|| anyhow!("missing recipe_fixes"))?;
    let mut fixes = Vec::new();
    if let Some(fv) = t.fixes() {
        for f in fv.iter() {
            let defect = match f.defect() {
                fb::RecipeDefectKind::EmptyMaterials => Defect::EmptyMaterials,
                fb::RecipeDefectKind::DuplicateMaterialKey => Defect::DuplicateMaterialKey,
                fb::RecipeDefectKind::MissingOutput => Defect::MissingOutput,
                fb::RecipeDefectKind::UnobtainableMaterial => Defect::UnobtainableMaterial,
                other => bail!("unknown RecipeDefectKind {:?}", other),
            };
            fixes.push(FixDecl {
                action: f.action(),
                source_section: opt_str(f.source_section()),
                source_line: f.source_line() as usize,
                defect,
                source_output: opt_str(f.source_output()),
                source_ingredients: str_vec(f.source_ingredients()),
                output: opt_str(f.output()),
                ingredients: f
                    .ingredients()
                    .map(|iv| {
                        iv.iter()
                            .map(|i| IngredientDecl {
                                item: opt_str(i.item()),
                                quantity: i.quantity(),
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                reason: opt_str(f.reason()),
            });
        }
    }
    Ok(RecipeFixesDecl {
        format: opt_str(t.format()),
        schema_version: t.schema_version(),
        provenance: HashMap::new(),
        fixes,
    })
}

pub(crate) fn decode_enhancement_rules(bytes: &[u8]) -> Result<EnhancementRulesFile> {
    let root = verify(bytes)?;
    let t = root
        .enhancement_rules()
        .ok_or_else(|| anyhow!("missing enhancement_rules"))?;
    Ok(EnhancementRulesFile {
        format: opt_str(t.format()),
        schema_version: t.schema_version(),
        rules_by_star: t
            .rules_by_star()
            .map(|v| v.iter().map(decode_enh_rule).collect())
            .unwrap_or_default(),
    })
}
