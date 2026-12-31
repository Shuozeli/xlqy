//! 灵兽谷 (pet) and 御风台 (mount) trial dungeons (design §8.2, decision 17).
//!
//! Both run on a private copy of an 八卦房 base map (`dungeon` instances):
//!
//! * 灵兽谷 on 天乾: waves of beasts, then a 兽王. One run is one floor; there
//!   is no last floor. The best floor is kept for good and decides where the
//!   next day starts (owner 2026-12-16: no grade by pet damage).
//! * 御风台 on 地兑: a route of checkpoints with guards. A checkpoint is
//!   passed once its guards are dead; the next one's guards then appear at
//!   its spot (the message names the direction). The grade is the elapsed
//!   time. Riding is not required: hits knock riders off (source rule), and
//!   a "ride back into the circle" condition used to leave parties stuck
//!   after the last guard fell (2026-11-30 owner report).
//!
//! 御风台's 普通/困难/噩梦 are gated by the equipped mount's 阶. Runs last at most the declared time limit;
//! a timeout gives nothing and uses no reward run. Each character has a
//! daily number of reward runs per trial; rewards are granted by the owning
//! session through `reward_grant::grant_reward` (ledger included).
use std::time::{Duration, Instant};

use xlqy3_shared::map_key::is_instance_key;
use xlqy3_shared::models::{NpcInstance, PlayerState, S2cMsg};
use xlqy3_shared::pet_mount::Trial;

use super::{FloorsDecl, Grade, TrialCatalogue, TrialDecl, MOUNT_KIND, MOUNT_SLOT, PET_KIND, PET_SLOT};
use crate::dungeon::{
    self, create_instance, dispatch, instance_for_owner, near_passable, owner_allows,
    players_inside, remove_instance, scaled_template, spawn_npc, DungeonSessionEvent,
    DungeonTransfer, InstanceOwner,
};
use crate::reward_grant::RewardEntry;
use crate::world::World;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrialPhase {
    Fighting,
    /// Cleared; everyone is sent home when the grace period ends.
    Finished,
    Failed,
}

/// Runtime state of one trial instance.
#[derive(Debug, Clone)]
pub struct TrialRun {
    pub trial: Trial,
    pub difficulty: u8,
    /// 灵兽谷 floor (0 in 御风台).
    pub floor: u16,
    pub party_size: u8,
    pub started_at: Instant,
    pub deadline: Instant,
    /// Current stage: a wave index, `waves.len()` for the 兽王, or a
    /// checkpoint index.
    pub stage: usize,
    /// Monster ids of the current stage.
    pub alive: Vec<String>,
    pub phase: TrialPhase,
}

/// What the owning session applies when a run is finished.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrialClear {
    pub key: String,
    pub trial: Trial,
    pub difficulty: u8,
    /// 灵兽谷 floor (0 in 御风台).
    pub floor: u16,
    /// 御风台 only.
    pub grade: Option<Grade>,
    /// Elapsed seconds.
    pub secs: u32,
}

/// Successful entry: who moves where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrialEntry {
    pub key: String,
    pub transfer: DungeonTransfer,
    pub participants: Vec<String>,
    /// The run was opened now, not joined: whoever opens it pays the fee.
    pub opened: bool,
}

/// The equipped item a trial gates on, if any.
fn gate_item(player: &PlayerState, trial: Trial) -> Option<&xlqy3_shared::models::ItemSlot> {
    let (slot, kind) = match trial {
        Trial::BeastValley => (PET_SLOT, PET_KIND),
        Trial::WindTerrace => (MOUNT_SLOT, MOUNT_KIND),
    };
    player
        .inventory
        .equip
        .get(slot)
        .and_then(Option::as_ref)
        .filter(|item| item.kind == kind)
}

/// The player's progress value a trial's difficulty gates on (宠物资质 /
/// 坐骑升阶), `None` without the equipped pet/mount.
pub(crate) fn progress_value(player: &PlayerState, trial: Trial) -> Option<u8> {
    gate_item(player, trial).map(|item| match trial {
        Trial::BeastValley => item.pet_aptitude,
        Trial::WindTerrace => item.mount_tier,
    })
}

/// Why `player` may not take part in `difficulty` of `decl` (or `None`).
pub(crate) fn gate_refusal(
    player: &PlayerState,
    decl: &TrialDecl,
    difficulty: usize,
) -> Option<String> {
    let trial = decl.kind();
    let choices = decl
        .floors
        .as_ref()
        .map_or(decl.difficulties.len(), |floors| floors.lower_choices.len() + 1);
    if difficulty >= choices {
        return Some(xlqy3_shared::tr!("没有这个难度").into());
    }
    let Some(item) = gate_item(player, trial) else {
        return Some(match trial {
            Trial::BeastValley => xlqy3_shared::tr!("需要装备一只宠物才能进入灵兽谷").into(),
            Trial::WindTerrace => xlqy3_shared::tr!("需要装备坐骑才能进入御风台").into(),
        });
    };
    match trial {
        Trial::BeastValley => {
            if item.pet_life <= 0 {
                return Some(xlqy3_shared::tr!("出战宠物已经阵亡，请先复活").into());
            }
        }
        Trial::WindTerrace => {
            let rule = &decl.difficulties[difficulty];
            if item.mount_tier < rule.min_progress {
                return Some(xlqy3_shared::tr!(
                    "御风台{}需要坐骑达到{}阶",
                    rule.name,
                    rule.min_progress
                ));
            }
        }
    }
    None
}

/// Today's 灵兽谷 floor of `player`.
pub(crate) fn todays_floor(player: &PlayerState, floors: &FloorsDecl, today: i32) -> u16 {
    let aptitude = progress_value(player, Trial::BeastValley).unwrap_or(0);
    player
        .trials
        .valley_floor(today, floors.start_below_best, floors.first_floor(aptitude))
}

/// The floors `player` may enter today: today's, then the easier ones.
/// Choice `index` of a 灵兽谷 entry is `floor_choices()[index]`.
pub(crate) fn floor_choices(player: &PlayerState, floors: &FloorsDecl, today: i32) -> Vec<u16> {
    let floor = todays_floor(player, floors, today);
    std::iter::once(0)
        .chain(floors.lower_choices.iter().copied())
        .map(|below| floor.saturating_sub(below).max(1))
        .collect()
}

/// Open (or join) the caller's trial instance. `today` is the local day of
/// the daily reward runs. The caller dispatches `transfer` to every
/// participant.
pub(crate) fn enter_trial(
    world: &mut World,
    player: &PlayerState,
    trial: Trial,
    difficulty: usize,
    today: i32,
    now: Instant,
) -> Result<TrialEntry, String> {
    let catalogue = world
        .dungeons
        .trials
        .as_ref()
        .ok_or(xlqy3_shared::tr!("灵兽谷与御风台暂未开放"))?;
    let decl = catalogue
        .trial(trial)
        .ok_or(xlqy3_shared::tr!("该副本暂未开放"))?
        .clone();
    let label = trial.label();
    if player.dead {
        return Err(xlqy3_shared::tr!(fmt "死亡状态不能进入{label}"));
    }
    if is_instance_key(&player.map) {
        return Err("你已经在副本中".into());
    }
    if let Some(reason) = gate_refusal(player, &decl, difficulty) {
        return Err(reason);
    }
    let max_party = usize::from(catalogue.party_max);
    let time_limit = Duration::from_secs(u64::from(catalogue.time_limit_secs));
    let boss_bonus = catalogue.boss_hp_bonus_pct_per_extra_member;
    let runs = catalogue.daily_reward_runs;
    let party = world.parties.find_by_member(&player.name).cloned();
    if party
        .as_ref()
        .is_some_and(|party| party.members().len() > max_party)
    {
        return Err(xlqy3_shared::tr!(fmt "{label}最多{max_party}人组队进入"));
    }
    let owner = match &party {
        Some(party) => InstanceOwner::Party(crate::party::XlqyPartyExt::id_string(party)),
        None => InstanceOwner::Player(player.name.clone()),
    };
    let (x, y) = near_passable(world, &decl.base_map, decl.entry.x, decl.entry.y);

    if let Some(existing) = instance_for_owner(world, trial.id(), &owner) {
        let open = world.dungeons.instances[&existing]
            .trial
            .as_ref()
            .is_some_and(|run| run.phase == TrialPhase::Fighting);
        if open {
            return Ok(TrialEntry {
                key: existing.clone(),
                transfer: DungeonTransfer {
                    map: existing,
                    x,
                    y,
                    revive: false,
                    notice: xlqy3_shared::tr!(fmt "进入{label}"),
                },
                participants: vec![player.name.clone()],
                opened: false,
            });
        }
        remove_instance(world, &existing);
    }
    if party
        .as_ref()
        .is_some_and(|party| party.leader() != &player.name)
    {
        let now_ms = world.simulation_clock.unix_time_ms();
        if let Some(text) = world.parties.leader_away_text(&player.name, now_ms) {
            return Err(text);
        }
        return Err(xlqy3_shared::tr!(fmt "只有队长可以开启{label}，队长开启后队员可以进入"));
    }
    // Opening a run needs a reward run left; joining a party's open run
    // does not (the clear then simply grants nothing). 灵兽谷 stays open: a
    // new floor still counts and pays its first clear.
    if decl.floors.is_none() && player.trials.runs_on(trial, today) >= runs {
        return Err(xlqy3_shared::tr!(fmt "今日{label}奖励次数已用完（每天{runs}次）"));
    }
    crate::v3_rules::can_pay_dungeon(player, trial.id())?;
    let participants: Vec<String> = match &party {
        Some(party) => party
            .members()
            .iter()
            .map(|member| member.id.clone())
            .filter(|name| {
                name == &player.name
                    || world.online.get(name).is_some_and(|member| {
                        member.map == player.map
                            && !member.dead
                            && !is_instance_key(&member.map)
                            && gate_refusal(member, &decl, difficulty).is_none()
                    })
            })
            .collect(),
        None => vec![player.name.clone()],
    };
    let party_size = u8::try_from(participants.len()).unwrap_or(u8::MAX);
    let floor = decl
        .floors
        .as_ref()
        .map_or(0, |floors| floor_choices(player, floors, today)[difficulty]);
    let key = create_instance(world, &decl.base_map, trial.id(), owner).map_err(|error| {
        tracing::error!(%error, "could not create trial instance");
        xlqy3_shared::tr!(fmt "{label}暂时无法进入")
    })?;
    let mut run = TrialRun {
        trial,
        difficulty: u8::try_from(difficulty).unwrap_or(0),
        floor,
        party_size,
        started_at: now,
        deadline: now + time_limit,
        stage: 0,
        alive: Vec::new(),
        phase: TrialPhase::Fighting,
    };
    match spawn_stage(world, &key, &decl, &run, boss_bonus) {
        Ok(alive) => run.alive = alive,
        Err(error) => {
            tracing::error!(%error, "could not spawn trial stage");
            remove_instance(world, &key);
            return Err(xlqy3_shared::tr!(fmt "{label}暂时无法进入"));
        }
    }
    if let Some(record) = world.dungeons.instances.get_mut(&key) {
        record.trial = Some(run);
    }
    let difficulty_name = level_name(&decl, difficulty, floor);
    Ok(TrialEntry {
        key: key.clone(),
        transfer: DungeonTransfer {
            map: key,
            x,
            y,
            revive: false,
            notice: match decl.checkpoints.first() {
                Some(first) if trial == Trial::WindTerrace => xlqy3_shared::tr!(
                    "进入{label}（{difficulty_name}），限时{}分钟。依次击败{}个检查点的守卫，第1个在{}方",
                    time_limit.as_secs() / 60,
                    decl.checkpoints.len(),
                    compass_word(decl.entry, first.spot)
                ),
                _ => xlqy3_shared::tr!(
                    "进入{label}（{difficulty_name}），限时{}分钟",
                    time_limit.as_secs() / 60
                ),
            },
        },
        participants,
        opened: true,
    })
}

/// 「第N层」 in 灵兽谷, the difficulty's name in 御风台.
pub(crate) fn level_name(decl: &TrialDecl, difficulty: usize, floor: u16) -> String {
    if decl.floors.is_some() {
        return xlqy3_shared::tr!("第{}层", floor);
    }
    decl.difficulties
        .get(difficulty)
        .map_or_else(String::new, |difficulty| difficulty.name.clone())
}

/// Spawn the monsters of `run.stage`. Returns their ids.
fn spawn_stage(
    world: &mut World,
    key: &str,
    decl: &TrialDecl,
    run: &TrialRun,
    boss_bonus_per_member: u32,
) -> anyhow::Result<Vec<String>> {
    use anyhow::Context;
    let scale = match &decl.floors {
        Some(floors) => floors.scale_pct(run.floor),
        None => decl
            .difficulties
            .get(usize::from(run.difficulty))
            .map_or(100, |difficulty| difficulty.scale_pct),
    };
    let (spot, radius, monsters, boss) = match decl.kind() {
        Trial::BeastValley if run.stage < decl.waves.len() => {
            let wave = &decl.waves[run.stage];
            (wave.spot, wave.radius, wave.monsters.clone(), false)
        }
        Trial::BeastValley => {
            let boss = decl.boss.as_ref().context("灵兽谷 has no 兽王")?;
            (
                boss.spot,
                0,
                vec![super::declaration::MonsterDecl {
                    monster: boss.monster.clone(),
                    count: 1,
                }],
                true,
            )
        }
        Trial::WindTerrace => {
            let checkpoint = decl
                .checkpoints
                .get(run.stage)
                .context("unknown 御风台 checkpoint")?;
            (
                checkpoint.spot,
                checkpoint.radius,
                checkpoint.monsters.clone(),
                false,
            )
        }
    };
    let life_bonus = if boss {
        boss_bonus_per_member.saturating_mul(u32::from(run.party_size.saturating_sub(1)))
    } else {
        0
    };
    let mut templates = Vec::new();
    for monster in &monsters {
        let base = world
            .data
            .npc_templates
            .get(&crate::world::template_id_for_name(&monster.monster))
            .context("trial monster template disappeared")?;
        let template = scaled_template(base, scale, life_bonus);
        for _ in 0..monster.count {
            templates.push(template.clone());
        }
    }
    let (center_x, center_y) = near_passable(world, key, spot.x, spot.y);
    let count = templates.len().max(1) as f64;
    let mut npcs = Vec::with_capacity(templates.len());
    for (index, template) in templates.into_iter().enumerate() {
        let (x, y) = if radius == 0 || count <= 1.0 {
            (center_x, center_y)
        } else {
            let angle = std::f64::consts::TAU * index as f64 / count;
            let x = (i32::from(center_x) + (f64::from(radius) * angle.cos() / 2.0) as i32)
                .clamp(0, i32::from(u16::MAX)) as u16;
            let y = (i32::from(center_y) + (f64::from(radius) * angle.sin() / 4.0) as i32)
                .clamp(0, i32::from(u16::MAX)) as u16;
            near_passable(world, key, x, y)
        };
        let spawn = format!("dungeon/{key}/stage-{}/{index}", run.stage);
        npcs.push(spawn_npc(template, &spawn, x, y, None));
    }
    let map = world
        .maps
        .get_mut(key)
        .context("trial instance map disappeared")?;
    let mut ids = Vec::with_capacity(npcs.len());
    for npc in npcs {
        ids.push(npc.id.clone());
        let event = S2cMsg::NpcSpawned {
            npc: crate::world::npc_view(&npc),
        };
        map.push_npc(npc);
        map.broadcast(event);
    }
    Ok(ids)
}

fn system(text: String) -> S2cMsg {
    S2cMsg::Chat {
        channel: 5,
        from: String::new(),
        to: String::new(),
        text,
    }
}

fn stage_alive(world: &World, key: &str, run: &TrialRun) -> bool {
    world.maps.get(key).is_some_and(|map| {
        run.alive
            .iter()
            .any(|id| map.find_npc(id).is_some_and(NpcInstance::is_alive))
    })
}

/// One-second pass over every trial instance (after `dungeon::tick`, in
/// the same world job): stage progress, finish and grading, timeouts and
/// the closing grace period.
pub(crate) fn tick(world: &mut World, now: Instant) {
    let Some(catalogue) = world.dungeons.trials.clone() else {
        return;
    };
    let mut keys: Vec<String> = world
        .dungeons
        .instances
        .iter()
        .filter(|(_, record)| record.trial.is_some())
        .map(|(key, _)| key.clone())
        .collect();
    keys.sort();
    for key in keys {
        tick_instance(world, &catalogue, &key, now);
    }
}

fn exit_all(world: &mut World, key: &str, notice: &str) {
    let Some(record) = world.dungeons.instances.get(key).cloned() else {
        return;
    };
    let mut sent = Vec::new();
    for player in players_inside(world, key) {
        if record.exiting.contains(&player.name) {
            continue;
        }
        sent.push((player.name.clone(), player.dead));
    }
    for (name, dead) in &sent {
        let transfer = dungeon::exit_transfer(world, *dead, notice);
        dispatch(world, name, DungeonSessionEvent::Transfer(transfer));
    }
    if let Some(record) = world.dungeons.instances.get_mut(key) {
        record.closing = true;
        record
            .exiting
            .extend(sent.into_iter().map(|(name, _)| name));
    }
}

fn tick_instance(world: &mut World, catalogue: &TrialCatalogue, key: &str, now: Instant) {
    let Some(record) = world.dungeons.instances.get(key).cloned() else {
        return;
    };
    let Some(run) = record.trial.clone() else {
        return;
    };
    let Some(decl) = catalogue.trial(run.trial) else {
        return;
    };
    let label = run.trial.label();
    match run.phase {
        TrialPhase::Failed => {}
        TrialPhase::Finished => {
            if now >= run.deadline && !record.closing {
                exit_all(
                    world,
                    key,
                    &xlqy3_shared::tr!(fmt "{label}已结束，返回杭州城"),
                );
            }
        }
        TrialPhase::Fighting => {
            if now >= run.deadline {
                if let Some(run) = trial_mut(world, key) {
                    run.phase = TrialPhase::Failed;
                }
                exit_all(
                    world,
                    key,
                    &xlqy3_shared::tr!(fmt "{label}挑战超时，被送回杭州城"),
                );
                return;
            }
            if stage_alive(world, key, &run) {
                return;
            }
            let next = run.stage + 1;
            if next < decl.stage_count() {
                advance_stage(world, catalogue, decl, key, &run, next);
            } else {
                finish(world, catalogue, decl, key, &record.owner, &run, now);
            }
        }
    }
}

/// Map direction from `from` to `to` (screen up is 北), for the next
/// checkpoint's message.
pub(crate) fn compass_word(from: dungeon::Point, to: dungeon::Point) -> &'static str {
    let dx = i64::from(to.x) - i64::from(from.x);
    // Source cells are 64×32: a world y step is twice as far on the ground.
    let dy = (i64::from(to.y) - i64::from(from.y)) * 2;
    let angle = (dy as f64).atan2(dx as f64).to_degrees();
    // 0° east, 90° south (y grows down), in octants.
    let octant = ((angle + 22.5).rem_euclid(360.0) / 45.0) as usize % 8;
    [
        xlqy3_shared::tr!("东"),
        xlqy3_shared::tr!("东南"),
        xlqy3_shared::tr!("南"),
        xlqy3_shared::tr!("西南"),
        xlqy3_shared::tr!("西"),
        xlqy3_shared::tr!("西北"),
        xlqy3_shared::tr!("北"),
        xlqy3_shared::tr!("东北"),
    ][octant]
}

fn trial_mut<'a>(world: &'a mut World, key: &str) -> Option<&'a mut TrialRun> {
    world
        .dungeons
        .instances
        .get_mut(key)
        .and_then(|record| record.trial.as_mut())
}

fn advance_stage(
    world: &mut World,
    catalogue: &TrialCatalogue,
    decl: &TrialDecl,
    key: &str,
    run: &TrialRun,
    next: usize,
) {
    let mut staged = run.clone();
    staged.stage = next;
    let alive = match spawn_stage(
        world,
        key,
        decl,
        &staged,
        catalogue.boss_hp_bonus_pct_per_extra_member,
    ) {
        Ok(alive) => alive,
        Err(error) => {
            tracing::error!(%error, instance = %key, "could not spawn the next trial stage");
            Vec::new()
        }
    };
    if let Some(run) = trial_mut(world, key) {
        run.stage = next;
        run.alive = alive;
    }
    let text = match run.trial {
        Trial::BeastValley if next == decl.waves.len() => {
            xlqy3_shared::tr!("兽王出现了！").to_owned()
        }
        Trial::BeastValley => xlqy3_shared::tr!("第{}波灵兽来袭", next + 1),
        Trial::WindTerrace => {
            let compass = decl
                .checkpoints
                .get(run.stage)
                .zip(decl.checkpoints.get(next))
                .map_or("", |(from, to)| compass_word(from.spot, to.spot));
            xlqy3_shared::tr!(
                "通过第{}个检查点（{}/{}），第{}个检查点的守卫出现在{}方",
                next,
                next,
                decl.checkpoints.len(),
                next + 1,
                compass
            )
        }
    };
    // 过关特效: fireworks and a banner for everyone inside.
    let title = match run.trial {
        Trial::BeastValley => xlqy3_shared::tr!("击退第{}波灵兽", next),
        Trial::WindTerrace => {
            xlqy3_shared::tr!(
                "通过第{}个检查点（{}/{}）",
                next,
                next,
                decl.checkpoints.len()
            )
        }
    };
    if let Some(map) = world.maps.get(key) {
        map.broadcast(stage_cleared(
            run.trial,
            next,
            decl.stage_count(),
            false,
            title,
        ));
        map.broadcast(system(text));
    }
}

/// `S2cStageCleared` for the clients' fireworks.
fn stage_cleared(
    trial: Trial,
    stage: usize,
    stages: usize,
    finished: bool,
    title: String,
) -> S2cMsg {
    S2cMsg::StageCleared {
        activity: match trial {
            Trial::BeastValley => xlqy3_shared::stage_clear::BEAST_VALLEY,
            Trial::WindTerrace => xlqy3_shared::stage_clear::WIND_TERRACE,
        },
        stage: u16::try_from(stage).unwrap_or(u16::MAX),
        stages: u16::try_from(stages).unwrap_or(u16::MAX),
        finished,
        title,
    }
}

fn finish(
    world: &mut World,
    catalogue: &TrialCatalogue,
    decl: &TrialDecl,
    key: &str,
    owner: &InstanceOwner,
    run: &TrialRun,
    now: Instant,
) {
    let elapsed = now.saturating_duration_since(run.started_at).as_secs();
    let secs = u32::try_from(elapsed).unwrap_or(u32::MAX);
    let grade = decl.floors.is_none().then(|| decl.grade_for(secs));
    if let Some(run) = trial_mut(world, key) {
        run.phase = TrialPhase::Finished;
        run.alive.clear();
        run.deadline = now + Duration::from_secs(u64::from(catalogue.finish_grace_secs));
    }
    let grace = catalogue.finish_grace_secs;
    let (title, line) = match grade {
        Some(grade) => (
            xlqy3_shared::tr!("{}通关！评分{}", run.trial.label(), grade.label()),
            xlqy3_shared::tr!(
                "{}通关！用时{secs}秒，评分{}。{grace}秒后返回杭州城",
                run.trial.label(),
                grade.label()
            ),
        ),
        None => (
            xlqy3_shared::tr!("灵兽谷第{}层通关！", run.floor),
            xlqy3_shared::tr!(
                "灵兽谷第{}层通关！用时{}秒。{}秒后返回杭州城",
                run.floor, secs, grace
            ),
        ),
    };
    if let Some(map) = world.maps.get(key) {
        map.broadcast(stage_cleared(
            run.trial,
            decl.stage_count(),
            decl.stage_count(),
            true,
            title,
        ));
        map.broadcast(system(line));
    }
    let members: Vec<String> = players_inside(world, key)
        .into_iter()
        .filter(|player| owner_allows(world, owner, &player.name))
        .map(|player| player.name.clone())
        .collect();
    let exiting = world
        .dungeons
        .instances
        .get(key)
        .map(|record| record.exiting.clone())
        .unwrap_or_default();
    for name in members.into_iter().filter(|name| !exiting.contains(name)) {
        dispatch(
            world,
            &name,
            DungeonSessionEvent::TrialCleared(TrialClear {
                key: key.to_owned(),
                trial: run.trial,
                difficulty: run.difficulty,
                floor: run.floor,
                grade,
                secs,
            }),
        );
    }
}

/// What a finished run pays one character.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ClearRewards {
    /// The daily reward run (`None` = used up today).
    pub(crate) daily: Option<Vec<RewardEntry>>,
    /// 灵兽谷: the floor's first clear.
    pub(crate) first_clear: Vec<RewardEntry>,
}

/// Record a finished run on `player` (floors and the daily run counter) and
/// return its rewards. The session grants and persists them.
pub(crate) fn settle_clear(
    decl: &TrialDecl,
    daily_runs: u8,
    player: &mut PlayerState,
    clear: &TrialClear,
    today: i32,
    luck: f64,
) -> ClearRewards {
    let paid = player.trials.runs_on(clear.trial, today) < daily_runs;
    let rewards = match &decl.floors {
        Some(floors) => {
            let todays = todays_floor(player, floors, today);
            let credit = player
                .trials
                .record_valley_clear(clear.floor, todays, today);
            ClearRewards {
                daily: paid.then(|| floors.rewards_of_a_run(credit.floor, luck)),
                first_clear: if credit.first {
                    floors.first_clear_rewards_on(credit.floor).to_vec()
                } else {
                    Vec::new()
                },
            }
        }
        None => ClearRewards {
            daily: paid.then(|| {
                decl.rewards_for(
                    usize::from(clear.difficulty),
                    clear.grade.unwrap_or(Grade::C),
                )
            }),
            first_clear: Vec::new(),
        },
    };
    if paid {
        player.trials.record_run(clear.trial, today);
    }
    rewards
}

/// Make every monster of the current stage dead (tests and GM tools).
#[cfg(test)]
pub(crate) fn kill_stage(world: &mut World, key: &str) {
    let ids = world.dungeons.instances[key]
        .trial
        .as_ref()
        .map(|run| run.alive.clone())
        .unwrap_or_default();
    let map = world.maps.get_mut(key).expect("instance map");
    for id in ids {
        if let Some(npc) = map.find_npc_mut(&id) {
            npc.hp = 0;
            npc.state = xlqy3_shared::models::EntityState::Dead;
        }
    }
}
