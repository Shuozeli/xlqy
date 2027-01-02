use super::catalogue::{
    consume_at, consume_named, find_named_slot, first_craft_item, insert_craft,
    promotion_steps, refresh_wear, source_appearance_flags,
    source_honor_cost_multiplier,
};
use super::*;

pub(super) fn execute_recipe<R: Rng>(
    operation: CraftOperation,
    recipe_name: &str,
    player: &mut PlayerState,
    catalogue: &CraftingCatalogue,
    items: &ItemCatalogue,
    rng: &mut R,
) -> CraftOutcome {
    let Some(recipe) = catalogue.recipe(operation as u8, recipe_name) else {
        return CraftOutcome::failed(operation, recipe_name, "unknown-recipe");
    };
    if !recipe.available {
        return CraftOutcome::failed(operation, recipe_name, "source-recipe-unavailable");
    }
    if player.inventory.craft.iter().flatten().count() >= SOURCE_CRAFT_SLOTS {
        return CraftOutcome::failed(operation, recipe_name, "craft-container-full");
    }

    if operation as u8 <= 8 {
        let Some(skill) = player
            .skills
            .iter()
            .find(|skill| skill.name == recipe.required_skill)
        else {
            return CraftOutcome::failed(operation, recipe_name, "life-skill-not-learned");
        };
        if skill.level < recipe.required_skill_level {
            // Combined.cpp:557 / 618: equipment and medicine have their own text.
            let reason = if operation as u8 <= 4 {
                "make-skill-level-too-low"
            } else {
                "medicine-skill-level-too-low"
            };
            return CraftOutcome::failed(operation, recipe_name, reason);
        }
    }

    if operation as u8 <= 4 {
        let mut score = 0_i32;
        let mut material_count = 0_i32;
        for ingredient in &recipe.ingredients {
            let Some(index) = find_named_slot(
                &player.inventory.craft,
                &ingredient.item.item_name,
                ingredient.quantity,
            ) else {
                // Combined.cpp:586: 缺少材料%s或数量不正确.
                let reason = format!("missing-material:{}", ingredient.item.item_name);
                return CraftOutcome::failed(operation, recipe_name, &reason);
            };
            let item = player.inventory.craft[index].as_ref().expect("found item");
            if item.item_class > 3 {
                return CraftOutcome::failed(operation, recipe_name, "artifact-material");
            }
            if item.kind == 10 {
                score += item.quality + item.item_class * 5;
                material_count += 1;
            }
        }
        let mut outcome = CraftOutcome::succeeded(operation, recipe_name, "made-equipment");
        for ingredient in &recipe.ingredients {
            consume_named(
                &mut player.inventory.craft,
                &ingredient.item.item_name,
                ingredient.quantity,
            );
            outcome.push_consumed(&ingredient.item.item_name, ingredient.quantity);
        }
        let average = score / material_count.max(1);
        // Equipment creation performs one explicit source Wu Xing roll after
        // loading the output template.  Starting with the deterministic
        // constructor avoids consuming an extra, invisible RNG value.
        let mut output = match items.new_slot(recipe_name, 1) {
            Ok(output) => output,
            Err(_) => return CraftOutcome::failed(operation, recipe_name, "invalid-output-item"),
        };
        output.item_class = average / 5;
        output.quality = average % 5;
        output.wu_xing = WuXing::from_u8(rng.gen_range(0_u8..=5) + 1);
        output.appearance_flags = source_appearance_flags(output.item_class, rng);
        let definition = items
            .definition(recipe_name)
            .expect("validated recipe output");
        refresh_wear(&mut output, definition, true);
        if !insert_craft(player, output) {
            return CraftOutcome::failed(operation, recipe_name, "craft-container-full");
        }
        outcome.output = recipe_name.to_string();
        outcome.quantity = 1;
        let live_exp = crate::source_flags::live_exp(
            player,
            (i32::from(recipe.required_skill_level) + 1) << 1,
        );
        if let Some(skill) = player
            .skills
            .iter_mut()
            .find(|skill| skill.name == recipe.required_skill)
        {
            if skill.level.saturating_sub(recipe.required_skill_level) < 2 {
                add_live_exp(skill, live_exp);
            }
            outcome.capture_skill(Some(skill));
        }
        return outcome;
    }

    if operation as u8 <= 8 {
        // `Medicine` consumes each material as it is found, even if a later
        // source row is absent. Preserve that non-atomic source ordering.
        let mut outcome = CraftOutcome::failed(operation, recipe_name, "missing-materials");
        let mut used = 0_usize;
        let mut first_missing = None;
        for ingredient in &recipe.ingredients {
            if consume_named(
                &mut player.inventory.craft,
                &ingredient.item.item_name,
                ingredient.quantity,
            ) {
                used += 1;
                outcome.push_consumed(&ingredient.item.item_name, ingredient.quantity);
            } else if first_missing.is_none() {
                first_missing = Some(ingredient.item.item_name.clone());
            }
        }
        if used != recipe.ingredients.len() {
            // Combined.cpp:642: 缺少材料%s或数量不正确.
            if let Some(name) = first_missing {
                outcome.reason = format!("missing-material:{name}");
            }
            return outcome;
        }
        let output = match items.new_slot(recipe_name, 1) {
            Ok(output) => output,
            Err(_) => return CraftOutcome::failed(operation, recipe_name, "invalid-output-item"),
        };
        outcome.ok = true;
        outcome.reason = "made-consumable".to_string();
        outcome.output = recipe_name.to_string();
        outcome.quantity = 1;
        if player.inventory.cursor.is_none() {
            crate::inventory::record_source_item_receipt(
                &mut player.inventory,
                &output.name,
                u64::from(output.quantity),
            );
            player.inventory.cursor = Some(output);
        } else {
            outcome.floor_output = Some(output);
        }
        let live_exp =
            crate::source_flags::live_exp(player, i32::from(recipe.required_skill_level) + 1);
        if let Some(skill) = player
            .skills
            .iter_mut()
            .find(|skill| skill.name == recipe.required_skill)
        {
            if skill.level.saturating_sub(recipe.required_skill_level) < 2 {
                add_live_exp(skill, live_exp);
            }
            outcome.capture_skill(Some(skill));
        }
        return outcome;
    }

    // Generic source combine has no learned-skill or level gate.
    for ingredient in &recipe.ingredients {
        if find_named_slot(
            &player.inventory.craft,
            &ingredient.item.item_name,
            ingredient.quantity,
        )
        .is_none()
        {
            // Combined.cpp:717: 没有%s或数量不正确.
            let reason = format!("missing-item:{}", ingredient.item.item_name);
            return CraftOutcome::failed(operation, recipe_name, &reason);
        }
    }
    let mut outcome = CraftOutcome::succeeded(operation, recipe_name, "combined");
    for ingredient in &recipe.ingredients {
        consume_named(
            &mut player.inventory.craft,
            &ingredient.item.item_name,
            ingredient.quantity,
        );
        outcome.push_consumed(&ingredient.item.item_name, ingredient.quantity);
    }
    let mut output = match items.new_slot(recipe_name, 1) {
        Ok(output) => output,
        Err(_) => return CraftOutcome::failed(operation, recipe_name, "invalid-output-item"),
    };
    if let Some(definition) = items.definition(recipe_name) {
        refresh_wear(&mut output, definition, true);
    }
    if !insert_craft(player, output) {
        return CraftOutcome::failed(operation, recipe_name, "craft-container-full");
    }
    outcome.output = recipe_name.to_string();
    outcome.quantity = 1;
    outcome
}

pub(super) fn decompose<R: Rng>(
    operation: CraftOperation,
    player: &mut PlayerState,
    catalogue: &CraftingCatalogue,
    items: &ItemCatalogue,
    rng: &mut R,
) -> CraftOutcome {
    let mut outcome = CraftOutcome::failed(operation, "", "empty-craft-container");
    if player.inventory.craft.iter().flatten().count() >= SOURCE_CRAFT_SLOTS {
        outcome.reason = "craft-container-full".to_string();
        return outcome;
    }
    let Some((index, item)) = first_craft_item(player) else {
        return outcome;
    };
    if item.kind > 6 {
        outcome.reason = "equipment-only".to_string();
        return outcome;
    }
    if i32::from(player.level) < (item.item_class + 1) * 10 {
        // Combined.cpp:664: 主角等级太低无法分解.
        outcome.reason = "decompose-player-level-too-low".to_string();
        return outcome;
    }
    if item.expires_at_day != 0 {
        outcome.reason = "dated-equipment".to_string();
        return outcome;
    }
    if item.item_class > 3 {
        outcome.reason = "artifact-equipment".to_string();
        return outcome;
    }
    let input = item.clone();
    player.inventory.craft[index] = None;
    outcome.push_consumed(&input.name, input.quantity);
    let Some(rule) = catalogue.decomposition.get(&input.name) else {
        outcome.reason = "source-decomposition-rule-missing".to_string();
        return outcome;
    };
    // A row whose 材料N is empty (a duplicated key in 分解.txt) still draws
    // `GmRandom(1, 10000) < 机率N` with the default 机率 of 1, so it can never
    // win while the other rows keep rolling (GameMain.cpp:15022-15046).
    let named_row_unavailable = rule
        .outputs_in_roll_order
        .iter()
        .any(|row| !row.item.available && !row.item.item_name.is_empty());
    if !rule.input.available || named_row_unavailable {
        outcome.reason = "source-decomposition-rule-unavailable".to_string();
        return outcome;
    }
    outcome.ok = true;
    outcome.reason = "no-output-roll".to_string();
    for row in &rule.outputs_in_roll_order {
        let roll = rng.gen_range(1..=10_000);
        if row.item.available && roll < row.odds_out_of_10000 {
            let mut output = match items.new_slot(&row.item.item_name, row.quantity) {
                Ok(output) => output,
                Err(_) => {
                    outcome.ok = false;
                    outcome.reason = "invalid-output-item".to_string();
                    return outcome;
                }
            };
            output.item_class = input.item_class;
            output.quality = crate::items::produced_quality(output.kind, input.quality);
            if !insert_craft(player, output) {
                outcome.ok = false;
                outcome.reason = "craft-container-full".to_string();
                return outcome;
            }
            outcome.output = row.item.item_name.clone();
            outcome.quantity = row.quantity;
            outcome.reason = "decomposed".to_string();
            break;
        }
    }
    outcome
}

pub(super) fn epurate<R: Rng>(
    operation: CraftOperation,
    player: &mut PlayerState,
    catalogue: &CraftingCatalogue,
    items: &ItemCatalogue,
    rng: &mut R,
) -> CraftOutcome {
    let Some((index, item)) = first_craft_item(player) else {
        return CraftOutcome::failed(operation, "", "empty-craft-container");
    };
    let input = item.clone();
    let mut outcome = CraftOutcome::failed(operation, &input.name, "epuration-failed");
    let kind = match input.kind {
        10 => "material",
        9 => "gem",
        _ => {
            outcome.reason = "item-cannot-be-epurated".to_string();
            return outcome;
        }
    };
    if input.quality >= 4 {
        outcome.reason = "maximum-quality".to_string();
        return outcome;
    }
    let rule = catalogue
        .epuration
        .get(kind)
        .expect("validated epuration family");
    let target_quality = input.quality + promotion_steps(&input);
    let Some(required) = (input.quality + 1..=target_quality).try_fold(1_u16, |n, grade| {
        let count = *rule.requirements_by_target_quality.get(&grade.to_string())?;
        n.checked_mul(count).filter(|&cost| cost > 0)
    }) else {
        outcome.reason = "source-epuration-cost-missing".to_string();
        return outcome;
    };
    if input.quantity < required {
        outcome.reason = "material-quantity-too-low".to_string();
        return outcome;
    }
    let remainder = input.quantity % required;
    if remainder != 0 && player.inventory.craft.iter().all(Option::is_some) {
        outcome.reason = "craft-container-full".to_string();
        return outcome;
    }
    if rng.gen_range(1..=100) <= rule.success_odds_percent {
        player.inventory.craft[index] = None;
        outcome.push_consumed(&input.name, input.quantity - remainder);
        let mut upgraded = items
            .new_slot(&input.name, input.quantity / required)
            .expect("validated epuration item");
        upgraded.quality = target_quality.min(4);
        upgraded.item_class = input.item_class;
        upgraded.expires_at_day = input.expires_at_day;
        upgraded.bound = input.bound;
        insert_craft(player, upgraded);
        if remainder != 0 {
            let mut remainder = items
                .new_slot(&input.name, remainder)
                .expect("validated epuration remainder");
            remainder.quality = input.quality;
            remainder.item_class = input.item_class;
            remainder.expires_at_day = input.expires_at_day;
            remainder.bound = input.bound;
            insert_craft(player, remainder);
        }
        outcome.ok = true;
        outcome.output = input.name;
        outcome.quantity = input.quantity / required;
        outcome.reason = "epurated".to_string();
    } else {
        consume_at(&mut player.inventory.craft, index, 1);
        outcome.push_consumed(&input.name, 1);
    }
    outcome
}

pub(super) fn enchase(
    operation: CraftOperation,
    rule_name: &str,
    player: &mut PlayerState,
    catalogue: &CraftingCatalogue,
    items: &ItemCatalogue,
) -> CraftOutcome {
    let Some(rule) = catalogue.enchantments.get(rule_name) else {
        return CraftOutcome::failed(operation, rule_name, "unknown-enchantment");
    };
    let mut outcome = CraftOutcome::failed(operation, rule_name, "enchase-failed");
    if !rule.available {
        outcome.reason = "source-enchantment-unavailable".to_string();
        return outcome;
    }
    if player.level < rule.required_player_level {
        // Combined.cpp:796: 您的等级不够，无法做这类镶嵌.
        outcome.reason = "enchase-player-level-too-low".to_string();
        return outcome;
    }
    let Some(equipment_index) = player
        .inventory
        .craft
        .iter()
        .position(|slot| slot.as_ref().is_some_and(|item| item.kind <= 6))
    else {
        outcome.reason = "equipment-required".to_string();
        return outcome;
    };
    let equipment = player.inventory.craft[equipment_index]
        .as_ref()
        .expect("found equipment")
        .clone();
    let definition = items
        .definition(&equipment.name)
        .expect("validated equipment");
    let gem_max = if equipment.item_class != 0 {
        equipment.item_class * 2 + 1
    } else {
        definition.stats.gem_max
    };
    if gem_max < 1 {
        outcome.reason = "equipment-has-no-gem-slots".to_string();
        return outcome;
    }
    if equipment.item_class < 1 {
        outcome.reason = "ordinary-equipment".to_string();
        return outcome;
    }
    if i32::from(equipment.gem_count) == gem_max {
        outcome.reason = "gem-slots-full".to_string();
        return outcome;
    }
    if equipment.appearance_flags & rule.appearance_flag != 0 {
        outcome.reason = "attribute-already-present".to_string();
        return outcome;
    }

    let mut gem_count = 0_u16;
    for ingredient in &rule.ingredients {
        let Some(index) = find_named_slot(
            &player.inventory.craft,
            &ingredient.item.item_name,
            ingredient.quantity,
        ) else {
            // Combined.cpp:874: 没有%s或数量不正确.
            outcome.reason = format!("missing-item:{}", ingredient.item.item_name);
            return outcome;
        };
        let gem = player.inventory.craft[index].as_ref().expect("found gem");
        if gem.quality != equipment.quality {
            outcome.reason = "gem-quality-mismatch".to_string();
            return outcome;
        }
        if gem.item_class != equipment.item_class {
            outcome.reason = "gem-class-mismatch".to_string();
            return outcome;
        }
        gem_count = gem_count.saturating_add(ingredient.quantity);
        consume_at(&mut player.inventory.craft, index, ingredient.quantity);
        outcome.push_consumed(&ingredient.item.item_name, ingredient.quantity);
    }
    if gem_max - i32::from(equipment.gem_count) < i32::from(gem_count) {
        outcome.reason = "insufficient-gem-slots".to_string();
        return outcome;
    }
    let equipment = player.inventory.craft[equipment_index]
        .as_mut()
        .expect("equipment cannot be one of the gem rows");
    equipment.appearance_flags |= rule.appearance_flag;
    equipment.gem_count = equipment.gem_count.saturating_add(gem_count as u8);
    refresh_wear(equipment, definition, false);
    outcome.ok = true;
    outcome.output = equipment.name.clone();
    outcome.quantity = 1;
    outcome.reason = "enchased".to_string();
    outcome
}

pub(super) fn bind_item(
    operation: CraftOperation,
    player: &mut PlayerState,
    items: &ItemCatalogue,
) -> CraftOutcome {
    let Some((index, item)) = first_craft_item(player) else {
        return CraftOutcome::succeeded(operation, "", "no-item");
    };
    let item_name = item.name.clone();
    if item.bound {
        return CraftOutcome::failed(operation, &item_name, "already-bound");
    }
    // KmCombined::Master (Combined.cpp:897-901): 生命太少不能滴血认主.
    if player.life < 100 {
        return CraftOutcome::failed(operation, &item_name, "bind-life-too-low");
    }
    let Some(token_index) = player
        .inventory
        .source_ordered_bag_indices()
        .into_iter()
        .find(|index| {
            player.inventory.bag[*index]
                .as_ref()
                .is_some_and(|item| item.name == "认主符" && item.quantity >= 1)
        })
    else {
        return CraftOutcome::failed(operation, &item_name, "binding-token-missing");
    };
    let item = player.inventory.craft[index].as_mut().expect("found item");
    item.bound = true;
    let definition = items.definition(&item.name).expect("validated item");
    refresh_wear(item, definition, false);
    consume_bag_at(&mut player.inventory, token_index, 1);
    let mut outcome = CraftOutcome::succeeded(operation, &item_name, "bound");
    outcome.output = item_name;
    outcome.quantity = 1;
    outcome.push_consumed("认主符", 1);
    outcome
}

pub(super) fn source_cost(
    base: i32,
    definition: &ItemDefinition,
    item: &ItemSlot,
    level_multipliers: &HashMap<String, i32>,
    enchant_multipliers: &HashMap<String, i32>,
) -> i32 {
    let mut value = base;
    value = value.saturating_add(
        value.saturating_mul(
            *level_multipliers
                .get(&definition.requirements.level.to_string())
                .unwrap_or(&0),
        ),
    );
    value.saturating_add(
        value.saturating_mul(
            *enchant_multipliers
                .get(&item.enchant.to_string())
                .unwrap_or(&0),
        ),
    )
}

pub(super) fn refine_item(
    operation: CraftOperation,
    player: &mut PlayerState,
    catalogue: &CraftingCatalogue,
    items: &ItemCatalogue,
) -> CraftOutcome {
    let Some((index, item)) = first_craft_item(player) else {
        return CraftOutcome::succeeded(operation, "", "no-item");
    };
    let input = item.clone();
    let mut outcome = CraftOutcome::failed(operation, &input.name, "refine-failed");
    // GameMain.cpp:15396-15417 (CombRefine) texts, one reason each.
    let score = input.item_class * 5 + input.quality;
    if score >= 20 {
        outcome.reason = "refine-maximum-quality".to_string();
        return outcome;
    }
    let target = score + promotion_steps(&input);
    let level = (target - 1) * SOURCE_CLASS_LEVEL;
    if i32::from(player.level) < level {
        outcome.reason = format!("refine-player-level-too-low:{level}");
        return outcome;
    }
    if input.quantity > 1 {
        outcome.reason = "refine-single-item-required".to_string();
        return outcome;
    }
    let definition = items.definition(&input.name).expect("validated item");
    let Some((gold, numen)) = catalogue.next_refinement_cost(definition, &input) else {
        outcome.reason = "item-cannot-be-refined".to_string();
        return outcome;
    };
    // GameMain.cpp:15443 / 15455 / 15458: gold, then numen, then a zero cost.
    if i128::from(player.gold) < i128::from(gold) {
        outcome.reason = "refine-insufficient-gold".to_string();
        return outcome;
    }
    if player.numen < numen {
        outcome.reason = "insufficient-numen".to_string();
        return outcome;
    }
    if gold <= 0 || numen <= 0 {
        outcome.reason = "source-refinement-cost-missing".to_string();
        return outcome;
    }
    let item = player.inventory.craft[index].as_mut().expect("found item");
    item.item_class = target / 5;
    item.quality = target % 5;
    refresh_wear(item, definition, false);
    player.gold -= gold as u64;
    player.numen -= numen;
    outcome.ok = true;
    outcome.output = input.name;
    outcome.quantity = 1;
    outcome.reason = "refined".to_string();
    outcome
}

pub(super) fn revive_pets(
    operation: CraftOperation,
    player: &mut PlayerState,
    items: &ItemCatalogue,
) -> CraftOutcome {
    // KmCombined::Relive (Combined.cpp:1033-1046): 请放入要复活的宠物.
    if !player
        .inventory
        .craft
        .iter()
        .flatten()
        .any(|item| item.kind == 8 && item.pet_life == 0)
    {
        return CraftOutcome::failed(operation, "", "no-pet-to-revive");
    }
    let mut outcome = CraftOutcome::succeeded(operation, "", "pet-revive-complete");
    let mut changed = 0_u16;
    for slot in &mut player.inventory.craft {
        let Some(item) = slot.as_mut() else { continue };
        if item.kind != 8 || item.pet_life != 0 {
            continue;
        }
        // CombRelive (GameMain.cpp:15582) charges 2 + score per level; the
        // carried-pet merchant command RelivePet uses 1 + score instead.
        let cost = i32::from(item.pet_level)
            .saturating_mul(2 + item.quality + item.item_class * 5)
            .max(0) as u64;
        if player.gold < cost {
            outcome.reason = "insufficient-gold".to_string();
            break;
        }
        player.gold -= cost;
        let definition = items.definition(&item.name).expect("validated pet");
        item.pet_life = source_pet_life_max(item, definition, items.pet_mount_rules());
        changed += 1;
    }
    outcome.quantity = changed;
    outcome
}

pub(super) fn tame_pets(operation: CraftOperation, player: &mut PlayerState) -> CraftOutcome {
    // KmCombined::Tame (Combined.cpp:1048-1066): the first pet that needs
    // taming must be alive, and there must be one.
    let first_tameable = player
        .inventory
        .source_ordered_craft_indices()
        .into_iter()
        .filter_map(|index| player.inventory.craft[index].as_ref())
        .find(|item| item.kind == 8 && item.pet_faith < 100);
    match first_tameable {
        None => return CraftOutcome::failed(operation, "", "no-pet-to-tame"),
        Some(pet) if pet.pet_life == 0 => {
            let name = pet.name.clone();
            return CraftOutcome::failed(operation, &name, "tame-dead-pet");
        }
        Some(_) => {}
    }
    let mut outcome = CraftOutcome::succeeded(operation, "", "pet-tame-complete");
    let mut changed = 0_u16;
    for slot in &mut player.inventory.craft {
        let Some(item) = slot.as_mut() else { continue };
        if item.kind != 8 || item.pet_faith >= 100 {
            continue;
        }
        let cost = if item.pet_faith > 50 {
            (item.pet_faith - 50).saturating_mul(100)
        } else {
            100
        }
        .max(0) as u64;
        if player.gold < cost {
            outcome.reason = "insufficient-gold".to_string();
            break;
        }
        player.gold -= cost;
        item.pet_faith += 1;
        changed += 1;
    }
    outcome.quantity = changed;
    outcome
}

pub(super) fn repair_items(
    operation: CraftOperation,
    player: &mut PlayerState,
    items: &ItemCatalogue,
) -> CraftOutcome {
    // KmCombined::Repair (Combined.cpp:1068-1081): 您的物品无需修理.
    if !player
        .inventory
        .craft
        .iter()
        .flatten()
        .any(|item| item.wear < item.wear_max)
    {
        return CraftOutcome::failed(operation, "", "item-does-not-need-repair");
    }
    let mut outcome = CraftOutcome::succeeded(operation, "", "repair-complete");
    let multiplier = source_honor_cost_multiplier(player.honor_v2);
    let mut changed = 0_u16;
    for slot in &mut player.inventory.craft {
        let Some(item) = slot.as_mut() else { continue };
        if item.wear >= item.wear_max || item.wear_max <= 0 {
            continue;
        }
        let definition = items.definition(&item.name).expect("validated item");
        let mut cost = definition
            .economy
            .base_price
            .saturating_mul(item.wear_max - item.wear)
            / item.wear_max;
        cost = cost.saturating_add(cost.saturating_mul(item.item_class + 1));
        cost = cost.saturating_mul(multiplier).max(0);
        if player.gold < cost as u64 {
            outcome.reason = "insufficient-gold".to_string();
            break;
        }
        player.gold -= cost as u64;
        item.wear = item.wear_max;
        changed += 1;
    }
    outcome.quantity = changed;
    outcome
}

/// Both start and completion must refer to the sole confirmed stack. Never
/// fall through to whichever item now happens to head the craft list.
pub(crate) fn validate_destroy(player: &PlayerState, guard: u64) -> Result<(), &'static str> {
    if guard == 0 {
        return Err(crate::inventory::missing_discard_guard());
    }
    let mut stacks = player.inventory.craft.iter().flatten();
    if !stacks
        .next()
        .is_some_and(|item| item.discard_guard() == guard)
        || stacks.next().is_some()
    {
        return Err("stale-discard");
    }
    Ok(())
}

pub(super) fn destroy_item(
    operation: CraftOperation,
    player: &mut PlayerState,
    today: i32,
    guard: u64,
) -> CraftOutcome {
    if player.item_lock {
        return CraftOutcome::failed(operation, "", "item-lock");
    }
    if let Err(reason) = validate_destroy(player, guard) {
        return CraftOutcome::failed(operation, "", reason);
    }
    let Some((index, item)) = first_craft_item(player) else {
        return CraftOutcome::failed(operation, "", "stale-discard");
    };
    let input = item.clone();
    if input.cash_shop && !is_expired(&input, today) {
        return CraftOutcome::failed(operation, &input.name, "cash-shop-item-not-expired");
    }
    player.inventory.craft[index] = None;
    player
        .inventory
        .note_source_item_removed(input.source_instance_id);
    let mut outcome = CraftOutcome::succeeded(operation, &input.name, "destroyed");
    outcome.push_consumed(&input.name, input.quantity);
    outcome
}

/// Execute one completed source timer operation. The caller owns persistence
/// and floor-item publication, and supplies RNG so tests can pin roll edges.
pub fn execute<R: Rng>(
    action: u8,
    recipe: &str,
    player: &mut PlayerState,
    catalogue: &CraftingCatalogue,
    items: &ItemCatalogue,
    today: i32,
    rng: &mut R,
) -> CraftOutcome {
    execute_guarded(action, recipe, player, catalogue, items, today, rng, 0)
}

pub(crate) fn execute_guarded<R: Rng>(
    action: u8,
    recipe: &str,
    player: &mut PlayerState,
    catalogue: &CraftingCatalogue,
    items: &ItemCatalogue,
    today: i32,
    rng: &mut R,
    discard_guard: u64,
) -> CraftOutcome {
    let Some(operation) = CraftOperation::from_u8(action) else {
        return CraftOutcome {
            ok: false,
            action,
            recipe: recipe.to_string(),
            output: String::new(),
            quantity: 0,
            consumed: Vec::new(),
            reason: "invalid-craft-operation".to_string(),
            floor_output: None,
            skill_name: String::new(),
            skill_level: 0,
            skill_exp: 0,
        };
    };
    if !player.inventory.has_source_geometry() {
        return CraftOutcome::failed(operation, recipe, "invalid-inventory-geometry");
    }
    // ITEM-05: CombItem refuses every life skill while the inventory is
    // locked (Combined.cpp:309-314); 销毁 keeps CombDestroy's own check.
    if player.item_lock && operation != CraftOperation::Destroy {
        return CraftOutcome::failed(operation, recipe, "item-lock-life-skill");
    }
    // Fail closed if a forged persisted slot bypassed ITEM-001 validation.
    if player
        .inventory
        .craft
        .iter()
        .flatten()
        .chain(player.inventory.cursor.iter())
        .any(|item| items.validate_slot(item).is_err())
    {
        return CraftOutcome::failed(operation, recipe, "invalid-source-item");
    }
    match operation {
        CraftOperation::MakeHat
        | CraftOperation::MakeBracer
        | CraftOperation::MakeClothes
        | CraftOperation::MakeShoes
        | CraftOperation::MakeWeapon
        | CraftOperation::Cook
        | CraftOperation::Brew
        | CraftOperation::MakeMedicine
        | CraftOperation::MakePill
        | CraftOperation::Combine => {
            execute_recipe(operation, recipe, player, catalogue, items, rng)
        }
        CraftOperation::Decompose => decompose(operation, player, catalogue, items, rng),
        CraftOperation::Epurate => epurate(operation, player, catalogue, items, rng),
        CraftOperation::Enchase => enchase(operation, recipe, player, catalogue, items),
        CraftOperation::Bind => bind_item(operation, player, items),
        CraftOperation::Refine => refine_item(operation, player, catalogue, items),
        // Pets grow in the dungeons (owner, 2026-12-26).
        CraftOperation::Sublime => CraftOutcome::failed(operation, "", "sublimation-removed"),
        CraftOperation::RevivePet => revive_pets(operation, player, items),
        CraftOperation::TamePet => tame_pets(operation, player),
        CraftOperation::Repair => repair_items(operation, player, items),
        // Nothing is ever unidentified (owner, 2026-12-26).
        CraftOperation::Identify => CraftOutcome::failed(operation, "", "item-already-identified"),
        CraftOperation::Destroy => destroy_item(operation, player, today, discard_guard),
    }
}

