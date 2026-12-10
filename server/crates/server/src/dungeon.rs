//! Private map instances (副本) and the 通天塔 climbing dungeon.
//!
//! The original game has no instances: every map is shared. A private copy
//! lives in `World::maps` under the key `<base>@<kind>:<id>` (see
//! `xlqy3_shared::map_key`). Terrain, passability, and client assets resolve
//! through the base map; the client is always told the base name, so old
//! desktop clients enter instances unchanged. Only the instance owner (one
//! player or one party) may enter, and everything keyed by the map key —
//! NPCs, players, map broadcasts, chat 当前频道, the assistant — is isolated.
//!
//! Instances are process-local. They are recycled 60 s after they become
//! empty (immediately after a failed run) and are all dropped on restart; a
//! save never contains an instance key (`sanitize_durable_location`).

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;
use xlqy3_shared::map_key::{instance_key, is_instance_key};
use xlqy3_shared::models::{
    EntityInteraction, EntityKind, NpcInstance, NpcSpawnProvenance, NpcTemplate, PlayerState,
    S2cMsg,
};
use xlqy3_shared::tower::{TowerProgress, TowerWeekRecord, TOWER_PROGRESS_SCHEMA_VERSION};

use crate::items::ItemCatalogue;
use crate::reward_grant::RewardEntry;
use crate::world::World;

pub const TOWER_KIND: &str = "tower";
pub const TOWER_FORMAT: &str = "xlqy-tower";
pub const TOWER_VERSION: u32 = 1;
/// Extra `TopTenRequest` category served by the tower leaderboard.
pub const TOWER_TOP_TEN_CATEGORY: u8 = 6;
/// Fallback return point beside 杭州城 活动大使 (原游戏推广员). Used when a save
/// is written while its character is inside an instance.
pub const RETURN_MAP: &str = "杭州城";
pub const RETURN_X: u16 = 10_139;
pub const RETURN_Y: u16 = 10_265;
/// Source PK mode 2: field rules, but every recall/goto script refuses it.
const INSTANCE_PK_MODE: u8 = 2;
const HISTORY_WEEKS: usize = 4;

// ── Declaration (data/dungeons/tower) ────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Point {
    pub x: u16,
    pub y: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReturnPoint {
    pub map: String,
    pub x: u16,
    pub y: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartyRules {
    pub min: u8,
    pub max: u8,
    /// Boss life bonus for every member beyond the first.
    pub boss_hp_bonus_pct_per_extra_member: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PortalDecl {
    pub template_id: String,
    pub name: String,
    pub anchor_x: u16,
    pub anchor_y: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SweepRules {
    /// 扫荡 reaches at most `last week's best − below_last_week_best`.
    pub below_last_week_best: u8,
    pub daily_floor_cap: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddDecl {
    /// Original `NpcList.txt` monster name.
    pub monster: String,
    pub count: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FloorDecl {
    pub floor: u8,
    /// Original `NpcList.txt` monster name.
    pub boss: String,
    #[serde(default)]
    pub gatekeeper: bool,
    /// Stat multiplier override in percent; default
    /// `100 + scale_pct_per_floor × (floor − 1)`.
    #[serde(default)]
    pub scale_pct: Option<u32>,
    pub adds: Vec<AddDecl>,
    /// Weekly first-clear rewards.
    pub first_clear: Vec<RewardEntry>,
    /// Lifetime first-reach rewards.
    #[serde(default)]
    pub all_time: Vec<RewardEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeeklyChest {
    pub min_floor: u8,
    pub rewards: Vec<RewardEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RankReward {
    /// Inclusive lowest rank (1-based) this row covers.
    pub rank_max: u8,
    pub title: String,
    pub rewards: Vec<RewardEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeaderboardDecl {
    pub size: u8,
    pub rewards: Vec<RankReward>,
}

/// Validated tower declaration.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TowerCatalogue {
    pub format: String,
    pub version: u32,
    pub base_map: String,
    pub time_limit_secs: u32,
    pub empty_grace_secs: u32,
    pub scale_pct_per_floor: u32,
    pub gatekeeper_every: u8,
    pub party: PartyRules,
    pub entry: Point,
    pub boss_spot: Point,
    pub add_radius: u16,
    pub return_point: ReturnPoint,
    pub portal: PortalDecl,
    pub sweep: SweepRules,
    pub floors: Vec<FloorDecl>,
    pub weekly_chests: Vec<WeeklyChest>,
    pub leaderboard: LeaderboardDecl,
}

impl TowerCatalogue {
    /// Load and validate the versioned tower declaration. Unknown versions,
    /// unknown fields, missing monsters, and unknown items fail closed.
    pub fn load(
        data_dir: &Path,
        templates: &HashMap<String, Arc<NpcTemplate>>,
        items: &ItemCatalogue,
    ) -> Result<Self> {
        let path = data_dir.join("dungeons").join("tower.json");
        let raw = std::fs::read_to_string(&path)
            .with_context(|| format!("read tower declaration {}", path.display()))?;
        Self::parse(&raw, templates, items)
            .with_context(|| format!("validate tower declaration {}", path.display()))
    }

    pub fn parse(
        raw: &str,
        templates: &HashMap<String, Arc<NpcTemplate>>,
        items: &ItemCatalogue,
    ) -> Result<Self> {
        let catalogue: Self = serde_json::from_str(raw).context("parse tower declaration")?;
        catalogue.validate(templates, items)?;
        Ok(catalogue)
    }

    fn validate(
        &self,
        templates: &HashMap<String, Arc<NpcTemplate>>,
        items: &ItemCatalogue,
    ) -> Result<()> {
        ensure!(
            self.format == TOWER_FORMAT,
            "unsupported tower format '{}'",
            self.format
        );
        ensure!(
            self.version == TOWER_VERSION,
            "unsupported tower version {} (server supports {TOWER_VERSION})",
            self.version
        );
        ensure!(
            !self.base_map.is_empty() && !is_instance_key(&self.base_map),
            "tower base map must be a public source map"
        );
        ensure!(
            self.time_limit_secs > 0,
            "tower time limit must be positive"
        );
        ensure!(self.empty_grace_secs > 0, "empty grace must be positive");
        ensure!(
            self.gatekeeper_every > 0,
            "gatekeeper_every must be positive"
        );
        ensure!(
            self.party.min == 1 && (self.party.min..=5).contains(&self.party.max),
            "tower party size must be 1..=max with max ≤ 5"
        );
        ensure!(
            !self.return_point.map.is_empty() && !is_instance_key(&self.return_point.map),
            "tower return point must be a public map"
        );
        ensure!(
            templates.contains_key(&self.portal.template_id),
            "unknown portal template '{}'",
            self.portal.template_id
        );
        ensure!(!self.portal.name.trim().is_empty(), "empty portal name");
        ensure!(self.sweep.daily_floor_cap > 0, "sweep cap must be positive");
        ensure!(!self.floors.is_empty(), "tower has no floors");
        ensure!(self.floors.len() <= usize::from(u8::MAX), "too many floors");
        for (index, floor) in self.floors.iter().enumerate() {
            let expected = u8::try_from(index + 1).expect("bounded floor count");
            ensure!(
                floor.floor == expected,
                "floor {} is out of order (expected {expected})",
                floor.floor
            );
            ensure!(
                floor.gatekeeper == (floor.floor % self.gatekeeper_every == 0),
                "floor {} gatekeeper flag disagrees with gatekeeper_every",
                floor.floor
            );
            ensure!(
                floor.scale_pct.is_none_or(|pct| pct > 0),
                "floor {} has a zero scale",
                floor.floor
            );
            check_enemy_template(templates, &floor.boss)
                .with_context(|| format!("floor {} boss", floor.floor))?;
            let adds: u32 = floor.adds.iter().map(|add| u32::from(add.count)).sum();
            ensure!(
                (4..=8).contains(&adds),
                "floor {} must have 4-8 adds, has {adds}",
                floor.floor
            );
            for add in &floor.adds {
                check_enemy_template(templates, &add.monster)
                    .with_context(|| format!("floor {} add", floor.floor))?;
            }
            ensure!(
                !floor.first_clear.is_empty(),
                "floor {} has no first-clear reward",
                floor.floor
            );
            for reward in floor.first_clear.iter().chain(&floor.all_time) {
                reward
                    .validate(items)
                    .with_context(|| format!("floor {} reward", floor.floor))?;
            }
        }
        let mut previous = 0;
        for chest in &self.weekly_chests {
            ensure!(
                chest.min_floor > previous && usize::from(chest.min_floor) <= self.floors.len(),
                "weekly chests must have increasing in-range min_floor"
            );
            previous = chest.min_floor;
            ensure!(!chest.rewards.is_empty(), "empty weekly chest");
            for reward in &chest.rewards {
                reward.validate(items).context("weekly chest reward")?;
            }
        }
        ensure!(
            (1..=10).contains(&self.leaderboard.size),
            "leaderboard size must be 1..=10"
        );
        let mut previous = 0;
        for row in &self.leaderboard.rewards {
            ensure!(
                row.rank_max > previous && row.rank_max <= self.leaderboard.size,
                "leaderboard reward ranks must increase within the board size"
            );
            previous = row.rank_max;
            ensure!(!row.title.trim().is_empty(), "leaderboard title is empty");
            for reward in &row.rewards {
                reward.validate(items).context("leaderboard reward")?;
            }
        }
        Ok(())
    }

    pub fn top_floor(&self) -> u8 {
        u8::try_from(self.floors.len()).unwrap_or(u8::MAX)
    }

    pub fn floor(&self, floor: u8) -> Option<&FloorDecl> {
        self.floors.get(usize::from(floor).checked_sub(1)?)
    }

    pub fn time_limit(&self) -> Duration {
        Duration::from_secs(u64::from(self.time_limit_secs))
    }

    fn scale_pct(&self, floor: &FloorDecl) -> u32 {
        floor.scale_pct.unwrap_or_else(|| {
            100_u32.saturating_add(
                self.scale_pct_per_floor
                    .saturating_mul(u32::from(floor.floor.saturating_sub(1))),
            )
        })
    }
}

pub(crate) fn check_enemy_template(
    templates: &HashMap<String, Arc<NpcTemplate>>,
    name: &str,
) -> Result<()> {
    let template = templates
        .get(&crate::world::template_id_for_name(name))
        .with_context(|| format!("unknown monster '{name}'"))?;
    ensure!(
        template.entity_kind == EntityKind::Enemy && template.life_max > 0,
        "monster '{name}' is not a combat enemy"
    );
    Ok(())
}

// ── Runtime registry ─────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstanceOwner {
    Player(String),
    /// Runtime party id (`Party::id`).
    Party(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TowerPhase {
    Fighting,
    Cleared,
    Failed,
}

#[derive(Debug, Clone)]
pub struct TowerRun {
    pub floor: u8,
    pub party_size: u8,
    pub started_at: Instant,
    pub deadline: Instant,
    pub boss_id: String,
    pub portal_id: String,
    pub phase: TowerPhase,
}

#[derive(Debug, Clone)]
pub struct InstanceRecord {
    pub key: String,
    pub kind: String,
    pub owner: InstanceOwner,
    pub empty_since: Option<Instant>,
    /// Members already sent an exit transfer, so the tick does not repeat it.
    pub exiting: HashSet<String>,
    pub tower: Option<TowerRun>,
    /// 灵兽谷 / 御风台 run (pet/mount progression).
    pub trial: Option<crate::pet_mount::trials::TrialRun>,
    /// The run is over: recycle as soon as the instance is empty.
    pub closing: bool,
}

#[derive(Debug, Default)]
pub struct DungeonRegistry {
    pub instances: HashMap<String, InstanceRecord>,
    next_id: u64,
    pub tower: Option<TowerCatalogue>,
    /// 灵兽谷 / 御风台 declaration (`data/dungeons/trials.json`).
    pub trials: Option<crate::pet_mount::TrialCatalogue>,
    /// Storage used to rank offline characters for the weekly leaderboard.
    pub storage_url: Option<String>,
}

/// Events delivered to a character's owning session through the existing
/// per-character remote event channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DungeonSessionEvent {
    Transfer(DungeonTransfer),
    FloorCleared {
        key: String,
        floor: u8,
        elapsed_ms: u64,
    },
    /// A 灵兽谷 / 御风台 run was finished: grade and rewards are applied by
    /// the owning session (daily reward runs, ledger).
    TrialCleared(crate::pet_mount::trials::TrialClear),
    /// 邮箱: mail rewards to the character (debug simulation route; any
    /// world-side system that rewards an online character can use it).
    Mail(MailOrder),
}

/// A reward mail for [`DungeonSessionEvent::Mail`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailOrder {
    pub title: String,
    pub body: String,
    /// Reward-ledger source of the attachments.
    pub source: String,
    pub rewards: Vec<crate::reward_grant::RewardEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DungeonTransfer {
    pub map: String,
    pub x: u16,
    pub y: u16,
    /// Revive a dead character (death inside the tower).
    pub revive: bool,
    pub notice: String,
}

/// Send one dungeon event to the character's owning session.
pub(crate) fn dispatch(world: &World, name: &str, event: DungeonSessionEvent) -> bool {
    world
        .mailboxes
        .remote_recall
        .post(name, crate::world::RemoteRecallSessionEvent::Dungeon(event))
}

/// Saves never contain an instance key: a character inside an instance is
/// persisted at the 杭州城 return point.
pub fn sanitize_durable_location(player: &mut PlayerState) -> bool {
    if !is_instance_key(&player.location.map) {
        return false;
    }
    player.location.map = RETURN_MAP.to_string();
    player.location.x = RETURN_X;
    player.location.y = RETURN_Y;
    true
}

pub(crate) fn owner_allows(world: &World, owner: &InstanceOwner, name: &str) -> bool {
    match owner {
        InstanceOwner::Player(owner) => owner == name,
        InstanceOwner::Party(id) => world
            .parties
            .find_by_member(name)
            .is_some_and(|party| &party.id == id),
    }
}

/// Whether `name` may be placed on map key `key`. Public maps are always
/// enterable here (their own source rules still apply).
pub(crate) fn may_enter_map(world: &World, key: &str, name: &str) -> bool {
    if !is_instance_key(key) {
        return world.maps.contains_key(key);
    }
    world.maps.contains_key(key)
        && world
            .dungeons
            .instances
            .get(key)
            .is_some_and(|record| owner_allows(world, &record.owner, name))
}

/// Create an empty private copy of `base`. The copy has no source NPCs,
/// floor items, or portals (those are keyed by the public map name).
pub(crate) fn create_instance(
    world: &mut World,
    base: &str,
    kind: &str,
    owner: InstanceOwner,
) -> Result<String> {
    ensure!(
        world.maps.contains_key(base) && !is_instance_key(base),
        "instance base map '{base}' is not a loaded public map"
    );
    world.dungeons.next_id += 1;
    let key = instance_key(base, kind, &world.dungeons.next_id.to_string());
    let mut map = crate::world::MapInstance::new(key.clone());
    map.pk_mode = INSTANCE_PK_MODE;
    world.maps.insert(key.clone(), map);
    world.dungeons.instances.insert(
        key.clone(),
        InstanceRecord {
            key: key.clone(),
            kind: kind.to_string(),
            owner,
            empty_since: None,
            exiting: HashSet::new(),
            tower: None,
            trial: None,
            closing: false,
        },
    );
    tracing::info!(instance = %key, "created map instance");
    Ok(key)
}

pub(crate) fn remove_instance(world: &mut World, key: &str) {
    world.dungeons.instances.remove(key);
    if world.maps.remove(key).is_some() {
        tracing::info!(instance = %key, "recycled map instance");
    }
}

pub(crate) fn instance_for_owner(
    world: &World,
    kind: &str,
    owner: &InstanceOwner,
) -> Option<String> {
    let mut keys: Vec<&String> = world
        .dungeons
        .instances
        .values()
        .filter(|record| record.kind == kind && &record.owner == owner)
        .map(|record| &record.key)
        .collect();
    keys.sort();
    keys.first().map(|key| (*key).clone())
}

pub(crate) fn players_inside<'a>(world: &'a World, key: &str) -> Vec<&'a PlayerState> {
    let mut players: Vec<&PlayerState> = world
        .online
        .values()
        .filter(|player| player.location.map == key)
        .collect();
    players.sort_by(|left, right| left.name.cmp(&right.name));
    players
}

/// Passable point near `point` on `map` (base passability).
pub(crate) fn near_passable(world: &World, map: &str, x: u16, y: u16) -> (u16, u16) {
    world
        .data
        .passability
        .nearest_passable_point(map, x, y, false)
        .unwrap_or((x, y))
}

/// 杭州城 point beside 活动大使 where tower exits land.
pub(crate) fn return_point(world: &World) -> (String, u16, u16) {
    let (map, x, y) = world
        .dungeons
        .tower
        .as_ref()
        .map(|tower| {
            (
                tower.return_point.map.clone(),
                tower.return_point.x,
                tower.return_point.y,
            )
        })
        .unwrap_or_else(|| (RETURN_MAP.to_string(), RETURN_X, RETURN_Y));
    if !world.maps.contains_key(&map) {
        return (map, x, y);
    }
    let (x, y) = near_passable(world, &map, x, y);
    (map, x, y)
}

/// Player-facing name of an instance kind.
pub(crate) fn kind_label(kind: &str) -> &'static str {
    match xlqy3_shared::pet_mount::Trial::from_id(kind) {
        Some(trial) => trial.label(),
        None => xlqy3_shared::tr!("通天塔"),
    }
}

pub(crate) fn exit_transfer(world: &World, revive: bool, notice: &str) -> DungeonTransfer {
    let (map, x, y) = return_point(world);
    DungeonTransfer {
        map,
        x,
        y,
        revive,
        notice: notice.to_string(),
    }
}

// ── Tower runtime ────────────────────────────────────────────────────────────

/// Scale every combat stat by `pct` percent; boss life additionally gets the
/// party bonus. Tower monsters never respawn and give no source EXP, drops,
/// or death scripts: tower rewards come only from first clears and 扫荡.
pub(crate) fn scaled_template(base: &NpcTemplate, pct: u32, life_bonus_pct: u32) -> NpcTemplate {
    fn scale(value: i32, pct: u32) -> i32 {
        let scaled = i64::from(value) * i64::from(pct) / 100;
        scaled.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
    }
    let mut template = base.clone();
    template.life_max = scale(
        scale(base.life_max, pct),
        100_u32.saturating_add(life_bonus_pct),
    )
    .max(1);
    template.accuracy = scale(base.accuracy, pct);
    template.dodge = scale(base.dodge, pct);
    template.phys_atk = scale(base.phys_atk, pct);
    template.phys_def = scale(base.phys_def, pct);
    template.magic_atk = scale(base.magic_atk, pct);
    template.magic_def = scale(base.magic_def, pct);
    template.fire_atk = scale(base.fire_atk, pct);
    template.fire_def = scale(base.fire_def, pct);
    template.lightning_atk = scale(base.lightning_atk, pct);
    template.lightning_def = scale(base.lightning_def, pct);
    template.ice_atk = scale(base.ice_atk, pct);
    template.ice_def = scale(base.ice_def, pct);
    template.poison_atk = scale(base.poison_atk, pct);
    template.poison_def = scale(base.poison_def, pct);
    // Source type 1: deleted on death, never respawned.
    template.source_type = 1;
    template.respawn_secs = 0;
    template.source_respawn_secs = 0;
    template.exp_reward = 0;
    template.drop_table.clear();
    template.min_drop_count = 0;
    template.max_drop_count = 0;
    template.death_script.clear();
    template
}

pub(crate) fn spawn_npc(
    template: NpcTemplate,
    spawn_id: &str,
    x: u16,
    y: u16,
    anchor: Option<(u16, u16)>,
) -> NpcInstance {
    let mut npc = crate::world::source_instance(
        template.clone(),
        spawn_id,
        template.entity_kind,
        &template.chr_file,
        0,
        template.interaction,
        template.source_action,
        anchor.map_or(0, |anchor| anchor.0),
        anchor.map_or(0, |anchor| anchor.1),
        anchor.is_some(),
        x,
        y,
        NpcSpawnProvenance::default(),
    );
    npc.temporary_lifetime_secs = 0;
    npc
}

/// Remove every map NPC from an instance (owned pets/summons stay).
fn clear_instance_npcs(world: &mut World, key: &str) {
    let Some(map) = world.maps.get_mut(key) else {
        return;
    };
    let mut removed = Vec::new();
    map.npcs.retain(|npc| {
        let owned = !npc.owner_name.is_empty()
            && matches!(npc.entity_kind, EntityKind::Pet | EntityKind::Summon);
        if !owned {
            removed.push(npc.id.clone());
        }
        owned
    });
    for id in removed {
        map.broadcast(S2cMsg::NpcDespawned { id });
    }
}

/// Reset the instance with `floor`'s boss and adds. Returns the boss id.
pub(crate) fn spawn_tower_floor(
    world: &mut World,
    key: &str,
    floor: u8,
    party_size: u8,
) -> Result<String> {
    let tower = world
        .dungeons
        .tower
        .as_ref()
        .context("tower declaration is not loaded")?;
    let declaration = tower.floor(floor).context("unknown tower floor")?.clone();
    let pct = tower.scale_pct(&declaration);
    let party_bonus = tower
        .party
        .boss_hp_bonus_pct_per_extra_member
        .saturating_mul(u32::from(party_size.saturating_sub(1)));
    let boss_spot = tower.boss_spot;
    let radius = i32::from(tower.add_radius);

    let boss_base = world
        .data
        .npc_templates
        .get(&crate::world::template_id_for_name(&declaration.boss))
        .context("tower boss template disappeared")?;
    let boss_template = scaled_template(boss_base, pct, party_bonus);
    let mut adds = Vec::new();
    for add in &declaration.adds {
        let base = world
            .data
            .npc_templates
            .get(&crate::world::template_id_for_name(&add.monster))
            .context("tower add template disappeared")?;
        let template = scaled_template(base, pct, 0);
        for _ in 0..add.count {
            adds.push(template.clone());
        }
    }

    clear_instance_npcs(world, key);
    let (boss_x, boss_y) = near_passable(world, key, boss_spot.x, boss_spot.y);
    let mut npcs = Vec::with_capacity(adds.len() + 1);
    let boss_spawn = format!("dungeon/{key}/floor-{floor}/boss");
    let boss = spawn_npc(boss_template, &boss_spawn, boss_x, boss_y, None);
    let boss_id = boss.id.clone();
    npcs.push(boss);
    let count = adds.len().max(1) as f64;
    for (index, template) in adds.into_iter().enumerate() {
        let angle = std::f64::consts::TAU * index as f64 / count;
        let x = (i32::from(boss_x) + (f64::from(radius) * angle.cos()) as i32)
            .clamp(0, i32::from(u16::MAX)) as u16;
        // Source cells are 64×32: halve the vertical radius for an even ring.
        let y = (i32::from(boss_y) + (f64::from(radius) * angle.sin() / 2.0) as i32)
            .clamp(0, i32::from(u16::MAX)) as u16;
        let (x, y) = near_passable(world, key, x, y);
        let spawn = format!("dungeon/{key}/floor-{floor}/add-{index}");
        npcs.push(spawn_npc(template, &spawn, x, y, None));
    }
    let map = world
        .maps
        .get_mut(key)
        .context("tower instance map disappeared")?;
    for npc in npcs {
        let event = S2cMsg::NpcSpawned {
            npc: crate::world::npc_view(&npc),
        };
        map.npcs.push(npc);
        map.broadcast(event);
    }
    Ok(boss_id)
}

fn spawn_portal(world: &mut World, key: &str, floor: u8) -> Result<String> {
    let tower = world
        .dungeons
        .tower
        .as_ref()
        .context("tower declaration is not loaded")?;
    let portal = tower.portal.clone();
    let spot = tower.boss_spot;
    let mut template = world
        .data
        .npc_templates
        .get(&portal.template_id)
        .context("tower portal template disappeared")?
        .as_ref()
        .clone();
    template.name = portal.name.clone();
    template.entity_kind = EntityKind::FriendlyNpc;
    template.interaction = EntityInteraction::Talk;
    template.source_action = 0;
    template.source_type = 0;
    template.death_script.clear();
    let (x, y) = near_passable(world, key, spot.x, spot.y);
    let spawn = format!("dungeon/{key}/floor-{floor}/portal");
    let npc = spawn_npc(
        template,
        &spawn,
        x,
        y,
        Some((portal.anchor_x, portal.anchor_y)),
    );
    let id = npc.id.clone();
    let map = world
        .maps
        .get_mut(key)
        .context("tower instance map disappeared")?;
    let event = S2cMsg::NpcSpawned {
        npc: crate::world::npc_view(&npc),
    };
    map.npcs.push(npc);
    map.broadcast(event);
    Ok(id)
}

/// Successful tower entry: who moves where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TowerEntry {
    pub key: String,
    pub floor: u8,
    pub transfer: DungeonTransfer,
    pub participants: Vec<String>,
}

/// Next floor to climb this week (1 or the floor after this week's best).
pub fn next_floor(progress: &TowerProgress, tower: &TowerCatalogue) -> u8 {
    progress
        .week
        .best_floor
        .saturating_add(1)
        .clamp(1, tower.top_floor())
}

/// Open (or join) the caller's tower instance. `player` must already have
/// its weekly progress rolled to the current week. The caller dispatches
/// `entry.transfer` to every participant.
pub(crate) fn enter_tower(
    world: &mut World,
    player: &PlayerState,
    now: Instant,
) -> std::result::Result<TowerEntry, String> {
    let Some(tower) = world.dungeons.tower.as_ref() else {
        return Err("通天塔暂未开放".into());
    };
    if player.actor.dead {
        return Err("死亡状态不能进入通天塔".into());
    }
    if is_instance_key(&player.location.map) {
        return Err("你已经在副本中".into());
    }
    let base = tower.base_map.clone();
    let max_party = usize::from(tower.party.max);
    let time_limit = tower.time_limit();
    let entry = tower.entry;
    let party = world.parties.find_by_member(&player.name).cloned();
    if party
        .as_ref()
        .is_some_and(|party| party.members.len() > max_party)
    {
        return Err(xlqy3_shared::tr!(fmt "通天塔最多{max_party}人组队进入"));
    }
    let owner = match &party {
        Some(party) => InstanceOwner::Party(party.id.clone()),
        None => InstanceOwner::Player(player.name.clone()),
    };
    let (x, y) = near_passable(world, &base, entry.x, entry.y);

    if let Some(existing) = instance_for_owner(world, TOWER_KIND, &owner) {
        let failed = world.dungeons.instances[&existing]
            .tower
            .as_ref()
            .is_none_or(|run| run.phase == TowerPhase::Failed);
        if !failed {
            let floor = world.dungeons.instances[&existing]
                .tower
                .as_ref()
                .map_or(1, |run| run.floor);
            return Ok(TowerEntry {
                key: existing.clone(),
                floor,
                transfer: DungeonTransfer {
                    map: existing,
                    x,
                    y,
                    revive: false,
                    notice: xlqy3_shared::tr!(fmt "进入通天塔第{floor}层"),
                },
                participants: vec![player.name.clone()],
            });
        }
        remove_instance(world, &existing);
    }

    if party
        .as_ref()
        .is_some_and(|party| party.leader != player.name)
    {
        return Err("只有队长可以开启通天塔，队长开启后队员可以进入".into());
    }
    let floor = next_floor(
        &player.tower,
        world.dungeons.tower.as_ref().expect("checked"),
    );
    let participants: Vec<String> = match &party {
        Some(party) => party
            .members
            .iter()
            .map(|member| member.name.clone())
            .filter(|name| {
                name == &player.name
                    || world.online.get(name).is_some_and(|member| {
                        member.location.map == player.location.map
                            && !member.actor.dead
                            && !is_instance_key(&member.location.map)
                    })
            })
            .collect(),
        None => vec![player.name.clone()],
    };
    let party_size = u8::try_from(participants.len()).unwrap_or(u8::MAX);
    let key = create_instance(world, &base, TOWER_KIND, owner).map_err(|error| {
        tracing::error!(%error, "could not create tower instance");
        xlqy3_shared::tr!("通天塔暂时无法进入").to_string()
    })?;
    let boss_id = match spawn_tower_floor(world, &key, floor, party_size) {
        Ok(boss_id) => boss_id,
        Err(error) => {
            tracing::error!(%error, "could not spawn tower floor");
            remove_instance(world, &key);
            return Err("通天塔暂时无法进入".into());
        }
    };
    if let Some(record) = world.dungeons.instances.get_mut(&key) {
        record.tower = Some(TowerRun {
            floor,
            party_size,
            started_at: now,
            deadline: now + time_limit,
            boss_id,
            portal_id: String::new(),
            phase: TowerPhase::Fighting,
        });
    }
    Ok(TowerEntry {
        key: key.clone(),
        floor,
        transfer: DungeonTransfer {
            map: key,
            x,
            y,
            revive: false,
            notice: xlqy3_shared::tr!(
                "进入通天塔第{floor}层，限时{}分钟",
                time_limit.as_secs() / 60
            ),
        },
        participants,
    })
}

/// Result of talking to the tower portal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PortalOutcome {
    NextFloor(u8),
    /// The top floor is cleared: the portal leads out.
    Exit,
}

pub(crate) fn tower_portal_owner(world: &World, key: &str, npc_id: &str) -> bool {
    world
        .dungeons
        .instances
        .get(key)
        .and_then(|record| record.tower.as_ref())
        .is_some_and(|run| run.phase == TowerPhase::Cleared && run.portal_id == npc_id)
}

/// Reset the same instance with the next floor's monsters.
pub(crate) fn advance_tower_floor(
    world: &mut World,
    key: &str,
    now: Instant,
) -> std::result::Result<PortalOutcome, String> {
    let (floor, top, time_limit) = {
        let record = world
            .dungeons
            .instances
            .get(key)
            .ok_or(xlqy3_shared::tr!("副本已关闭"))?;
        let run = record
            .tower
            .as_ref()
            .ok_or(xlqy3_shared::tr!("这里不是通天塔"))?;
        if run.phase != TowerPhase::Cleared {
            return Err("请先击败本层守卫".into());
        }
        let tower = world
            .dungeons
            .tower
            .as_ref()
            .ok_or(xlqy3_shared::tr!("通天塔暂未开放"))?;
        (run.floor, tower.top_floor(), tower.time_limit())
    };
    if floor >= top {
        return Ok(PortalOutcome::Exit);
    }
    let next = floor + 1;
    let party_size = u8::try_from(
        players_inside(world, key)
            .iter()
            .filter(|player| {
                world
                    .dungeons
                    .instances
                    .get(key)
                    .is_some_and(|record| owner_allows(world, &record.owner, &player.name))
            })
            .count()
            .max(1),
    )
    .unwrap_or(u8::MAX);
    let boss_id = spawn_tower_floor(world, key, next, party_size).map_err(|error| {
        tracing::error!(%error, "could not spawn the next tower floor");
        xlqy3_shared::tr!("通天塔暂时无法进入下一层").to_string()
    })?;
    if let Some(run) = world
        .dungeons
        .instances
        .get_mut(key)
        .and_then(|record| record.tower.as_mut())
    {
        run.floor = next;
        run.party_size = party_size;
        run.started_at = now;
        run.deadline = now + time_limit;
        run.boss_id = boss_id;
        run.portal_id.clear();
        run.phase = TowerPhase::Fighting;
    }
    if let Some(map) = world.maps.get(key) {
        map.broadcast(S2cMsg::Chat {
            channel: 5,
            from: String::new(),
            to: String::new(),
            text: xlqy3_shared::tr!(
                "通天塔第{next}层开始，限时{}分钟",
                time_limit.as_secs() / 60
            ),
        });
    }
    Ok(PortalOutcome::NextFloor(next))
}

/// One-second instance pass: ownership, deaths, boss clears, timeouts, and
/// recycling. Called from the world tick while the world lock is held.
pub(crate) fn tick(world: &mut World, now: Instant) {
    // Safety net: a character on an instance key that no longer exists.
    let orphaned: Vec<String> = world
        .online
        .values()
        .filter(|player| {
            is_instance_key(&player.location.map) && !world.maps.contains_key(&player.location.map)
        })
        .map(|player| player.name.clone())
        .collect();
    for name in orphaned {
        let transfer = exit_transfer(world, true, xlqy3_shared::tr!("副本已关闭，你被送回杭州城"));
        dispatch(world, &name, DungeonSessionEvent::Transfer(transfer));
    }

    let mut keys: Vec<String> = world.dungeons.instances.keys().cloned().collect();
    keys.sort();
    let grace = world
        .dungeons
        .tower
        .as_ref()
        .map_or(Duration::from_secs(60), |tower| {
            Duration::from_secs(u64::from(tower.empty_grace_secs))
        });
    for key in keys {
        let Some(record) = world.dungeons.instances.get(&key).cloned() else {
            continue;
        };
        let inside: Vec<(String, bool, bool)> = players_inside(world, &key)
            .into_iter()
            .map(|player| {
                (
                    player.name.clone(),
                    player.actor.dead,
                    owner_allows(world, &record.owner, &player.name),
                )
            })
            .collect();
        let mut exits: Vec<(String, DungeonTransfer)> = Vec::new();
        for (name, dead, allowed) in &inside {
            if record.exiting.contains(name) {
                continue;
            }
            if !allowed {
                exits.push((
                    name.clone(),
                    exit_transfer(
                        world,
                        *dead,
                        xlqy3_shared::tr!("你已不在副本队伍中，被送回杭州城"),
                    ),
                ));
            } else if *dead {
                exits.push((
                    name.clone(),
                    exit_transfer(
                        world,
                        true,
                        &xlqy3_shared::tr!("你在{}中阵亡，被送回杭州城", kind_label(&record.kind)),
                    ),
                ));
            }
        }

        let mut cleared: Option<(u8, u64)> = None;
        let mut failed = false;
        if let Some(run) = record.tower.as_ref() {
            match run.phase {
                TowerPhase::Fighting => {
                    let boss_alive = world
                        .maps
                        .get(&key)
                        .and_then(|map| map.find_npc(&run.boss_id))
                        .is_some_and(NpcInstance::is_alive);
                    if !boss_alive {
                        let elapsed = now.saturating_duration_since(run.started_at);
                        cleared = Some((
                            run.floor,
                            elapsed.as_millis().min(u128::from(u64::MAX)) as u64,
                        ));
                    } else if now >= run.deadline {
                        failed = true;
                    }
                }
                TowerPhase::Cleared => failed = now >= run.deadline,
                TowerPhase::Failed => {}
            }
        }
        if failed {
            for (name, dead, _) in &inside {
                if !record.exiting.contains(name) && !exits.iter().any(|(exit, _)| exit == name) {
                    exits.push((
                        name.clone(),
                        exit_transfer(
                            world,
                            *dead,
                            xlqy3_shared::tr!("通天塔挑战超时，被送回杭州城"),
                        ),
                    ));
                }
            }
        }

        if let Some((floor, elapsed_ms)) = cleared {
            let portal_id = spawn_portal(world, &key, floor).unwrap_or_else(|error| {
                tracing::error!(%error, instance = %key, "could not spawn tower portal");
                String::new()
            });
            let time_limit = world
                .dungeons
                .tower
                .as_ref()
                .map_or(Duration::from_secs(600), TowerCatalogue::time_limit);
            if let Some(run) = world
                .dungeons
                .instances
                .get_mut(&key)
                .and_then(|record| record.tower.as_mut())
            {
                run.phase = TowerPhase::Cleared;
                run.portal_id = portal_id;
                // The portal waits one more time limit before the run expires.
                run.deadline = now + time_limit;
            }
            let top = world
                .dungeons
                .tower
                .as_ref()
                .map_or(floor, TowerCatalogue::top_floor);
            if let Some(map) = world.maps.get(&key) {
                map.broadcast(S2cMsg::Chat {
                    channel: 5,
                    from: String::new(),
                    to: String::new(),
                    text: if floor >= top {
                        xlqy3_shared::tr!(fmt "恭喜通关通天塔第{floor}层（塔顶）！与传送阵对话离开")
                    } else {
                        xlqy3_shared::tr!(fmt "恭喜通关通天塔第{floor}层！与传送阵对话进入下一层")
                    },
                });
            }
            // TODO(assistant-auto-advance): when a member's assistant profile
            // enables "通关后自动进入下一层", call `advance_tower_floor` here.
            for (name, _, allowed) in &inside {
                if *allowed && !record.exiting.contains(name) {
                    dispatch(
                        world,
                        name,
                        DungeonSessionEvent::FloorCleared {
                            key: key.clone(),
                            floor,
                            elapsed_ms,
                        },
                    );
                }
            }
        }

        let recycle = {
            let Some(record) = world.dungeons.instances.get_mut(&key) else {
                continue;
            };
            if failed {
                if let Some(run) = record.tower.as_mut() {
                    run.phase = TowerPhase::Failed;
                }
            }
            for (name, _) in &exits {
                record.exiting.insert(name.clone());
            }
            record
                .exiting
                .retain(|name| inside.iter().any(|(inside, _, _)| inside == name));
            if inside.is_empty() {
                let since = *record.empty_since.get_or_insert(now);
                let run_failed = record
                    .tower
                    .as_ref()
                    .is_some_and(|run| run.phase == TowerPhase::Failed);
                run_failed || record.closing || now.saturating_duration_since(since) >= grace
            } else {
                record.empty_since = None;
                false
            }
        };
        for (name, transfer) in exits {
            dispatch(world, &name, DungeonSessionEvent::Transfer(transfer));
        }
        if recycle {
            remove_instance(world, &key);
        }
    }
}

// ── Durable progress (pure) ──────────────────────────────────────────────────

/// Monday-based week id of a local day number (days since 1970-01-01, a
/// Thursday): every id starts on Monday 00:00 server local time.
pub fn week_id_for_day(day: i64) -> i64 {
    (day + 3).div_euclid(7)
}

/// Local day number of a Unix millisecond timestamp in the server timezone.
pub fn local_day_at(unix_ms: u64) -> i64 {
    use chrono::TimeZone;
    let local = chrono::Local
        .timestamp_millis_opt(i64::try_from(unix_ms).unwrap_or(i64::MAX))
        .single()
        .unwrap_or_else(chrono::Local::now);
    let epoch = chrono::NaiveDate::from_ymd_opt(1970, 1, 1).expect("valid epoch");
    (local.date_naive() - epoch).num_days()
}

pub fn validate_progress(progress: &TowerProgress) -> Result<()> {
    if progress.schema_version != TOWER_PROGRESS_SCHEMA_VERSION {
        bail!(
            "unsupported tower progress version {} (server supports {TOWER_PROGRESS_SCHEMA_VERSION})",
            progress.schema_version
        );
    }
    Ok(())
}

/// Move a finished week into history. Returns true when anything changed.
pub fn roll_week(progress: &mut TowerProgress, current_week: i64) -> bool {
    if progress.week.week_id == current_week {
        return false;
    }
    let finished = std::mem::replace(
        &mut progress.week,
        TowerWeekRecord {
            week_id: current_week,
            ..TowerWeekRecord::default()
        },
    );
    if finished.week_id != 0 && finished.week_id < current_week {
        progress.history.push(finished);
        if progress.history.len() > HISTORY_WEEKS {
            let excess = progress.history.len() - HISTORY_WEEKS;
            progress.history.drain(..excess);
        }
    }
    true
}

/// Finished weeks whose settlement has not been granted, oldest first.
pub fn pending_settlements(progress: &TowerProgress) -> Vec<TowerWeekRecord> {
    progress
        .history
        .iter()
        .filter(|record| record.week_id > progress.settled_week_id && record.best_floor > 0)
        .cloned()
        .collect()
}

/// Record of one week on one character, for ranking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TowerRank {
    pub name: String,
    pub floor: u8,
    pub elapsed_ms: u64,
    pub reached_at_ms: i64,
}

fn week_record(progress: &TowerProgress, week_id: i64) -> Option<&TowerWeekRecord> {
    std::iter::once(&progress.week)
        .chain(progress.history.iter())
        .find(|record| record.week_id == week_id && record.best_floor > 0)
}

/// Weekly leaderboard: highest floor, then least accumulated time, then
/// earliest arrival, then name.
pub fn leaderboard(players: &[PlayerState], week_id: i64, size: usize) -> Vec<TowerRank> {
    let mut ranks: Vec<TowerRank> = players
        .iter()
        .filter_map(|player| {
            week_record(&player.tower, week_id).map(|record| TowerRank {
                name: player.name.clone(),
                floor: record.best_floor,
                elapsed_ms: record.elapsed_ms,
                reached_at_ms: record.reached_at_ms,
            })
        })
        .collect();
    ranks.sort_by(|left, right| {
        right
            .floor
            .cmp(&left.floor)
            .then_with(|| left.elapsed_ms.cmp(&right.elapsed_ms))
            .then_with(|| left.reached_at_ms.cmp(&right.reached_at_ms))
            .then_with(|| left.name.cmp(&right.name))
    });
    ranks.truncate(size);
    ranks
}

/// A reward bundle with its ledger source key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RewardBundle {
    pub source: &'static str,
    pub detail: String,
    pub rewards: Vec<RewardEntry>,
}

/// Weekly settlement: chest by the best floor plus the leaderboard row.
pub fn settlement_bundles(
    tower: &TowerCatalogue,
    record: &TowerWeekRecord,
    rank: Option<usize>,
) -> (Vec<RewardBundle>, Option<String>) {
    let mut bundles = Vec::new();
    if let Some(chest) = tower
        .weekly_chests
        .iter()
        .rev()
        .find(|chest| record.best_floor >= chest.min_floor)
    {
        bundles.push(RewardBundle {
            source: "tower.weekly_chest",
            detail: format!("week={} floor={}", record.week_id, record.best_floor),
            rewards: chest.rewards.clone(),
        });
    }
    let mut title = None;
    if let Some(rank) = rank {
        if let Some(row) = tower
            .leaderboard
            .rewards
            .iter()
            .find(|row| rank <= usize::from(row.rank_max))
        {
            bundles.push(RewardBundle {
                source: "tower.leaderboard",
                detail: format!("week={} rank={rank}", record.week_id),
                rewards: row.rewards.clone(),
            });
            title = Some(row.title.clone());
        }
    }
    (bundles, title)
}

/// Apply a cleared floor to progress and return the rewards it earns:
/// weekly first clear (`floor > this week's best`) and lifetime first reach
/// (`floor > all-time best`). Re-clearing a floor earns nothing.
pub fn record_floor_clear(
    progress: &mut TowerProgress,
    tower: &TowerCatalogue,
    floor: u8,
    elapsed_ms: u64,
    now_ms: i64,
) -> Vec<RewardBundle> {
    let Some(declaration) = tower.floor(floor) else {
        return Vec::new();
    };
    let mut bundles = Vec::new();
    if floor > progress.week.best_floor {
        progress.week.best_floor = floor;
        progress.week.elapsed_ms = progress.week.elapsed_ms.saturating_add(elapsed_ms);
        progress.week.reached_at_ms = now_ms;
        bundles.push(RewardBundle {
            source: "tower.first_clear",
            detail: format!("week={} floor={floor}", progress.week.week_id),
            rewards: declaration.first_clear.clone(),
        });
    }
    if floor > progress.all_time_best_floor {
        progress.all_time_best_floor = floor;
        if !declaration.all_time.is_empty() {
            bundles.push(RewardBundle {
                source: "tower.all_time_first",
                detail: format!("floor={floor}"),
                rewards: declaration.all_time.clone(),
            });
        }
    }
    bundles
}

/// Highest floor 扫荡 may reach this week.
pub fn sweep_limit(progress: &TowerProgress, tower: &TowerCatalogue) -> u8 {
    let last_week = progress.week.week_id - 1;
    progress
        .history
        .iter()
        .find(|record| record.week_id == last_week)
        .map_or(0, |record| {
            record
                .best_floor
                .saturating_sub(tower.sweep.below_last_week_best)
        })
}

/// One-click 扫荡: grant first-clear rewards for floors above this week's
/// best up to `sweep_limit`, at most `daily_floor_cap` floors per local day.
/// Swept floors count toward the leaderboard with the full time limit each.
pub fn sweep(
    progress: &mut TowerProgress,
    tower: &TowerCatalogue,
    today: i64,
    now_ms: i64,
) -> std::result::Result<(u8, Vec<RewardBundle>), String> {
    if progress.sweep_day != today {
        progress.sweep_day = today;
        progress.swept_today = 0;
    }
    let limit = sweep_limit(progress, tower);
    if limit <= progress.week.best_floor {
        return Err(if limit == 0 {
            xlqy3_shared::tr!("上周没有可扫荡的层数（上周最高层减5层以内可扫荡）").into()
        } else {
            xlqy3_shared::tr!("本周已到达第{}层，没有可扫荡的层", progress.week.best_floor)
        });
    }
    let remaining = tower
        .sweep
        .daily_floor_cap
        .saturating_sub(progress.swept_today);
    if remaining == 0 {
        return Err(xlqy3_shared::tr!(
            "今日扫荡次数已用完（每天最多{}层）",
            tower.sweep.daily_floor_cap
        ));
    }
    let start = progress.week.best_floor + 1;
    let end = limit.min(progress.week.best_floor.saturating_add(remaining));
    let mut bundles = Vec::new();
    let per_floor_ms = u64::from(tower.time_limit_secs) * 1_000;
    for floor in start..=end {
        let Some(declaration) = tower.floor(floor) else {
            break;
        };
        progress.week.best_floor = floor;
        progress.week.elapsed_ms = progress.week.elapsed_ms.saturating_add(per_floor_ms);
        progress.week.reached_at_ms = now_ms;
        progress.swept_today = progress.swept_today.saturating_add(1);
        bundles.push(RewardBundle {
            source: "tower.sweep",
            detail: format!("week={} floor={floor}", progress.week.week_id),
            rewards: declaration.first_clear.clone(),
        });
    }
    Ok((end, bundles))
}

#[cfg(test)]
#[path = "dungeon_tests.rs"]
pub(crate) mod tests;
