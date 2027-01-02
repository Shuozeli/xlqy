//! Source-backed item identity and template catalogue.
//!
//! The selected Windows server keys items by the effective section name in
//! `Data/ItemList.txt`.  This module loads the lossless generated catalogue,
//! validates the selected-build contract, and provides the only trusted path
//! for resolving a display name into source kind/requirements/stack rules.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use anyhow::{bail, Context, Result};
use rand::Rng;
use xlqy3_shared::models::ItemSlot;
use xlqy3_shared::proto::wrapper::xlqy3::proto as p;
use xlqy3_shared::wu_xing::WuXing;

pub const SOURCE_ITEM_COUNT: usize = 2_114;
pub const SOURCE_SECTION_COUNT: usize = 2_118;
pub const SOURCE_STACK_LIMIT: u16 = xlqy3_shared::models::ITEM_STACK_LIMIT;
pub const SOURCE_STACKABLE_KIND_MIN: u8 = 9;
pub const SOURCE_EQUIPMENT_KIND_MAX: u8 = 8;
pub const SOURCE_TASK_KIND: u8 = 14;
pub const SELECTED_SERVER_ITEM_SHA256: &str =
    "ba2ee7e2490dae83b8251d32b5a81afb751335c917e74b59f2adbe4cf5072cd3";
pub const SELECTED_CLIENT_ITEM_SHA256: &str =
    "e0119f3321c2479e4319ed34553e4d8230371ba058ca94ff4e519db0580c2345";

/// Selected-server `ItemLog` predicate.
///
/// `Usr/GameServer/GameServer.inc` contains the complete `[物品记录]`
/// section for this build, and every explicit name is disabled (`=0`).
/// Consequently only cash-shop provenance, class, and star can make a source
/// item-log attempt durable.
pub(crate) fn source_item_loggable(item: &ItemSlot) -> bool {
    item.cash_shop || item.item_class >= 3 || item.enchant >= 3
}

/// The three distinct constructors used by the selected server's NPC death
/// path. They share table rolling but do not initialize identical instances.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceNpcDropKind {
    Specific,
    Common,
    Task,
}

const SOURCE_KIND_NAMES: [&str; 16] = [
    "hat",
    "adornment",
    "ring",
    "bracer",
    "clothes",
    "shoes",
    "weapon",
    "mount",
    "pet",
    "gem",
    "material",
    "food",
    "pet_food",
    "charm",
    "task",
    "object",
];

/// Source names whose `ImgFile` values already include `.img`.
///
/// The selected client removes the first extension before appending the
/// inventory-state suffix. Keeping these bindings in the runtime contract
/// prevents a pre-normalization catalogue from being paired with the current
/// asset registry, which would otherwise produce valid item rows whose icon
/// IDs can never resolve.
const EXTENSION_NORMALIZED_VISUAL_BINDINGS: [(&str, &str); 7] = [
    ("荧光点点", "item-visual/d7ca3f81fd986e2e"),
    ("鸾凤合鸣", "item-visual/b1e0ba898935049e"),
    ("雪纷飞", "item-visual/f36b052cae0aa36a"),
    ("桃舞飘香", "item-visual/437ea589180f3c50"),
    ("星光灿烂", "item-visual/03f1901deb10e372"),
    ("心心相印", "item-visual/bea5c9197519594f"),
    ("龙凤两仪", "item-visual/ec29f4846f9b0f7e"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemKindDefinition {
    pub source_id: u8,
    pub name: String,
    pub equipment: bool,
    pub equip_slot: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemRequirements {
    pub gender: i32,
    pub profession: i32,
    pub level: i32,
    pub numen: i32,
    pub strength: i32,
    pub celerity: i32,
    pub body: i32,
    pub soul: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemEconomy {
    pub base_price: i32,
    pub general_shop_can_sell: bool,
    pub player_sale_identified_divisor: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemStats {
    pub attack: [i32; 6],
    pub defend: [i32; 6],
    pub accuracy: i32,
    pub dodge: i32,
    pub life: i32,
    pub thew: i32,
    pub mana: i32,
    pub luck: i32,
    pub restore: [i32; 4],
    pub fetch: [i32; 4],
    pub enhance: [i32; 4],
    pub durability_max: i32,
    pub gem_max: i32,
    pub speed: i32,
    pub suit: i32,
    pub hurt_max: i32,
    pub unit_hurt: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemStackRules {
    pub enabled: bool,
    pub limit: u16,
    pub merge_keys: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemBehavior {
    pub use_kind: String,
    pub script_file: Option<String>,
    /// Exact value from the selected client's `Shop/UseItem.txt`. Absence
    /// means `KmEquip::UseItem` never sends a task/object use request. A
    /// nonzero value only requested an optimistic client decrement; durable
    /// consumption is still decided by the server item script.
    pub client_use_mode: Option<i32>,
    pub duration_seconds: i32,
    pub stack: ItemStackRules,
    pub source_flags: u8,
    pub can_drop: bool,
    pub can_trade: bool,
    pub can_player_sell: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemSourceLocation {
    pub server_line: usize,
    pub client_line: usize,
    pub occurrence_lines: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemInstanceFileDefaults {
    pub class: i32,
    pub quality: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemDefinition {
    pub id: String,
    pub name: String,
    pub source_order: usize,
    pub source: ItemSourceLocation,
    pub kind: ItemKindDefinition,
    pub equip_id: i32,
    pub requirements: ItemRequirements,
    pub economy: ItemEconomy,
    pub stats: ItemStats,
    pub behavior: ItemBehavior,
    pub instance_defaults_in_source_file: ItemInstanceFileDefaults,
    pub visual_asset_id: String,
    pub image_base: String,
    pub sound_file: String,
    pub sound_source: Option<String>,
    pub sound_source_sha256: Option<String>,
    pub description: String,
    pub source_fields: HashMap<String, String>,
}

struct SourceItemFile {
    schema_version: u8,
    source_sections: usize,
    effective_items: usize,
    duplicate_section_occurrences: usize,
    resolved_sound_files: usize,
    server_item_list: String,
    server_item_list_sha256: String,
    client_item_list: String,
    client_item_list_sha256: String,
    duplicate_policy: String,
    kind_names: Vec<String>,
    visual_asset_ids: Vec<String>,
    items: Vec<ItemDefinition>,
}

#[derive(Debug, Default)]
pub struct ItemCatalogue {
    definitions: Vec<ItemDefinition>,
    by_name: HashMap<String, usize>,
    by_id: HashMap<String, usize>,
    /// Section names of the server `ShopItem.txt` (`m_ShopItem`). The shop
    /// catalogue registers them once when it loads against this catalogue.
    /// Trades and stall purchases set `m_IbFlag` on any listed item.
    cash_shop_names: std::sync::OnceLock<HashSet<String>>,
    /// Level-scaled restore floor (the versioned potion scaling declaration),
    /// validated against this catalogue when it loads.
    potion_scaling: crate::potion_scaling::PotionScaling,
    /// 宠物资质 / 坐骑升阶 rules (the pet/mount declaration), validated
    /// against this catalogue and attached at start-up; they change the
    /// derived stats of pets and mounts.
    pet_mount: Option<std::sync::Arc<crate::pet_mount::PetMountRules>>,
}

impl ItemCatalogue {
    /// Attach the pet/mount progression rules (start-up, after loading them
    /// against this catalogue).
    pub(crate) fn attach_pet_mount_rules(
        &mut self,
        rules: std::sync::Arc<crate::pet_mount::PetMountRules>,
    ) {
        self.pet_mount = Some(rules);
    }

    /// The pet/mount progression rules: none until start-up attaches them
    /// (pets and mounts then get no progression bonus); unit tests read the
    /// production declaration.
    pub(crate) fn pet_mount_rules(&self) -> Option<&crate::pet_mount::PetMountRules> {
        #[cfg(test)]
        if self.pet_mount.is_none() {
            return Some(crate::pet_mount::test_rules_shared());
        }
        self.pet_mount.as_deref()
    }

    pub fn load(data_root: &Path) -> Result<Self> {
        let path = data_root.join("items/catalogue.fbs");
        let raw = std::fs::read(&path)
            .with_context(|| format!("read item catalogue {}", path.display()))?;
        let root = flatbuffers::size_prefixed_root::<p::ItemCatalogueStorage>(&raw)
            .with_context(|| format!("verify item catalogue {}", path.display()))?;
        let source = decode_source_file(root)
            .with_context(|| format!("decode item catalogue {}", path.display()))?;
        validate_source_file(&source)?;
        let mut source = source;
        // Descriptions corrected to the remake's real grants (pinned rows).
        crate::item_description_fixes::apply(&mut source.items)?;
        // Remake-only items (versioned declaration, validated fail-closed).
        let extensions = crate::item_extensions::load(data_root, &source.items)?;
        source.items.extend(extensions);

        let mut by_name = HashMap::with_capacity(source.items.len());
        let mut by_id = HashMap::with_capacity(source.items.len());
        for (index, item) in source.items.iter().enumerate() {
            validate_definition(item, index)?;
            if by_name.insert(item.name.clone(), index).is_some() {
                bail!("item catalogue contains duplicate name '{}'", item.name);
            }
            if by_id.insert(item.id.clone(), index).is_some() {
                bail!("item catalogue contains duplicate id '{}'", item.id);
            }
        }
        let mut catalogue = Self {
            definitions: source.items,
            by_name,
            by_id,
            cash_shop_names: std::sync::OnceLock::new(),
            potion_scaling: crate::potion_scaling::PotionScaling::default(),
            pet_mount: None,
        };
        catalogue.potion_scaling =
            crate::potion_scaling::PotionScaling::load(data_root, &catalogue)?;
        Ok(catalogue)
    }

    pub fn potion_scaling(&self) -> &crate::potion_scaling::PotionScaling {
        &self.potion_scaling
    }

    /// `[life, thew, mana]` restored by one use of `definition` for a user
    /// whose current maxima are `maxima` (docs/potion-scaling-design.md).
    pub fn restore_amounts(&self, definition: &ItemDefinition, maxima: [i32; 3]) -> [i32; 3] {
        self.potion_scaling.amounts(definition, maxima)
    }

    /// Register the `m_ShopItem` section names. Only the first registration
    /// takes effect; a different later list is a configuration error.
    pub fn register_cash_shop_names(&self, names: HashSet<String>) -> Result<()> {
        match self.cash_shop_names.get() {
            Some(existing) if *existing == names => Ok(()),
            Some(_) => bail!("conflicting cash-shop item lists for one item catalogue"),
            None => {
                let _ = self.cash_shop_names.set(names);
                Ok(())
            }
        }
    }

    /// `m_ShopItem.FindSection(m_DispName)`.
    pub fn is_source_cash_shop_item(&self, name: &str) -> bool {
        self.cash_shop_names
            .get()
            .is_some_and(|names| names.contains(name))
    }

    /// Set `m_IbFlag` when the source does on trade/stall transfer
    /// (GameMain.cpp:4181-4199, 11122-11127). The flag is never cleared.
    pub fn mark_source_cash_shop(&self, item: &mut ItemSlot) {
        if !item.cash_shop && self.is_source_cash_shop_item(&item.name) {
            item.cash_shop = true;
        }
    }

    pub fn len(&self) -> usize {
        self.definitions.len()
    }

    pub fn definition(&self, name: &str) -> Option<&ItemDefinition> {
        self.by_name
            .get(name)
            .and_then(|index| self.definitions.get(*index))
    }

    pub fn definition_by_id(&self, id: &str) -> Option<&ItemDefinition> {
        self.by_id
            .get(id)
            .and_then(|index| self.definitions.get(*index))
    }

    pub fn definitions(&self) -> impl Iterator<Item = &ItemDefinition> {
        self.definitions.iter()
    }

    /// Create a durable item instance from trusted source identity and source
    /// class/quality defaults and source pet-instance initialization. This
    /// deterministic form is used by converters and golden fixtures; live
    /// source grants must use `new_source_slot` so equipment receives its
    /// source `GmRandom(0, 5)` Wu Xing roll.
    pub fn new_slot(&self, name: &str, quantity: u16) -> Result<ItemSlot> {
        self.new_slot_with_source_wu_xing(name, quantity, 0)
    }

    /// Create a live item instance with the selected server's creation-time
    /// Wu Xing roll. `KsItem::InitItemData` clears Wu Xing for gem and later
    /// kinds, so only equipment and pets retain the roll.
    pub fn new_source_slot(&self, name: &str, quantity: u16) -> Result<ItemSlot> {
        self.new_source_slot_with_rng(name, quantity, &mut rand::thread_rng())
    }

    /// Reconstruct `AddSpcTaskItem`: source scripts supply the instance class,
    /// quality, appearance flags, owner binding, and star level before
    /// `LoadItemData` initializes durability and kind-specific fields.
    pub fn new_task_reward_slot(
        &self,
        name: &str,
        item_class: i32,
        quality: i32,
        appearance_flags: u32,
        bound: bool,
        star: u8,
    ) -> Result<ItemSlot> {
        if item_class < 0 || quality < 0 {
            bail!("task reward item class and quality must be nonnegative");
        }
        let mut item = self.new_source_slot(name, 1)?;
        item.item_class = item_class;
        item.quality = quality;
        item.appearance_flags = appearance_flags;
        item.bound = bound;
        item.enchant = star;

        // `KsItem::InitItemData` clears these enhancement fields for gem and
        // later kinds. Equipment retains them and derives maximum wear from
        // the same class/quality score used by the selected server.
        if item.kind >= SOURCE_STACKABLE_KIND_MIN {
            item.item_class = 0;
            item.quality = 0;
            item.appearance_flags = 0;
        }
        let definition = self
            .definition(name)
            .expect("validated source item disappeared during construction");
        let score = item
            .item_class
            .checked_mul(5)
            .and_then(|value| value.checked_add(item.quality))
            .context("task reward item score overflow")?;
        item.wear_max = definition
            .stats
            .durability_max
            .saturating_add(score.saturating_mul(definition.stats.durability_max) / 10);
        item.wear = item.wear_max;
        Ok(item)
    }

    pub fn new_source_slot_with_rng<R: Rng>(
        &self,
        name: &str,
        quantity: u16,
        rng: &mut R,
    ) -> Result<ItemSlot> {
        self.new_slot_with_source_wu_xing(name, quantity, rng.gen_range(0_u8..=5))
    }

    /// Reconstruct the instance created by `NpcDropItem`,
    /// `NpcDropCommonItem`, or `NpcDropTaskItem` before it enters `m_MapItem`.
    pub fn new_npc_drop_slot<R: Rng>(
        &self,
        name: &str,
        npc_class: u8,
        drop_kind: SourceNpcDropKind,
        rng: &mut R,
    ) -> Result<ItemSlot> {
        // Preserve the C++ call order: quality, attachment flags, Wu Xing,
        // then `LoadItemData` and durability initialization.
        let (score, appearance_flags, source_wu_xing) = if drop_kind == SourceNpcDropKind::Specific
        {
            let score = source_drop_quality(npc_class, rng);
            let item_class = score / 5;
            let appearance_flags = if item_class > 0 {
                source_appearance_flags(item_class, rng)
            } else {
                0
            };
            (score, appearance_flags, rng.gen_range(0_u8..=5))
        } else {
            (0, 0, 0)
        };
        let mut item = self.new_slot_with_source_wu_xing(name, 1, source_wu_xing)?;

        match drop_kind {
            SourceNpcDropKind::Specific => {
                item.item_class = score / 5;
                item.quality = produced_quality(item.kind, score % 5);
                if item.kind <= SOURCE_EQUIPMENT_KIND_MAX {
                    item.appearance_flags = appearance_flags;
                }
            }
            SourceNpcDropKind::Common => {
                item.item_class = 0;
                item.quality = 0;
                item.appearance_flags = 0;
            }
            SourceNpcDropKind::Task => {
                item.item_class = 0;
                item.quality = 0;
                item.appearance_flags = 0;
            }
        }

        // `KsItem::InitItemData` applies the class/quality contribution to the
        // durable maximum before each drop producer copies max wear to wear.
        let definition = self
            .definition(name)
            .expect("validated source item disappeared during construction");
        let source_score = if item.kind >= 11 {
            item.item_class = 0;
            item.quality = 0;
            0
        } else {
            item.item_class * 5 + item.quality
        };
        item.wear_max = definition
            .stats
            .durability_max
            .saturating_add(source_score.saturating_mul(definition.stats.durability_max) / 10);
        item.wear = item.wear_max;

        // NPC floor constructors start from zeroed memory; unlike direct
        // `AddSpcItem`, they do not initialize a newly created pet's state.
        if item.kind == 8 {
            item.pet_level = 0;
            item.pet_exp = 0;
            item.pet_life = 0;
            item.pet_faith = 0;
        }
        Ok(item)
    }

    /// Reconstruct the item created by the task host
    /// `SpcDropItem(KsSpc*, char*)`.
    ///
    /// The source begins with zeroed item memory, rolls Wu Xing before
    /// `LoadItemData`, restores full wear, and identifies materials only. It
    /// does not run NPC quality/appearance rolls or the direct task-grant pet
    /// initialization.
    pub fn new_player_script_drop_slot<R: Rng>(&self, name: &str, rng: &mut R) -> Result<ItemSlot> {
        let mut item = self.new_slot_with_source_wu_xing(name, 1, rng.gen_range(0_u8..=5))?;
        item.item_class = 0;
        item.quality = 0;
        item.appearance_flags = 0;

        let definition = self
            .definition(name)
            .expect("validated source item disappeared during construction");
        item.wear_max = definition.stats.durability_max;
        item.wear = item.wear_max;
        if item.kind == 8 {
            item.pet_level = 0;
            item.pet_exp = 0;
            item.pet_life = 0;
            item.pet_faith = 0;
        }
        Ok(item)
    }

    fn new_slot_with_source_wu_xing(
        &self,
        name: &str,
        quantity: u16,
        source_wu_xing: u8,
    ) -> Result<ItemSlot> {
        if source_wu_xing > 5 {
            bail!("source Wu Xing {} is outside 0..=5", source_wu_xing);
        }
        let definition = self
            .definition(name)
            .with_context(|| format!("unknown source item '{name}'"))?;
        if quantity == 0 || quantity > definition.behavior.stack.limit {
            bail!(
                "item '{}' quantity {} is outside source limit 1..={}",
                name,
                quantity,
                definition.behavior.stack.limit
            );
        }
        let is_pet = definition.kind.source_id == 8;
        Ok(ItemSlot {
            source_instance_id: 0,
            name: definition.name.clone(),
            quantity,
            enchant: 0,
            bound: false,
            kind: definition.kind.source_id,
            wear: definition.stats.durability_max,
            wear_max: definition.stats.durability_max,
            expires_at_day: 0,
            item_class: definition.instance_defaults_in_source_file.class,
            quality: produced_quality(
                definition.kind.source_id,
                definition.instance_defaults_in_source_file.quality,
            ),
            cash_shop: false,
            wu_xing: if definition.kind.source_id <= SOURCE_EQUIPMENT_KIND_MAX {
                WuXing::from_u8(source_wu_xing + 1)
            } else {
                WuXing::None
            },
            appearance_flags: 0,
            gem_count: 0,
            pet_name: String::new(),
            pet_level: u8::from(is_pet),
            pet_exp: 0,
            pet_life: if is_pet { definition.stats.life } else { 0 },
            pet_faith: if is_pet { 50 } else { 0 },
            sale_price: 0,
            hurt: 0,
            inlay_stacks: Vec::new(),
            refine_lines: Vec::new(),
            pet_spring: 0,
            pet_spring_expires_day: 0,
            pet_aptitude: 0,
            mount_tier: 0,
            item_uid: 0,
            expires_at_ms: 0,
            innate_affixes: Vec::new(),
            v3_enchant_id: String::new(),
            v3_enchant_value: 0,
            v3_enchant_label: String::new(),
            v3_enchant_expires_ms: 0,
            v3_enchant_remaining_secs: 0,
        })
    }

    pub fn validate_slot(&self, slot: &ItemSlot) -> Result<&ItemDefinition> {
        let definition = self
            .definition(&slot.name)
            .with_context(|| format!("unknown source item '{}'", slot.name))?;
        if slot.kind != definition.kind.source_id {
            bail!(
                "item '{}' has kind {}, expected {}",
                slot.name,
                slot.kind,
                definition.kind.source_id
            );
        }
        if slot.quantity == 0 || slot.quantity > definition.behavior.stack.limit {
            bail!(
                "item '{}' quantity {} is outside source limit 1..={}",
                slot.name,
                slot.quantity,
                definition.behavior.stack.limit
            );
        }
        Ok(definition)
    }
}

/// Only newly produced crafting materials use three qualities. Preserve
/// both extremes and group 中、上、精 as 上. Class still contributes five
/// points to crafting. Never normalize on inventory load, move or merge.
pub(crate) fn produced_quality(kind: u8, quality: i32) -> i32 {
    match (kind, quality) {
        (10, 1..=3) => 2,
        _ => quality,
    }
}

fn source_drop_quality<R: Rng>(npc_class: u8, rng: &mut R) -> i32 {
    let npc_class = i32::from(npc_class);
    let minimum = (npc_class * 3 - 1).max(1);
    let maximum = (npc_class * 5 + 1).min(20);
    let ratio = if npc_class == 0 { 10_u32 } else { 1_u32 };
    if maximum < minimum {
        return 0;
    }
    for quality in (minimum..=maximum).rev() {
        let shift = u32::try_from(quality - minimum).unwrap_or(31).min(30);
        let denominator = ratio.saturating_mul(1_u32 << shift).max(1);
        if rng.gen_range(1..=denominator) == 1 {
            return quality;
        }
    }
    0
}

/// Source `SetItemAppe` (one bit per class roll range, in source order).
fn source_appearance_flags<R: Rng>(item_class: i32, rng: &mut R) -> u32 {
    crate::equipment_progression::classes::roll_appearance(item_class, rng)
}

fn required_string(value: Option<&str>, field: &str) -> Result<String> {
    value
        .map(str::to_owned)
        .with_context(|| format!("item catalogue is missing {field}"))
}

fn decode_definition(source: p::ItemDefinitionStorage<'_>) -> Result<ItemDefinition> {
    let location = source
        .source()
        .context("item definition is missing source")?;
    let kind = source.kind().context("item definition is missing kind")?;
    let requirements = source
        .requirements()
        .context("item definition is missing requirements")?;
    let economy = source
        .economy()
        .context("item definition is missing economy")?;
    let stats = source.stats().context("item definition is missing stats")?;
    let behavior = source
        .behavior()
        .context("item definition is missing behavior")?;
    let stack = behavior
        .stack()
        .context("item behavior is missing stack rules")?;
    let defaults = source
        .instance_defaults()
        .context("item definition is missing defaults")?;
    let array6 = |value: Option<flatbuffers::Vector<'_, i32>>, field: &str| -> Result<[i32; 6]> {
        value
            .with_context(|| field.to_owned())?
            .iter()
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_| anyhow::anyhow!("{field} must contain six values"))
    };
    let array4 = |value: Option<flatbuffers::Vector<'_, i32>>, field: &str| -> Result<[i32; 4]> {
        value
            .with_context(|| field.to_owned())?
            .iter()
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_| anyhow::anyhow!("{field} must contain four values"))
    };
    let mut source_fields = HashMap::new();
    for pair in source
        .source_fields()
        .context("item definition is missing source fields")?
    {
        let key = required_string(pair.key(), "source field key")?;
        let value = required_string(pair.value(), "source field value")?;
        if source_fields.insert(key.clone(), value).is_some() {
            bail!("item contains duplicate source field '{key}'")
        }
    }
    Ok(ItemDefinition {
        id: required_string(source.id(), "id")?,
        name: required_string(source.name(), "name")?,
        source_order: usize::try_from(source.source_order())
            .context("item source order exceeds usize")?,
        source: ItemSourceLocation {
            server_line: usize::try_from(location.server_line())
                .context("server line exceeds usize")?,
            client_line: usize::try_from(location.client_line())
                .context("client line exceeds usize")?,
            occurrence_lines: location
                .occurrence_lines()
                .context("item source is missing occurrence lines")?
                .iter()
                .map(usize::try_from)
                .collect::<std::result::Result<Vec<_>, _>>()
                .context("occurrence line exceeds usize")?,
        },
        kind: ItemKindDefinition {
            source_id: kind.source_id(),
            name: required_string(kind.name(), "kind name")?,
            equipment: kind.equipment(),
            equip_slot: kind.has_equip_slot().then(|| kind.equip_slot()),
        },
        equip_id: source.equip_id(),
        requirements: ItemRequirements {
            gender: requirements.gender(),
            profession: requirements.profession(),
            level: requirements.level(),
            numen: requirements.numen(),
            strength: requirements.strength(),
            celerity: requirements.celerity(),
            body: requirements.body(),
            soul: requirements.soul(),
        },
        economy: ItemEconomy {
            base_price: economy.base_price(),
            general_shop_can_sell: economy.general_shop_can_sell(),
            player_sale_identified_divisor: economy.player_sale_identified_divisor(),
        },
        stats: ItemStats {
            attack: array6(stats.attack(), "item attack")?,
            defend: array6(stats.defend(), "item defend")?,
            accuracy: stats.accuracy(),
            dodge: stats.dodge(),
            life: stats.life(),
            thew: stats.thew(),
            mana: stats.mana(),
            luck: stats.luck(),
            restore: array4(stats.restore(), "item restore")?,
            fetch: array4(stats.fetch(), "item fetch")?,
            enhance: array4(stats.enhance(), "item enhance")?,
            durability_max: stats.durability_max(),
            gem_max: stats.gem_max(),
            speed: stats.speed(),
            suit: stats.suit(),
            hurt_max: stats.hurt_max(),
            unit_hurt: stats.unit_hurt(),
        },
        behavior: ItemBehavior {
            use_kind: required_string(behavior.use_kind(), "item use kind")?,
            script_file: behavior
                .has_script_file()
                .then(|| required_string(behavior.script_file(), "script file"))
                .transpose()?,
            client_use_mode: behavior
                .has_client_use_mode()
                .then(|| behavior.client_use_mode()),
            duration_seconds: behavior.duration_seconds(),
            stack: ItemStackRules {
                enabled: stack.enabled(),
                limit: stack.limit(),
                merge_keys: stack
                    .merge_keys()
                    .context("item stack is missing merge keys")?
                    .iter()
                    .map(str::to_owned)
                    .collect(),
            },
            source_flags: behavior.source_flags(),
            can_drop: behavior.can_drop(),
            can_trade: behavior.can_trade(),
            can_player_sell: behavior.can_player_sell(),
        },
        instance_defaults_in_source_file: ItemInstanceFileDefaults {
            class: defaults.class(),
            quality: defaults.quality(),
        },
        visual_asset_id: required_string(source.visual_asset_id(), "visual asset id")?,
        image_base: required_string(source.image_base(), "image base")?,
        sound_file: required_string(source.sound_file(), "sound file")?,
        sound_source: source
            .has_sound_source()
            .then(|| required_string(source.sound_source(), "sound source"))
            .transpose()?,
        sound_source_sha256: source
            .has_sound_source_sha256()
            .then(|| required_string(source.sound_source_sha256(), "sound hash"))
            .transpose()?,
        description: required_string(source.description(), "description")?,
        source_fields,
    })
}

fn decode_source_file(source: p::ItemCatalogueStorage<'_>) -> Result<SourceItemFile> {
    Ok(SourceItemFile {
        schema_version: source.schema_version(),
        source_sections: source.source_sections() as usize,
        effective_items: source.effective_items() as usize,
        duplicate_section_occurrences: source.duplicate_section_occurrences() as usize,
        resolved_sound_files: source.resolved_sound_files() as usize,
        server_item_list: required_string(source.server_item_list(), "server item path")?,
        server_item_list_sha256: required_string(
            source.server_item_list_sha256(),
            "server item hash",
        )?,
        client_item_list: required_string(source.client_item_list(), "client item path")?,
        client_item_list_sha256: required_string(
            source.client_item_list_sha256(),
            "client item hash",
        )?,
        duplicate_policy: required_string(source.duplicate_policy(), "duplicate policy")?,
        kind_names: source
            .kind_names()
            .context("item catalogue is missing kind names")?
            .iter()
            .map(str::to_owned)
            .collect(),
        visual_asset_ids: source
            .visual_asset_ids()
            .context("item catalogue is missing visual ids")?
            .iter()
            .map(str::to_owned)
            .collect(),
        items: source
            .items()
            .context("item catalogue is missing definitions")?
            .iter()
            .map(decode_definition)
            .collect::<Result<Vec<_>>>()?,
    })
}

fn validate_source_file(source: &SourceItemFile) -> Result<()> {
    if source.schema_version != 1 {
        bail!(
            "unsupported item catalogue schema version {}",
            source.schema_version
        );
    }
    if source.server_item_list != "Usr/GameServer/Data/ItemList.txt"
        || source.server_item_list_sha256 != SELECTED_SERVER_ITEM_SHA256
        || source.client_item_list != "originalxlqy2/extracted_big/shop/Shop/ItemList.txt"
        || source.client_item_list_sha256 != SELECTED_CLIENT_ITEM_SHA256
        || source.duplicate_policy != "merge-section-first-key-wins"
    {
        bail!("item catalogue does not match the selected Windows build");
    }
    if source.source_sections != SOURCE_SECTION_COUNT
        || source.effective_items != SOURCE_ITEM_COUNT
        || source.duplicate_section_occurrences != SOURCE_SECTION_COUNT - SOURCE_ITEM_COUNT
        || source.items.len() != SOURCE_ITEM_COUNT
        || source.resolved_sound_files != SOURCE_ITEM_COUNT
    {
        bail!("item catalogue count contract is inconsistent");
    }
    if source.kind_names != SOURCE_KIND_NAMES {
        bail!("item catalogue kind constants differ from KmItem.h");
    }
    let visual_ids: HashSet<_> = source.visual_asset_ids.iter().map(String::as_str).collect();
    if visual_ids.len() != source.visual_asset_ids.len() {
        bail!("item catalogue contains duplicate visual ids")
    }
    if source
        .items
        .iter()
        .any(|item| !visual_ids.contains(item.visual_asset_id.as_str()))
    {
        bail!("item definition references an unknown visual asset");
    }
    for (name, expected_visual_id) in EXTENSION_NORMALIZED_VISUAL_BINDINGS {
        let item = source
            .items
            .iter()
            .find(|item| item.name == name)
            .with_context(|| format!("item catalogue is missing source item '{name}'"))?;
        if item.visual_asset_id != expected_visual_id {
            bail!(
                "item catalogue has stale extension-normalized visual binding for '{name}': expected '{expected_visual_id}', got '{}'",
                item.visual_asset_id
            );
        }
    }
    Ok(())
}

fn validate_definition(item: &ItemDefinition, index: usize) -> Result<()> {
    if item.name.trim().is_empty() || item.id.trim().is_empty() {
        bail!("item catalogue contains an empty identity");
    }
    if item.source_order != index || item.source.server_line == 0 || item.source.client_line == 0 {
        bail!("item '{}' has invalid source order/provenance", item.name);
    }
    let kind = item.kind.source_id;
    let expected_name = SOURCE_KIND_NAMES
        .get(usize::from(kind))
        .with_context(|| format!("item '{}' has invalid kind {}", item.name, kind))?;
    if item.kind.name != *expected_name
        || item.kind.equipment != (kind <= SOURCE_EQUIPMENT_KIND_MAX)
        || item.kind.equip_slot != (kind <= SOURCE_EQUIPMENT_KIND_MAX).then_some(kind)
    {
        bail!("item '{}' kind metadata is inconsistent", item.name);
    }
    let stackable = kind >= SOURCE_STACKABLE_KIND_MIN;
    if item.behavior.stack.enabled != stackable
        || item.behavior.stack.limit != if stackable { SOURCE_STACK_LIMIT } else { 1 }
        || (stackable && item.behavior.stack.merge_keys.len() != 6)
        || (!stackable && !item.behavior.stack.merge_keys.is_empty())
    {
        bail!(
            "item '{}' stack rules differ from KsItem::MergeItem",
            item.name
        );
    }
    if item.behavior.duration_seconds == 0 {
        bail!(
            "item '{}' retained an invalid zero source duration",
            item.name
        );
    }
    if kind == SOURCE_TASK_KIND
        && (item.behavior.can_drop || item.behavior.can_trade || item.behavior.can_player_sell)
    {
        bail!("task item '{}' lacks source restrictions", item.name);
    }
    if item.economy.player_sale_identified_divisor != 2
        || item.image_base.is_empty()
        || item.sound_file.is_empty()
        || item.sound_source.as_deref().unwrap_or_default().is_empty()
        || item.sound_source_sha256.as_deref().map_or(0, str::len) != 64
        || item.description.is_empty()
    {
        bail!(
            "item '{}' has incomplete source behavior/presentation",
            item.name
        );
    }
    for key in [xlqy3_shared::tr!("类型"), xlqy3_shared::tr!("装备"), "价格", xlqy3_shared::tr!("图像"), xlqy3_shared::tr!("声音"), "简介"] {
        if !item.source_fields.contains_key(key) {
            bail!("item '{}' lacks source field '{key}'", item.name);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::rngs::mock::StepRng;

    fn source_data() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
    }

    #[test]
    fn loads_every_effective_source_item_with_stable_identity() {
        let catalogue = ItemCatalogue::load(&source_data()).expect("source items");
        let extensions = catalogue
            .definitions()
            .filter(|item| item.id.starts_with(crate::item_extensions::ID_PREFIX))
            .count();
        assert_eq!(catalogue.len(), SOURCE_ITEM_COUNT + extensions);
        assert_eq!(
            catalogue
                .definitions()
                .map(|item| item.source_order)
                .sum::<usize>(),
            (0..SOURCE_ITEM_COUNT + extensions).sum::<usize>()
        );

        let hat = catalogue.definition("暗龙冠").expect("暗龙冠");
        assert_eq!(hat.id, "item/606443931723d0f0");
        assert_eq!(hat.kind.source_id, 0);
        assert_eq!(hat.requirements.profession, 2);
        assert_eq!(hat.requirements.soul, 12);
        assert_eq!(hat.economy.base_price, 48);
        assert_eq!(catalogue.definition_by_id(&hat.id).unwrap().name, "暗龙冠");

        let mount = catalogue.definition("浮云").expect("浮云");
        assert_eq!(
            (mount.kind.source_id, mount.equip_id, mount.stats.speed),
            (7, 1, 1)
        );
        let pet = catalogue.definition("蜗牛").expect("蜗牛");
        assert_eq!(
            (pet.kind.source_id, pet.equip_id, pet.stats.life),
            (8, 44, 112)
        );
    }

    #[test]
    fn extension_normalized_visual_bindings_match_the_selected_client() {
        // Arrange
        let catalogue = ItemCatalogue::load(&source_data()).expect("source items");

        // Act
        let observed = EXTENSION_NORMALIZED_VISUAL_BINDINGS.map(|(name, expected)| {
            let item = catalogue
                .definition(name)
                .unwrap_or_else(|| panic!("missing source item {name}"));
            (item.name.as_str(), item.visual_asset_id.as_str(), expected)
        });

        // Assert
        assert!(observed
            .iter()
            .all(|(name, actual, expected)| !name.is_empty() && actual == expected));
    }

    #[test]
    fn stale_extension_normalized_visual_binding_is_rejected() {
        // Arrange
        let path = source_data().join("items/catalogue.fbs");
        let raw = std::fs::read(&path).expect("read source catalogue");
        let root = flatbuffers::size_prefixed_root::<p::ItemCatalogueStorage>(&raw)
            .expect("verify source catalogue");
        let mut source = decode_source_file(root).expect("decode source catalogue");
        let stale_visual_id = "item-visual/4630ab1d17750791";
        source
            .items
            .iter_mut()
            .find(|item| item.name == "荧光点点")
            .expect("extension-normalized fixture")
            .visual_asset_id = stale_visual_id.to_owned();
        source.visual_asset_ids.push(stale_visual_id.to_owned());

        // Act
        let error = validate_source_file(&source).expect_err("stale mapping must fail");

        // Assert
        assert!(format!("{error:#}")
            .contains("stale extension-normalized visual binding for '荧光点点'"));
    }

    #[test]
    fn source_stack_and_task_restrictions_are_not_guessed() {
        let catalogue = ItemCatalogue::load(&source_data()).expect("source items");
        let equipment = catalogue.definition("暗龙冠").unwrap();
        assert!(!equipment.behavior.stack.enabled);
        assert_eq!(equipment.behavior.stack.limit, 1);

        let food = catalogue.definition("小还丹").unwrap();
        assert_eq!(food.behavior.use_kind, "timed_restore");
        assert_eq!(food.behavior.duration_seconds, 5);
        assert_eq!(food.behavior.stack.limit, SOURCE_STACK_LIMIT);

        let task = catalogue.definition("木材").unwrap();
        assert_eq!(task.kind.source_id, SOURCE_TASK_KIND);
        assert_eq!(
            task.behavior.script_file.as_deref(),
            Some("\\task\\物品\\木材.txt")
        );
        assert!(!task.behavior.can_drop);
        assert!(!task.behavior.can_trade);
        assert!(!task.behavior.can_player_sell);
        assert_eq!(task.behavior.client_use_mode, None);

        let usable = catalogue.definition("优质树苗").unwrap();
        assert_eq!(usable.behavior.client_use_mode, Some(0));
        assert_eq!(
            usable.behavior.script_file.as_deref(),
            Some("\\task\\物品\\优质树苗.txt")
        );
        assert_eq!(
            catalogue
                .definitions()
                .filter(|item| item.behavior.client_use_mode.is_some())
                .count(),
            317
        );

        let candle = catalogue.definition("凤烛").expect("source quest candle");
        assert_eq!(candle.behavior.client_use_mode, Some(1));
        assert_eq!(
            candle.behavior.script_file.as_deref(),
            Some("\\task\\物品\\凤烛.txt")
        );
    }

    #[test]
    fn source_recovery_medicine_contract_is_visible() {
        let catalogue = ItemCatalogue::load(&source_data()).expect("source items");
        for (name, life, duration) in [
            ("红升散", 150, 1),
            ("青埃散", 240, 1),
            ("坤灵丹", 60, 1),
            ("益元丹", 880, 1),
        ] {
            let item = catalogue
                .definition(name)
                .unwrap_or_else(|| panic!("missing {name}"));
            assert_eq!(
                (
                    item.kind.source_id,
                    item.stats.life,
                    item.behavior.duration_seconds,
                    item.behavior.use_kind.as_str(),
                ),
                (11, life, duration, "timed_restore"),
            );
        }
    }

    #[test]
    fn trusted_instance_creation_rejects_unknown_and_over_limit_items() {
        let catalogue = ItemCatalogue::load(&source_data()).expect("source items");
        let potion = catalogue.new_slot("小还丹", 100).expect("source potion");
        assert_eq!((potion.kind, potion.quantity), (11, 100));
        catalogue
            .validate_slot(&potion)
            .expect("valid source instance");
        assert!(catalogue.new_slot("小还丹", 10001).is_err());
        assert!(catalogue.new_slot("暗龙冠", 2).is_err());
        assert!(catalogue.new_slot("伪造物品", 1).is_err());
    }

    #[test]
    fn source_instance_fields_keep_wu_xing_and_pet_initialization_rules() {
        let catalogue = ItemCatalogue::load(&source_data()).expect("source items");
        for source_wu_xing in 0_u8..=5 {
            let equipment = catalogue
                .new_slot_with_source_wu_xing("暗龙冠", 1, source_wu_xing)
                .expect("source equipment instance");
            assert_eq!(equipment.wu_xing, WuXing::from_u8(source_wu_xing + 1));
        }
        assert!(catalogue
            .new_slot_with_source_wu_xing("暗龙冠", 1, 6)
            .is_err());

        let food = catalogue
            .new_slot_with_source_wu_xing("小还丹", 1, 5)
            .expect("source consumable instance");
        assert_eq!(food.wu_xing, WuXing::None);

        let pet = catalogue
            .new_slot_with_source_wu_xing("蜗牛", 1, 4)
            .expect("source pet instance");
        assert_eq!(pet.wu_xing, WuXing::Fire);
        assert_eq!((pet.pet_level, pet.pet_exp, pet.pet_faith), (1, 0, 50));
        assert_eq!(
            pet.pet_life,
            catalogue.definition("蜗牛").unwrap().stats.life
        );
    }

    #[test]
    fn only_new_materials_use_three_qualities_in_each_class() {
        let catalogue = ItemCatalogue::load(&source_data()).unwrap();
        let mut ore = catalogue.new_slot("铅矿石", 1).unwrap();
        assert_eq!(ore.kind, 10);
        for class in 0..=4 {
            for (rolled, expected) in [(0, 0), (1, 2), (2, 2), (3, 2), (4, 4)] {
                crate::gathering::apply_source_quality(&mut ore, class * 5 + rolled, 10);
                assert_eq!((ore.item_class, ore.quality), (class, expected));
                assert_eq!(ore.wear, 10 + class * 5 + expected);
                assert_eq!(produced_quality(9, rolled), rolled);
                assert_eq!(produced_quality(1, rolled), rolled);
            }
        }
        let drop = catalogue
            .new_npc_drop_slot(
                "铅矿石",
                2,
                SourceNpcDropKind::Specific,
                &mut StepRng::new(0, 0),
            )
            .unwrap();
        assert_eq!((drop.item_class, drop.quality), (2, 2));
        crate::gathering::apply_source_quality(&mut ore, 13, 10);
        assert!(crate::inventory::can_merge(&ore, &drop));
        for legacy in [1, 3] {
            ore.quality = legacy;
            assert!(!crate::inventory::can_merge(&ore, &drop));
            assert!(crate::inventory::can_merge(&ore, &ore.clone()));
        }
    }

    #[test]
    fn npc_floor_constructors_preserve_specific_common_and_task_differences() {
        let catalogue = ItemCatalogue::load(&source_data()).expect("source items");
        let base_wear = catalogue
            .definition("暗龙冠")
            .expect("source equipment")
            .stats
            .durability_max;

        let mut lowest_rolls = StepRng::new(0, 0);
        let specific = catalogue
            .new_npc_drop_slot("暗龙冠", 2, SourceNpcDropKind::Specific, &mut lowest_rolls)
            .expect("specific NPC drop");
        assert_eq!((specific.item_class, specific.quality), (2, 1));
        assert_eq!(
            specific.appearance_flags,
            (1 << 0) | (1 << 20) | (1 << 12) | (1 << 16)
        );
        assert_eq!(specific.wu_xing, WuXing::None);
        assert_eq!(
            (specific.wear, specific.wear_max),
            (
                base_wear + 11 * base_wear / 10,
                base_wear + 11 * base_wear / 10
            )
        );

        let common = catalogue
            .new_npc_drop_slot("暗龙冠", 4, SourceNpcDropKind::Common, &mut lowest_rolls)
            .expect("Common drop");
        assert_eq!((common.item_class, common.quality), (0, 0));
        assert_eq!(common.wear_max, base_wear);

        let task = catalogue
            .new_npc_drop_slot("木材", 4, SourceNpcDropKind::Task, &mut lowest_rolls)
            .expect("task drop");
        assert_eq!((task.item_class, task.quality), (0, 0));

        let pet = catalogue
            .new_npc_drop_slot("蜗牛", 0, SourceNpcDropKind::Common, &mut lowest_rolls)
            .expect("floor pet");
        assert_eq!(
            (pet.pet_level, pet.pet_exp, pet.pet_life, pet.pet_faith),
            (0, 0, 0, 0)
        );
    }

    #[test]
    fn specific_npc_drop_of_consumable_is_identified_even_after_a_quality_roll() {
        // Arrange: the lowest rolls give a class-2 NPC drop a nonzero score.
        let catalogue = ItemCatalogue::load(&source_data()).expect("source items");
        let mut lowest_rolls = StepRng::new(0, 0);

        // Act
        let potion = catalogue
            .new_npc_drop_slot("小还丹", 2, SourceNpcDropKind::Specific, &mut lowest_rolls)
            .expect("specific consumable drop");

        // Assert
        assert_eq!((potion.kind, potion.item_class, potion.quality), (11, 0, 0));
    }

    #[test]
    fn player_script_drop_uses_zeroed_instance_fields() {
        let catalogue = ItemCatalogue::load(&source_data()).expect("source items");
        let mut rolls = StepRng::new(0, 0);
        let equipment = catalogue
            .new_player_script_drop_slot("暗龙冠", &mut rolls)
            .expect("player-script equipment drop");
        assert_eq!((equipment.item_class, equipment.quality), (0, 0));
        assert_eq!(equipment.appearance_flags, 0);
        assert_eq!(equipment.wear, equipment.wear_max);

        let pet = catalogue
            .new_player_script_drop_slot("蜗牛", &mut rolls)
            .expect("player-script pet drop");
        assert_eq!(
            (pet.pet_level, pet.pet_exp, pet.pet_life, pet.pet_faith),
            (0, 0, 0, 0)
        );
    }
}
