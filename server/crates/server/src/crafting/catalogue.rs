use super::operations::source_cost;
use super::validation::validate_source;
use super::*;

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SourceRecord {
    pub(crate) path: String,
    pub(crate) sha256: String,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct PairedSource {
    pub(crate) operation: String,
    pub(crate) server: SourceRecord,
    pub(crate) client: SourceRecord,
    pub(crate) client_matches_server: bool,
    pub(crate) section_occurrences: usize,
    pub(crate) effective_sections: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct CraftingSources {
    pub(crate) recipe_files: Vec<RecipeSource>,
    pub(crate) special_files: Vec<PairedSource>,
    pub(crate) equipment_enhancement: PairedSource,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct RecipeSource {
    pub(crate) action: u8,
    pub(crate) operation: String,
    pub(crate) server: SourceRecord,
    pub(crate) client: SourceRecord,
    pub(crate) client_matches_server: bool,
    pub(crate) section_occurrences: usize,
    pub(crate) effective_sections: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct CraftContract {
    pub(crate) operation_order: Vec<String>,
    pub(crate) craft_container_slots: usize,
    pub(crate) craft_delay_seconds: u8,
    pub(crate) refinement_player_level_per_score: i32,
    pub(crate) life_skill_level_cap: u8,
    pub(crate) decomposition_roll_min: u32,
    pub(crate) decomposition_roll_max: u32,
    pub(crate) decomposition_comparison: String,
    pub(crate) epuration_roll_min: u32,
    pub(crate) epuration_roll_max: u32,
    pub(crate) epuration_comparison: String,
    pub(crate) equipment_enhancement_star_cap: u8,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SourceCounts {
    pub(crate) operations: usize,
    pub(crate) life_skills: usize,
    pub(crate) recipe_section_occurrences: usize,
    pub(crate) recipes: usize,
    pub(crate) available_recipes: usize,
    pub(crate) decomposition_rules: usize,
    pub(crate) enchantment_rules: usize,
    pub(crate) equipment_enhancement_rules: usize,
    pub(crate) epuration_families: usize,
    pub(crate) refinement_families: usize,
    pub(crate) sublimation_families: usize,
    pub(crate) unavailable_recipe_outputs: usize,
    pub(crate) unavailable_materials: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct ItemReference {
    pub(crate) item_name: String,
    pub(crate) item_id: String,
    pub(crate) available: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct QuantityReference {
    #[serde(flatten)]
    pub(crate) item: ItemReference,
    pub(crate) quantity: u16,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CraftRecipe {
    pub action: u8,
    pub operation: String,
    pub(crate) source_section: String,
    pub(crate) source_line: usize,
    pub(crate) output: QuantityReference,
    pub required_skill: String,
    pub required_skill_level: u8,
    pub(crate) ingredients: Vec<QuantityReference>,
    pub(crate) available: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct DecompositionOutput {
    #[serde(flatten)]
    pub(crate) item: ItemReference,
    pub(crate) quantity: u16,
    pub(crate) odds_out_of_10000: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct DecompositionRule {
    pub(crate) source_section: String,
    pub(crate) source_line: usize,
    pub(crate) input: ItemReference,
    pub(crate) outputs_in_roll_order: Vec<DecompositionOutput>,
    pub(crate) available: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct EpurationRule {
    pub(crate) item_kind: String,
    pub(crate) source_section: String,
    pub(crate) source_line: usize,
    pub(crate) requirements_by_target_quality: HashMap<String, u16>,
    pub(crate) success_odds_percent: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct EnchantmentRule {
    pub(crate) name: String,
    pub(crate) source_line: usize,
    pub(crate) required_player_level: u8,
    pub(crate) appearance_flag: u32,
    pub(crate) ingredients: Vec<QuantityReference>,
    pub(crate) available: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct EquipmentEnhancementRule {
    pub(crate) star: u8,
    pub(crate) gold_factor: i32,
    pub(crate) numen_factor: i32,
    pub(crate) gem_quantity: u16,
    pub(crate) success_percent: i32,
    pub(crate) failure_regress: u8,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct EquipmentEnhancement {
    pub(crate) class_limits: HashMap<String, u8>,
    pub(crate) rules_by_star: Vec<EquipmentEnhancementRule>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct RefinementRule {
    pub(crate) item_kind: String,
    pub(crate) source_section: String,
    pub(crate) source_line: usize,
    pub(crate) gold_by_target_score: HashMap<String, i32>,
    pub(crate) numen_by_target_score: HashMap<String, i32>,
    pub(crate) level_multipliers: HashMap<String, i32>,
    pub(crate) enchant_multipliers: HashMap<String, i32>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SublimationRule {
    pub(crate) item_kind: String,
    pub(crate) source_section: String,
    pub(crate) source_line: usize,
    pub(crate) pet_level_by_target_score: HashMap<String, u8>,
    pub(crate) gold_by_target_score: HashMap<String, i32>,
    pub(crate) numen_by_target_score: HashMap<String, i32>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct LifeSkillDefinition {
    pub(crate) name: String,
    pub(crate) file_stem: String,
    pub(crate) function: i32,
    pub(crate) max_level: u8,
    pub(crate) craft_actions: Vec<u8>,
    pub(crate) source: SourceRecord,
}

#[derive(Debug, Deserialize)]
pub(crate) struct SourceCraftingFile {
    pub(crate) schema_version: u8,
    pub(crate) contract: CraftContract,
    pub(crate) sources: CraftingSources,
    pub(crate) life_skills: Vec<LifeSkillDefinition>,
    pub(crate) recipes: Vec<CraftRecipe>,
    pub(crate) decomposition: Vec<DecompositionRule>,
    pub(crate) epuration: Vec<EpurationRule>,
    pub(crate) enchantments: Vec<EnchantmentRule>,
    pub(crate) equipment_enhancement: EquipmentEnhancement,
    pub(crate) refinement: Vec<RefinementRule>,
    pub(crate) sublimation: SublimationRule,
    pub(crate) counts: SourceCounts,
}

#[derive(Debug, Default)]
pub struct CraftingCatalogue {
    pub(super) recipes: HashMap<(u8, String), CraftRecipe>,
    pub(super) decomposition: HashMap<String, DecompositionRule>,
    pub(super) epuration: HashMap<String, EpurationRule>,
    pub(super) enchantments: HashMap<String, EnchantmentRule>,
    pub(super) equipment_enhancement: Option<EquipmentEnhancement>,
    pub(super) refinement: HashMap<String, RefinementRule>,
    pub(super) sublimation: Option<SublimationRule>,
    // Validated at load (exactly 13 source life skills); read only by the
    // catalogue-count tests until a life-skill command consumes it.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) life_skills: HashMap<String, LifeSkillDefinition>,
    /// How far pets go (`crate::pet_rules`); it may change while the game runs.
    pub(super) pet_star_limit: AtomicU8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CraftIngredientDefinition {
    pub item_id: String,
    pub item_name: String,
    pub quantity: u16,
    pub available: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CraftRecipeDefinition {
    pub action: u8,
    pub operation: String,
    pub recipe: String,
    pub output_item_id: String,
    pub output_item_name: String,
    pub output_quantity: u16,
    pub required_skill: String,
    pub required_skill_level: u8,
    pub ingredients: Vec<CraftIngredientDefinition>,
    pub available: bool,
}

impl CraftingCatalogue {
    /// How many stars a pet may be enhanced to. The class limits still count.
    pub fn pet_star_limit(&self) -> u8 {
        self.pet_star_limit.load(Ordering::Relaxed)
    }

    pub(crate) fn limit_pet_stars(&self, most: u8) {
        self.pet_star_limit.store(most, Ordering::Relaxed);
    }

    pub fn load(data_root: &Path, items: &ItemCatalogue) -> Result<Self> {
        let path = data_root.join(crate::world_tables_fbs::WORLD_TABLES_FILE);
        let raw = std::fs::read(&path)
            .with_context(|| format!("read crafting catalogue {}", path.display()))?;
        let source = crate::world_tables_fbs::crafting::decode_crafting(&raw)
            .with_context(|| format!("decode crafting catalogue {}", path.display()))?;
        validate_source(&source, items)?;
        let mut recipes: recipe_fixes::Recipes = source
            .recipes
            .into_iter()
            .map(|recipe| ((recipe.action, recipe.source_section.clone()), recipe))
            .collect();
        recipe_fixes::load(data_root, &mut recipes, items)?;
        if let Some(((_, name), _)) = recipes.iter().find(|(_, recipe)| !recipe.available) {
            bail!("crafting recipe '{name}' is still unavailable after the recipe fixes");
        }

        Ok(Self {
            recipes,
            decomposition: source
                .decomposition
                .into_iter()
                .map(|rule| (rule.source_section.clone(), rule))
                .collect(),
            epuration: source
                .epuration
                .into_iter()
                .map(|rule| (rule.item_kind.clone(), rule))
                .collect(),
            enchantments: source
                .enchantments
                .into_iter()
                .map(|rule| (rule.name.clone(), rule))
                .collect(),
            equipment_enhancement: Some(EquipmentEnhancement {
                rules_by_star: enhancement_rules::load(data_root)?,
                ..source.equipment_enhancement
            }),
            refinement: source
                .refinement
                .into_iter()
                .map(|rule| (rule.item_kind.clone(), rule))
                .collect(),
            sublimation: Some(source.sublimation),
            life_skills: source
                .life_skills
                .into_iter()
                .map(|skill| (skill.name.clone(), skill))
                .collect(),
            pet_star_limit: AtomicU8::new(SOURCE_EQUIPMENT_ENHANCEMENT_STAR_CAP),
        })
    }

    pub fn len(&self) -> usize {
        self.recipes.len()
            + self.decomposition.len()
            + self.enchantments.len()
            + self
                .equipment_enhancement
                .as_ref()
                .map_or(0, |rules| rules.rules_by_star.len())
            + self.epuration.len()
            + self.refinement.len()
            + usize::from(self.sublimation.is_some())
    }

    pub fn recipe(&self, action: u8, name: &str) -> Option<&CraftRecipe> {
        self.recipes.get(&(action, name.to_string()))
    }

    /// Stable one-shot projection for the FlatBuffers login catalogue.
    pub fn recipe_definitions(&self) -> Vec<CraftRecipeDefinition> {
        let mut rows = self
            .recipes
            .iter()
            .map(|((_, name), recipe)| CraftRecipeDefinition {
                action: recipe.action,
                operation: recipe.operation.clone(),
                recipe: name.clone(),
                output_item_id: recipe.output.item.item_id.clone(),
                output_item_name: recipe.output.item.item_name.clone(),
                output_quantity: recipe.output.quantity,
                required_skill: recipe.required_skill.clone(),
                required_skill_level: recipe.required_skill_level,
                ingredients: recipe
                    .ingredients
                    .iter()
                    .map(|ingredient| CraftIngredientDefinition {
                        item_id: ingredient.item.item_id.clone(),
                        item_name: ingredient.item.item_name.clone(),
                        quantity: ingredient.quantity,
                        available: ingredient.item.available,
                    })
                    .collect(),
                available: recipe.available && recipe.output.item.available,
            })
            .collect::<Vec<_>>();
        rows.sort_by(|left, right| {
            left.action
                .cmp(&right.action)
                .then_with(|| left.recipe.cmp(&right.recipe))
        });
        rows
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CraftOutcome {
    pub ok: bool,
    pub action: u8,
    pub recipe: String,
    pub output: String,
    pub quantity: u16,
    pub consumed: Vec<String>,
    pub reason: String,
    /// Medicine output when the source cursor was already occupied.
    pub floor_output: Option<ItemSlot>,
    pub skill_name: String,
    pub skill_level: u8,
    pub skill_exp: i32,
}

impl CraftOutcome {
    pub(super) fn failed(operation: CraftOperation, recipe: &str, reason: &str) -> Self {
        Self {
            ok: false,
            action: operation as u8,
            recipe: recipe.to_string(),
            output: String::new(),
            quantity: 0,
            consumed: Vec::new(),
            reason: reason.to_string(),
            floor_output: None,
            skill_name: String::new(),
            skill_level: 0,
            skill_exp: 0,
        }
    }

    pub(super) fn succeeded(operation: CraftOperation, recipe: &str, reason: &str) -> Self {
        let mut value = Self::failed(operation, recipe, reason);
        value.ok = true;
        value
    }

    pub(super) fn push_consumed(&mut self, name: &str, quantity: u16) {
        self.consumed.push(format!("{name}×{quantity}"));
    }

    pub(super) fn capture_skill(&mut self, skill: Option<&SkillEntry>) {
        if let Some(skill) = skill {
            self.skill_name = skill.name.clone();
            self.skill_level = skill.level;
            self.skill_exp = skill.exp;
        }
    }
}


/// 升华 is gone (owner, 2026-12-26); clients up to 3.0.2 still show its button.
pub(crate) fn sublimation_removed() -> &'static str {
    xlqy3_shared::tr!("宠物升华已经取消。去灵兽谷打兽魂石，可以提升宠物资质")
}

/// The 炼化 confirm the original client builds before it starts the
/// operation (`KmCombined::CheckRefine`, Combined.cpp:
/// 1187-1282), or its refusal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CostPrompt {
    /// `炼化%s需要金钱%d，元神%d。确定开始炼化吗？`
    Confirm(String),
    /// A refusal that stops before the confirm.
    Refuse(String),
}

impl CraftingCatalogue {
    /// One 分解.txt roll for `name` outside the 生活技能 box (一键分解 /
    /// 自动回收): `None` when the item has no available rule, `Some(None)`
    /// when no row won, as in [`decompose`].
    pub(crate) fn decomposition_roll<R: Rng + ?Sized>(
        &self,
        name: &str,
        rng: &mut R,
    ) -> Option<Option<(String, u16)>> {
        let rule = self.decomposition.get(name)?;
        let named_row_unavailable = rule
            .outputs_in_roll_order
            .iter()
            .any(|row| !row.item.available && !row.item.item_name.is_empty());
        if !rule.input.available || named_row_unavailable {
            return None;
        }
        for row in &rule.outputs_in_roll_order {
            let roll = rng.gen_range(1..=10_000);
            if row.item.available && roll < row.odds_out_of_10000 {
                return Some(Some((row.item.item_name.clone(), row.quantity)));
            }
        }
        Some(None)
    }

    /// Whether `name` has an available 分解.txt rule.
    pub(crate) fn decomposable(&self, name: &str) -> bool {
        self.decomposition.get(name).is_some_and(|rule| {
            rule.input.available
                && !rule
                    .outputs_in_roll_order
                    .iter()
                    .any(|row| !row.item.available && !row.item.item_name.is_empty())
        })
    }

    /// The cost confirm of 炼化 (14) for the first craft-slot
    /// item, or `None` for another action or an empty box (the original
    /// shows nothing). The costs are the ones `refine_item` charges; every
    /// other gate is checked when the operation runs.
    pub fn cost_prompt(
        &self,
        action: u8,
        player: &PlayerState,
        items: &ItemCatalogue,
    ) -> Option<CostPrompt> {
        let (_, item) = first_craft_item(player)?;
        let score = item.item_class * 5 + item.quality;
        match action {
            14 => {
                if score >= 20 {
                    return Some(CostPrompt::Refuse(
                        xlqy3_shared::tr!("此物品已经无法炼化").into(),
                    ));
                }
                let cost = items
                    .definition(&item.name)
                    .and_then(|definition| self.next_refinement_cost(definition, item));
                let Some((gold, numen)) = cost else {
                    return Some(CostPrompt::Refuse(xlqy3_shared::tr!("此物品无法炼化").into()));
                };
                // No price row for the target (score 19 → 20: 仙器极品 is the
                // last 炼化 step, 神器 only comes from drops). `refine_item`
                // would refuse the zero cost after the confirm; refuse first.
                if gold <= 0 || numen <= 0 {
                    return Some(CostPrompt::Refuse(
                        xlqy3_shared::tr!("此物品已炼化到仙器极品，不能再炼化").into(),
                    ));
                }
                let name = &item.name;
                Some(CostPrompt::Confirm(
                    xlqy3_shared::tr!(
                        fmt "炼化{name}需要金钱{gold}，元神{numen}。确定开始炼化吗？"
                    )
                    .into(),
                ))
            }
            15 => Some(CostPrompt::Refuse(sublimation_removed().into())),
            _ => None,
        }
    }

    pub(super) fn next_refinement_cost(
        &self,
        definition: &ItemDefinition,
        item: &ItemSlot,
    ) -> Option<(i32, i32)> {
        let score = item.item_class * 5 + item.quality;
        let mut total = (0_i32, 0_i32);
        for step in 1..=promotion_steps(item) {
            let (gold, numen) = self.refinement_step_cost(definition, item, score + step)?;
            if gold <= 0 || numen <= 0 {
                return Some((0, 0));
            }
            total.0 = total.0.checked_add(gold)?;
            total.1 = total.1.checked_add(numen)?;
        }
        Some(total)
    }

    /// Gold and numen of the 炼化 step to `target_score` (`m_Class × 5 +
    /// m_Quality`) for `item` read as `definition`, as `refine_item` charges
    /// it. `None` for items 炼化 does not accept.
    pub(crate) fn refinement_step_cost(
        &self,
        definition: &ItemDefinition,
        item: &ItemSlot,
        target_score: i32,
    ) -> Option<(i32, i32)> {
        let kind = refinement_kind(item.kind)?;
        let rule = self.refinement.get(kind)?;
        Some(refinement_cost(rule, definition, item, target_score))
    }
}

pub(super) fn promotion_steps(item: &ItemSlot) -> i32 {
    match (item.kind, item.quality) {
        (10, 0 | 2) => 2,
        _ => 1,
    }
}

pub(super) fn refinement_kind(kind: u8) -> Option<&'static str> {
    match kind {
        10 => Some("material"),
        9 => Some("gem"),
        0..=6 => Some("equipment"),
        _ => None,
    }
}

pub(super) fn refinement_cost(
    rule: &RefinementRule,
    definition: &ItemDefinition,
    item: &ItemSlot,
    target_score: i32,
) -> (i32, i32) {
    let key = target_score.to_string();
    let gold = source_cost(
        *rule.gold_by_target_score.get(&key).unwrap_or(&0),
        definition,
        item,
        &rule.level_multipliers,
        &rule.enchant_multipliers,
    );
    let numen = source_cost(
        *rule.numen_by_target_score.get(&key).unwrap_or(&0),
        definition,
        item,
        &rule.level_multipliers,
        &rule.enchant_multipliers,
    );
    (gold, numen)
}

pub(super) fn source_honor_cost_multiplier(honor: i32) -> i32 {
    if honor >= 20 {
        10
    } else if honor >= 10 {
        5
    } else if honor >= 3 {
        2
    } else {
        1
    }
}

pub(super) fn find_named_slot(
    slots: &xlqy3_shared::slot_pages::SlotPages,
    name: &str,
    quantity: u16,
) -> Option<usize> {
    slots.iter().position(|slot| {
        slot.as_ref()
            .is_some_and(|item| item.name == name && item.quantity >= quantity)
    })
}

pub(super) fn consume_at(slots: &mut xlqy3_shared::slot_pages::SlotPages, index: usize, quantity: u16) {
    let item = slots[index].as_mut().expect("validated source item");
    item.quantity -= quantity;
    if item.quantity == 0 {
        slots[index] = None;
    }
}

pub(crate) fn consume_bag_at(
    inventory: &mut xlqy3_shared::models::Inventory,
    index: usize,
    quantity: u16,
) {
    let item = inventory.bag[index]
        .as_mut()
        .expect("validated source carry item");
    item.quantity -= quantity;
    if item.quantity == 0 {
        let source_instance_id = item.source_instance_id;
        inventory.bag[index] = None;
        inventory.note_source_item_removed(source_instance_id);
    }
}

pub(super) fn consume_named(
    slots: &mut xlqy3_shared::slot_pages::SlotPages,
    name: &str,
    quantity: u16,
) -> bool {
    let Some(index) = find_named_slot(slots, name, quantity) else {
        return false;
    };
    consume_at(slots, index, quantity);
    true
}

/// `m_CombItem.GetHead()`: the earliest-inserted craft item, which is not
/// necessarily the lowest slot once a lower slot was freed and refilled.
pub(super) fn first_craft_item(player: &PlayerState) -> Option<(usize, &ItemSlot)> {
    let index = player.inventory.first_craft_index()?;
    player.inventory.craft[index]
        .as_ref()
        .map(|item| (index, item))
}

/// `m_CombItem.AddTail(item)`: the item occupies the first free visual slot
/// but joins the end of the source list order.
pub(super) fn insert_craft(player: &mut PlayerState, mut item: ItemSlot) -> bool {
    let Some(index) = player.inventory.craft.iter().position(Option::is_none) else {
        return false;
    };
    player.inventory.prepare_source_item_for_insert(&mut item);
    let source_instance_id = item.source_instance_id;
    player.inventory.craft[index] = Some(item);
    player
        .inventory
        .note_source_item_appended(ItemContainer::Craft, source_instance_id);
    true
}

pub(super) fn source_appearance_flags<R: Rng>(item_class: i32, rng: &mut R) -> u32 {
    let mut flags = 0_u32;
    let mut set = |minimum, maximum| flags |= 1_u32 << rng.gen_range(minimum..=maximum);
    match item_class {
        0 => set(20, 22),
        1 => {
            set(0, 3);
            set(20, 22);
        }
        2 => {
            set(0, 3);
            set(20, 22);
            set(12, 14);
            set(16, 18);
        }
        3 => {
            set(0, 3);
            set(20, 22);
            set(12, 14);
            set(16, 18);
            set(8, 10);
        }
        4 => {
            set(0, 3);
            set(20, 22);
            set(12, 14);
            set(16, 18);
            set(8, 10);
            set(4, 6);
        }
        _ => {}
    }
    flags
}

pub(super) fn refresh_wear(item: &mut ItemSlot, definition: &ItemDefinition, refill: bool) {
    let score = if item.kind >= 11 {
        0
    } else {
        item.item_class * 5 + item.quality
    };
    let mut wear_max = definition.stats.durability_max;
    wear_max = wear_max.saturating_add(score.saturating_mul(wear_max) / 10);
    if item.bound {
        wear_max = wear_max.saturating_add(wear_max / 10);
    }
    item.wear_max = wear_max;
    if refill {
        item.wear = wear_max;
    } else {
        item.wear = item.wear.min(wear_max);
    }
}

/// `pet_mount`: the 宠物资质 rules (`ItemCatalogue::pet_mount_rules`).
pub(crate) fn source_pet_life_max(
    item: &ItemSlot,
    definition: &ItemDefinition,
    pet_mount: Option<&crate::pet_mount::PetMountRules>,
) -> i32 {
    let mut life = definition.stats.life;
    life += i32::from(item.pet_level) * life * 10 / 100;
    let score = item.item_class * 5 + item.quality;
    life += score * life / 10;
    if item.bound {
        life += life / 10;
    }
    if item.item_class != 0 {
        life += life * item.item_class / 5;
    }
    if item.enchant > 0 {
        life = (life as f32 * 1.15_f32.powi(i32::from(item.enchant))) as i32;
    }
    // 宠物资质 (remake progression) raises the maximum the same way it raises
    // the live pet's derived life (`pet_mount::apply_item_bonus`).
    if item.pet_aptitude > 0 {
        if let Some(rules) = pet_mount {
            let pct = i64::from(rules.aptitude_bonus_pct(item.pet_aptitude));
            life = (i64::from(life) * (100 + pct) / 100).min(i64::from(i32::MAX)) as i32;
        }
    }
    life.max(0)
}

pub(crate) fn add_live_exp(skill: &mut SkillEntry, amount: i32) {
    if skill.level >= SOURCE_LIFE_SKILL_CAP {
        return;
    }
    let level = i32::from(skill.level) + 1;
    let maximum = 50 * level * level;
    if skill.exp < maximum {
        skill.exp = skill.exp.saturating_add(amount).min(maximum);
    }
}

