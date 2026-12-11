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
/// Source compiled default of `最低红名数值` (GameMain.cpp:238-246).
pub const RED_NAME_VALUE: i32 = 3;
/// Source compiled default of `自动流放数值` (GameMain.cpp:238-246).
pub const PRISON_PK_VALUE: i32 = 100;
/// Source `m_Check[11] = 180`, decremented once per one-second timer.
pub const PK_MODE_COOLDOWN: Duration = Duration::from_secs(180);
/// Source `IsCanPk` 新手保护 and the `RecvSpcPk` 仇杀 level floor.
pub const FEUD_MIN_LEVEL: u8 = 30;
/// Source `Mpc.Level - Spc.Level <= 5`: a killer six or more levels above a
/// white victim does not trigger `SpcDiePunish`.
pub const PUNISH_LEVEL_GAP: i32 = 5;
/// Source `m_Honor > 20`: 通缉 announcement and capture-exile threshold.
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
        player.standing.honor >= self.red_name_value
    }

    /// Source `m_Pk == 2 || m_Honor >= m_RedNameValue`.
    pub fn feud_or_red(&self, player: &PlayerState) -> bool {
        player.standing.pk == PK_MODE_FEUD || self.is_red(player)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PkModeFailure {
    InvalidMode,
    Cooldown,
    FeudDisabled,
    LevelTooLow,
}

/// Apply the server-side `RecvSpcPk` contract. The original client suppresses
/// same-mode requests, while the server validates every packet it receives.
pub fn set_pk_mode(
    player: &mut PlayerState,
    mode: i32,
    allow_feud: bool,
    now: Instant,
) -> Result<(), PkModeFailure> {
    if !matches!(mode, PK_MODE_PEACE | PK_MODE_DUEL | PK_MODE_FEUD) {
        return Err(PkModeFailure::InvalidMode);
    }
    if player
        .conn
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
    }
    player.standing.pk = mode;
    player.conn.last_pk_toggle = Some(now);
    Ok(())
}

/// The 30-level 仇杀 floor and 新手保护. Remake rule (survey 2026-11-22): an
/// ascended character is never "under 30" — 一至三飞 reset the level to 1,
/// which the source floor (raw `m_Level`) would treat as a newcomer.
pub fn meets_feud_level(player: &PlayerState) -> bool {
    player.progress.level >= FEUD_MIN_LEVEL
        || player.profile.asc_class != xlqy3_shared::models::AscClass::Mortal
}

/// Source `m_Pk` is not stored: `LoadPlayerData` builds a fresh `KsSpc`
/// (GameMain.cpp:6888-6893) and restores only `m_Honor`, so every login
/// starts in 和平 with no switch cooldown (design §7 Q5).
pub fn reset_pk_mode_on_login(player: &mut PlayerState) {
    player.standing.pk = PK_MODE_PEACE;
    player.conn.last_pk_toggle = None;
}

/// Both players are in 切磋 mode. The source checks this before the map rule,
/// so it works on town and arena maps alike.
pub fn is_mutual_duel(first: &PlayerState, second: &PlayerState) -> bool {
    first.standing.pk == PK_MODE_DUEL && second.standing.pk == PK_MODE_DUEL
}

fn same_guild(first: &PlayerState, second: &PlayerState) -> bool {
    // The source compares `m_Menpai`, which holds the guild (帮派) name
    // (`SendGroupMsg` looks the group up by it). The remake keeps the guild in
    // `guild_name` and uses `menpai` for the sect.
    !first.relations.guild_name.is_empty()
        && first.relations.guild_name == second.relations.guild_name
}

/// Preserve the original `IsCanPk(victim, attacker, map)` decision order.
pub fn can_pk(
    victim: &PlayerState,
    attacker: &PlayerState,
    map_pk_mode: u8,
    rules: &PkRules,
    same_party: bool,
) -> bool {
    if victim.name == attacker.name || victim.actor.dead || attacker.actor.dead || same_party {
        return false;
    }
    // Mutual sparring deliberately precedes the city-map restriction.
    if is_mutual_duel(victim, attacker) {
        return true;
    }
    match map_pk_mode {
        0 => false,
        1 | 2 => {
            (rules.feud_or_red(victim) || rules.feud_or_red(attacker))
                && rules.allow_feud
                && meets_feud_level(victim)
                && meets_feud_level(attacker)
                && !same_guild(victim, attacker)
                && victim.relations.partner != attacker.name
        }
        3 => {
            victim.progress.level.abs_diff(attacker.progress.level) <= 10
                && !same_guild(victim, attacker)
        }
        4 => same_arena_bracket(victim.progress.level, attacker.progress.level),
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
        && victim.standing.pk == PK_MODE_PEACE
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

/// On field/activity maps, a feud/red attacker gains one criminal point only
/// when the victim is neither feud mode nor already red. A kill between two
/// 切磋 players never counts (design §7 Q1).
pub fn kill_gains_honor(
    attacker: &PlayerState,
    victim: &PlayerState,
    map_pk_mode: u8,
    rules: &PkRules,
) -> bool {
    !is_mutual_duel(attacker, victim)
        && map_pk_mode <= 2
        && rules.feud_or_red(attacker)
        && !rules.feud_or_red(victim)
}

pub fn arena_kill_exp(victim: &PlayerState, map_pk_mode: u8) -> i64 {
    if map_pk_mode != 4 {
        return 0;
    }
    let class_multiplier = 1_i64
        .checked_shl(u32::from(victim.profile.asc_class as u8))
        .unwrap_or(i64::MAX);
    i64::from(victim.progress.level)
        .saturating_mul(i64::from(victim.progress.level))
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
        && (victim.standing.honor != 0
            || i32::from(attacker.progress.level) - i32::from(victim.progress.level)
                <= PUNISH_LEVEL_GAP)
}

/// Source capture exile: a hostile-branch victim with PK value above 20 is
/// exiled for `m_Honor / 4` hours.
pub fn capture_exile_hours(victim: &PlayerState) -> Option<i32> {
    (victim.standing.honor > WANTED_PK_VALUE).then_some(victim.standing.honor / 4)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HonorChange {
    /// `『X』因杀人过多被系统通缉` is due.
    pub wanted: bool,
    /// `SendSpcToPrison(Spc, m_Honor / 4)` is due, in hours.
    pub prison_hours: Option<i32>,
}

/// Source `AddSpcHonor` (GameMain.cpp:6433-6458): add, clamp at zero, and
/// report the world 通缉 announcement (above 20) and the automatic exile (at
/// the configured value, only when that value exceeds 20).
pub fn add_honor(player: &mut PlayerState, value: i32, rules: &PkRules) -> HonorChange {
    player.standing.honor = player.standing.honor.saturating_add(value).max(0);
    HonorChange {
        wanted: value > 0 && player.standing.honor > WANTED_PK_VALUE,
        prison_hours: (value > 0
            && player.standing.honor >= rules.prison_pk_value
            && rules.prison_pk_value > WANTED_PK_VALUE)
            .then_some(player.standing.honor / 4),
    }
}

/// Source `SendSpcToPrison` flag and return-point half. A dead player stays
/// where it fell; the caller moves a live one.
pub fn apply_prison(player: &mut PlayerState, hours: i32) {
    let seconds = hours.wrapping_mul(3_600);
    player.clocks.source_flags[crate::source_flags::PUNISH] = seconds;
    player.clocks.source_flags[crate::source_flags::BLOCK] = seconds;
    player.location.return_map = PRISON_MAP.into();
    player.location.return_x = PRISON_X;
    player.location.return_y = PRISON_Y;
}

/// Source client `仇人` command (`Friend.cpp:332-342`): the killer joins the
/// enemy list unless they are a friend. The list is de-duplicated and holds
/// at most 100 names, like a manual `FriendRelationSet`.
pub fn record_enemy(victim: &mut PlayerState, killer: &str) -> bool {
    if killer.is_empty()
        || killer == victim.name
        || victim
            .relations
            .friends
            .iter()
            .any(|friend| friend == killer)
        || victim.relations.enemies.iter().any(|enemy| enemy == killer)
        || victim.relations.enemies.len() >= 100
    {
        return false;
    }
    victim.relations.enemies.push(killer.to_string());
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
    if requester.relations.friends.len() >= SOURCE_MAX_FRIENDS {
        Some(xlqy3_shared::tr!("你的好友人数已满"))
    } else if target.relations.friends.len() >= SOURCE_MAX_FRIENDS {
        Some(xlqy3_shared::tr!("对方的好友人数已满"))
    } else {
        None
    }
}

/// Source `SpcOnTimer` 花名夫妻自动回复生命 (GameMain.cpp:11946-11961): with
/// a partner and a 花名, a same-map partner inside the 400x300 rectangle adds
/// 5 life for an identical 花名 and 5 more when married.
pub fn partner_life_bonus(player: &PlayerState, partner: Option<&PlayerState>) -> i32 {
    if player.relations.partner.is_empty() || player.profile.flower.is_empty() {
        return 0;
    }
    let Some(partner) = partner.filter(|partner| {
        partner.name == player.relations.partner
            && partner.location.map == player.location.map
            && partner.location.x.abs_diff(player.location.x) < 400
            && partner.location.y.abs_diff(player.location.y) < 300
    }) else {
        return 0;
    };
    let mut life = 0;
    if player.profile.flower == partner.profile.flower {
        life += 5;
    }
    if player.relations.married {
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
        player.progress.level = level;
        player.pools.life = 100;
        player.derived.life_max = 100;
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
        assert_eq!(high.standing.pk, PK_MODE_PEACE);
    }

    #[test]
    fn login_reset_returns_to_peace_without_cooldown() {
        // Arrange
        let mut feud = player("仇家", 40);
        feud.standing.pk = PK_MODE_FEUD;
        feud.conn.last_pk_toggle = Some(Instant::now());

        // Act
        reset_pk_mode_on_login(&mut feud);

        // Assert
        assert_eq!(
            (feud.standing.pk, feud.conn.last_pk_toggle),
            (PK_MODE_PEACE, None)
        );
    }

    #[test]
    fn mutual_duel_precedes_city_restriction_but_party_precedes_duel() {
        let mut victim = player("甲", 10);
        let mut attacker = player("乙", 10);
        victim.standing.pk = PK_MODE_DUEL;
        attacker.standing.pk = PK_MODE_DUEL;
        assert!(can_pk(&victim, &attacker, 0, &rules(), false));
        assert!(!can_pk(&victim, &attacker, 0, &rules(), true));
    }

    #[test]
    fn one_sided_duel_in_town_is_refused() {
        // Arrange
        let victim = player("甲", 40);
        let mut attacker = player("乙", 40);
        attacker.standing.pk = PK_MODE_DUEL;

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
        attacker.standing.pk = PK_MODE_FEUD;

        // Act
        let allowed = can_pk(&victim, &attacker, 0, &rules(), false);

        // Assert
        assert!(!allowed);
    }

    #[test]
    fn field_feud_requires_server_level_and_relationship_guards() {
        let mut victim = player("甲", 30);
        let mut attacker = player("乙", 30);
        attacker.standing.pk = PK_MODE_FEUD;
        assert!(can_pk(&victim, &attacker, 1, &rules(), false));
        let closed = PkRules {
            allow_feud: false,
            ..rules()
        };
        assert!(!can_pk(&victim, &attacker, 1, &closed, false));
        victim.relations.guild_name = "同帮".into();
        attacker.relations.guild_name = "同帮".into();
        assert!(!can_pk(&victim, &attacker, 1, &rules(), false));
        victim.relations.guild_name.clear();
        victim.relations.partner = attacker.name.clone();
        assert!(!can_pk(&victim, &attacker, 1, &rules(), false));
    }

    #[test]
    fn same_sect_without_a_guild_does_not_block_feud() {
        // Arrange
        let mut victim = player("甲", 30);
        let mut attacker = player("乙", 30);
        attacker.standing.pk = PK_MODE_FEUD;
        victim.profile.menpai = "释家".into();
        attacker.profile.menpai = "释家".into();

        // Act
        let allowed = can_pk(&victim, &attacker, 1, &rules(), false);

        // Assert
        assert!(allowed);
    }

    #[test]
    fn an_ascended_low_level_character_has_no_newbie_protection() {
        // Arrange: 一飞 resets the level to 1.
        let mut victim = player("甲", 5);
        victim.profile.asc_class = xlqy3_shared::models::AscClass::First;
        let mut attacker = player("乙", 30);
        attacker.standing.pk = PK_MODE_FEUD;

        // Act
        let allowed = can_pk(&victim, &attacker, 1, &rules(), false);

        // Assert
        assert!(allowed);
    }

    #[test]
    fn an_ascended_low_level_character_may_switch_to_feud() {
        // Arrange
        let mut ascended = player("丙", 1);
        ascended.profile.asc_class = xlqy3_shared::models::AscClass::Second;

        // Act
        let result = set_pk_mode(&mut ascended, PK_MODE_FEUD, true, Instant::now());

        // Assert
        assert!(result.is_ok());
        assert_eq!(ascended.standing.pk, PK_MODE_FEUD);
    }

    #[test]
    fn newbie_protection_blocks_feud_under_level_thirty_either_side() {
        // Arrange
        let victim = player("甲", 29);
        let mut attacker = player("乙", 30);
        attacker.standing.pk = PK_MODE_FEUD;

        // Act
        let allowed = can_pk(&victim, &attacker, 1, &rules(), false);
        let reverse = can_pk(&attacker, &victim, 2, &rules(), false);

        // Assert
        assert!(!allowed && !reverse);
    }

    #[test]
    fn a_peaceful_victim_may_strike_back_at_a_feud_attacker() {
        // Arrange
        let mut feud = player("仇", 35);
        feud.standing.pk = PK_MODE_FEUD;
        let peace = player("和", 35);

        // Act
        let allowed = can_pk(&feud, &peace, 1, &rules(), false);

        // Assert
        assert!(allowed);
    }

    #[test]
    fn red_name_counts_as_feud_with_configured_threshold() {
        // Arrange
        let mut red = player("红", 35);
        red.standing.honor = 5;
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
        guild_attacker.progress.level = 50;
        assert!(can_pk(&guild_victim, &guild_attacker, 3, &rules(), false));
        guild_victim.relations.guild_name = "一帮".into();
        guild_attacker.relations.guild_name = "一帮".into();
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
        attacker.standing.pk = PK_MODE_FEUD;
        let mut duelling = victim.clone();
        duelling.standing.pk = PK_MODE_DUEL;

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
        attacker.standing.pk = PK_MODE_FEUD;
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
        victim.standing.pk = PK_MODE_DUEL;
        attacker.standing.pk = PK_MODE_DUEL;
        attacker.standing.honor = 10;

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
        six_above.standing.pk = PK_MODE_FEUD;
        let mut five_above = player("丙", 40);
        five_above.standing.pk = PK_MODE_FEUD;

        // Act
        let six = pvp_death_is_punished(&victim, &six_above, 1, &rules());
        let five = pvp_death_is_punished(&victim, &five_above, 1, &rules());

        // Assert
        assert!(!six && five);
        assert!(pvp_death_is_hostile(&victim, &six_above, 1, &rules()));
    }

    #[test]
    fn add_honor_announces_wanted_above_twenty_and_exiles_at_the_threshold() {
        // Arrange
        let mut killer = player("凶", 40);
        killer.standing.honor = 20;

        // Act
        let wanted = add_honor(&mut killer, 1, &rules());
        killer.standing.honor = 99;
        let exiled = add_honor(&mut killer, 1, &rules());

        // Assert
        assert_eq!(
            wanted,
            HonorChange {
                wanted: true,
                prison_hours: None
            }
        );
        assert_eq!(
            exiled,
            HonorChange {
                wanted: true,
                prison_hours: Some(25)
            }
        );
    }

    #[test]
    fn record_enemy_skips_friends_and_duplicates() {
        // Arrange
        let mut victim = player("甲", 35);
        victim.relations.friends = vec!["友".into()];

        // Act
        let friend = record_enemy(&mut victim, "友");
        let first = record_enemy(&mut victim, "凶");
        let again = record_enemy(&mut victim, "凶");

        // Assert
        assert_eq!((friend, first, again), (false, true, false));
        assert_eq!(victim.relations.enemies, ["凶"]);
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
        wife.relations.partner = husband.name.clone();
        husband.relations.partner = wife.name.clone();
        wife.relations.married = married;
        husband.relations.married = married;
        wife.profile.flower = "牡丹".into();
        husband.profile.flower = flower.into();
        wife.location.map = "杭州城".into();
        husband.location.map = "杭州城".into();
        wife.location.x = 1_000;
        wife.location.y = 1_000;
        husband.location.x = 1_399;
        husband.location.y = 1_299;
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
        far.location.x = 1_400;
        let (_, mut elsewhere) = couple(true, "牡丹");
        elsewhere.location.map = "苏州城".into();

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
        wife.profile.flower.clear();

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
        target.relations.friends = full.clone();
        let target_full = friend_request_capacity_error(&requester, &target);
        requester.relations.friends = full;
        let requester_full = friend_request_capacity_error(&requester, &target);

        // Assert
        assert_eq!(open, None);
        assert_eq!(target_full, Some("对方的好友人数已满"));
        assert_eq!(requester_full, Some("你的好友人数已满"));
    }
}
