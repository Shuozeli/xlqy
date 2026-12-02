//! Redis-backed (default) or local SQLite player/account storage.
//!
//! Gameplay state is authoritative in the server process. The selected backend
//! stores a versioned `PlayerState` snapshot envelope for recovery; a storage
//! failure must not invalidate state the server has already accepted. Some
//! atomic storage call sites remain synchronous while they are migrated onto
//! the snapshot boundary. Redis remains the default URL/backend.

use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{bail, Context, Result};
use encoding_rs::GBK;
use redis::{Commands, Script};
use serde::{Deserialize, Serialize};
use xlqy3_shared::models::{
    CharBrief, EntityState, Gender, PlayerState, Profession, StoredAssistantActivityConfig,
    StoredAssistantActivityKind, StoredAssistantConfig, StoredAssistantEfficiencyConfig,
    StoredAssistantSkillSlot, StoredAssistantTargetFilter,
};

#[path = "db/local_sqlite.rs"]
mod local_sqlite;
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
pub const PLAYER_SAVE_VERSION: u32 = 12;
/// First save version whose envelope must carry `player.event_log`.
const EVENT_LOG_SAVE_VERSION: u32 = 10;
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

const GUILD_SAVE_FORMAT: &str = "xlqy3-guild-registry";
const GUILD_SAVE_VERSION: u32 = 1;

#[derive(Debug, Serialize, Deserialize)]
struct GuildSaveEnvelope {
    format: String,
    version: u32,
    saved_at_unix_ms: u64,
    registry: crate::guild::GuildRegistry,
}

#[derive(Debug, Clone)]
struct StoreSpec {
    redis_url: String,
    prefix: String,
}

impl StoreSpec {
    fn parse(input: &str) -> Self {
        let (redis_url, prefix) = input
            .split_once('#')
            .map(|(url, prefix)| (url.to_string(), prefix.to_string()))
            .unwrap_or_else(|| (input.to_string(), "xlqy3".to_string()));
        let prefix = if prefix.trim().is_empty() {
            "xlqy3".to_string()
        } else {
            prefix
        };
        Self { redis_url, prefix }
    }

    fn key(&self, suffix: impl AsRef<str>) -> String {
        format!("{}:{}", self.prefix, suffix.as_ref())
    }

    fn account_key(&self, account: &str) -> String {
        self.key(format!("account:{account}"))
    }

    fn account_chars_key(&self, account: &str) -> String {
        self.key(format!("account_chars:{account}"))
    }

    fn char_key(&self, account: &str, name: &str) -> String {
        self.key(format!("char:{account}:{name}"))
    }

    fn active_name_key(&self, folded_name: &str) -> String {
        self.key(format!("active_name:{folded_name}"))
    }

    fn restore_queue_key(&self) -> String {
        self.key("restore_commands")
    }

    fn reward_ledger_key(&self) -> String {
        self.key("reward_ledger")
    }

    fn guild_registry_key(&self) -> String {
        self.key("guild_registry")
    }

    fn char_scan_pattern(&self) -> String {
        self.key("char:*")
    }
}

fn conn(storage_url: &str) -> Result<(StoreSpec, redis::Connection)> {
    let spec = StoreSpec::parse(storage_url);
    let client = redis::Client::open(spec.redis_url.as_str())
        .with_context(|| format!("open Redis storage at '{}'", spec.redis_url))?;
    let connection = client
        .get_connection()
        .with_context(|| format!("connect Redis storage at '{}'", spec.redis_url))?;
    Ok((spec, connection))
}

fn saved_at_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(u128::from(u64::MAX)) as u64
}

fn encode_player(player: &PlayerState) -> Result<String> {
    let mut player = player.clone();
    normalize_inventory(&mut player)?;
    validate_assistant_profile(&player)?;
    crate::dungeon::validate_progress(&player.tower)?;
    crate::pet_mount::validate_save(&player)?;
    // Private map instances are process-local; never persist their key.
    crate::dungeon::sanitize_durable_location(&mut player);
    serde_json::to_string(&PlayerSaveEnvelope {
        format: PLAYER_SAVE_FORMAT.into(),
        version: PLAYER_SAVE_VERSION,
        saved_at_unix_ms: saved_at_unix_ms(),
        player,
    })
    .context("encode versioned player save")
}

fn encode_guild_registry(registry: &crate::guild::GuildRegistry) -> Result<String> {
    registry
        .validate_durable()
        .map_err(anyhow::Error::msg)
        .context("validate guild registry snapshot")?;
    serde_json::to_string(&GuildSaveEnvelope {
        format: GUILD_SAVE_FORMAT.into(),
        version: GUILD_SAVE_VERSION,
        saved_at_unix_ms: saved_at_unix_ms(),
        registry: registry.clone(),
    })
    .context("encode versioned guild registry save")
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
    Ok(changed)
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
                obj.insert("identified".to_string(), serde_json::Value::from(true));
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
        if let Some(arr) = inventory.get_mut(key).and_then(|v| v.as_array_mut()) {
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
        normalize_inventory(&mut player)?;
        normalize_task_state(&mut player)?;
        normalize_source_flags(&mut player);
        migrate_source_award_time(&mut player, 0);
        migrate_legacy_spring_pools(&mut player);
        crate::assistant::migrate_profile(&mut player.assistant_profile)?;
        // 挂机 schema 1/2 -> 3 (活动任务; removed 任务挂机 settings dropped).
        player.afk.migrate();
        validate_assistant_profile(&player)?;
        crate::dungeon::validate_progress(&player.tower)?;
        crate::pet_mount::validate_save(&player)?;
        crate::dungeon::sanitize_durable_location(&mut player);
        return Ok((player, true));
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
    if envelope.version >= PLAYER_SAVE_VERSION && statistics_missing {
        bail!("current player save is missing assistant statistics");
    }
    if envelope.version >= EVENT_LOG_SAVE_VERSION && event_log_missing {
        bail!("current player save is missing the player event log");
    }
    let mut player = envelope.player;
    let mut migrated = pre_migrated || envelope.version < PLAYER_SAVE_VERSION;
    migrated |= normalize_inventory(&mut player)?;
    migrated |= normalize_task_state(&mut player)?;
    migrated |= normalize_source_flags(&mut player);
    migrated |= migrate_source_award_time(&mut player, envelope.version);
    migrated |= migrate_legacy_spring_pools(&mut player);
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
    if local_sqlite::handles(storage_url) {
        return local_sqlite::init_schema(storage_url);
    }
    let _ = conn(storage_url)?;
    Ok(())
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
    AccountExists,
}

impl RegisterError {
    /// The player-facing message, in the source's wording where it exists.
    pub fn message(self) -> &'static str {
        match self {
            Self::InvalidAccount => xlqy3_shared::tr!("你要登录的帐号不合法"),
            Self::InvalidPassword => xlqy3_shared::tr!("密码不能为空，且最多30个字符"),
            Self::AccountExists => xlqy3_shared::tr!("该帐号已经存在"),
        }
    }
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
    let created = if local_sqlite::handles(storage_url) {
        local_sqlite::register_account(storage_url, account, password)?
    } else {
        let (spec, mut c) = conn(storage_url)?;
        let key = spec.account_key(account);
        let created: bool = redis::cmd("HSETNX")
            .arg(&key)
            .arg("password")
            .arg(password::hash(password)?)
            .query(&mut c)?;
        if created {
            let _: () = redis::pipe()
                .hset(&key, "account_kind", 0)
                .hset(&key, "member_remaining_seconds", 0)
                .query(&mut c)?;
        }
        created
    };
    Ok(if created {
        Ok(())
    } else {
        Err(RegisterError::AccountExists)
    })
}

/// Salted Argon2id password hashes (PHC strings). Rows written before
/// hashing hold the plaintext; `check` reports those so callers can upgrade.
pub(crate) mod password {
    use anyhow::{anyhow, Result};
    use argon2::password_hash::{phc::PasswordHash, PasswordHasher, PasswordVerifier};
    use argon2::Argon2;

    #[derive(Debug, PartialEq, Eq)]
    pub enum Check {
        Match,
        LegacyMatch,
        Mismatch,
    }

    pub fn hash(password: &str) -> Result<String> {
        Ok(Argon2::default()
            .hash_password(password.as_bytes())
            .map_err(|error| anyhow!("hash password: {error}"))?
            .to_string())
    }

    pub fn check(stored: &str, password: &str) -> Check {
        if stored.starts_with("$argon2") {
            return match PasswordHash::new(stored) {
                Ok(parsed)
                    if Argon2::default()
                        .verify_password(password.as_bytes(), &parsed)
                        .is_ok() =>
                {
                    Check::Match
                }
                _ => Check::Mismatch,
            };
        }
        // Legacy plaintext row: constant-time compare, then caller rehashes.
        let (a, b) = (stored.as_bytes(), password.as_bytes());
        let mut diff = a.len() ^ b.len();
        for (x, y) in a.iter().zip(b) {
            diff |= usize::from(x ^ y);
        }
        if diff == 0 {
            Check::LegacyMatch
        } else {
            Check::Mismatch
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn hashed_password_verifies_and_rejects_wrong_password() {
            // Arrange
            let stored = hash("correct horse").unwrap();

            // Act
            let right = check(&stored, "correct horse");
            let wrong = check(&stored, "battery staple");

            // Assert
            assert!(stored.starts_with("$argon2id$"));
            assert_eq!(right, Check::Match);
            assert_eq!(wrong, Check::Mismatch);
        }

        #[test]
        fn legacy_plaintext_row_is_reported_for_upgrade() {
            // Arrange
            let stored = "old-pass";

            // Act
            let result = check(stored, "old-pass");

            // Assert
            assert_eq!(result, Check::LegacyMatch);
            assert_eq!(check(stored, "old-pas"), Check::Mismatch);
        }
    }
}

pub fn verify_account(storage_url: &str, account: &str, password: &str) -> Result<bool> {
    if validate_credentials(account, password).is_err() {
        return Ok(false);
    }
    if local_sqlite::handles(storage_url) {
        return local_sqlite::verify_account(storage_url, account, password);
    }
    // Same rule as local saves: a new account name is created on first login
    // (password hashed); an existing account needs its password, and a
    // legacy plaintext password is accepted once and upgraded.
    let (spec, mut c) = conn(storage_url)?;
    let key = spec.account_key(account);
    let stored: Option<String> = c.hget(&key, "password")?;
    let Some(stored) = stored else {
        let created: bool = redis::cmd("HSETNX")
            .arg(&key)
            .arg("password")
            .arg(password::hash(password)?)
            .query(&mut c)?;
        if created {
            let _: () = redis::pipe()
                .hset(&key, "account_kind", 0)
                .hset(&key, "member_remaining_seconds", 0)
                .query(&mut c)?;
            return Ok(true);
        }
        return verify_account(storage_url, account, password);
    };
    Ok(match password::check(&stored, password) {
        password::Check::Match => true,
        password::Check::LegacyMatch => {
            let _: () = c.hset(&key, "password", password::hash(password)?)?;
            true
        }
        password::Check::Mismatch => false,
    })
}

pub fn account_exists(storage_url: &str, account: &str) -> Result<bool> {
    if account.trim().is_empty() {
        return Ok(false);
    }
    if local_sqlite::handles(storage_url) {
        return local_sqlite::account_exists(storage_url, account);
    }
    let (spec, mut c) = conn(storage_url)?;
    Ok(c.exists(spec.account_key(account))?)
}

pub fn load_account_runtime(storage_url: &str, account: &str) -> Result<AccountRuntime> {
    if local_sqlite::handles(storage_url) {
        return local_sqlite::load_account_runtime(storage_url, account);
    }
    let (spec, mut c) = conn(storage_url)?;
    let key = spec.account_key(account);
    let values: HashMap<String, String> = c.hgetall(key)?;
    Ok(AccountRuntime {
        kind: values
            .get("account_kind")
            .and_then(|v| v.parse().ok())
            .unwrap_or_default(),
        member_remaining_seconds: values
            .get("member_remaining_seconds")
            .and_then(|v| v.parse().ok())
            .unwrap_or_default(),
    })
}

pub fn list_chars(storage_url: &str, account: &str) -> Result<Vec<CharBrief>> {
    if account.trim().is_empty() {
        bail!("refusing to list characters without an account");
    }
    if local_sqlite::handles(storage_url) {
        return local_sqlite::list_chars(storage_url, account);
    }
    let (spec, mut c) = conn(storage_url)?;
    let mut names: Vec<String> = c.smembers(spec.account_chars_key(account))?;
    names.sort();
    let mut out = Vec::new();
    for name in names {
        if let Some(record) = load_player_record(storage_url, account, &name)? {
            let ps = record.player;
            out.push(CharBrief {
                name: ps.name.clone(),
                level: ps.level,
                profession: ps.profession,
                gender: ps.gender,
                map: ps.map.clone(),
                portrait: ps.portrait,
            });
        }
    }
    Ok(out)
}

pub fn active_players(storage_url: &str) -> Result<Vec<PlayerState>> {
    if local_sqlite::handles(storage_url) {
        return local_sqlite::active_players(storage_url);
    }
    let (spec, mut c) = conn(storage_url)?;
    let keys: Vec<String> = c.scan_match(spec.char_scan_pattern())?.collect();
    let mut players = Vec::new();
    for key in keys {
        let deleted: i32 = c.hget(&key, "deleted").unwrap_or(0);
        if deleted != 0 {
            continue;
        }
        let Some(json): Option<String> = c.hget(&key, "data").ok() else {
            continue;
        };
        players.push(decode_player(&json)?.0);
    }
    players.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(players)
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

pub fn active_character_names(storage_url: &str) -> Result<HashSet<String>> {
    Ok(active_players(storage_url)?
        .into_iter()
        .map(|player| player.name)
        .collect())
}

pub fn deleted_character_counts(storage_url: &str) -> Result<HashMap<String, u32>> {
    if local_sqlite::handles(storage_url) {
        return local_sqlite::deleted_character_counts(storage_url);
    }
    let (spec, mut c) = conn(storage_url)?;
    let keys: Vec<String> = c.scan_match(spec.char_scan_pattern())?.collect();
    let mut counts = HashMap::new();
    for key in keys {
        let deleted: i32 = c.hget(&key, "deleted").unwrap_or(0);
        if deleted == 0 {
            continue;
        }
        let Some(json): Option<String> = c.hget(&key, "data").ok() else {
            continue;
        };
        let player = decode_player(&json)?.0;
        *counts.entry(player.name).or_insert(0) += 1;
    }
    Ok(counts)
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
    if local_sqlite::handles(storage_url) {
        return local_sqlite::load_player_record(storage_url, account, name);
    }
    let (spec, mut c) = conn(storage_url)?;
    let key = spec.char_key(account, name);
    let exists: bool = c.exists(&key)?;
    if !exists {
        return Ok(None);
    }
    let deleted: i32 = c.hget(&key, "deleted").unwrap_or(0);
    if deleted != 0 {
        return Ok(None);
    }
    let json: String = c.hget(&key, "data")?;
    let revision: i64 = c.hget(&key, "revision")?;
    let (player, legacy) = decode_player(&json)?;
    let revision = if legacy {
        save_player_if_revision(storage_url, account, revision, &player)?
    } else {
        revision
    };
    Ok(Some(LoadedPlayer { player, revision }))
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
    if local_sqlite::handles(storage_url) {
        return local_sqlite::save_player(storage_url, account, player);
    }
    let (spec, mut c) = conn(storage_url)?;
    let json = encode_player(player)?;
    let key = spec.char_key(account, &player.name);
    let current_revision: Option<i64> = c.hget(&key, "revision").ok();
    let revision = current_revision.unwrap_or(-1).saturating_add(1);
    let _: () = redis::pipe()
        .hset(&key, "data", json)
        .hset(&key, "revision", revision)
        .hset(&key, "deleted", 0)
        .sadd(spec.account_chars_key(account), &player.name)
        .set(
            spec.active_name_key(&player.name.to_ascii_lowercase()),
            format!("{account}:{}", player.name),
        )
        .query(&mut c)?;
    Ok(())
}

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
    if local_sqlite::handles(storage_url) {
        return local_sqlite::save_player_if_revision(
            storage_url,
            account,
            expected_revision,
            player,
        );
    }
    let (spec, mut c) = conn(storage_url)?;
    let key = spec.char_key(account, &player.name);
    let json = encode_player(player)?;
    let updated: i64 = Script::new(
        r#"
        local expected = tonumber(ARGV[1])
        local current = tonumber(redis.call('HGET', KEYS[1], 'revision') or '-1')
        if current < expected then current = expected end
        local next = current + 1
        redis.call('HSET', KEYS[1], 'data', ARGV[2], 'revision', next, 'deleted', 0)
        redis.call('SADD', KEYS[2], ARGV[3])
        redis.call('SET', KEYS[3], ARGV[4])
        return next
        "#,
    )
    .key(key)
    .key(spec.account_chars_key(account))
    .key(spec.active_name_key(&player.name.to_ascii_lowercase()))
    .arg(expected_revision)
    .arg(json)
    .arg(&player.name)
    .arg(format!("{account}:{}", player.name))
    .invoke(&mut c)?;
    Ok(updated)
}

/// Mirror one process-authoritative snapshot without allowing an older
/// background write to replace a newer Redis record.
///
/// Unlike `save_player_if_revision`, this is deliberately conditional: direct
/// mutation/transaction writes remain authoritative even when Redis has a
/// surprising revision, while delayed mirror work must yield to any write that
/// has already advanced beyond its revision hint.
pub fn mirror_player_snapshot(
    storage_url: &str,
    account: &str,
    revision_hint: i64,
    player: &PlayerState,
) -> Result<i64> {
    if account.trim().is_empty() {
        bail!(
            "refusing to mirror player '{}' without an account",
            player.name
        );
    }
    if player.name.trim().is_empty() {
        bail!("refusing to mirror an unnamed player");
    }
    if revision_hint < 0 {
        bail!("invalid negative player revision hint {revision_hint}");
    }
    if local_sqlite::handles(storage_url) {
        return local_sqlite::mirror_player_snapshot(storage_url, account, revision_hint, player);
    }
    let (spec, mut c) = conn(storage_url)?;
    let key = spec.char_key(account, &player.name);
    let json = encode_player(player)?;
    let revision: i64 = Script::new(
        r#"
        local expected = tonumber(ARGV[1])
        local current = tonumber(redis.call('HGET', KEYS[1], 'revision') or '-1')
        if current > expected then return current end
        local next = expected + 1
        redis.call('HSET', KEYS[1], 'data', ARGV[2], 'revision', next, 'deleted', 0)
        redis.call('SADD', KEYS[2], ARGV[3])
        redis.call('SET', KEYS[3], ARGV[4])
        return next
        "#,
    )
    .key(key)
    .key(spec.account_chars_key(account))
    .key(spec.active_name_key(&player.name.to_ascii_lowercase()))
    .arg(revision_hint)
    .arg(json)
    .arg(&player.name)
    .arg(format!("{account}:{}", player.name))
    .invoke(&mut c)?;
    Ok(revision)
}

/// Recover the complete process-authoritative guild registry. A missing key is
/// a clean first start. Persisted presence is reset offline because a new
/// process has not admitted any character sessions yet.
pub fn load_guild_registry(storage_url: &str) -> Result<LoadedGuildRegistry> {
    if local_sqlite::handles(storage_url) {
        return local_sqlite::load_guild_registry(storage_url);
    }
    let (spec, mut c) = conn(storage_url)?;
    let key = spec.guild_registry_key();
    if !c.exists(&key)? {
        return Ok(LoadedGuildRegistry {
            registry: crate::guild::GuildRegistry::new(),
            revision: 0,
        });
    }
    let json: String = c.hget(&key, "data")?;
    let revision: i64 = c.hget(&key, "revision")?;
    if revision < 0 {
        bail!("invalid guild registry revision {revision}");
    }
    Ok(LoadedGuildRegistry {
        registry: decode_guild_registry(&json)?,
        revision,
    })
}

/// Mirror one server-authoritative guild snapshot without allowing delayed
/// work to replace a newer registry revision.
pub fn mirror_guild_registry_snapshot(
    storage_url: &str,
    revision_hint: i64,
    registry: &crate::guild::GuildRegistry,
) -> Result<i64> {
    if revision_hint < 0 {
        bail!("invalid guild registry revision hint {revision_hint}");
    }
    if local_sqlite::handles(storage_url) {
        return local_sqlite::mirror_guild_registry_snapshot(storage_url, revision_hint, registry);
    }
    let (spec, mut c) = conn(storage_url)?;
    let key = spec.guild_registry_key();
    let json = encode_guild_registry(registry)?;
    let revision: i64 = Script::new(
        r#"
        local expected = tonumber(ARGV[1])
        local current = tonumber(redis.call('HGET', KEYS[1], 'revision') or '-1')
        if current > expected then return current end
        local next = expected + 1
        redis.call('HSET', KEYS[1], 'data', ARGV[2], 'revision', next)
        return next
        "#,
    )
    .key(key)
    .arg(revision_hint)
    .arg(json)
    .invoke(&mut c)?;
    Ok(revision)
}

pub fn save_players_if_revisions(
    storage_url: &str,
    players: &[(&str, i64, &PlayerState)],
) -> Result<Vec<i64>> {
    if players.is_empty() {
        bail!("atomic player save requires at least one character row");
    }
    if local_sqlite::handles(storage_url) {
        return local_sqlite::save_players_if_revisions(storage_url, players);
    }
    let (spec, mut c) = conn(storage_url)?;
    let mut identities = HashSet::with_capacity(players.len());
    let script = Script::new(
        r#"
        local n = tonumber(ARGV[1])
        local out = {}
        for i = 1, n do
          local key = KEYS[((i - 1) * 3) + 1]
          local account_chars = KEYS[((i - 1) * 3) + 2]
          local active_name = KEYS[((i - 1) * 3) + 3]
          local expected = tonumber(ARGV[1 + ((i - 1) * 4) + 1])
          local json = ARGV[1 + ((i - 1) * 4) + 2]
          local name = ARGV[1 + ((i - 1) * 4) + 3]
          local active_value = ARGV[1 + ((i - 1) * 4) + 4]
          local current = tonumber(redis.call('HGET', key, 'revision') or '-1')
          if current < expected then current = expected end
          local next = current + 1
          redis.call('HSET', key, 'data', json, 'revision', next, 'deleted', 0)
          redis.call('SADD', account_chars, name)
          redis.call('SET', active_name, active_value)
          table.insert(out, next)
        end
        return out
        "#,
    );
    let mut invocation = script.prepare_invoke();
    invocation.arg(players.len() as i64);
    for (account, revision, player) in players {
        if account.trim().is_empty() || player.name.trim().is_empty() || *revision < 0 {
            bail!("invalid atomic player save row");
        }
        if !identities.insert(((*account).to_string(), player.name.clone())) {
            bail!(
                "atomic player save contains duplicate account '{}' character '{}'",
                account,
                player.name
            );
        }
        invocation.key(spec.char_key(account, &player.name));
        invocation.key(spec.account_chars_key(account));
        invocation.key(spec.active_name_key(&player.name.to_ascii_lowercase()));
        invocation.arg(*revision);
        invocation.arg(encode_player(player)?);
        invocation.arg(&player.name);
        invocation.arg(format!("{account}:{}", player.name));
    }
    let revisions: Vec<i64> = invocation.invoke(&mut c)?;
    if revisions.len() != players.len() {
        bail!("Redis player snapshot save returned an invalid revision count");
    }
    Ok(revisions)
}

pub fn save_two_players_if_revisions(
    storage_url: &str,
    first_account: &str,
    first_revision: i64,
    first: &PlayerState,
    second_account: &str,
    second_revision: i64,
    second: &PlayerState,
) -> Result<(i64, i64)> {
    let revisions = save_players_if_revisions(
        storage_url,
        &[
            (first_account, first_revision, first),
            (second_account, second_revision, second),
        ],
    )?;
    Ok((revisions[0], revisions[1]))
}

pub fn rename_player_and_partner_if_revisions(
    storage_url: &str,
    actor_account: &str,
    actor_old_name: &str,
    actor_expected_revision: i64,
    actor: &PlayerState,
    partner: Option<(&str, i64, &PlayerState)>,
) -> Result<(i64, Option<i64>)> {
    if actor_account.trim().is_empty()
        || actor_old_name.trim().is_empty()
        || actor.name.trim().is_empty()
        || actor_old_name == actor.name
        || actor_expected_revision < 0
    {
        bail!("invalid player rename request");
    }
    if local_sqlite::handles(storage_url) {
        return local_sqlite::rename_player_and_partner_if_revisions(
            storage_url,
            actor_account,
            actor_old_name,
            actor_expected_revision,
            actor,
            partner,
        );
    }
    let (spec, mut c) = conn(storage_url)?;
    let old_key = spec.char_key(actor_account, actor_old_name);
    let new_key = spec.char_key(actor_account, &actor.name);
    let active_new = spec.active_name_key(&actor.name.to_ascii_lowercase());
    let active_old = spec.active_name_key(&actor_old_name.to_ascii_lowercase());
    let actor_json = encode_player(actor)?;
    let script = Script::new(
        r#"
        local has_partner = tonumber(ARGV[4])
        local actor_expected = tonumber(ARGV[1])
        local actor_current = tonumber(redis.call('HGET', KEYS[1], 'revision') or '-1')
        if actor_current < actor_expected then actor_current = actor_expected end
        local actor_next = actor_current + 1
        if has_partner == 1 then
          local partner_expected = tonumber(ARGV[5])
          local partner_current = tonumber(redis.call('HGET', KEYS[5], 'revision') or '-1')
          if partner_current < partner_expected then partner_current = partner_expected end
          redis.call('HSET', KEYS[5], 'data', ARGV[8], 'revision', partner_current + 1, 'deleted', 0)
        end
        redis.call('HSET', KEYS[2], 'data', ARGV[2], 'revision', actor_next, 'deleted', 0)
        redis.call('DEL', KEYS[1])
        redis.call('SREM', KEYS[4], ARGV[3])
        redis.call('SADD', KEYS[4], ARGV[6])
        redis.call('DEL', KEYS[6])
        redis.call('SET', KEYS[3], ARGV[7])
        if has_partner == 1 then
          local partner_next = tonumber(redis.call('HGET', KEYS[5], 'revision') or ARGV[5])
          return {actor_next, partner_next}
        end
        return {actor_next}
        "#,
    );
    script
        .key(old_key)
        .key(new_key)
        .key(active_new)
        .key(spec.account_chars_key(actor_account))
        .key(
            partner
                .as_ref()
                .map(|(account, _, player)| spec.char_key(account, &player.name))
                .unwrap_or_else(|| spec.key("unused-partner-key")),
        )
        .key(active_old)
        .arg(actor_expected_revision)
        .arg(actor_json)
        .arg(actor_old_name)
        .arg(i32::from(partner.is_some()))
        .arg(partner.as_ref().map(|(_, rev, _)| *rev).unwrap_or(0))
        .arg(&actor.name)
        .arg(format!("{actor_account}:{}", actor.name))
        .arg(match partner {
            Some((_, _, player)) => encode_player(player)?,
            None => String::new(),
        });
    let revisions: Vec<i64> = script.invoke(&mut c)?;
    if revisions.is_empty() || revisions[0] < 0 {
        bail!("Redis player rename snapshot returned an invalid revision");
    }
    Ok((revisions[0], revisions.get(1).copied()))
}

pub fn enqueue_restores(storage_url: &str, names: &[String]) -> Result<()> {
    if local_sqlite::handles(storage_url) {
        return local_sqlite::enqueue_restores(storage_url, names);
    }
    let (spec, mut c) = conn(storage_url)?;
    if names.is_empty() {
        return Ok(());
    }
    let _: () = c.rpush(spec.restore_queue_key(), names)?;
    Ok(())
}

/// Append reward ledger rows (`crate::rewards::ledger`). Rows are written in
/// order; an invalid row fails the whole batch before anything is written.
pub fn append_reward_ledger(
    storage_url: &str,
    entries: &[crate::rewards::ledger::RewardLedgerEntry],
) -> Result<()> {
    for entry in entries {
        entry.validate()?;
    }
    if local_sqlite::handles(storage_url) {
        return local_sqlite::append_reward_ledger(storage_url, entries);
    }
    if entries.is_empty() {
        return Ok(());
    }
    let (spec, mut c) = conn(storage_url)?;
    let rows: Vec<String> = entries.iter().map(|entry| entry.to_redis_row()).collect();
    let _: () = c.rpush(spec.reward_ledger_key(), rows)?;
    Ok(())
}

/// GM/test query: the newest `limit` ledger rows of `character` (every
/// character when empty), newest first. No GM command calls it yet.
#[cfg_attr(not(test), allow(dead_code))]
pub fn reward_ledger(
    storage_url: &str,
    character: &str,
    limit: usize,
) -> Result<Vec<crate::rewards::ledger::RewardLedgerEntry>> {
    if local_sqlite::handles(storage_url) {
        return local_sqlite::reward_ledger(storage_url, character, limit);
    }
    let (spec, mut c) = conn(storage_url)?;
    let rows: Vec<String> = c.lrange(spec.reward_ledger_key(), 0, -1)?;
    let mut entries = Vec::new();
    for (index, row) in rows.iter().enumerate().rev() {
        let entry =
            crate::rewards::ledger::RewardLedgerEntry::from_redis_row(index as i64 + 1, row)?;
        if character.is_empty() || entry.character == character {
            entries.push(entry);
            if entries.len() >= limit {
                break;
            }
        }
    }
    Ok(entries)
}

/// `(account, character)` of every 活跃度 chest claim recorded for `day`;
/// seeds the per-account daily claim limit at startup.
pub fn reward_chest_claimers(storage_url: &str, day: i32) -> Result<Vec<(String, String)>> {
    if local_sqlite::handles(storage_url) {
        return local_sqlite::reward_chest_claimers(storage_url, day);
    }
    let (spec, mut c) = conn(storage_url)?;
    let rows: Vec<String> = c.lrange(spec.reward_ledger_key(), 0, -1)?;
    let mut claimers = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let entry =
            crate::rewards::ledger::RewardLedgerEntry::from_redis_row(index as i64 + 1, row)?;
        if entry.day == day && entry.is_chest_claim() {
            let pair = (entry.account, entry.character);
            if !claimers.contains(&pair) {
                claimers.push(pair);
            }
        }
    }
    Ok(claimers)
}

pub fn save_player_and_enqueue_restores_if_revision(
    storage_url: &str,
    account: &str,
    expected_revision: i64,
    player: &PlayerState,
    names: &[String],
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
    if local_sqlite::handles(storage_url) {
        return local_sqlite::save_player_and_enqueue_restores_if_revision(
            storage_url,
            account,
            expected_revision,
            player,
            names,
        );
    }
    let (spec, mut c) = conn(storage_url)?;
    let key = spec.char_key(account, &player.name);
    let json = encode_player(player)?;
    let script = Script::new(
        r#"
        local expected = tonumber(ARGV[1])
        local current = tonumber(redis.call('HGET', KEYS[1], 'revision') or '-1')
        if current < expected then current = expected end
        local next = current + 1
        redis.call('HSET', KEYS[1], 'data', ARGV[2], 'revision', next, 'deleted', 0)
        redis.call('SADD', KEYS[3], ARGV[4])
        redis.call('SET', KEYS[4], ARGV[5])
        local n = tonumber(ARGV[3])
        for i = 1, n do
          redis.call('RPUSH', KEYS[2], ARGV[5 + i])
        end
        return next
        "#,
    );
    let mut invocation = script.prepare_invoke();
    invocation
        .key(key)
        .key(spec.restore_queue_key())
        .key(spec.account_chars_key(account))
        .key(spec.active_name_key(&player.name.to_ascii_lowercase()))
        .arg(expected_revision)
        .arg(json)
        .arg(names.len() as i64)
        .arg(&player.name)
        .arg(format!("{account}:{}", player.name));
    for name in names {
        invocation.arg(name);
    }
    let updated: i64 = invocation.invoke(&mut c)?;
    if updated < 0 {
        bail!(
            "stale player save rejected for account '{}' character '{}' at revision {}",
            account,
            player.name,
            expected_revision,
        );
    }
    Ok(updated)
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
    if local_sqlite::handles(storage_url) {
        return local_sqlite::soft_delete_character(storage_url, account, name, expected_revision);
    }
    let (spec, mut c) = conn(storage_url)?;
    let outcome: i64 = Script::new(
        r#"
        if redis.call('EXISTS', KEYS[1]) == 0 then return 0 end
        if tonumber(redis.call('HGET', KEYS[1], 'deleted') or '0') ~= 0 then return 0 end
        local current = tonumber(redis.call('HGET', KEYS[1], 'revision') or '-1')
        if current ~= tonumber(ARGV[1]) then return -1 end
        redis.call('HSET', KEYS[1], 'deleted', 1, 'revision', current + 1)
        return 1
        "#,
    )
    .key(spec.char_key(account, name))
    .arg(expected_revision)
    .invoke(&mut c)?;
    Ok(match outcome {
        1 => CharacterDeleteOutcome::Deleted,
        0 => CharacterDeleteOutcome::Missing,
        _ => CharacterDeleteOutcome::Stale,
    })
}

pub fn drain_character_commands(storage_url: &str) -> Result<CharacterCommandDrain> {
    if local_sqlite::handles(storage_url) {
        return local_sqlite::drain_character_commands(storage_url);
    }
    let (spec, mut c) = conn(storage_url)?;
    let queue = spec.restore_queue_key();
    let names: Vec<String> = c.lrange(&queue, 0, -1)?;
    let _: () = c.del(&queue)?;
    let mut report = CharacterCommandDrain::default();
    for name in names {
        let keys: Vec<String> = c.scan_match(spec.char_scan_pattern())?.collect();
        let mut deleted = Vec::new();
        for key in keys {
            let deleted_flag: i32 = c.hget(&key, "deleted").unwrap_or(0);
            if deleted_flag == 0 {
                continue;
            }
            let Some(json): Option<String> = c.hget(&key, "data").ok() else {
                continue;
            };
            if decode_player(&json)?.0.name == name {
                deleted.push(key);
            }
        }
        if deleted.len() > 1 {
            let _: () = c.rpush(&queue, &name)?;
            report.ambiguous += 1;
            continue;
        }
        if let Some(key) = deleted.first() {
            let revision: i64 = c.hget(key, "revision").unwrap_or(0);
            let _: () = c.hset_multiple(
                key,
                &[("deleted", "0"), ("revision", &(revision + 1).to_string())],
            )?;
        }
        report.completed += 1;
    }
    Ok(report)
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
    insert_source_character(storage_url, account, prepared.0)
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
    if local_sqlite::handles(storage_url) {
        return local_sqlite::insert_source_character(storage_url, account, player);
    }
    let (spec, mut c) = conn(storage_url)?;
    let key = spec.char_key(account, &player.name);
    let active_key = spec.active_name_key(&player.name.to_ascii_lowercase());
    let json = encode_player(&player)?;
    let created: i64 = Script::new(
        r#"
        if redis.call('EXISTS', KEYS[2]) ~= 0 then return 0 end
        if redis.call('EXISTS', KEYS[1]) ~= 0 then return 0 end
        redis.call('SET', KEYS[2], ARGV[3])
        redis.call('HSET', KEYS[1], 'data', ARGV[1], 'revision', 0, 'deleted', 0)
        redis.call('SADD', KEYS[3], ARGV[2])
        return 1
        "#,
    )
    .key(key)
    .key(active_key)
    .key(spec.account_chars_key(account))
    .arg(json)
    .arg(&player.name)
    .arg(format!("{account}:{}", player.name))
    .invoke(&mut c)?;
    if created == 0 {
        Ok(SourceCharacterCreationOutcome::RejectedNameOccupied)
    } else {
        Ok(SourceCharacterCreationOutcome::Created(LoadedPlayer {
            player,
            revision: 0,
        }))
    }
}

pub(crate) fn source_assistant_config() -> StoredAssistantConfig {
    let activity = |kind| StoredAssistantActivityConfig {
        kind,
        enabled: true,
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
        escape: xlqy3_shared::assistant_escape::Config {
            enabled: true,
            green: true,
            blue: true,
            purple: true,
            gold: true,
        },
        auto_mount: true,
        chat: xlqy3_shared::assistant_chat::Config::default(),
        auto_team: true,
        auto_repair: true,
        auto_identify: true,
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

    fn test_storage_url() -> String {
        let redis_base =
            std::env::var("XLQY_REDIS_URL").unwrap_or_else(|_| "redis://127.0.0.1:6379/0".into());
        format!(
            "{}#xlqy3_storage_test_{}",
            redis_base.split('#').next().unwrap_or(&redis_base),
            uuid::Uuid::new_v4()
        )
    }

    fn clear_prefix(storage_url: &str) -> Result<()> {
        let (spec, mut c) = conn(storage_url)?;
        let keys: Vec<String> = c.scan_match(spec.key("*"))?.collect();
        if !keys.is_empty() {
            let _: () = redis::cmd("DEL").arg(keys).query(&mut c)?;
        }
        Ok(())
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
    fn server_snapshot_push_accepts_stale_redis_revision_and_enqueues_restore() -> Result<()> {
        let storage_url = test_storage_url();
        if conn(&storage_url).is_err() {
            eprintln!("skipping Redis storage test because Redis is unavailable");
            return Ok(());
        }
        clear_prefix(&storage_url)?;

        let account = "storage-atomic-account";
        let mut player = PlayerState {
            name: "AtomicHero".into(),
            map: SOURCE_CREATION_MAP_ID.into(),
            ..PlayerState::default()
        };
        save_player(&storage_url, account, &player)?;
        let loaded = load_player_record(&storage_url, account, &player.name)?
            .expect("seeded player should load");
        assert_eq!(loaded.revision, 0);

        player.gold = 10;
        let restores = vec!["RestoreTarget".to_string()];
        let next = save_player_and_enqueue_restores_if_revision(
            &storage_url,
            account,
            0,
            &player,
            &restores,
        )?;
        assert_eq!(next, 1);
        assert_eq!(
            load_player_record(&storage_url, account, &player.name)?
                .expect("saved player should load")
                .player
                .gold,
            10
        );

        let (spec, mut c) = conn(&storage_url)?;
        let queued: Vec<String> = c.lrange(spec.restore_queue_key(), 0, -1)?;
        assert_eq!(queued, restores);

        player.gold = 99;
        let second_restore = "ShouldQueueBecauseServerStateIsAuthoritative".to_string();
        let next = save_player_and_enqueue_restores_if_revision(
            &storage_url,
            account,
            0,
            &player,
            std::slice::from_ref(&second_restore),
        )?;
        assert_eq!(next, 2);
        assert_eq!(
            load_player_record(&storage_url, account, &player.name)?
                .expect("player should still load")
                .player
                .gold,
            99,
            "Redis must accept the server's authoritative snapshot"
        );
        let queued_after_stale: Vec<String> = c.lrange(spec.restore_queue_key(), 0, -1)?;
        assert_eq!(
            queued_after_stale,
            vec![restores[0].clone(), second_restore],
            "restore queue follows accepted server snapshots"
        );

        clear_prefix(&storage_url)?;
        Ok(())
    }

    #[test]
    fn delayed_background_snapshot_cannot_replace_a_newer_direct_write() -> Result<()> {
        let storage_url = test_storage_url();
        if conn(&storage_url).is_err() {
            eprintln!("skipping Redis storage test because Redis is unavailable");
            return Ok(());
        }
        clear_prefix(&storage_url)?;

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

        clear_prefix(&storage_url)?;
        Ok(())
    }

    #[test]
    fn atomic_two_player_snapshot_updates_both_rows_and_returns_revisions() -> Result<()> {
        let storage_url = test_storage_url();
        if conn(&storage_url).is_err() {
            eprintln!("skipping Redis storage test because Redis is unavailable");
            return Ok(());
        }
        clear_prefix(&storage_url)?;

        let mut left = PlayerState {
            name: "AtomicTradeLeft".into(),
            map: SOURCE_CREATION_MAP_ID.into(),
            gold: 1_000,
            ..PlayerState::default()
        };
        let mut right = PlayerState {
            name: "AtomicTradeRight".into(),
            map: SOURCE_CREATION_MAP_ID.into(),
            gold: 2_000,
            ..PlayerState::default()
        };
        save_player(&storage_url, "atomic-left", &left)?;
        save_player(&storage_url, "atomic-right", &right)?;

        left.gold = 1_250;
        right.gold = 1_750;
        let (left_revision, right_revision) = save_two_players_if_revisions(
            &storage_url,
            "atomic-left",
            0,
            &left,
            "atomic-right",
            0,
            &right,
        )?;
        assert_eq!((left_revision, right_revision), (1, 1));
        assert_eq!(
            load_player_record(&storage_url, "atomic-left", &left.name)?
                .expect("left row")
                .player
                .gold,
            1_250
        );
        assert_eq!(
            load_player_record(&storage_url, "atomic-right", &right.name)?
                .expect("right row")
                .player
                .gold,
            1_750
        );

        clear_prefix(&storage_url)?;
        Ok(())
    }

    #[test]
    fn full_player_snapshot_round_trip_recovers_every_persisted_domain() -> Result<()> {
        let storage_url = test_storage_url();
        if conn(&storage_url).is_err() {
            eprintln!("skipping Redis storage test because Redis is unavailable");
            return Ok(());
        }
        clear_prefix(&storage_url)?;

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
                identified: false,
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
            manage_time_seconds: 222,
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
            },
            mount_active: true,
            on_sale: false,
            sale_ad: "完整快照摊位".into(),
            item_lock: true,
            item_lock_password: "lock-secret".into(),
            cloth_appearance: 0x1203,
            weapon_appearance: 0x45,
            task_vars: HashMap::from([("剧情计数".into(), 17)]),
            task_strings: HashMap::from([("剧情文本".into(), "已确认".into())]),
            task_log: vec!["旧任务".into()],
            friends: vec!["好友甲".into(), "好友乙".into()],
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
            trust_manage_requested: true,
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
            .expect("full Redis snapshot should load");
        assert_eq!(loaded.revision, revision);
        assert_eq!(serde_json::to_value(&loaded.player)?, expected);

        assert_eq!(loaded.player.account_kind, 0);
        assert_eq!(loaded.player.member_remaining_seconds, 0);
        assert!(!loaded.player.trust_manage_requested);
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

        clear_prefix(&storage_url)?;
        Ok(())
    }

    #[test]
    fn full_guild_registry_snapshot_recovers_and_resets_presence() -> Result<()> {
        let storage_url = test_storage_url();
        if conn(&storage_url).is_err() {
            eprintln!("skipping Redis storage test because Redis is unavailable");
            return Ok(());
        }
        clear_prefix(&storage_url)?;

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

        clear_prefix(&storage_url)?;
        Ok(())
    }
}
