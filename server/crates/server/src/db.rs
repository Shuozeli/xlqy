//! Player/account storage: one local SQLite file (`sqlite:/absolute/path`).
//!
//! Gameplay state is authoritative in the server process. Storage keeps a
//! versioned `PlayerState` snapshot envelope for recovery; a storage failure
//! must not invalidate state the server has already accepted. Some atomic
//! storage call sites remain synchronous while they are migrated onto the
//! snapshot boundary. The Redis backend was removed on 2026-12-02; production
//! had run on SQLite since 2026-11-16.

use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{bail, Context, Result};
use encoding_rs::GBK;
use serde::{Deserialize, Serialize};
use xlqy3_shared::models::{
    CharBrief, EntityState, Gender, PlayerState, Profession, StoredAssistantActivityConfig,
    StoredAssistantActivityKind, StoredAssistantConfig, StoredAssistantEfficiencyConfig,
    StoredAssistantSkillSlot, StoredAssistantTargetFilter,
};

#[path = "db/local_sqlite.rs"]
mod local_sqlite;
mod removed_shards;
mod save_file;
pub(crate) use save_file::SaveFile;
pub(crate) mod admin_log;
pub(crate) mod backup;
pub(crate) mod gift_codes;
pub(crate) mod kept_bosses;
pub(crate) mod kept_teams;
pub(crate) mod run_seats;
pub(crate) mod stored;
pub(crate) mod resume_tokens;

#[path = "db/afk_tests.rs"]
mod afk_tests;
#[cfg(test)]
#[path = "db/assistant_profile_tests.rs"]
mod assistant_profile_tests;
#[cfg(test)]
#[path = "db/assistant_statistics_tests.rs"]
mod assistant_statistics_tests;
#[cfg(test)]
#[path = "db/equipment_progress_tests.rs"]
mod equipment_progress_tests;
#[path = "db/goals_tests.rs"]
mod goals_tests;
#[cfg(test)]
#[path = "db/local_sqlite_tests.rs"]
mod local_sqlite_tests;
#[cfg(test)]
#[path = "db/pet_mount_tests.rs"]
mod pet_mount_tests;
#[cfg(test)]
#[path = "db/player_log_tests.rs"]
mod player_log_tests;

const PLAYER_SAVE_FORMAT: &str = "xlqy3-player";
/// 10 (2026-11-18): adds the durable `event_log` (日志, `player_log` schema 1).
/// 11 (2026-11-19): equipment progression v2 — item `refine_lines`, player `equipment_progress`.
/// 12 (2026-11-21): retires 30-day `timed_effects` (merged into permanent
/// `appearance_flags`) and legacy attribute scrolls (converted 1:1 to single-attribute
/// inlay gems); adds uncapped stackable `inlay_stacks`.
/// 13 (2026-12-11): every 雪刃虎 is raised to 11 stars once (owner request;
/// [`crate::pets::services::raise_snowblade_tigers`]); no layout change.
/// 14 (2026-12-19): `event_log` moved out of the character JSON save into the
/// standalone WAL-mode `event_log.sqlite3` store; legacy v10..=13 saves still
/// decode `event_log` once for migration on login.
/// 15: sparse 40-cell pages for the ordinary bag and warehouse.
pub const PLAYER_SAVE_VERSION: u32 = 15;
const PAGED_INVENTORY_VERSION: u32 = 15;
/// Saves written before this version get their 雪刃虎 raised to 11 stars.
const SNOWBLADE_TIGER_SAVE_VERSION: u32 = 13;
/// First save version whose envelope carried `player.event_log` inline.
const EVENT_LOG_SAVE_VERSION: u32 = 10;
/// First save version whose `event_log` lives in standalone `event_log.sqlite3`.
const STANDALONE_EVENT_LOG_SAVE_VERSION: u32 = 14;
pub const SOURCE_CREATION_MAP_ID: &str = "杭州城";
pub const SOURCE_CREATION_SPAWNS: [(u16, u16); 4] = [
    (18_184, 5_944),
    (10_015, 11_534),
    (17_218, 11_741),
    (8_142, 7_777),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceCharacterCreationSpec {
    pub name: String,
    pub source_gender: u16,
    pub source_portrait: u16,
    pub source_profession: u16,
    pub spawn_index: u8,
}

#[derive(Debug)]
pub enum SourceCharacterCreationOutcome {
    Created(LoadedPlayer),
    RejectedNameOccupied,
}

/// Outcome of a 删除角色 soft delete.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharacterDeleteOutcome {
    Deleted,
    /// No active row of this account has that name.
    Missing,
    /// The row was saved after it was loaded; nothing was changed.
    Stale,
}

#[derive(Debug)]
pub struct LoadedPlayer {
    pub player: PlayerState,
    pub revision: i64,
}

#[derive(Debug)]
pub struct LoadedGuildRegistry {
    pub registry: crate::guild::GuildRegistry,
    pub revision: i64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CharacterCommandDrain {
    pub completed: usize,
    pub ambiguous: usize,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AccountRuntime {
    pub kind: i32,
    pub member_remaining_seconds: i64,
}

#[derive(Debug, Serialize, Deserialize)]
struct PlayerSaveEnvelope {
    format: String,
    version: u32,
    saved_at_unix_ms: u64,
    player: PlayerState,
}

#[derive(Serialize)]
struct PlayerSaveEnvelopeRef<'a> {
    format: &'static str,
    version: u32,
    saved_at_unix_ms: u64,
    player: &'a PlayerState,
}

const GUILD_SAVE_FORMAT: &str = "xlqy3-guild-registry";
const GUILD_SAVE_VERSION: u32 = 1;

#[derive(Debug, Serialize, Deserialize)]
struct GuildSaveEnvelope {
    format: String,
    version: u32,
    saved_at_unix_ms: u64,
    registry: crate::guild::GuildRegistry,
}

#[derive(Serialize)]
struct GuildSaveEnvelopeRef<'a> {
    format: &'static str,
    version: u32,
    saved_at_unix_ms: u64,
    registry: &'a crate::guild::GuildRegistry,
}

pub(crate) fn saved_at_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(u128::from(u64::MAX)) as u64
}

fn encode_player(player: &PlayerState) -> Result<String> {
    let mut owned;
    let to_encode: &PlayerState = if xlqy3_shared::map_key::is_instance_key(&player.map)
        || !inventory_geometry_normalized(player)?
    {
        owned = player.clone();
        normalize_inventory(&mut owned)?;
        crate::dungeon::sanitize_durable_location(&mut owned);
        &owned
    } else {
        player
    };
    validate_assistant_profile(to_encode)?;
    crate::dungeon::validate_progress(&to_encode.tower)?;
    crate::pet_mount::validate_save(to_encode)?;
    // Pre-size buffer to avoid repeated Vec realloc/memcpy inside serde_json.
    let mut buf = Vec::with_capacity(16 * 1024);
    serde_json::to_writer(
        &mut buf,
        &PlayerSaveEnvelopeRef {
            format: PLAYER_SAVE_FORMAT,
            version: PLAYER_SAVE_VERSION,
            saved_at_unix_ms: saved_at_unix_ms(),
            player: to_encode,
        },
    )
    .context("encode versioned player save")?;
    String::from_utf8(buf).context("player save JSON must be valid UTF-8")
}

fn encode_guild_registry(registry: &crate::guild::GuildRegistry) -> Result<String> {
    registry
        .validate_durable()
        .map_err(anyhow::Error::msg)
        .context("validate guild registry snapshot")?;
    let mut buf = Vec::with_capacity(4 * 1024);
    serde_json::to_writer(
        &mut buf,
        &GuildSaveEnvelopeRef {
            format: GUILD_SAVE_FORMAT,
            version: GUILD_SAVE_VERSION,
            saved_at_unix_ms: saved_at_unix_ms(),
            registry,
        },
    )
    .context("encode versioned guild registry save")?;
    String::from_utf8(buf).context("guild registry JSON must be valid UTF-8")
}

fn decode_guild_registry(json: &str) -> Result<crate::guild::GuildRegistry> {
    let envelope: GuildSaveEnvelope =
        serde_json::from_str(json).context("parse guild registry save JSON")?;
    if envelope.format != GUILD_SAVE_FORMAT {
        bail!(
            "unsupported guild registry save format '{}'",
            envelope.format
        );
    }
    if envelope.version != GUILD_SAVE_VERSION {
        bail!(
            "unsupported guild registry save version {} (server supports {})",
            envelope.version,
            GUILD_SAVE_VERSION,
        );
    }
    let mut registry = envelope.registry;
    registry
        .prepare_recovered()
        .map_err(anyhow::Error::msg)
        .context("validate recovered guild registry")?;
    Ok(registry)
}

/// Fast read-only check whether `player.inventory` already has exact slot
/// lengths so `encode_player` can serialize `&PlayerState` directly without
/// cloning when nothing needs normalization.
fn inventory_geometry_normalized(player: &PlayerState) -> Result<bool> {
    use xlqy3_shared::models::Inventory;
    let inv = &player.inventory;
    if inv.equip.len() > Inventory::EQUIP_SLOTS
        || inv.bag.len() > Inventory::BAG_SLOTS
        || inv.quick.len() > Inventory::QUICK_SLOTS
        || inv.craft.len() > Inventory::CRAFT_SLOTS
        || inv.sale.len() > Inventory::SALE_SLOTS
        || inv.store.len() > Inventory::STORE_SLOTS
        || inv.trade.len() > Inventory::TRADE_SLOTS
    {
        bail!("player '{}' has overlong inventory geometry", player.name);
    }
    let exact_lengths = inv.equip.len() == Inventory::EQUIP_SLOTS
        && inv.bag.len() == Inventory::BAG_SLOTS
        && inv.quick.len() == Inventory::QUICK_SLOTS
        && inv.craft.len() == Inventory::CRAFT_SLOTS
        && inv.sale.len() == Inventory::SALE_SLOTS
        && inv.store.len() == Inventory::STORE_SLOTS
        && inv.trade.len() == Inventory::TRADE_SLOTS;
    Ok(exact_lengths && inv.source_item_order_normalized())
}

fn normalize_inventory(player: &mut PlayerState) -> Result<bool> {
    use xlqy3_shared::models::Inventory;
    if player.inventory.equip.len() > Inventory::EQUIP_SLOTS
        || player.inventory.bag.len() > Inventory::BAG_SLOTS
        || player.inventory.quick.len() > Inventory::QUICK_SLOTS
        || player.inventory.craft.len() > Inventory::CRAFT_SLOTS
        || player.inventory.sale.len() > Inventory::SALE_SLOTS
        || player.inventory.store.len() > Inventory::STORE_SLOTS
        || player.inventory.trade.len() > Inventory::TRADE_SLOTS
    {
        bail!("player '{}' has overlong inventory geometry", player.name);
    }
    let mut changed = player.inventory.normalize_source_geometry();
    changed |= player.inventory.normalize_source_item_order();
    changed |= bind_untradable_items(&mut player.inventory);
    Ok(changed)
}

/// What a character got before its kind of item was bound for everybody.
fn bind_untradable_items(inventory: &mut xlqy3_shared::models::Inventory) -> bool {
    use crate::inventory::bind_untradable;
    let mut changed = false;
    for places in [
        &mut inventory.bag,
        &mut inventory.quick,
        &mut inventory.craft,
        &mut inventory.sale,
        &mut inventory.store,
        &mut inventory.trade,
    ] {
        for item in places.items_mut() {
            changed |= bind_untradable(item);
        }
    }
    let loose = inventory
        .cursor
        .iter_mut()
        .chain(&mut inventory.pending_pick_items);
    for item in loose {
        changed |= bind_untradable(item);
    }
    changed
}

fn normalize_task_state(player: &mut PlayerState) -> Result<bool> {
    crate::task_state::migrate_player(player)
}

fn normalize_source_flags(player: &mut PlayerState) -> bool {
    crate::source_flags::migrate_task_vars(player)
}

fn migrate_source_award_time(player: &mut PlayerState, save_version: u32) -> bool {
    if save_version >= 4 {
        return false;
    }
    player.award_time_secs = player.online_time_secs;
    true
}

/// Version < 12: merge retired `timed_effects` permanently into
/// `appearance_flags`, strip the removed field, and convert any legacy
/// attribute scroll items 1:1 into their new single-attribute inlay gems.
fn migrate_v11_timed_effects_and_scrolls(value: &mut serde_json::Value) -> bool {
    fn migrate_item(item: &mut serde_json::Value) -> bool {
        let Some(obj) = item.as_object_mut() else {
            return false;
        };
        let mut changed = false;
        if let Some(timed) = obj.remove("timed_effects") {
            changed = true;
            if let Some(arr) = timed.as_array() {
                let mut flags = obj
                    .get("appearance_flags")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0) as u32;
                for entry in arr {
                    if let Some(bit) = entry.get("bit").and_then(|v| v.as_u64()) {
                        if bit < 32 {
                            flags |= 1_u32 << (bit as u32);
                        }
                    }
                }
                obj.insert(
                    "appearance_flags".to_string(),
                    serde_json::Value::from(flags),
                );
            }
        }
        if let Some(name) = obj.get("name").and_then(|v| v.as_str()) {
            if let Some(gem) = crate::equipment_progression::inlay::legacy_scroll_gem(name) {
                obj.insert("name".to_string(), serde_json::Value::from(gem));
                obj.insert("kind".to_string(), serde_json::Value::from(9_u8));
                changed = true;
            }
        }
        changed
    }

    let inventory = if value.get("player").is_some() {
        value.get_mut("player").and_then(|p| p.get_mut("inventory"))
    } else {
        value.get_mut("inventory")
    };
    let Some(inventory) = inventory.and_then(|inv| inv.as_object_mut()) else {
        return false;
    };
    let mut changed = false;
    for key in ["equip", "bag", "quick", "craft", "sale", "store", "trade"] {
        if let Some(pages) = inventory
            .get_mut(key)
            .and_then(|v| v.get_mut("pages"))
            .and_then(|v| v.as_array_mut())
        {
            for page in pages {
                if let Some(items) = page.get_mut(2).and_then(|v| v.as_array_mut()) {
                    for slot in items {
                        changed |= migrate_item(slot);
                    }
                }
            }
        } else if let Some(arr) = inventory.get_mut(key).and_then(|v| v.as_array_mut()) {
            for slot in arr.iter_mut() {
                changed |= migrate_item(slot);
            }
        }
    }
    if let Some(cursor) = inventory.get_mut("cursor") {
        changed |= migrate_item(cursor);
    }
    changed
}

/// 灵泉 became a timed buff (2026-11-19): a retired 灵泉值 pool > 0 on any
/// owned item becomes a 7-day buff from the load day. Idempotent (the pool
/// is cleared), so it runs on every load.
fn migrate_legacy_spring_pools(player: &mut PlayerState) -> bool {
    let today = crate::inventory::source_local_day();
    let mut changed = false;
    crate::equipment_progression::classes::for_each_item_mut(player, |item, _| {
        changed |= xlqy3_shared::pet_mount::migrate_legacy_spring(item, today);
    });
    changed
}

fn validate_assistant_profile(player: &PlayerState) -> Result<()> {
    if player.assistant_profile.schema_version
        != xlqy3_shared::models::ASSISTANT_CONFIG_SCHEMA_VERSION
    {
        bail!(
            "player '{}' has unsupported assistant config version {} (server supports {})",
            player.name,
            player.assistant_profile.schema_version,
            xlqy3_shared::models::ASSISTANT_CONFIG_SCHEMA_VERSION,
        );
    }
    player
        .assistant_profile
        .statistics
        .validate()
        .map_err(anyhow::Error::msg)
        .with_context(|| format!("player '{}' has invalid assistant statistics", player.name))?;
    // 福利 state (schema 1): an unknown version or out-of-range counter fails
    // closed instead of granting from a misread record.
    player
        .welfare
        .validate()
        .map_err(anyhow::Error::msg)
        .with_context(|| format!("player '{}' has invalid welfare state", player.name))?;
    // 挂机 state (schema 3): 每日委托, 活动任务, 离线挂机 samples and pending
    // settlement. Unknown versions or out-of-range values fail closed.
    player
        .afk
        .validate()
        .map_err(anyhow::Error::msg)
        .with_context(|| format!("player '{}' has invalid afk state", player.name))?;
    // 赛季 and 成就 state (batch 4, schema 1): fail closed likewise.
    player
        .goals
        .validate()
        .map_err(anyhow::Error::msg)
        .with_context(|| format!("player '{}' has invalid goals state", player.name))?;
    Ok(())
}

fn decode_player(json: &str) -> Result<(PlayerState, bool)> {
    let mut value: serde_json::Value =
        serde_json::from_str(json).context("parse player save JSON")?;
    if value.get("format").is_none() && value.get("version").is_none() {
        migrate_v11_timed_effects_and_scrolls(&mut value);
        let mut player =
            serde_json::from_value(value).context("decode legacy version-0 player save")?;
        removed_shards::delete(&mut player);
        normalize_inventory(&mut player)?;
        normalize_task_state(&mut player)?;
        normalize_source_flags(&mut player);
        migrate_source_award_time(&mut player, 0);
        migrate_legacy_spring_pools(&mut player);
        crate::pets::services::migrate_legacy_faith_scrolls(&mut player);
        crate::pets::services::raise_snowblade_tigers(&mut player);
        crate::assistant::migrate_profile(&mut player.assistant_profile)?;
        // 挂机 schema 1/2 -> 3 (活动任务; removed 任务挂机 settings dropped).
        player.afk.migrate();
        validate_assistant_profile(&player)?;
        crate::dungeon::validate_progress(&player.tower)?;
        crate::pet_mount::validate_save(&player)?;
        crate::dungeon::sanitize_durable_location(&mut player);
        return Ok((player, true));
    }

    if value
        .get("version")
        .and_then(|v| v.as_u64())
        .is_some_and(|v| v >= u64::from(PAGED_INVENTORY_VERSION))
    {
        use xlqy3_shared::models::Inventory;
        for (name, capacity) in [
            ("bag", Inventory::BAG_SLOTS),
            ("store", Inventory::STORE_SLOTS),
        ] {
            if value["player"]["inventory"][name]["capacity"].as_u64() != Some(capacity as u64) {
                bail!("invalid sparse {name} capacity");
            }
        }
    }

    // Serde supplies zero counters only for genuinely missing legacy data.
    // Current envelopes must contain their declared durable domain; explicit
    // null/malformed records are always rejected by typed decoding below.
    let statistics_missing = value
        .get("player")
        .and_then(|player| player.get("assistant_profile"))
        .and_then(|profile| profile.get("statistics"))
        .is_none();
    let event_log_missing = value
        .get("player")
        .and_then(|player| player.get("event_log"))
        .is_none();
    let mut value = value;
    let pre_migrated = migrate_v11_timed_effects_and_scrolls(&mut value);
    let envelope: PlayerSaveEnvelope =
        serde_json::from_value(value).context("decode versioned player save envelope")?;
    if envelope.format != PLAYER_SAVE_FORMAT {
        bail!("unsupported player save format '{}'", envelope.format);
    }
    if envelope.version == 0 || envelope.version > PLAYER_SAVE_VERSION {
        bail!(
            "unsupported player save version {} (server supports {})",
            envelope.version,
            PLAYER_SAVE_VERSION,
        );
    }
    if envelope.version >= STANDALONE_EVENT_LOG_SAVE_VERSION && statistics_missing {
        bail!("current player save is missing assistant statistics");
    }
    if (EVENT_LOG_SAVE_VERSION..STANDALONE_EVENT_LOG_SAVE_VERSION).contains(&envelope.version)
        && event_log_missing
    {
        bail!("current player save is missing the player event log");
    }
    let mut player = envelope.player;
    let mut migrated = pre_migrated || envelope.version < PLAYER_SAVE_VERSION;
    migrated |= removed_shards::delete(&mut player);
    migrated |= normalize_inventory(&mut player)?;
    migrated |= normalize_task_state(&mut player)?;
    migrated |= normalize_source_flags(&mut player);
    migrated |= migrate_source_award_time(&mut player, envelope.version);
    migrated |= migrate_legacy_spring_pools(&mut player);
    // 宠物忠诚卷轴 became 宠物自动复活卷轴 (2026-12-11): idempotent rename.
    migrated |= crate::pets::services::migrate_legacy_faith_scrolls(&mut player);
    // 雪刃虎 +11 (2026-12-12): once, for saves older than version 13. The
    // save is then written back at the current version, which marks it done.
    if envelope.version < SNOWBLADE_TIGER_SAVE_VERSION {
        migrated |= crate::pets::services::raise_snowblade_tigers(&mut player);
    }
    migrated |= crate::assistant::migrate_profile(&mut player.assistant_profile)?;
    // 挂机 schema 1/2 -> 3: accepted 每日委托 become 活动任务 rows as they
    // are, and the removed 任务挂机 settings (dropped on decode) are no
    // longer written.
    migrated |= player.afk.migrate();
    validate_assistant_profile(&player)?;
    crate::dungeon::validate_progress(&player.tower)?;
    crate::pet_mount::validate_save(&player)?;
    migrated |= crate::dungeon::sanitize_durable_location(&mut player);
    Ok((player, migrated))
}

pub fn init_schema(storage_url: &str) -> Result<()> {
    local_sqlite::init_schema(storage_url)
}

/// Account rules for a standalone install (set once at startup by
/// `--strict-accounts`): passwords are hashed and checked; logging in with a
/// new account name creates that account (auto-registration), and an
/// existing account needs its password.
static STRICT_ACCOUNTS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_strict_accounts(strict: bool) {
    STRICT_ACCOUNTS.store(strict, std::sync::atomic::Ordering::Release);
}

/// Why a registration was refused; sent to the client as `S2cLoginFail`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegisterError {
    InvalidAccount,
    InvalidPassword,
    InvalidQq,
    AccountExists,
}

impl RegisterError {
    /// The player-facing message, in the source's wording where it exists.
    pub fn message(self) -> &'static str {
        match self {
            Self::InvalidAccount => xlqy3_shared::tr!("你要登录的帐号不合法"),
            Self::InvalidPassword => xlqy3_shared::tr!("密码不能为空，且最多30个字符"),
            Self::InvalidQq => {
                xlqy3_shared::tr!("请填写正确的 QQ 号（5–12 位纯数字，不能以 0 开头）")
            }
            Self::AccountExists => xlqy3_shared::tr!("该帐号已经存在"),
        }
    }
}

/// Outcome of strict login-only account verification (never auto-creates).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerifyExistingOutcome {
    Authenticated { qq: String },
    AccountNotFound,
    WrongPassword,
}

pub const QQ_MIN_DIGITS: usize = 5;
pub const QQ_MAX_DIGITS: usize = 12;

/// Validate a player's QQ number: 5–12 ASCII digits, not starting with `'0'`.
pub fn validate_qq(qq: &str) -> std::result::Result<String, RegisterError> {
    let trimmed = qq.trim();
    if !(QQ_MIN_DIGITS..=QQ_MAX_DIGITS).contains(&trimmed.len())
        || trimmed.starts_with('0')
        || !trimmed.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(RegisterError::InvalidQq);
    }
    Ok(trimmed.to_string())
}

pub const ACCOUNT_MAX_CHARS: usize = 30;
pub const PASSWORD_MIN_CHARS: usize = 1;
pub const PASSWORD_MAX_CHARS: usize = 30;

/// Source `LoginMain::IsValidName`/`IsValidChar` after `strlwr`: only
/// ASCII letters, digits and `. @ # - _`, at most 30 bytes (the 31-byte
/// account buffer). Callers lowercase the account first
/// ([`normalize_account`]). Passwords fit the client's 30-character edit box.
fn validate_credentials(account: &str, password: &str) -> std::result::Result<(), RegisterError> {
    if account.is_empty()
        || account.len() > ACCOUNT_MAX_CHARS
        || !account
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'@' | b'#' | b'-' | b'_'))
    {
        return Err(RegisterError::InvalidAccount);
    }
    let length = password.chars().count();
    if !(PASSWORD_MIN_CHARS..=PASSWORD_MAX_CHARS).contains(&length)
        || password.chars().any(char::is_control)
    {
        return Err(RegisterError::InvalidPassword);
    }
    Ok(())
}

/// Source login `strlwr(Account)`: account names are case-insensitive.
pub fn normalize_account(account: &str) -> String {
    account.to_ascii_lowercase()
}

/// Whether `account` passes the source account-name check.
pub fn valid_account_name(account: &str) -> bool {
    validate_credentials(account, "x").is_ok()
}

/// Create a new account. `Ok(Err(..))` is a refusal to report to the player.
pub fn register_account(
    storage_url: &str,
    account: &str,
    password: &str,
) -> Result<std::result::Result<(), RegisterError>> {
    if let Err(error) = validate_credentials(account, password) {
        return Ok(Err(error));
    }
    let created = local_sqlite::register_account(storage_url, account, password)?;
    Ok(if created {
        Ok(())
    } else {
        Err(RegisterError::AccountExists)
    })
}

/// Create a new account via the official website portal (QQ number required).
pub fn register_account_with_qq(
    storage_url: &str,
    account: &str,
    password: &str,
    qq: &str,
) -> Result<std::result::Result<(), RegisterError>> {
    let normalized = normalize_account(account.trim());
    if let Err(error) = validate_credentials(&normalized, password) {
        return Ok(Err(error));
    }
    let validated_qq = match validate_qq(qq) {
        Ok(val) => val,
        Err(error) => return Ok(Err(error)),
    };
    let created =
        local_sqlite::register_account_with_qq(storage_url, &normalized, password, &validated_qq)?;
    Ok(if created {
        Ok(())
    } else {
        Err(RegisterError::AccountExists)
    })
}

/// Strict login-only verification (never auto-creates an unknown account).
pub fn verify_account_existing_only(
    storage_url: &str,
    account: &str,
    password: &str,
) -> Result<VerifyExistingOutcome> {
    let normalized = normalize_account(account.trim());
    if validate_credentials(&normalized, password).is_err() {
        return Ok(VerifyExistingOutcome::WrongPassword);
    }
    local_sqlite::verify_account_existing_only(storage_url, &normalized, password)
}

pub fn verify_account(storage_url: &str, account: &str, password: &str) -> Result<bool> {
    if validate_credentials(account, password).is_err() {
        return Ok(false);
    }
    local_sqlite::verify_account(storage_url, account, password)
}

pub fn account_exists(storage_url: &str, account: &str) -> Result<bool> {
    if account.trim().is_empty() {
        return Ok(false);
    }
    local_sqlite::account_exists(storage_url, account)
}

pub fn load_account_runtime(storage_url: &str, account: &str) -> Result<AccountRuntime> {
    local_sqlite::load_account_runtime(storage_url, account)
}

pub fn list_chars(storage_url: &str, account: &str) -> Result<Vec<CharBrief>> {
    if account.trim().is_empty() {
        bail!("refusing to list characters without an account");
    }
    local_sqlite::list_chars(storage_url, account)
}
pub(crate) use local_sqlite::active_players_with_v3;
pub fn active_players(storage_url: &str) -> Result<Vec<PlayerState>> {
    local_sqlite::active_players(storage_url)
}

/// Every active character with its account and revision, for offline
/// maintenance commands run against a stopped server's local SQLite file.
/// The file must already exist (opening would otherwise create an empty one).
pub(crate) fn active_player_records(storage_url: &str) -> Result<Vec<(String, LoadedPlayer)>> {
    if !local_sqlite::handles(storage_url) {
        bail!("offline maintenance supports only local SQLite storage (sqlite:/absolute/path)");
    }
    let path = storage_url
        .strip_prefix("sqlite://")
        .or_else(|| storage_url.strip_prefix("sqlite:"))
        .unwrap_or_default();
    if !std::path::Path::new(path).is_file() {
        bail!("SQLite storage '{path}' does not exist");
    }
    local_sqlite::active_player_records(storage_url)
}

/// Rows of durable game data in the storage (the test-world isolation check).
#[cfg(any(test, feature = "test-world-harness"))]
pub(crate) fn stored_row_count(storage_url: &str) -> Result<i64> {
    local_sqlite::stored_row_count(storage_url)
}

pub fn active_character_names(storage_url: &str) -> Result<HashSet<String>> {
    Ok(active_players(storage_url)?
        .into_iter()
        .map(|player| player.name)
        .collect())
}

pub fn deleted_character_counts(storage_url: &str) -> Result<HashMap<String, u32>> {
    local_sqlite::deleted_character_counts(storage_url)
}

/// A character, and the names it is bound to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Ties {
    pub(crate) name: String,
    pub(crate) partner: String,
    pub(crate) master: String,
    pub(crate) prentice: String,
    pub(crate) former_names: Vec<String>,
}

/// The ties of the active character called `name`, whatever account it is on.
pub(crate) fn ties_of(storage_url: &str, name: &str) -> Result<Option<Ties>> {
    local_sqlite::ties_of(storage_url, name)
}

/// The active characters who are bound to `name` in any way. Reads every
/// save, so only for the rare name that leads nowhere.
pub(crate) fn tied_to(storage_url: &str, name: &str) -> Result<Vec<Ties>> {
    local_sqlite::tied_to(storage_url, name)
}

pub fn load_player_record(
    storage_url: &str,
    account: &str,
    name: &str,
) -> Result<Option<LoadedPlayer>> {
    if account.trim().is_empty() {
        bail!("refusing to load a player without an account");
    }
    if name.trim().is_empty() {
        bail!("refusing to load an unnamed player");
    }
    local_sqlite::load_player_record(storage_url, account, name)
}

/// The 3.0 record in a character's row, or `None` when it has none yet.
pub(crate) fn load_v3_record(
    storage_url: &str,
    account: &str,
    name: &str,
) -> Result<Option<crate::v3_store::V3PlayerRecord>> {
    let connection = local_sqlite::connect(storage_url)?;
    crate::v3_store::read_record(&connection, account, name).map_err(|error| anyhow::anyhow!(error))
}

/// The tower weeks, for the start of the server.
pub(crate) fn load_tower_history(storage_url: &str) -> Result<crate::v3_store::TowerHistory> {
    let connection = local_sqlite::connect(storage_url)?;
    crate::v3_store::query_tower_history(&connection).map_err(|error| anyhow::anyhow!(error))
}

#[cfg(test)]
pub fn load_player(storage_url: &str, account: &str, name: &str) -> Result<Option<PlayerState>> {
    Ok(load_player_record(storage_url, account, name)?.map(|record| record.player))
}

#[cfg(any(test, feature = "test-world-harness"))]
pub fn save_player(storage_url: &str, account: &str, player: &PlayerState) -> Result<()> {
    if account.trim().is_empty() {
        bail!(
            "refusing to save player '{}' without an account",
            player.name
        );
    }
    if player.name.trim().is_empty() {
        bail!("refusing to save an unnamed player");
    }
    local_sqlite::save_player(storage_url, account, player)
}

#[cfg(test)]
pub fn save_player_if_revision(
    storage_url: &str,
    account: &str,
    expected_revision: i64,
    player: &PlayerState,
) -> Result<i64> {
    if account.trim().is_empty() {
        bail!(
            "refusing to save player '{}' without an account",
            player.name
        );
    }
    if player.name.trim().is_empty() {
        bail!("refusing to save an unnamed player");
    }
    if expected_revision < 0 {
        bail!("invalid negative player revision {expected_revision}");
    }
    local_sqlite::save_player_if_revision(storage_url, account, expected_revision, player)
}

/// Mirror one process-authoritative snapshot without allowing an older
/// background write to replace a newer stored record.
///
/// Unlike `save_player_if_revision`, this is deliberately conditional: direct
/// mutation/transaction writes remain authoritative even when storage has a
/// surprising revision, while delayed mirror work must yield to any write that
/// has already advanced beyond its revision hint.
#[cfg(test)]
pub fn mirror_player_snapshot(
    storage_url: &str,
    account: &str,
    revision_hint: i64,
    player: &PlayerState,
) -> Result<i64> {
    let rows = crate::storage_snapshot::CharacterRows {
        account: account.to_owned(),
        revision_hint,
        player: player.clone(),
        v3_record: None,
        steps: Vec::new(),
    };
    let batch = crate::storage_snapshot::SnapshotBatch {
        characters: [((account.to_owned(), player.name.clone()), rows)].into(),
        ..Default::default()
    };
    write_batch(storage_url, &batch)?;
    Ok(load_player_record(storage_url, account, &player.name)?
        .expect("the character was just saved")
        .revision)
}

/// Refuse a storage that cannot be written, before anybody plays on it.
pub(crate) fn check_writable(storage_url: &str) -> Result<()> {
    local_sqlite::check_writable(storage_url)
}

/// Write one batch, whole or not at all.
#[cfg(test)]
pub(crate) fn write_batch(
    storage_url: &str,
    batch: &crate::storage_snapshot::SnapshotBatch,
) -> Result<()> {
    SaveFile::new(storage_url.to_owned()).write(batch)
}

/// What follows from a batch that is in storage.
fn after_save(storage_url: &str, batch: &crate::storage_snapshot::SnapshotBatch) -> Result<()> {
    for renamed in &batch.renamed {
        crate::player_log::EventLogStore::for_storage_url(storage_url)
            .rename_character(&renamed.old_name, &renamed.new_name);
    }
    crate::item_ledger::after_save(storage_url, batch);
    if batch.restores.is_empty() {
        return Ok(());
    }
    let report = drain_character_commands(storage_url).context("bring back characters")?;
    if report.ambiguous > 0 {
        tracing::warn!(
            ambiguous = report.ambiguous,
            "character restoration command is pending because its name is ambiguous"
        );
    }
    Ok(())
}

/// Recover the complete process-authoritative guild registry. A missing key is
/// a clean first start. Persisted presence is reset offline because a new
/// process has not admitted any character sessions yet.
pub fn load_guild_registry(storage_url: &str) -> Result<LoadedGuildRegistry> {
    local_sqlite::load_guild_registry(storage_url)
}

/// Mirror one server-authoritative guild snapshot without allowing delayed
/// work to replace a newer registry revision.
#[cfg(any(test, feature = "test-world-harness"))]
pub fn mirror_guild_registry_snapshot(
    storage_url: &str,
    revision_hint: i64,
    registry: &crate::guild::GuildRegistry,
) -> Result<i64> {
    if revision_hint < 0 {
        bail!("invalid guild registry revision hint {revision_hint}");
    }
    local_sqlite::mirror_guild_registry_snapshot(storage_url, revision_hint, registry)
}

pub fn save_players_if_revisions(
    storage_url: &str,
    players: &[(&str, i64, &PlayerState)],
) -> Result<Vec<i64>> {
    if players.is_empty() {
        bail!("atomic player save requires at least one character row");
    }
    local_sqlite::save_players_if_revisions(storage_url, players)
}

#[cfg(test)]
pub fn enqueue_restores(storage_url: &str, names: &[String]) -> Result<()> {
    local_sqlite::enqueue_restores(storage_url, names)
}

/// Append reward ledger rows (`crate::rewards::ledger`). Rows are written in
/// order; an invalid row fails the whole batch before anything is written.
#[cfg(test)]
pub fn append_reward_ledger(
    storage_url: &str,
    entries: &[crate::rewards::ledger::RewardLedgerEntry],
) -> Result<()> {
    for entry in entries {
        entry.validate()?;
    }
    local_sqlite::append_reward_ledger(storage_url, entries)
}

/// GM/test query: the newest `limit` ledger rows of `character` (every
/// character when empty), newest first. No GM command calls it yet.
#[cfg_attr(not(test), allow(dead_code))]
pub fn reward_ledger(
    storage_url: &str,
    character: &str,
    limit: usize,
) -> Result<Vec<crate::rewards::ledger::RewardLedgerEntry>> {
    local_sqlite::reward_ledger(storage_url, character, limit)
}

/// `(account, character)` of every 活跃度 chest claim recorded for `day`;
/// seeds the per-account daily claim limit at startup.
pub fn reward_chest_claimers(storage_url: &str, day: i32) -> Result<Vec<(String, String)>> {
    local_sqlite::reward_chest_claimers(storage_url, day)
}

/// Deletes the login addresses last used before `oldest_kept_ms`; returns how
/// many there were.
pub fn forget_login_addresses(storage_url: &str, oldest_kept_ms: u64) -> Result<usize> {
    local_sqlite::forget_login_addresses(storage_url, oldest_kept_ms)
}

/// Persist `(account, ip)` login association for audit and multi-account review.
pub fn record_account_login_ip(storage_url: &str, account: &str, ip: &str) -> Result<()> {
    if account.trim().is_empty() || ip.trim().is_empty() {
        return Ok(());
    }
    local_sqlite::record_account_login_ip(storage_url, account, ip, saved_at_unix_ms())
}

/// Load all recorded login IPs for `account` from `account_login_ips`.
pub fn load_account_login_ips(storage_url: &str, account: &str) -> Result<Vec<String>> {
    if account.trim().is_empty() {
        return Ok(Vec::new());
    }
    local_sqlite::load_account_login_ips(storage_url, account)
}

/// 删除角色: mark the account's character deleted, like the source chat
/// server (`删除=1`, ChatMain.cpp:382-409). The row, its account membership
/// and the reserved name all stay, so the name cannot be taken again and the
/// restore queue (`enqueue_restores`) can bring the character back. The
/// revision guard refuses a row that was saved after `expected_revision` was
/// read, and the bumped revision makes any older snapshot mirror a no-op.
pub fn soft_delete_character(
    storage_url: &str,
    account: &str,
    name: &str,
    expected_revision: i64,
) -> Result<CharacterDeleteOutcome> {
    if account.trim().is_empty() {
        bail!("refusing to delete a character without an account");
    }
    if name.trim().is_empty() {
        bail!("refusing to delete an unnamed character");
    }
    local_sqlite::soft_delete_character(storage_url, account, name, expected_revision)
}

pub fn drain_character_commands(storage_url: &str) -> Result<CharacterCommandDrain> {
    local_sqlite::drain_character_commands(storage_url)
}

fn source_valid_character_name_bytes(bytes: &[u8]) -> bool {
    if !(2..=16).contains(&bytes.len()) {
        return false;
    }
    let mut index = 0;
    while index < bytes.len() {
        let first = bytes[index];
        if first.is_ascii_alphanumeric() {
            index += 1;
            continue;
        }
        if index + 1 >= bytes.len() {
            return false;
        }
        let second = bytes[index + 1];
        if !(0xb0..=0xf7).contains(&first)
            || !(0xa1..=0xfe).contains(&second)
            || (first == 0xd7 && second == 0xfc)
        {
            return false;
        }
        index += 2;
    }
    true
}

pub fn source_valid_character_name(name: &str) -> bool {
    let (encoded, _, had_errors) = GBK.encode(name);
    !had_errors && source_valid_character_name_bytes(encoded.as_ref())
}

pub fn build_source_character(spec: &SourceCharacterCreationSpec) -> Result<PlayerState> {
    if !source_valid_character_name(&spec.name) {
        bail!("refusing to create an invalid CP936 source character name");
    }
    let gender = match spec.source_gender {
        0 => Gender::Male,
        1 => Gender::Female,
        value => bail!("invalid selected-source character gender {value}"),
    };
    if spec.source_portrait != 0 {
        bail!(
            "invalid selected-source creation portrait {}",
            spec.source_portrait
        );
    }
    let (profession, strength, celerity, body, soul) = match spec.source_profession {
        0 => (Profession::Buddhist, 30, 20, 30, 10),
        1 => (Profession::Scholar, 10, 10, 10, 30),
        2 => (Profession::Taoist, 10, 15, 20, 20),
        value => bail!("invalid selected-source character profession {value}"),
    };
    let &(x, y) = SOURCE_CREATION_SPAWNS
        .get(usize::from(spec.spawn_index))
        .ok_or_else(|| {
            anyhow::anyhow!(
                "invalid selected-source creation spawn index {}",
                spec.spawn_index
            )
        })?;

    let mut player = PlayerState::default();
    player.name = spec.name.clone();
    // Assistant.cpp GetFromIniFile initializes a new local INI with these
    // first-open values. Keep this fresh-character policy separate from serde
    // defaults so loading an old save never activates newly introduced work.
    player.assistant_profile.config = source_assistant_config();
    player.profession = profession;
    player.gender = gender;
    player.portrait = 0;
    player.level = 1;
    player.exp = 0;
    player.numen = 0;
    player.base_pts = 5;
    player.fight_pts = 1;
    player.live_pts = 1;
    player.strength = strength;
    player.celerity = celerity;
    player.body = body;
    player.soul = soul;
    player.speed = 4;
    player.life = 1_000;
    player.thew = 1_000;
    player.mana = 1_000;
    player.gold = 0;
    player.store_gold = 0;
    player.item_gold = 0;
    player.treasure_points = 0;
    player.quest_points = 0;
    player.pk = 0;
    player.fame = 0;
    player.honor = 0;
    player.rank = 0;
    player.menpai.clear();
    player.flower.clear();
    player.married = false;
    player.partner.clear();
    player.master.clear();
    player.prentice.clear();
    player.guild_name.clear();
    player.guild_place.clear();
    player.favor = 0;
    player.friends.clear();
    player.inventory = Default::default();
    player.skills.clear();
    player.quick_skill_ids = Default::default();
    player.sale_ad.clear();
    player.map = SOURCE_CREATION_MAP_ID.to_string();
    player.x = x;
    player.y = y;
    player.return_map.clear();
    player.return_x = 0;
    player.return_y = 0;
    player.fight_map.clear();
    player.fight_x = 0;
    player.fight_y = 0;
    player.fixed_map.clear();
    player.fixed_x = 0;
    player.fixed_y = 0;
    player.dead = false;
    player.entity_state = EntityState::Stand;
    Ok(player)
}

#[derive(Debug)]
pub(crate) struct PreparedSourceCharacter(PlayerState);

pub(crate) fn prepare_source_character_with_onboarding(
    spec: &SourceCharacterCreationSpec,
    onboarding: impl FnOnce(&mut PlayerState) -> Result<()>,
) -> Result<PreparedSourceCharacter> {
    let mut player = build_source_character(spec)?;
    onboarding(&mut player)?;
    Ok(PreparedSourceCharacter(player))
}

#[cfg(test)]
pub fn create_source_character(
    storage_url: &str,
    account: &str,
    spec: &SourceCharacterCreationSpec,
) -> Result<SourceCharacterCreationOutcome> {
    let player = build_source_character(spec)?;
    insert_source_character(storage_url, account, player)
}

pub(crate) fn insert_prepared_source_character(
    storage_url: &str,
    account: &str,
    prepared: PreparedSourceCharacter,
) -> Result<SourceCharacterCreationOutcome> {
    let outcome = insert_source_character(storage_url, account, prepared.0)?;
    if let SourceCharacterCreationOutcome::Created(created) = &outcome {
        crate::item_ledger::created(storage_url, &created.player.name);
    }
    Ok(outcome)
}

fn insert_source_character(
    storage_url: &str,
    account: &str,
    player: PlayerState,
) -> Result<SourceCharacterCreationOutcome> {
    if account.trim().is_empty() {
        bail!("refusing source character creation without an account");
    }
    if !account_exists(storage_url, account)? {
        bail!("refusing source character creation for unknown account '{account}'");
    }
    local_sqlite::insert_source_character(storage_url, account, player)
}

pub(crate) fn source_assistant_config() -> StoredAssistantConfig {
    let activity = |kind| StoredAssistantActivityConfig {
        kind,
        // Resource work takes priority over combat. Leave it opt-in at creation.
        enabled: matches!(
            kind,
            StoredAssistantActivityKind::Combat | StoredAssistantActivityKind::Pickup
        ),
        // The source first-open filter masters are off. Skin has no matching
        // source name-filter control, so it keeps the explicit absent switch.
        filter: StoredAssistantTargetFilter {
            name_filter_enabled: (kind != StoredAssistantActivityKind::Skin).then_some(false),
            ..Default::default()
        },
    };
    let skill = |quick_slot, min_interval_ms| StoredAssistantSkillSlot {
        disabled: false,
        quick_slot: Some(quick_slot),
        skill_id: String::new(),
        min_interval_ms,
        ..Default::default()
    };
    let meditation_rule = || xlqy3_shared::assistant_meditation::Rule {
        enabled: true,
        threshold_percent: 20,
    };

    StoredAssistantConfig {
        activities: [
            StoredAssistantActivityKind::Combat,
            StoredAssistantActivityKind::Pickup,
            StoredAssistantActivityKind::Gather,
            StoredAssistantActivityKind::Mine,
            StoredAssistantActivityKind::Skin,
        ]
        .into_iter()
        .map(activity)
        .collect(),
        attack_skills: (0..6).map(|slot| skill(slot, 3_000)).collect(),
        support_skills: (6..10).map(|slot| skill(slot, 30_000)).collect(),
        medicine: xlqy3_shared::assistant_medicine::Config {
            enabled: true,
            ..Default::default()
        },
        meditation: xlqy3_shared::assistant_meditation::Config {
            enabled: true,
            life: meditation_rule(),
            thew: meditation_rule(),
            mana: meditation_rule(),
            pet_life: meditation_rule(),
        },
        // Escape colors also veto acquisition when the escape master is off.
        // Only new characters get these defaults. Never normalize a saved profile.
        escape: Default::default(),
        auto_mount: true,
        chat: xlqy3_shared::assistant_chat::Config::default(),
        auto_team: true,
        auto_repair: true,
        auto_identify: false,
        auto_open_package: true,
        efficiency: StoredAssistantEfficiencyConfig {
            enabled: true,
            interval_seconds: 60,
        },
        // User decision (2026-11-14): new characters show life numbers.
        show_life: true,
        // Remake-only 自动捕捉 is opt-in: capturing spares pet monsters.
        auto_capture: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use xlqy3_shared::{
        models::{
            AscClass, AscPath, AssistantProfile, ItemSlot, SkillEntry,
            StoredAssistantActivityConfig, StoredAssistantActivityKind, StoredAssistantConfig,
            StoredAssistantTargetFilter, TaskLifecycleRecord, TaskLifecycleStatus,
            TaskObjectiveKind, TaskObjectiveRecord, TaskPresentationTimer,
        },
        wu_xing::WuXing,
    };

    /// A throwaway SQLite save in its own temp directory, removed on drop.
    struct TestStorage {
        directory: std::path::PathBuf,
        url: String,
    }

    impl TestStorage {
        fn new() -> Self {
            let directory =
                std::env::temp_dir().join(format!("xlqy3-storage-test-{}", uuid::Uuid::new_v4()));
            let url = format!("sqlite://{}", directory.join("save.sqlite3").display());
            Self { directory, url }
        }
    }

    impl Drop for TestStorage {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.directory);
        }
    }

    #[test]
    fn old_bags_expand_once_without_reordering_and_the_last_slot_round_trips() -> Result<()> {
        for length in [40, 200, 1000] {
            let mut player = PlayerState::default();
            let item = ItemSlot {
                name: "小还丹".into(),
                quantity: 7,
                source_instance_id: 42,
                ..Default::default()
            };
            player.inventory.bag[length - 1] = Some(item.clone());
            player.inventory.store[63] = Some(ItemSlot {
                source_instance_id: 43,
                ..item.clone()
            });
            normalize_inventory(&mut player)?;
            let mut old: serde_json::Value = serde_json::from_str(&encode_player(&player)?)?;
            old["version"] = 14.into();
            old["player"]["inventory"]["bag"] =
                serde_json::to_value(&player.inventory.bag.to_vec()[..length])?;
            old["player"]["inventory"]["store"] =
                serde_json::to_value(&player.inventory.store.to_vec()[..64])?;
            let (mut loaded, migrated) = decode_player(&old.to_string())?;
            assert_eq!(loaded.inventory.store, player.inventory.store);
            loaded.inventory.store.swap(63, 1999);
            assert!(migrated);
            assert_eq!(loaded.inventory.bag.len(), 1000);
            assert_eq!(loaded.inventory.bag, player.inventory.bag);
            assert_eq!(loaded.inventory.store.len(), 2000);
            assert_eq!(loaded.inventory.bag[length - 1].as_ref(), Some(&item));
            loaded.inventory.bag.swap(length - 1, 999);
            let saved = encode_player(&loaded)?;
            let (again, migrated) = decode_player(&saved)?;
            assert!(!migrated);
            assert_eq!(again.inventory.store, loaded.inventory.store);
            assert_eq!(again.inventory.bag, loaded.inventory.bag);
            assert_eq!(again.inventory.bag[999].as_ref(), Some(&item));
            let mut invalid: serde_json::Value = serde_json::from_str(&saved)?;
            assert_eq!(invalid["version"], 15);
            assert_eq!(invalid["player"]["inventory"]["bag"]["pages"][0][0], 24);
            assert_eq!(invalid["player"]["inventory"]["store"]["pages"][0][0], 49);
            invalid["player"]["inventory"]["bag"]["capacity"] = 1001.into();
            assert!(decode_player(&invalid.to_string()).is_err());
        }
        Ok(())
    }

    #[test]
    fn a_loaded_character_can_no_longer_trade_the_souls_it_has() {
        // Arrange
        let soul = |bound| {
            Some(ItemSlot {
                name: "魔魄".into(),
                quantity: 3,
                kind: 11,
                bound,
                ..ItemSlot::default()
            })
        };
        let mut player = PlayerState::default();
        player.inventory.bag[0] = soul(false);
        player.inventory.store[2] = soul(false);
        player.inventory.bag[1] = Some(ItemSlot {
            name: "小还丹".into(),
            ..soul(false).unwrap()
        });

        // Act
        let changed = normalize_inventory(&mut player).unwrap();
        let again = normalize_inventory(&mut player).unwrap();

        // Assert
        assert!(changed && !again);
        let bound = |slot: &Option<ItemSlot>| slot.as_ref().unwrap().bound;
        assert!(bound(&player.inventory.bag[0]) && bound(&player.inventory.store[2]));
        assert!(!bound(&player.inventory.bag[1]));
    }

    #[test]
    fn assistant_profile_unknown_version_fails_closed() {
        let mut player = PlayerState {
            name: "版本错误角色".into(),
            ..PlayerState::default()
        };
        player.assistant_profile.schema_version = 999;
        let error = encode_player(&player).expect_err("unknown assistant config version");
        assert!(error
            .to_string()
            .contains("unsupported assistant config version"));
    }

    #[test]
    fn delayed_background_snapshot_cannot_replace_a_newer_direct_write() -> Result<()> {
        let storage = TestStorage::new();
        let storage_url = storage.url.clone();

        let account = "storage-mirror-order-account";
        let mut player = PlayerState {
            name: "MirrorOrderHero".into(),
            map: SOURCE_CREATION_MAP_ID.into(),
            gold: 1,
            ..PlayerState::default()
        };
        save_player(&storage_url, account, &player)?;
        let stale = player.clone();

        player.gold = 99;
        let direct_revision = save_player_if_revision(&storage_url, account, 0, &player)?;
        assert_eq!(direct_revision, 1);

        let observed_revision = mirror_player_snapshot(&storage_url, account, 0, &stale)?;
        assert_eq!(observed_revision, direct_revision);
        let loaded = load_player_record(&storage_url, account, &player.name)?
            .expect("directly written player should remain present");
        assert_eq!(loaded.revision, direct_revision);
        assert_eq!(loaded.player.gold, 99);

        Ok(())
    }

    #[test]
    fn full_player_snapshot_round_trip_recovers_every_persisted_domain() -> Result<()> {
        let storage = TestStorage::new();
        let storage_url = storage.url.clone();

        fn item(id: u64, name: &str) -> ItemSlot {
            ItemSlot {
                source_instance_id: id,
                name: name.into(),
                quantity: 7,
                enchant: 4,
                bound: true,
                kind: 9,
                wear: 71,
                wear_max: 99,
                expires_at_day: 24_000,
                item_class: 3,
                quality: 5,
                cash_shop: true,
                wu_xing: WuXing::Fire,
                appearance_flags: 0x1234,
                gem_count: 2,
                pet_name: format!("灵宠-{name}"),
                pet_level: 8,
                pet_exp: 9_876,
                pet_life: 654,
                pet_faith: 77,
                sale_price: 88_888,
                hurt: 13,
                inlay_stacks: Vec::new(),
                refine_lines: Vec::new(),
                pet_spring: 0,
                pet_spring_expires_day: 0,
                pet_aptitude: 0,
                mount_tier: 0,
                item_uid: 0,
                expires_at_ms: 0,
                ..ItemSlot::default()
            }
        }

        let mut player = PlayerState {
            name: "完整快照角色".into(),
            profession: Profession::Scholar,
            gender: Gender::Female,
            portrait: 17,
            menpai: "儒家".into(),
            flower: "寒梅".into(),
            asc_class: AscClass::Fourth,
            level: 47,
            exp: 8_765_432,
            numen: 321,
            treasure_points: 654,
            quest_points: 987,
            online_time_secs: 1_234,
            award_time_secs: 1_111,
            source_flags: std::array::from_fn(|index| index as i32 + 10),
            recovery_reserves: [101, 202, 303, 404],
            base_pts: 11,
            fight_pts: 22,
            live_pts: 33,
            strength: 41,
            celerity: 42,
            body: 43,
            soul: 44,
            life: 501,
            thew: 502,
            mana: 503,
            dander: 64,
            gold: 1_000_001,
            store_gold: 2_000_002,
            item_gold: 3_000_003,
            pk: 2,
            fame: 777,
            honor: 12,
            rank: 9,
            married: true,
            partner: "伴侣".into(),
            master: "师父".into(),
            prentice: "徒弟".into(),
            guild_name: "测试帮派".into(),
            favor: 456,
            asc_path: AscPath::Immortal,
            quick_skill_ids: std::array::from_fn(|index| format!("skill/{index}")),
            assistant_profile: AssistantProfile {
                schema_version: xlqy3_shared::models::ASSISTANT_CONFIG_SCHEMA_VERSION,
                config_revision: 7,
                statistics: Default::default(),
                config: StoredAssistantConfig {
                    chat: Default::default(),
                    medicine: Default::default(),
                    meditation: Default::default(),
                    escape: Default::default(),
                    auto_mount: false,
                    auto_team: false,
                    auto_repair: false,
                    auto_identify: false,
                    auto_open_package: false,
                    efficiency: Default::default(),
                    show_life: false,
                    auto_capture: true,
                    activities: vec![StoredAssistantActivityConfig {
                        kind: StoredAssistantActivityKind::Combat,
                        enabled: true,
                        filter: StoredAssistantTargetFilter {
                            include_exact_names: vec!["武夷山强盗".into()],
                            ..Default::default()
                        },
                    }],
                    attack_skills: Vec::new(),
                    support_skills: Vec::new(),
                },
            }
            .into(),
            mount_active: true,
            on_sale: false,
            sale_ad: "完整快照摊位".into(),
            item_lock: true,
            item_lock_password: "lock-secret".into(),
            cloth_appearance: 0x1203,
            weapon_appearance: 0x45,
            task_vars: HashMap::from([("剧情计数".into(), 17)]).into(),
            task_strings: HashMap::from([("剧情文本".into(), "已确认".into())]).into(),
            task_log: vec!["旧任务".into()].into(),
            friends: vec!["好友甲".into(), "好友乙".into()].into(),
            map: "武夷山".into(),
            x: 12_345,
            y: 6_789,
            return_map: "杭州城".into(),
            return_x: 7_135,
            return_y: 9_949,
            fight_map: "七星洞".into(),
            fight_x: 333,
            fight_y: 444,
            fixed_map: "江陵府".into(),
            fixed_x: 555,
            fixed_y: 666,
            move_direction: 6,
            // Set representative connection-only fields away from their
            // defaults. The assertions below prove they do not leak through
            // the durable snapshot.
            account_kind: 7,
            member_remaining_seconds: 8_888,
            dead: true,
            party_leader: "运行时队长".into(),
            move_running: true,
            basic_attack_target: "runtime-target".into(),
            ..PlayerState::default()
        };

        player.inventory.equip[7] = Some(item(101, "持久武器"));
        player.inventory.bag[41] = Some(item(102, "持久背包物品"));
        player.inventory.quick[2] = Some(item(103, "持久快捷物品"));
        player.inventory.craft[3] = Some(item(104, "持久制造材料"));
        player.inventory.cursor = Some(item(105, "持久鼠标物品"));
        player
            .inventory
            .pending_pick_items
            .push(item(106, "持久隐藏拾取物"));
        player.inventory.sale[4] = Some(item(107, "持久摆摽物品"));
        player.inventory.store[5] = Some(item(108, "持久仓库物品"));
        player.inventory.trade[6] = Some(item(109, "持久交易物品"));
        player.inventory.next_source_instance_id = 200;
        player.skills.push(SkillEntry {
            skill_id: "儒家/冰系/001".into(),
            name: "寒冰诀".into(),
            level: 6,
            exp: 543,
            cooldown_ticks: 9,
        });
        player.task_state.transition_seq = 13;
        player.task_state.records.insert(
            "任务/完整快照".into(),
            TaskLifecycleRecord {
                id: "任务/完整快照".into(),
                title: "完整快照任务".into(),
                status: TaskLifecycleStatus::Active,
                step: 2,
                cycle: 3,
                completion_count: 1,
                repeatable: true,
                failure_reason: "尚未失败".into(),
                revision: 11,
                ..TaskLifecycleRecord::default()
            },
        );
        player.task_state.source_logs.insert("原版任务".into(), 2);
        player.task_state.source_log_order.push("原版任务".into());
        player.task_state.presentation_timers.insert(
            "timer/完整快照".into(),
            TaskPresentationTimer {
                id: "timer/完整快照".into(),
                task_id: "任务/完整快照".into(),
                cycle: 3,
                step: 2,
                duration_seconds: 600,
                source_key: "T完整快照".into(),
                started_at_epoch_seconds: 1_700_000_000,
                deadline_epoch_seconds: 1_700_000_600,
                reliability_deviation: true,
                revision: 12,
            },
        );
        player.task_state.objectives.insert(
            "timer/完整快照".into(),
            TaskObjectiveRecord {
                id: "timer/完整快照".into(),
                task_id: "任务/完整快照".into(),
                cycle: 3,
                step: 2,
                kind: TaskObjectiveKind::Timer,
                target: "任务/完整快照".into(),
                required: 600,
                progress: 7,
                complete: false,
                revision: 12,
            },
        );
        player.task_state.objectives.insert(
            "objective/完整快照".into(),
            TaskObjectiveRecord {
                id: "objective/完整快照".into(),
                task_id: "任务/完整快照".into(),
                cycle: 3,
                step: 2,
                kind: TaskObjectiveKind::Kill,
                target: "山贼".into(),
                required: 20,
                progress: 7,
                complete: false,
                revision: 13,
            },
        );
        player
            .task_state
            .source_kill_counts
            .insert("山贼".into(), 7);
        player.task_state.source_values.insert(
            "Day".into(),
            std::collections::BTreeMap::from([("每日计数".into(), 3)]),
        );
        player.task_state.source_day = 20_000;

        // Compare the complete serde projection, not a hand-picked subset.
        // Normalization runs before both persistence and the expected value so
        // source container geometry/order is tested in its canonical form.
        normalize_inventory(&mut player)?;
        normalize_task_state(&mut player)?;
        normalize_source_flags(&mut player);
        let expected = serde_json::to_value(&player)?;

        let revision = mirror_player_snapshot(&storage_url, "full-snapshot-account", 0, &player)?;
        assert_eq!(revision, 1);
        let loaded = load_player_record(&storage_url, "full-snapshot-account", &player.name)?
            .expect("full snapshot should load");
        assert_eq!(loaded.revision, revision);
        assert_eq!(serde_json::to_value(&loaded.player)?, expected);

        assert_eq!(loaded.player.account_kind, 0);
        assert_eq!(loaded.player.member_remaining_seconds, 0);
        assert!(!loaded.player.dead);
        assert!(loaded.player.party_leader.is_empty());
        assert!(!loaded.player.move_running);
        assert!(loaded.player.basic_attack_target.is_empty());
        assert_eq!(loaded.player.assistant_profile.config_revision, 7);
        assert_eq!(
            loaded.player.assistant_profile.config.activities[0]
                .filter
                .include_exact_names,
            vec!["武夷山强盗"]
        );

        Ok(())
    }

    #[test]
    fn full_guild_registry_snapshot_recovers_and_resets_presence() -> Result<()> {
        let storage = TestStorage::new();
        let storage_url = storage.url.clone();

        let mut registry = crate::guild::GuildRegistry::new();
        let mut leader = PlayerState {
            name: "掌门".into(),
            fame: 30,
            ..PlayerState::default()
        };
        registry.create("测试帮", &mut leader).unwrap();
        // Joining uses the source treasury fee; fund the guild before adding
        // the member whose durable fields this snapshot test exercises.
        registry.guilds.get_mut("测试帮").unwrap().money = 100;
        let mut member = PlayerState {
            name: "帮众".into(),
            level: 42,
            ..PlayerState::default()
        };
        registry.join("测试帮", &mut member).unwrap();
        {
            let guild = registry.guilds.get_mut("测试帮").unwrap();
            guild.money = 12_345;
            guild.exp = 9;
            guild.members.get_mut("帮众").unwrap().rank = "长老".into();
            guild.members.get_mut("帮众").unwrap().title = "护法".into();
        }

        let revision = mirror_guild_registry_snapshot(&storage_url, 0, &registry)?;
        assert_eq!(revision, 1);
        let loaded = load_guild_registry(&storage_url)?;
        assert_eq!(loaded.revision, revision);
        let guild = &loaded.registry.guilds["测试帮"];
        assert_eq!(guild.master, "掌门");
        assert_eq!(guild.money, 12_345);
        assert_eq!(guild.exp, 9);
        assert_eq!(guild.member_order, vec!["掌门", "帮众"]);
        assert_eq!(guild.members["帮众"].rank, "长老");
        assert_eq!(guild.members["帮众"].title, "护法");
        assert!(guild.members.values().all(|member| !member.online));

        let stale = registry.clone();
        registry.guilds.get_mut("测试帮").unwrap().money = 99_999;
        let current = mirror_guild_registry_snapshot(&storage_url, revision, &registry)?;
        assert_eq!(current, 2);
        assert_eq!(
            mirror_guild_registry_snapshot(&storage_url, 0, &stale)?,
            current
        );
        assert_eq!(
            load_guild_registry(&storage_url)?.registry.guilds["测试帮"].money,
            99_999
        );

        Ok(())
    }
}
