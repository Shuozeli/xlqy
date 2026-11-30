use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const TEST_WORLD_FORMAT: &str = "xlqy-test-world";
pub const BAG_SLOT_COUNT: u16 = 200;
pub const STORE_SLOT_COUNT: u16 = 64;
pub const QUICK_ITEM_SLOT_COUNT: u16 = 5;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TestWorld {
    pub format: String,
    pub id: String,
    pub random_seed: u64,
    pub clock: ClockSeed,
    pub accounts: Vec<AccountSeed>,
    #[serde(default)]
    pub guilds: Vec<GuildSeed>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum ClockSeed {
    Controlled { unix_ms: u64 },
    System,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccountSeed {
    pub id: String,
    pub password: PasswordSeed,
    pub characters: Vec<CharacterSeed>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum PasswordSeed {
    TestDefault,
    Environment { variable: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CharacterSeed {
    /// Offline Arrange-only resource values, checked against derived maxima.
    #[serde(default)]
    pub pools: PoolSeed,
    pub id: String,
    pub name: String,
    pub archetype: CharacterArchetype,
    pub profession: ProfessionSeed,
    pub gender: GenderSeed,
    pub level: u8,
    /// Exact source EXP at this checkpoint. Kept separate from level because
    /// main-story slices must preserve accumulated rewards between runs.
    #[serde(default)]
    pub experience: i64,
    /// Exact source numen at this checkpoint.
    #[serde(default)]
    pub numen: i32,
    #[serde(default)]
    pub ascension: u8,
    #[serde(default)]
    pub ascension_path: AscensionPathSeed,
    #[serde(default)]
    pub portrait: u8,
    #[serde(default)]
    pub attributes: AttributeSeed,
    #[serde(default)]
    pub currencies: CurrencySeed,
    #[serde(default)]
    pub fame: i32,
    pub location: LocationSeed,
    /// Source return-city destination. When omitted it is the spawn location,
    /// preserving the historical fixture contract.
    #[serde(default)]
    pub return_location: Option<LocationSeed>,
    #[serde(default)]
    pub equipment: Vec<EquipmentSeed>,
    #[serde(default)]
    pub bag: Vec<BagItemSeed>,
    /// Source 1..5 consumable bindings in `Inventory.quick`.
    #[serde(default)]
    pub quick_items: Vec<BagItemSeed>,
    /// Compact declarative ranges for capacity and pagination scenarios. Each
    /// inclusive range materializes independent source item instances and may
    /// not overlap explicit `bag` slots or another range.
    #[serde(default)]
    pub bag_ranges: Vec<BagRangeSeed>,
    /// Source Store.cpp warehouse slots. Uses the same item declaration shape
    /// as the bag while retaining its independent 64-slot capacity.
    #[serde(default)]
    pub store: Vec<BagItemSeed>,
    #[serde(default)]
    pub skills: Vec<SkillSeed>,
    #[serde(default)]
    pub quick_skills: Vec<QuickSkillSeed>,
    #[serde(default)]
    pub tasks: TaskSeed,
    /// Ordinary friend rows can reference offline characters outside the
    /// fixture. This mirrors durable PlayerState and makes long-list UI worlds
    /// declarative without creating twenty browser accounts.
    #[serde(default)]
    pub friends: Vec<FriendSeed>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PoolSeed {
    #[serde(default)]
    pub life: Option<u32>,
    #[serde(default)]
    pub thew: Option<u32>,
    #[serde(default)]
    pub mana: Option<u32>,
    #[serde(default)]
    pub pet_life: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FriendSeed {
    pub name: String,
    #[serde(default)]
    pub favor: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CharacterArchetype {
    FreshCharacter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProfessionSeed {
    Buddhist,
    Taoist,
    Scholar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GenderSeed {
    Male,
    Female,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AscensionPathSeed {
    #[default]
    None,
    Immortal,
    Demon,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocationSeed {
    pub map: String,
    pub x: u16,
    pub y: u16,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AttributeSeed {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strength: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub celerity: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub soul: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_points: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fight_points: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub life_skill_points: Option<i32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CurrencySeed {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gold: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stored_gold: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_gold: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub treasure_points: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quest_points: Option<i32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EquipmentSlotSeed {
    Head,
    Accessory,
    RingLeft,
    RingRight,
    Wrist,
    Body,
    Feet,
    Weapon,
    Mount,
    Pet,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EquipmentSeed {
    pub slot: EquipmentSlotSeed,
    pub item: String,
    #[serde(default = "one_u16")]
    pub quantity: u16,
    #[serde(default)]
    pub enchant: u8,
    #[serde(default)]
    pub bound: bool,
    #[serde(default)]
    pub quality: i32,
    #[serde(default)]
    pub item_class: i32,
    #[serde(default)]
    pub appearance_flags: u32,
    #[serde(default = "true_bool")]
    pub identified: bool,
    /// Optional current durability; maximum always comes from the source item.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wear: Option<i32>,
    /// Original m_WuXing value, 0=无 and 1..=5=金木水火土.
    #[serde(default)]
    pub wu_xing: u8,
    #[serde(default)]
    pub gem_count: u8,
    /// Source pet-instance state. These fields are accepted only for the pet
    /// equipment slot; ordinary equipment must leave them absent/false.
    #[serde(default)]
    pub pet_name: Option<String>,
    #[serde(default)]
    pub pet_level: Option<u8>,
    #[serde(default)]
    pub pet_experience: Option<i64>,
    #[serde(default)]
    pub pet_faith: Option<i32>,
    #[serde(default)]
    pub pet_full_life: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BagItemSeed {
    pub slot: u16,
    pub item: String,
    #[serde(default = "one_u16")]
    pub quantity: u16,
    #[serde(default)]
    pub enchant: u8,
    #[serde(default)]
    pub bound: bool,
    #[serde(default)]
    pub quality: i32,
    #[serde(default)]
    pub item_class: i32,
    #[serde(default)]
    pub appearance_flags: u32,
    #[serde(default = "true_bool")]
    pub identified: bool,
    /// Optional current durability; maximum always comes from the source item.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wear: Option<i32>,
    #[serde(default)]
    pub wu_xing: u8,
    #[serde(default)]
    pub gem_count: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BagRangeSeed {
    pub first_slot: u16,
    pub last_slot: u16,
    pub item: String,
    #[serde(default = "one_u16")]
    pub quantity: u16,
    #[serde(default)]
    pub enchant: u8,
    #[serde(default)]
    pub bound: bool,
    #[serde(default)]
    pub quality: i32,
    #[serde(default)]
    pub item_class: i32,
    #[serde(default)]
    pub appearance_flags: u32,
    #[serde(default = "true_bool")]
    pub identified: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wear: Option<i32>,
    #[serde(default)]
    pub wu_xing: u8,
    #[serde(default)]
    pub gem_count: u8,
}

const fn one_u16() -> u16 {
    1
}

const fn true_bool() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillSeed {
    pub skill: String,
    pub level: u8,
    #[serde(default)]
    pub experience: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuickSkillSeed {
    pub slot: u8,
    pub skill: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TaskSeed {
    pub variables: BTreeMap<String, i32>,
    pub strings: BTreeMap<String, String>,
    /// Exact non-canonical source INI sections used as durable task counters.
    /// Canonical sections (`任务变量`, `任务记录`, and `杀怪记录`) continue to
    /// use their dedicated declarations above so fixtures cannot create two
    /// competing representations of the same state.
    pub source_values: BTreeMap<String, BTreeMap<String, i32>>,
    pub completed: Vec<String>,
    /// Active task-log rows materialized through the same TASK-003 lifecycle
    /// API used by production commands.
    pub active: Vec<ActiveTaskSeed>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActiveTaskSeed {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub repeatable: bool,
    #[serde(default)]
    pub step: i32,
    /// Source kill subscriptions that the original task script established
    /// before this checkpoint. Materialization registers them through the
    /// production task-objective API; a raw counter alone has no ownership.
    #[serde(default)]
    pub kill_objectives: Vec<KillObjectiveSeed>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KillObjectiveSeed {
    pub id: String,
    pub target: String,
    pub required: u32,
    #[serde(default)]
    pub initial: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuildSeed {
    pub id: String,
    pub name: String,
    pub level: u16,
    #[serde(default)]
    pub experience: i64,
    #[serde(default)]
    pub fame: i32,
    #[serde(default)]
    pub treasury: i64,
    pub members: Vec<GuildMemberSeed>,
    #[serde(default)]
    pub notices: Vec<GuildNoticeSeed>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuildMemberSeed {
    pub character: String,
    pub authority: GuildAuthoritySeed,
    pub position: String,
    pub title: String,
    #[serde(default)]
    pub contribution: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GuildAuthoritySeed {
    Master,
    Deputy,
    Member,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuildNoticeSeed {
    pub id: u64,
    pub author: String,
    pub text: String,
    #[serde(default)]
    pub created_at_unix_ms: u64,
}
