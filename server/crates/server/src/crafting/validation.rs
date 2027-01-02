use super::*;

pub(super) fn validate_source(source: &SourceCraftingFile, items: &ItemCatalogue) -> Result<()> {
    if source.schema_version != 1
        || source.contract.operation_order != SOURCE_OPERATION_NAMES.map(str::to_string).to_vec()
        || source.contract.craft_container_slots != SOURCE_CRAFT_SLOTS
        || source.contract.craft_delay_seconds != SOURCE_CRAFT_DELAY_SECONDS
        || source.contract.refinement_player_level_per_score != SOURCE_CLASS_LEVEL
        || source.contract.life_skill_level_cap != SOURCE_LIFE_SKILL_CAP
        || source.contract.decomposition_roll_min != 1
        || source.contract.decomposition_roll_max != 10_000
        || source.contract.decomposition_comparison != "roll < odds"
        || source.contract.epuration_roll_min != 1
        || source.contract.epuration_roll_max != 100
        || source.contract.epuration_comparison != "roll <= odds"
        || source.contract.equipment_enhancement_star_cap != SOURCE_EQUIPMENT_ENHANCEMENT_STAR_CAP
    {
        bail!("crafting catalogue contract differs from the selected Windows build");
    }
    let counts = &source.counts;
    if counts.operations != SOURCE_OPERATION_COUNT
        || counts.life_skills != 13
        || counts.recipe_section_occurrences != SOURCE_RECIPE_COUNT
        || counts.recipes != SOURCE_RECIPE_COUNT
        || counts.available_recipes != 367
        || counts.decomposition_rules != SOURCE_DECOMPOSITION_COUNT
        || counts.enchantment_rules != SOURCE_ENCHANTMENT_COUNT
        || counts.equipment_enhancement_rules != SOURCE_EQUIPMENT_ENHANCEMENT_COUNT
        || counts.epuration_families != 2
        || counts.refinement_families != 3
        || counts.sublimation_families != 1
        || counts.unavailable_recipe_outputs != 1
        || counts.unavailable_materials != 1
    {
        bail!("crafting catalogue selected-build counts are inconsistent");
    }
    if source.sources.recipe_files.len() != 10 || source.sources.special_files.len() != 5 {
        bail!("crafting catalogue source-file count is inconsistent");
    }
    for record in &source.sources.recipe_files {
        validate_paired_source(
            &record.operation,
            &record.server,
            &record.client,
            record.client_matches_server,
        )?;
        if usize::from(record.action) >= 10
            || record.operation != SOURCE_OPERATION_NAMES[usize::from(record.action)]
            || record.section_occurrences != record.effective_sections
        {
            bail!("crafting recipe source metadata is inconsistent");
        }
    }
    for record in &source.sources.special_files {
        validate_paired_source(
            &record.operation,
            &record.server,
            &record.client,
            record.client_matches_server,
        )?;
        if record.section_occurrences != record.effective_sections {
            bail!("crafting special source metadata is inconsistent");
        }
    }
    let enhancement_source = &source.sources.equipment_enhancement;
    if enhancement_source.operation != "装备强化"
        || enhancement_source.client_matches_server
        || enhancement_source.section_occurrences != 6
        || enhancement_source.effective_sections != 6
        || enhancement_source.server.sha256
            != "3533dbca5a2b9b6aa4e1f16d73d4e7cceb6a2d8f5a205d2aaa159a7e050bc8b1"
        || enhancement_source.client.sha256
            != "5f1e125d79d883aa1fdb3eec27855f4076f027a39c2f77a6ba6477212fbb0bbf"
        || enhancement_source.server.path != "Usr/GameServer/Item/强化.txt"
        || enhancement_source.client.path != "originalxlqy2/extracted_big/shop/Shop/物品/强化.txt"
    {
        bail!("equipment-enhancement source metadata is inconsistent");
    }
    if source.life_skills.len() != 13 {
        bail!("life-skill catalogue is incomplete");
    }
    for skill in &source.life_skills {
        if skill.name.is_empty()
            || skill.file_stem.is_empty()
            || !matches!(skill.function, 19 | 20)
            || skill.max_level != SOURCE_LIFE_SKILL_CAP
            || skill.source.path.is_empty()
            || skill.source.sha256.len() != 64
            || skill.craft_actions.iter().any(|action| *action > 8)
        {
            bail!("life-skill '{}' has invalid source metadata", skill.name);
        }
    }
    for recipe in &source.recipes {
        if recipe.action > 9
            || recipe.operation != SOURCE_OPERATION_NAMES[usize::from(recipe.action)]
            || recipe.source_line == 0
            || recipe.output.quantity != 1
            || recipe.ingredients.is_empty()
            || recipe.ingredients.iter().any(|row| row.quantity == 0)
        {
            bail!("crafting recipe '{}' is malformed", recipe.source_section);
        }
        validate_reference(&recipe.output.item, items)?;
        for ingredient in &recipe.ingredients {
            validate_reference(&ingredient.item, items)?;
        }
        let resolved =
            recipe.output.item.available && recipe.ingredients.iter().all(|row| row.item.available);
        if recipe.available != resolved {
            bail!(
                "crafting recipe '{}' availability is inconsistent",
                recipe.source_section
            );
        }
    }
    for rule in &source.decomposition {
        if rule.source_line == 0 || rule.outputs_in_roll_order.is_empty() {
            bail!("decomposition rule '{}' is malformed", rule.source_section);
        }
        validate_reference(&rule.input, items)?;
        for output in &rule.outputs_in_roll_order {
            validate_reference(&output.item, items)?;
            if output.quantity == 0 || output.odds_out_of_10000 > 10_000 {
                bail!(
                    "decomposition output '{}' is malformed",
                    output.item.item_name
                );
            }
        }
        if rule.available
            != (rule.input.available
                && rule
                    .outputs_in_roll_order
                    .iter()
                    .all(|row| row.item.available))
        {
            bail!(
                "decomposition rule '{}' availability is inconsistent",
                rule.source_section
            );
        }
    }
    for rule in &source.epuration {
        if !matches!(rule.item_kind.as_str(), "material" | "gem")
            || rule.source_section.is_empty()
            || rule.source_line == 0
            || rule.requirements_by_target_quality.len() != 4
            || rule.success_odds_percent > 100
        {
            bail!("epuration rule '{}' is malformed", rule.item_kind);
        }
    }
    for rule in &source.enchantments {
        if rule.name.is_empty()
            || rule.source_line == 0
            || rule.appearance_flag == 0
            || rule.ingredients.is_empty()
            || !rule.available
        {
            bail!("enchantment rule '{}' is malformed", rule.name);
        }
        for ingredient in &rule.ingredients {
            validate_reference(&ingredient.item, items)?;
        }
    }
    let enhancement = &source.equipment_enhancement;
    let expected_limits = [(0_u8, 0_u8), (1, 3), (2, 5), (3, 7), (4, 20)];
    if enhancement.class_limits.len() != expected_limits.len()
        || expected_limits
            .iter()
            .any(|(class, limit)| enhancement.class_limits.get(&class.to_string()) != Some(limit))
        || enhancement.rules_by_star.len() != SOURCE_EQUIPMENT_ENHANCEMENT_COUNT
    {
        bail!("equipment-enhancement rule table is incomplete");
    }
    for (star, rule) in enhancement.rules_by_star.iter().enumerate() {
        if usize::from(rule.star) != star
            || rule.gold_factor < 0
            || rule.numen_factor < 0
            || rule.gem_quantity == 0
            || !(0..=100).contains(&rule.success_percent)
            || rule.failure_regress > rule.star
        {
            bail!("equipment-enhancement rule {star} is malformed");
        }
    }
    for item_name in ["强化宝石", "强化幸运符", "强化灵符"] {
        if items.definition(item_name).is_none() {
            bail!("equipment-enhancement item '{item_name}' is unavailable");
        }
    }
    for rule in &source.refinement {
        if !matches!(rule.item_kind.as_str(), "material" | "gem" | "equipment")
            || rule.source_section.is_empty()
            || rule.source_line == 0
            || rule.gold_by_target_score.len() != 19
            || rule.numen_by_target_score.len() != 19
        {
            bail!("refinement rule '{}' is malformed", rule.item_kind);
        }
    }
    if source.sublimation.item_kind != "pet"
        || source.sublimation.source_section != "宠物"
        || source.sublimation.source_line == 0
        || source.sublimation.pet_level_by_target_score.len() != 19
        || source.sublimation.gold_by_target_score.len() != 19
        || source.sublimation.numen_by_target_score.len() != 19
    {
        bail!("sublimation rule is malformed");
    }
    Ok(())
}

pub(super) fn validate_paired_source(
    operation: &str,
    server: &SourceRecord,
    client: &SourceRecord,
    matches: bool,
) -> Result<()> {
    if operation.is_empty()
        || !matches
        || server.sha256.len() != 64
        || server.sha256 != client.sha256
        || !server.path.starts_with("Usr/GameServer/Item/")
        || !client
            .path
            .starts_with("originalxlqy2/extracted_big/shop/Shop/物品/")
    {
        bail!("crafting source pair for '{operation}' is inconsistent");
    }
    Ok(())
}

pub(super) fn validate_reference(reference: &ItemReference, items: &ItemCatalogue) -> Result<()> {
    match items.definition(&reference.item_name) {
        Some(definition) => {
            if !reference.available || reference.item_id != definition.id {
                bail!(
                    "crafting item reference '{}' is inconsistent",
                    reference.item_name
                );
            }
        }
        None => {
            if reference.available || !reference.item_id.is_empty() {
                bail!(
                    "unknown crafting item '{}' claims availability",
                    reference.item_name
                );
            }
        }
    }
    Ok(())
}
