//! Source-parity PK mode, eligibility, and criminal-score rules.
//!
//! The original has no invitation duel and no vendetta item: 切磋 and 仇杀 are
//! the player's own PK mode (`KsSpc::m_Pk`), switched from the HUD PK menu
//! (`RecvSpcPk`, GameServer GameMain.cpp:5495-5522). Whether one player may
//! hurt another is the single `IsCanPk` decision (GameMain.cpp:17885-17946),
//! and kill accounting follows `SpcBeAttackByMpc` (GameMain.cpp:4957-5103).
//! See docs/design/pvp-duel-vendetta.md.

use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{ensure, Context, Result};
use xlqy3_shared::models::PlayerState;

pub const PK_MODE_PEACE: i32 = 0;
pub const PK_MODE_DUEL: i32 = 1;
pub const PK_MODE_FEUD: i32 = 2;
/// 3.0.8 default red-name threshold (`honor_v2 >= 1` marks a character red).
pub const RED_NAME_VALUE: i32 = 1;
/// 3.0.8 PK criminal score gained for killing a white player (10 full days × 3 dailies = 30).
pub const FEUD_KILL_HONOR: i32 = 30;
/// 3.0.8 online-only 仇杀 lock duration: 24 hours in milliseconds.
pub const FEUD_LOCK_DURATION_MS: u64 = 24 * 60 * 60 * 1_000;
/// Self-defense window (seconds) after a hostile player hits a white victim.
pub const SELF_DEFENSE_WINDOW_SECS: u64 = 60;
/// Source compiled default of `自动流放数值` (GameMain.cpp:238-246).
pub const PRISON_PK_VALUE: i32 = 100;
/// Single-point switch for automatic桃花岛 exile at `PRISON_PK_VALUE` (3.0.8).
/// Pending owner's final confirmation: keep false by default so red players
/// cannot escape main-city pursuit/drops via automatic prison exile.
pub const AUTO_PRISON_ON_KILL: bool = false;
/// Source `m_Check[11] = 180`, decremented once per one-second timer.
pub const PK_MODE_COOLDOWN: Duration = Duration::from_secs(180);
/// 3.0.8 仇杀 entry threshold: 3rd ascension (三飞) level 80 (or 4th ascension).
pub const FEUD_MIN_LEVEL: u8 = 80;
/// Source `Mpc.Level - Spc.Level <= 5`: a killer six or more levels above a
/// white victim does not trigger `SpcDiePunish`.
pub const PUNISH_LEVEL_GAP: i32 = 5;
/// Legacy `m_Honor > 20` threshold retained only as constant; wanted mechanism
/// is disabled in 3.0.8.
#[allow(dead_code)]
pub const WANTED_PK_VALUE: i32 = 20;
/// Bag item that blocks feud/red damage on a white peaceful victim.
pub const PROTECTION_CHARM: &str = "护身符";
/// Source `[流放]` section of the selected `GameServer.inc`.
pub const PRISON_MAP: &str = r"\map\海岛\桃花岛.map";
pub const PRISON_X: u16 = 12_800;
pub const PRISON_Y: u16 = 10_000;

const RULES_PATH: &str = "social/pk.json";
const RULES_FORMAT: &str = "xlqy-pk-rules";
const RULES_VERSION: u32 = 1;

/// The selected `GameServer.ini` PK switches (`允许仇杀模式`, `最低红名数值`,
/// `自动流放数值`), read from the server-only `data/social/pk`
/// declaration. Defaults equal the source compiled defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PkRules {
    pub allow_feud: bool,
    pub red_name_value: i32,
    pub prison_pk_value: i32,
}

impl Default for PkRules {
    fn default() -> Self {
        Self {
            allow_feud: true,
            red_name_value: RED_NAME_VALUE,
            prison_pk_value: PRISON_PK_VALUE,
        }
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct PkRulesDeclaration {
    format: String,
    version: u32,
    #[allow(dead_code)]
    provenance: String,
    allow_feud: bool,
    red_name_value: i32,
    prison_pk_value: i32,
}

impl PkRules {
    /// Load and validate the `data/social/pk` declaration. A missing file keeps the
    /// source defaults; a present file with an unknown format, version or
    /// value fails closed.
    pub fn load(data_root: &Path) -> Result<Self> {
        let path = data_root.join(RULES_PATH);
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = std::fs::read(&path).with_context(|| format!("read {}", path.display()))?;
        Self::parse(&raw).with_context(|| format!("parse {}", path.display()))
    }

    pub(crate) fn parse(raw: &[u8]) -> Result<Self> {
        let declaration: PkRulesDeclaration = serde_json::from_slice(raw)?;
        ensure!(
            declaration.format == RULES_FORMAT && declaration.version == RULES_VERSION,
            "unsupported PK rules {} v{}",
            declaration.format,
            declaration.version
        );
        ensure!(
            declaration.red_name_value > 0,
            "red_name_value must be positive"
        );
        ensure!(
            declaration.prison_pk_value >= 0,
            "prison_pk_value must not be negative"
        );
        Ok(Self {
            allow_feud: declaration.allow_feud,
            red_name_value: declaration.red_name_value,
            prison_pk_value: declaration.prison_pk_value,
        })
    }

    pub fn is_red(&self, player: &PlayerState) -> bool {
        player.honor_v2 >= self.red_name_value
    }

    /// Source `m_Pk == 2 || is_red`.
    pub fn feud_or_red(&self, player: &PlayerState) -> bool {
        player.pk == PK_MODE_FEUD || self.is_red(player)
    }

    /// Construct the wire `PkUpdate` frame carrying `honor_v2`, lock timer, and red flag.
    pub fn pk_update_msg(&self, player: &PlayerState) -> xlqy3_shared::models::S2cMsg {
        xlqy3_shared::models::S2cMsg::PkUpdate {
            pk: player.pk,
            honor: player.honor_v2,
            fame: player.fame,
            feud_lock_remaining_ms: if is_feud_locked(player) {
                player.feud_lock_remaining_ms
            } else {
                0
            },
            is_red: self.is_red(player),
        }
    }
}

/// True while the player is inside the 24h online 仇杀 lock.
pub fn is_feud_locked(player: &PlayerState) -> bool {
    player.feud_locked && player.feud_lock_remaining_ms > 0
}

/// True while the player is red under the 3.0.8 `honor_v2` rules (`>= 1`).
pub fn is_red_v2(player: &PlayerState) -> bool {
    player.honor_v2 >= RED_NAME_VALUE
}

/// Format remaining lock milliseconds as a short human-readable Chinese string.
pub fn format_lock_remaining(ms: u64) -> String {
    let total_mins = ms.div_ceil(60_000);
    let hours = total_mins / 60;
    let mins = total_mins % 60;
    if hours > 0 {
        xlqy3_shared::tr!("{}小时{}分钟", hours, mins)
    } else {
        xlqy3_shared::tr!("{}分钟", mins.max(1))
    }
}

/// Advance the online 24h 仇杀 lock timer by `elapsed_ms`. Returns `true` when
/// the lock expires on this tick (caller should push a fresh `PkUpdate`).
pub fn tick_feud_lock(player: &mut PlayerState, elapsed_ms: u64) -> bool {
    if !player.feud_locked {
        return false;
    }
    if player.feud_lock_remaining_ms <= elapsed_ms {
        player.feud_lock_remaining_ms = 0;
        player.feud_locked = false;
        true
    } else {
        player.feud_lock_remaining_ms -= elapsed_ms;
        false
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PkModeFailure {
    InvalidMode,
    Cooldown,
    FeudDisabled,
    LevelTooLow,
    FeudLocked { remaining_ms: u64 },
}

/// Apply the 3.0.8 `RecvSpcPk` contract:
/// - Entering 仇杀 requires 3rd ascension level 80 (`三飞80级`) and locks the
///   player in 仇杀 mode for 24 online hours.
/// - While locked, leaving 仇杀 is refused with `FeudLocked`.
pub fn set_pk_mode(
    player: &mut PlayerState,
    mode: i32,
    allow_feud: bool,
    now: Instant,
) -> Result<(), PkModeFailure> {
    if !matches!(mode, PK_MODE_PEACE | PK_MODE_DUEL | PK_MODE_FEUD) {
        return Err(PkModeFailure::InvalidMode);
    }
    if is_feud_locked(player) && mode != PK_MODE_FEUD {
        return Err(PkModeFailure::FeudLocked {
            remaining_ms: player.feud_lock_remaining_ms,
        });
    }
    if player.pk == mode {
        return Ok(());
    }
    if player
        .last_pk_toggle
        .is_some_and(|last| now.saturating_duration_since(last) < PK_MODE_COOLDOWN)
    {
        return Err(PkModeFailure::Cooldown);
    }
    if mode == PK_MODE_FEUD {
        if !allow_feud {
            return Err(PkModeFailure::FeudDisabled);
        }
        if !meets_feud_level(player) {
            return Err(PkModeFailure::LevelTooLow);
        }
        player.feud_locked = true;
        player.feud_lock_remaining_ms = FEUD_LOCK_DURATION_MS;
    }
    player.pk = mode;
    player.last_pk_toggle = Some(now);
    Ok(())
}

/// 3.0.8 仇杀 entry threshold: 3rd ascension level 80 (三飞80级, incl. 四飞).
pub fn meets_feud_level(player: &PlayerState) -> bool {
    let asc = player.asc_class as u8;
    let third = xlqy3_shared::models::AscClass::Third as u8;
    asc > third || (asc == third && player.level >= FEUD_MIN_LEVEL)
}

/// On login (3.0.8): keep 仇杀 mode if the 24h online lock is still active;
/// otherwise start in 和平 with no switch cooldown.
pub fn reset_pk_mode_on_login(player: &mut PlayerState) {
    if is_feud_locked(player) {
        player.pk = PK_MODE_FEUD;
    } else {
        player.feud_locked = false;
        player.feud_lock_remaining_ms = 0;
        player.pk = PK_MODE_PEACE;
    }
    player.last_pk_toggle = None;
}

/// Both players are in 切磋 mode. The source checks this before the map rule,
/// so it works on town and arena maps alike.
pub fn is_mutual_duel(first: &PlayerState, second: &PlayerState) -> bool {
    first.pk == PK_MODE_DUEL && second.pk == PK_MODE_DUEL
}

fn same_guild(first: &PlayerState, second: &PlayerState) -> bool {
    // The source compares `m_Menpai`, which holds the guild (帮派) name
    // (`SendGroupMsg` looks the group up by it). The remake keeps the guild in
    // `guild_name` and uses `menpai` for the sect.
    !first.guild_name.is_empty() && first.guild_name == second.guild_name
}

/// Preserve the original `IsCanPk(victim, attacker, map)` decision order.
pub fn can_pk(
    victim: &PlayerState,
    attacker: &PlayerState,
    map_pk_mode: u8,
    rules: &PkRules,
    same_party: bool,
) -> bool {
    if victim.name == attacker.name || victim.dead || attacker.dead || same_party {
        return false;
    }
    // Mutual sparring deliberately precedes the city-map restriction.
    if is_mutual_duel(victim, attacker) {
        return true;
    }
    match map_pk_mode {
        // 3.0.8: safe cities allow attacking red players (even after their 24h
        // feud lock expires and they switch back to Peace).
        0 => {
            rules.allow_feud
                && rules.is_red(victim)
                && !same_guild(victim, attacker)
                && victim.partner != attacker.name
        }
        1 | 2 => {
            if !rules.allow_feud || same_guild(victim, attacker) || victim.partner == attacker.name {
                return false;
            }
            // Any white player may attack or defend against a red/feud target;
            // initiating feud against a white victim requires 3rd ascension lv80.
            if rules.is_red(victim) || victim.pk == PK_MODE_FEUD {
                true
            } else {
                rules.feud_or_red(attacker) && meets_feud_level(attacker)
            }
        }
        3 => victim.level.abs_diff(attacker.level) <= 10 && !same_guild(victim, attacker),
        4 => same_arena_bracket(victim.level, attacker.level),
        _ => false,
    }
}

/// Source `SpcBeAttackByMpc` 护身符 branch (GameMain.cpp:4974-4980): a feud
/// or red attacker cannot hurt a white peaceful victim on a map of mode at
/// most 2 while the victim carries the charm. `FindCarryItem` only checks;
/// the charm is never consumed.
pub fn protected_by_charm(
    victim: &PlayerState,
    attacker: &PlayerState,
    map_pk_mode: u8,
    rules: &PkRules,
) -> bool {
    rules.feud_or_red(attacker)
        && map_pk_mode <= 2
        && victim.pk == PK_MODE_PEACE
        && !rules.is_red(victim)
        && victim
            .inventory
            .bag
            .iter()
            .flatten()
            .any(|item| item.name == PROTECTION_CHARM && item.quantity > 0)
}

fn same_arena_bracket(first: u8, second: u8) -> bool {
    matches!(
        (first, second),
        (30..=59, 30..=59) | (60..=89, 60..=89) | (90..=u8::MAX, 90..=u8::MAX)
    )
}

/// 3.0.8: killing a white player in feud/red mode awards `+30` (`FEUD_KILL_HONOR`)
/// unless it is mutual 切磋, arena, the victim is already red/feud, or the
/// attacker was acting in self-defense.
#[allow(dead_code)]
pub fn kill_gains_honor(
    attacker: &PlayerState,
    victim: &PlayerState,
    map_pk_mode: u8,
    rules: &PkRules,
) -> bool {
    kill_gains_honor_with_defense(attacker, victim, map_pk_mode, rules, false)
}

pub fn kill_gains_honor_with_defense(
    attacker: &PlayerState,
    victim: &PlayerState,
    map_pk_mode: u8,
    rules: &PkRules,
    is_self_defense: bool,
) -> bool {
    !is_self_defense
        && !is_mutual_duel(attacker, victim)
        && map_pk_mode <= 2
        && rules.feud_or_red(attacker)
        && !rules.feud_or_red(victim)
}

pub fn arena_kill_exp(victim: &PlayerState, map_pk_mode: u8) -> i64 {
    if map_pk_mode != 4 {
        return 0;
    }
    let class_multiplier = 1_i64
        .checked_shl(u32::from(victim.asc_class as u8))
        .unwrap_or(i64::MAX);
    i64::from(victim.level)
        .saturating_mul(i64::from(victim.level))
        .saturating_mul(class_multiplier)
}

/// Source `死亡惩罚` branch: either side feud or red, outside the personal
/// arena (mode 4 returns before it). Kill notices, the automatic 仇人 entry,
/// `SpcDiePunish` and capture exile all live inside it. A mutual 切磋 death
/// skips the whole branch (design §7 Q1).
pub fn pvp_death_is_hostile(
    victim: &PlayerState,
    attacker: &PlayerState,
    map_pk_mode: u8,
    rules: &PkRules,
) -> bool {
    map_pk_mode != 4
        && !is_mutual_duel(victim, attacker)
        && (rules.feud_or_red(victim) || rules.feud_or_red(attacker))
}

/// Source `if (Spc->m_Honor || Mpc->m_Level - Spc->m_Level <= 5)
/// SpcDiePunish(...)` inside the hostile branch. `SpcDiePunish` itself
/// re-checks `m_AllowPk` and the map mode.
pub fn pvp_death_is_punished(
    victim: &PlayerState,
    attacker: &PlayerState,
    map_pk_mode: u8,
    rules: &PkRules,
) -> bool {
    pvp_death_is_hostile(victim, attacker, map_pk_mode, rules)
        && (rules.is_red(victim)
            || i32::from(attacker.level) - i32::from(victim.level) <= PUNISH_LEVEL_GAP)
}

/// 3.0.8: wanted capture exile (`WANTED_PK_VALUE`) is removed.
pub fn capture_exile_hours(_victim: &PlayerState) -> Option<i32> {
    None
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HonorChange {
    /// Legacy 通缉 broadcast; always `false` in 3.0.8.
    pub wanted: bool,
    /// Optional automatic exile at `prison_pk_value`, gated by `AUTO_PRISON_ON_KILL`.
    pub prison_hours: Option<i32>,
}

/// 3.0.8: update `honor_v2` (clamped at 0), never emit wanted broadcasts, and
/// gate automatic prison exile behind the single-point `AUTO_PRISON_ON_KILL` switch.
pub fn add_honor(player: &mut PlayerState, value: i32, rules: &PkRules) -> HonorChange {
    player.honor_v2 = player.honor_v2.saturating_add(value).max(0);
    HonorChange {
        wanted: false,
        prison_hours: (AUTO_PRISON_ON_KILL
            && value > 0
            && rules.prison_pk_value > 0
            && player.honor_v2 >= rules.prison_pk_value)
            .then_some((player.honor_v2 / 4).max(1)),
    }
}

/// Source `SendSpcToPrison` flag and return-point half. A dead player stays
/// where it fell; the caller moves a live one.
pub fn apply_prison(player: &mut PlayerState, hours: i32) {
    let seconds = hours.wrapping_mul(3_600);
    player.source_flags[crate::source_flags::PUNISH] = seconds;
    player.source_flags[crate::source_flags::BLOCK] = seconds;
    player.return_map = PRISON_MAP.into();
    player.return_x = PRISON_X;
    player.return_y = PRISON_Y;
}

/// Source client `仇人` command (`Friend.cpp:332-342`): the killer joins the
/// enemy list unless they are a friend. The list is de-duplicated and holds
/// at most 100 names, like a manual `FriendRelationSet`.
pub fn record_enemy(victim: &mut PlayerState, killer: &str) -> bool {
    if killer.is_empty()
        || killer == victim.name
        || victim.friends.iter().any(|friend| friend == killer)
        || victim.enemies.iter().any(|enemy| enemy == killer)
        || victim.enemies.len() >= 100
    {
        return false;
    }
    victim.enemies.push(killer.to_string());
    true
}

/// Selected `GameServer.ini` leaves `最大好友数量` at its compiled default
/// (GameMain.cpp:225).
pub const SOURCE_MAX_FRIENDS: usize = 60;

/// Source `AddSpcFriend` (GameMain.cpp:10265): both online lists are checked
/// when the request is sent, never when it is accepted.
pub fn friend_request_capacity_error(
    requester: &PlayerState,
    target: &PlayerState,
) -> Option<&'static str> {
    if requester.friends.len() >= SOURCE_MAX_FRIENDS {
        Some(xlqy3_shared::tr!("你的好友人数已满"))
    } else if target.friends.len() >= SOURCE_MAX_FRIENDS {
        Some(xlqy3_shared::tr!("对方的好友人数已满"))
    } else {
        None
    }
}

/// Source `SpcOnTimer` 花名夫妻自动回复生命 (GameMain.cpp:11946-11961): with
/// a partner and a 花名, a same-map partner inside the 400x300 rectangle adds
/// 5 life for an identical 花名 and 5 more when married.
pub fn partner_life_bonus(player: &PlayerState, partner: Option<&PlayerState>) -> i32 {
    if player.partner.is_empty() || player.flower.is_empty() {
        return 0;
    }
    let Some(partner) = partner.filter(|partner| {
        partner.name == player.partner
            && partner.map == player.map
            && partner.x.abs_diff(player.x) < 400
            && partner.y.abs_diff(player.y) < 300
    }) else {
        return 0;
    };
    let mut life = 0;
    if player.flower == partner.flower {
        life += 5;
    }
    if player.married {
        life += 5;
    }
    life
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player(name: &str, level: u8) -> PlayerState {
        let mut player = PlayerState::default();
        player.name = name.into();
        player.level = level;
        player.life = 100;
        player.life_max = 100;
        player
    }

    fn rules() -> PkRules {
        PkRules::default()
    }

    #[test]
    fn mode_switch_is_server_throttled_and_feud_requires_level_thirty() {
        let now = Instant::now();
        let mut low = player("少侠", 29);
        assert_eq!(
            set_pk_mode(&mut low, PK_MODE_FEUD, true, now),
            Err(PkModeFailure::LevelTooLow),
        );
        assert!(set_pk_mode(&mut low, PK_MODE_DUEL, true, now).is_ok());
        assert_eq!(
            set_pk_mode(
                &mut low,
                PK_MODE_PEACE,
                true,
                now + Duration::from_secs(179),
            ),
            Err(PkModeFailure::Cooldown),
        );
        assert!(set_pk_mode(
            &mut low,
            PK_MODE_PEACE,
            true,
            now + Duration::from_secs(180),
        )
        .is_ok());
    }

    #[test]
    fn feud_switch_fails_when_the_server_disallows_it() {
        // Arrange
        let mut high = player("侠客", 40);

        // Act
        let result = set_pk_mode(&mut high, PK_MODE_FEUD, false, Instant::now());

        // Assert
        assert_eq!(result, Err(PkModeFailure::FeudDisabled));
        assert_eq!(high.pk, PK_MODE_PEACE);
    }

    #[test]
    fn login_reset_returns_to_peace_without_cooldown() {
        // Arrange
        let mut feud = player("仇家", 40);
        feud.pk = PK_MODE_FEUD;
        feud.last_pk_toggle = Some(Instant::now());

        // Act
        reset_pk_mode_on_login(&mut feud);

        // Assert
        assert_eq!((feud.pk, feud.last_pk_toggle), (PK_MODE_PEACE, None));
    }

    #[test]
    fn mutual_duel_precedes_city_restriction_but_party_precedes_duel() {
        let mut victim = player("甲", 10);
        let mut attacker = player("乙", 10);
        victim.pk = PK_MODE_DUEL;
        attacker.pk = PK_MODE_DUEL;
        assert!(can_pk(&victim, &attacker, 0, &rules(), false));
        assert!(!can_pk(&victim, &attacker, 0, &rules(), true));
    }

    #[test]
    fn one_sided_duel_in_town_is_refused() {
        // Arrange
        let victim = player("甲", 40);
        let mut attacker = player("乙", 40);
        attacker.pk = PK_MODE_DUEL;

        // Act
        let allowed = can_pk(&victim, &attacker, 0, &rules(), false);

        // Assert
        assert!(!allowed);
    }

    #[test]
    fn feud_in_town_is_refused() {
        // Arrange
        let victim = player("甲", 40);
        let mut attacker = player("乙", 40);
        attacker.pk = PK_MODE_FEUD;

        // Act
        let allowed = can_pk(&victim, &attacker, 0, &rules(), false);

        // Assert
        assert!(!allowed);
    }

    #[test]
    fn field_feud_requires_server_level_and_relationship_guards() {
        let mut victim = player("甲", 30);
        let mut attacker = player("乙", 80);
        attacker.asc_class = xlqy3_shared::models::AscClass::Third;
        attacker.pk = PK_MODE_FEUD;
        assert!(can_pk(&victim, &attacker, 1, &rules(), false));
        let closed = PkRules {
            allow_feud: false,
            ..rules()
        };
        assert!(!can_pk(&victim, &attacker, 1, &closed, false));
        victim.guild_name = "同帮".into();
        attacker.guild_name = "同帮".into();
        assert!(!can_pk(&victim, &attacker, 1, &rules(), false));
        victim.guild_name.clear();
        victim.partner = attacker.name.clone();
        assert!(!can_pk(&victim, &attacker, 1, &rules(), false));
    }

    #[test]
    fn same_sect_without_a_guild_does_not_block_feud() {
        // Arrange
        let mut victim = player("甲", 30);
        let mut attacker = player("乙", 80);
        attacker.asc_class = xlqy3_shared::models::AscClass::Third;
        attacker.pk = PK_MODE_FEUD;
        victim.menpai = "释家".into();
        attacker.menpai = "释家".into();

        // Act
        let allowed = can_pk(&victim, &attacker, 1, &rules(), false);

        // Assert
        assert!(allowed);
    }

    #[test]
    fn third_ascension_lv80_and_fourth_ascension_may_switch_to_feud_and_lock_24h() {
        let now = Instant::now();
        let mut second = player("丙", 100);
        second.asc_class = xlqy3_shared::models::AscClass::Second;
        assert_eq!(
            set_pk_mode(&mut second, PK_MODE_FEUD, true, now),
            Err(PkModeFailure::LevelTooLow)
        );
        let mut third_79 = player("丙", 79);
        third_79.asc_class = xlqy3_shared::models::AscClass::Third;
        assert_eq!(
            set_pk_mode(&mut third_79, PK_MODE_FEUD, true, now),
            Err(PkModeFailure::LevelTooLow)
        );
        let mut third_80 = player("丙", 80);
        third_80.asc_class = xlqy3_shared::models::AscClass::Third;
        assert!(set_pk_mode(&mut third_80, PK_MODE_FEUD, true, now).is_ok());
        assert!(is_feud_locked(&third_80));
        assert_eq!(third_80.feud_lock_remaining_ms, FEUD_LOCK_DURATION_MS);
        // Leaving feud is blocked while locked, and re-login preserves feud mode.
        assert!(matches!(
            set_pk_mode(&mut third_80, PK_MODE_PEACE, true, now + PK_MODE_COOLDOWN),
            Err(PkModeFailure::FeudLocked { .. })
        ));
        reset_pk_mode_on_login(&mut third_80);
        assert_eq!(third_80.pk, PK_MODE_FEUD);
        // Online tick unlocks after 24h.
        assert!(!tick_feud_lock(&mut third_80, FEUD_LOCK_DURATION_MS - 1_000));
        assert!(is_feud_locked(&third_80));
        assert!(tick_feud_lock(&mut third_80, 1_000));
        assert!(!is_feud_locked(&third_80));
        assert!(set_pk_mode(&mut third_80, PK_MODE_PEACE, true, now + PK_MODE_COOLDOWN).is_ok());

        let mut fourth = player("丁", 1);
        fourth.asc_class = xlqy3_shared::models::AscClass::Fourth;
        assert!(set_pk_mode(&mut fourth, PK_MODE_FEUD, true, now).is_ok());
    }

    #[test]
    fn feud_attack_on_white_requires_third_ascension_lv80_and_town_allows_hunting_red() {
        let mut victim = player("甲", 29);
        let mut low_attacker = player("乙", 79);
        low_attacker.asc_class = xlqy3_shared::models::AscClass::Third;
        low_attacker.pk = PK_MODE_FEUD;
        assert!(!can_pk(&victim, &low_attacker, 1, &rules(), false));
        // Any white player can still retaliate against a feud player.
        assert!(can_pk(&low_attacker, &victim, 1, &rules(), false));
        // In safe city (map_pk_mode == 0), white player can attack a red player.
        assert!(!can_pk(&victim, &low_attacker, 0, &rules(), false));
        victim.honor_v2 = 30;
        let white = player("丙", 10);
        assert!(can_pk(&victim, &white, 0, &rules(), false));
    }

    #[test]
    fn a_peaceful_victim_may_strike_back_at_a_feud_attacker() {
        // Arrange
        let mut feud = player("仇", 35);
        feud.pk = PK_MODE_FEUD;
        let peace = player("和", 35);

        // Act
        let allowed = can_pk(&feud, &peace, 1, &rules(), false);

        // Assert
        assert!(allowed);
    }

    #[test]
    fn red_name_counts_as_feud_with_configured_threshold() {
        // Arrange: 3.0.8 uses honor_v2 (legacy honor is ignored).
        let mut red = player("红", 80);
        red.asc_class = xlqy3_shared::models::AscClass::Third;
        red.honor_v2 = 5;
        let white = player("白", 35);
        let strict = PkRules {
            red_name_value: 6,
            ..rules()
        };

        // Act
        let default_rules = can_pk(&white, &red, 1, &rules(), false);
        let strict_rules = can_pk(&white, &red, 1, &strict, false);

        // Assert
        assert!(default_rules && !strict_rules);
    }

    #[test]
    fn arena_modes_preserve_source_level_rules() {
        let victim = player("甲", 59);
        let attacker = player("乙", 60);
        assert!(!can_pk(&victim, &attacker, 4, &rules(), false));
        let attacker = player("乙", 50);
        assert!(can_pk(&victim, &attacker, 4, &rules(), false));

        let mut guild_victim = player("丙", 40);
        let mut guild_attacker = player("丁", 51);
        assert!(!can_pk(&guild_victim, &guild_attacker, 3, &rules(), false));
        guild_attacker.level = 50;
        assert!(can_pk(&guild_victim, &guild_attacker, 3, &rules(), false));
        guild_victim.guild_name = "一帮".into();
        guild_attacker.guild_name = "一帮".into();
        assert!(!can_pk(&guild_victim, &guild_attacker, 3, &rules(), false));
    }

    #[test]
    fn charm_blocks_feud_damage_on_white_peaceful_victim_only() {
        // Arrange
        let mut victim = player("甲", 35);
        victim.inventory.bag[0] = Some(xlqy3_shared::models::ItemSlot {
            name: PROTECTION_CHARM.into(),
            quantity: 1,
            ..xlqy3_shared::models::ItemSlot::default()
        });
        let mut attacker = player("乙", 35);
        attacker.pk = PK_MODE_FEUD;
        let mut duelling = victim.clone();
        duelling.pk = PK_MODE_DUEL;

        // Act
        let peaceful = protected_by_charm(&victim, &attacker, 1, &rules());
        let in_duel_mode = protected_by_charm(&duelling, &attacker, 1, &rules());
        let arena = protected_by_charm(&victim, &attacker, 3, &rules());

        // Assert
        assert!(peaceful && !in_duel_mode && !arena);
    }

    #[test]
    fn kill_accounting_uses_honor_as_criminal_score() {
        let victim = player("甲", 35);
        let mut attacker = player("乙", 35);
        attacker.pk = PK_MODE_FEUD;
        assert!(kill_gains_honor(&attacker, &victim, 1, &rules()));
        assert_eq!(arena_kill_exp(&victim, 4), 35_i64 * 35);
        assert!(pvp_death_is_punished(&victim, &attacker, 1, &rules()));
        assert!(pvp_death_is_punished(&victim, &attacker, 3, &rules()));
        assert!(!pvp_death_is_punished(&victim, &attacker, 4, &rules()));
    }

    #[test]
    fn mutual_duel_death_is_neither_hostile_nor_counted_even_when_red() {
        // Arrange
        let mut victim = player("甲", 35);
        let mut attacker = player("乙", 35);
        victim.pk = PK_MODE_DUEL;
        attacker.pk = PK_MODE_DUEL;
        attacker.honor = 10;

        // Act
        let hostile = pvp_death_is_hostile(&victim, &attacker, 0, &rules());
        let honor = kill_gains_honor(&attacker, &victim, 0, &rules());

        // Assert
        assert!(!hostile && !honor);
    }

    #[test]
    fn a_much_stronger_killer_of_a_white_victim_skips_the_punishment() {
        // Arrange
        let victim = player("甲", 35);
        let mut six_above = player("乙", 41);
        six_above.pk = PK_MODE_FEUD;
        let mut five_above = player("丙", 40);
        five_above.pk = PK_MODE_FEUD;

        // Act
        let six = pvp_death_is_punished(&victim, &six_above, 1, &rules());
        let five = pvp_death_is_punished(&victim, &five_above, 1, &rules());

        // Assert
        assert!(!six && five);
        assert!(pvp_death_is_hostile(&victim, &six_above, 1, &rules()));
    }

    #[test]
    fn add_honor_updates_honor_v2_without_wanted_broadcast_and_respects_auto_prison_switch() {
        let mut killer = player("凶", 80);
        killer.honor = 5; // legacy honor stays untouched
        killer.honor_v2 = 0;

        let first = add_honor(&mut killer, FEUD_KILL_HONOR, &rules());
        assert_eq!(killer.honor, 5);
        assert_eq!(killer.honor_v2, 30);
        assert_eq!(first, HonorChange { wanted: false, prison_hours: None });

        killer.honor_v2 = 90;
        let fourth = add_honor(&mut killer, FEUD_KILL_HONOR, &rules());
        assert_eq!(killer.honor_v2, 120);
        assert_eq!(
            fourth,
            HonorChange {
                wanted: false,
                prison_hours: AUTO_PRISON_ON_KILL.then_some(30),
            }
        );
    }

    #[test]
    fn record_enemy_skips_friends_and_duplicates() {
        // Arrange
        let mut victim = player("甲", 35);
        victim.friends = vec!["友".into()].into();

        // Act
        let friend = record_enemy(&mut victim, "友");
        let first = record_enemy(&mut victim, "凶");
        let again = record_enemy(&mut victim, "凶");

        // Assert
        assert_eq!((friend, first, again), (false, true, false));
        assert_eq!(victim.enemies, ["凶"]);
    }

    #[test]
    fn pk_rules_declaration_fails_closed_on_unknown_version() {
        // Arrange
        let raw = br#"{"format":"xlqy-pk-rules","version":2,"provenance":"","allow_feud":true,"red_name_value":3,"prison_pk_value":100}"#;

        // Act
        let parsed = PkRules::parse(raw);

        // Assert
        assert!(parsed.is_err());
    }

    #[test]
    fn checked_in_pk_rules_match_the_source_defaults() {
        // Arrange
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");

        // Act
        let loaded = PkRules::load(&data).expect("data/social/pk.json");

        // Assert
        assert_eq!(loaded, PkRules::default());
    }

    fn couple(married: bool, flower: &str) -> (PlayerState, PlayerState) {
        let mut wife = player("妻", 30);
        let mut husband = player("夫", 30);
        wife.partner = husband.name.clone();
        husband.partner = wife.name.clone();
        wife.married = married;
        husband.married = married;
        wife.flower = "牡丹".into();
        husband.flower = flower.into();
        wife.map = "杭州城".into();
        husband.map = "杭州城".into();
        wife.x = 1_000;
        wife.y = 1_000;
        husband.x = 1_399;
        husband.y = 1_299;
        (wife, husband)
    }

    #[test]
    fn married_same_flower_partner_nearby_restores_ten_life() {
        // Arrange
        let (wife, husband) = couple(true, "牡丹");

        // Act
        let bonus = partner_life_bonus(&wife, Some(&husband));

        // Assert
        assert_eq!(bonus, 10);
    }

    #[test]
    fn unmarried_partner_with_other_flower_restores_nothing() {
        // Arrange
        let (wife, husband) = couple(false, "芍药");

        // Act
        let bonus = partner_life_bonus(&wife, Some(&husband));

        // Assert
        assert_eq!(bonus, 0);
    }

    #[test]
    fn partner_outside_the_source_rectangle_or_map_restores_nothing() {
        // Arrange
        let (wife, mut far) = couple(true, "牡丹");
        far.x = 1_400;
        let (_, mut elsewhere) = couple(true, "牡丹");
        elsewhere.map = "苏州城".into();

        // Act
        let far_bonus = partner_life_bonus(&wife, Some(&far));
        let elsewhere_bonus = partner_life_bonus(&wife, Some(&elsewhere));

        // Assert
        assert_eq!((far_bonus, elsewhere_bonus), (0, 0));
    }

    #[test]
    fn married_without_flower_name_gets_no_bonus() {
        // Arrange
        let (mut wife, husband) = couple(true, "牡丹");
        wife.flower.clear();

        // Act
        let bonus = partner_life_bonus(&wife, Some(&husband));

        // Assert
        assert_eq!(bonus, 0);
    }

    #[test]
    fn friend_requests_stop_at_sixty_on_either_side() {
        // Arrange
        let mut requester = player("甲", 30);
        let mut target = player("乙", 30);
        let full: Vec<String> = (0..SOURCE_MAX_FRIENDS).map(|i| format!("友{i}")).collect();

        // Act
        let open = friend_request_capacity_error(&requester, &target);
        target.friends = full.clone().into();
        let target_full = friend_request_capacity_error(&requester, &target);
        requester.friends = full.into();
        let requester_full = friend_request_capacity_error(&requester, &target);

        // Assert
        assert_eq!(open, None);
        assert_eq!(target_full, Some("对方的好友人数已满"));
        assert_eq!(requester_full, Some("你的好友人数已满"));
    }
}
