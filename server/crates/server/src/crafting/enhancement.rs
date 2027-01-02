use super::catalogue::first_craft_item;
use super::*;

/// Batch-4 赛季 reward: a failed 强化 consumes one and keeps the star.
pub(crate) const STAR_GUARD_ITEM: &str = "强化保护";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceEquipmentEnhancementOutcome {
    pub changed: bool,
    pub success: Option<bool>,
    pub item_name: String,
    pub star_before: u8,
    pub star_after: u8,
    pub gold_spent: u64,
    pub numen_spent: i32,
    pub gem_quantity: u16,
    pub luck_charm_consumed: bool,
    pub protection_charm_consumed: bool,
    /// 强化保护 (batch 4) kept the star of a failed attempt.
    pub star_guard_consumed: bool,
    pub messages: Vec<String>,
    pub audit_detail: Option<String>,
}

impl SourceEquipmentEnhancementOutcome {
    fn no_item() -> Self {
        Self {
            changed: false,
            success: None,
            item_name: String::new(),
            star_before: 0,
            star_after: 0,
            gold_spent: 0,
            numen_spent: 0,
            gem_quantity: 0,
            luck_charm_consumed: false,
            protection_charm_consumed: false,
            star_guard_consumed: false,
            messages: Vec::new(),
            audit_detail: None,
        }
    }

    fn rejected(item_name: String, star: u8, message: &str) -> Self {
        let mut value = Self::no_item();
        value.item_name = item_name;
        value.star_before = star;
        value.star_after = star;
        value.messages.push(message.to_string());
        value
    }
}

impl CraftingCatalogue {
    /// Execute `TMainForm::EnhanceSpcItem` for the first source craft-slot
    /// item, with the costs and chances from the enhancement rules table.
    pub fn enhance_source_equipment<R: Rng>(
        &self,
        player: &mut PlayerState,
        items: &ItemCatalogue,
        today: i32,
        rng: &mut R,
    ) -> Result<SourceEquipmentEnhancementOutcome> {
        let Some((craft_index, selected)) = first_craft_item(player) else {
            return Ok(SourceEquipmentEnhancementOutcome::no_item());
        };
        let selected = selected.clone();
        let definition = items
            .validate_slot(&selected)
            .context("EnhanceItem selected an invalid source item")?;
        let item_name = selected.name.clone();
        let star = selected.enchant;
        if !definition.kind.equipment {
            return Ok(SourceEquipmentEnhancementOutcome::rejected(
                item_name,
                star,
                xlqy3_shared::tr!("当前物品无法强化"),
            ));
        }

        let global_cap = if selected.kind == crate::item_commands::SOURCE_PET_KIND {
            self.pet_star_limit()
        } else {
            SOURCE_EQUIPMENT_ENHANCEMENT_STAR_CAP
        };
        if star >= global_cap {
            return Ok(SourceEquipmentEnhancementOutcome::rejected(
                item_name,
                star,
                xlqy3_shared::tr!("装备强化次数已经达到上限"),
            ));
        }
        // `m_Level` after `LoadItemData`: the catalogue level for equipment,
        // but for a pet the faith-adjusted pet level (never below 1), so a
        // pet whose catalogue level is 0 is still enhanceable.
        let item_level = source_enhancement_item_level(&selected, definition);
        if item_level == 0 || selected.item_class == 0 {
            return Ok(SourceEquipmentEnhancementOutcome::rejected(
                item_name,
                star,
                xlqy3_shared::tr!("零级装备和凡器装备不能强化"),
            ));
        }

        let rules = self
            .equipment_enhancement
            .as_ref()
            .context("equipment-enhancement rules are unavailable")?;
        let class_limit = rules
            .class_limits
            .get(&selected.item_class.to_string())
            .copied()
            .unwrap_or(0);
        if star >= class_limit {
            return Ok(SourceEquipmentEnhancementOutcome::rejected(
                item_name,
                star,
                xlqy3_shared::tr!("装备强化次数已经达到上限"),
            ));
        }
        let rule = rules
            .rules_by_star
            .get(usize::from(star))
            .filter(|rule| rule.star == star)
            .context("equipment-enhancement star rule is unavailable")?;

        const GEM: &str = "强化宝石";
        if carried::held(player, GEM, u64::from(rule.gem_quantity), today) == 0 {
            return Ok(SourceEquipmentEnhancementOutcome::rejected(
                item_name,
                star,
                xlqy3_shared::tr!("强化宝石数量不足"),
            ));
        }
        let (gold_cost, numen_cost) =
            enhancement_attempt_cost(rule, item_level, selected.item_class)?;
        if player.gold < gold_cost {
            return Ok(SourceEquipmentEnhancementOutcome::rejected(
                item_name,
                star,
                xlqy3_shared::tr!("强化所需金钱不足"),
            ));
        }
        if player.numen < numen_cost {
            return Ok(SourceEquipmentEnhancementOutcome::rejected(
                item_name,
                star,
                xlqy3_shared::tr!("强化所需元神不足"),
            ));
        }

        anyhow::ensure!(
            carried::take(player, GEM, rule.gem_quantity, today),
            "the enhancement gems are gone"
        );
        player.gold -= gold_cost;
        player.numen -= numen_cost;

        let luck_charm = carried::take(player, "强化幸运符", 1, today);
        let success_rate = rule.success_percent + if luck_charm { 10 } else { 0 };
        let rolled = rng.gen_range(1..=100) <= success_rate;
        // 强化保底 (decision 15): full pity points force a success.
        let pity =
            crate::equipment_progression::enhance_pity::guaranteed(&player.equipment_progress);
        let success = rolled || pity;
        let mut star_after = star;
        let mut messages = Vec::new();
        if pity && !rolled {
            messages
                .push(crate::equipment_progression::enhance_pity::GUARANTEED_MESSAGE.to_string());
        }
        let protection_charm_consumed;
        let mut star_guard_consumed = false;
        if success {
            star_after = star_after
                .saturating_add(1)
                .min(SOURCE_EQUIPMENT_ENHANCEMENT_STAR_CAP);
            messages.push(xlqy3_shared::tr!("恭喜你，强化成功！").to_string());
            protection_charm_consumed = false;
        } else {
            messages.push(xlqy3_shared::tr!("对不起，强化失败！").to_string());
            // 强化保护 (batch-4 赛季 reward, remake-only): a failed attempt
            // keeps its star. It is used before (and instead of) 强化灵符.
            if rule.failure_regress > 0 && carried::take(player, STAR_GUARD_ITEM, 1, today) {
                star_guard_consumed = true;
                protection_charm_consumed = false;
                messages.push(xlqy3_shared::tr!(fmt "使用1个『{STAR_GUARD_ITEM}』，本次强化不掉星。"));
            } else {
                star_after = star_after.saturating_sub(rule.failure_regress);
                // Remake fix (survey 2026-11-22): 强化灵符 only reduces a real
                // loss. The Windows host added a star after any failure that
                // found the charm, so a failed +0 (倒退 0) became +1.
                protection_charm_consumed =
                    rule.failure_regress > 0 && carried::take(player, "强化灵符", 1, today);
                if protection_charm_consumed {
                    star_after = star_after.saturating_add(1);
                    messages.push(xlqy3_shared::tr!("使用1张『强化灵符』，失败损失减少1步。").to_string());
                }
            }
        }
        crate::equipment_progression::enhance_pity::record(
            &mut player.equipment_progress,
            success,
            u32::try_from(rule.success_percent).unwrap_or(0),
        );
        if !success {
            messages.push(crate::equipment_progression::enhance_pity::status_message(
                &player.equipment_progress,
            ));
        }

        player.inventory.craft[craft_index]
            .as_mut()
            .expect("selected source craft item disappeared")
            .enchant = star_after;
        let outcome = SourceEquipmentEnhancementOutcome {
            changed: true,
            success: Some(success),
            item_name: item_name.clone(),
            star_before: star,
            star_after,
            gold_spent: gold_cost,
            numen_spent: numen_cost,
            gem_quantity: rule.gem_quantity,
            luck_charm_consumed: luck_charm,
            protection_charm_consumed,
            star_guard_consumed,
            messages,
            audit_detail: Some(xlqy3_shared::tr!(
                "强化{}，物品={},次数={}",
                if success { xlqy3_shared::tr!("成功") } else { xlqy3_shared::tr!("失败") },
                item_name,
                if success || star_guard_consumed {
                    star_after
                } else {
                    star.saturating_sub(rule.failure_regress)
                },
            )),
        };
        Ok(outcome)
    }
}


fn source_enhancement_item_level(item: &ItemSlot, definition: &ItemDefinition) -> i32 {
    if item.kind == crate::item_commands::SOURCE_PET_KIND {
        crate::pets::source_item_level(item)
    } else {
        i32::from(definition.requirements.level)
    }
}

fn enhancement_attempt_cost(
    rule: &EquipmentEnhancementRule,
    item_level: i32,
    item_class: i32,
) -> Result<(u64, i32)> {
    let level = i64::from(item_level);
    let item_class = i64::from(item_class);
    let gold_cost = i64::from(rule.gold_factor)
        .checked_mul(level)
        .and_then(|value| value.checked_mul(item_class))
        .context("equipment-enhancement gold cost overflow")?;
    let gold_cost =
        u64::try_from(gold_cost).context("equipment-enhancement gold cost is negative")?;
    let numen_cost = i64::from(rule.numen_factor)
        .checked_mul(level)
        .and_then(|value| value.checked_mul(item_class))
        .context("equipment-enhancement numen cost overflow")?;
    let numen_cost =
        i32::try_from(numen_cost).context("equipment-enhancement numen cost outside i32")?;
    Ok((gold_cost, numen_cost))
}

/// The 强化 confirmation the original client builds before it runs the
/// enhancement (`KmCombined::EnhanceItem`, GameClient Combined.cpp:1299-1319).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceEnhancementPrompt {
    /// The step being attempted: `m_Star + 1`.
    pub step: u16,
    pub gem_quantity: u16,
    pub gold: u64,
    pub numen: i32,
    pub success_percent: i32,
    pub failure_regress: u8,
}

impl SourceEnhancementPrompt {
    /// `第%d步强化需要消耗：强化宝石%d颗；金钱%d两；元神%d个；成功概率%d％，若失败倒退%d步；确定开始强化吗？`
    pub fn sentence(&self) -> String {
        let Self {
            step,
            gem_quantity,
            gold,
            numen,
            success_percent,
            failure_regress,
        } = self;
        xlqy3_shared::tr!(
            fmt "第{step}步强化需要消耗：强化宝石{gem_quantity}颗；金钱{gold}两；元神{numen}个；成功概率{success_percent}％，若失败倒退{failure_regress}步；确定开始强化吗？"
        )
    }
}


impl CraftingCatalogue {
    /// The confirmation for the first craft-slot item, or `None` when the
    /// 生活技能 box is empty (EnhanceItem returns before ShowMessage). Like the
    /// original, it only reads the table: every gate (class, level, star cap,
    /// gem, gold and numen) is checked when the enhancement runs. A star with
    /// no table row uses the client ini defaults (`GetInt(..., 1/1000/500/0/0)`).
    pub fn enhance_source_equipment_prompt(
        &self,
        player: &PlayerState,
        items: &ItemCatalogue,
    ) -> Result<Option<SourceEnhancementPrompt>> {
        let Some((_, selected)) = first_craft_item(player) else {
            return Ok(None);
        };
        let definition = items
            .validate_slot(selected)
            .context("EnhanceItem selected an invalid source item")?;
        let star = selected.enchant;
        let rule = self
            .equipment_enhancement
            .as_ref()
            .and_then(|rules| rules.rules_by_star.get(usize::from(star)))
            .filter(|rule| rule.star == star)
            .cloned()
            .unwrap_or(EquipmentEnhancementRule {
                star,
                gold_factor: 1000,
                numen_factor: 500,
                gem_quantity: 1,
                success_percent: 0,
                failure_regress: 0,
            });
        let item_level = source_enhancement_item_level(selected, definition);
        let (gold, numen) = enhancement_attempt_cost(&rule, item_level, selected.item_class)?;
        Ok(Some(SourceEnhancementPrompt {
            step: u16::from(star) + 1,
            gem_quantity: rule.gem_quantity,
            gold,
            numen,
            success_percent: rule.success_percent,
            failure_regress: rule.failure_regress,
        }))
    }

    /// Gold and numen of the 强化 attempt that takes `item_class` equipment
    /// from `star` to `star + 1`, as `enhance_source_equipment` charges it.
    pub(crate) fn enhancement_attempt_cost(
        &self,
        definition: &ItemDefinition,
        item_class: i32,
        star: u8,
    ) -> Result<(u64, i32)> {
        let rule = self
            .equipment_enhancement
            .as_ref()
            .and_then(|rules| rules.rules_by_star.get(usize::from(star)))
            .filter(|rule| rule.star == star)
            .context("equipment-enhancement star rule is unavailable")?;
        enhancement_attempt_cost(rule, i32::from(definition.requirements.level), item_class)
    }

    // A material promotion can span two price rows. Quote and debit the
    // same total, and never skip a missing price at the end of the table.
}
