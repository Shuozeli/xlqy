use super::*;

// ── World tick loop ───────────────────────────────────────────────────────────

pub async fn tick_once(world: &SharedWorld) -> Option<i32> {
    let (reset_source_rewards, source_global_experience) =
        decision_tick_in(&mut *world.lease().await);

    if reset_source_rewards {
        world
            .lease()
            .await
            .source_death_scripts
            .clear_task_rewards();
    }
    source_global_experience
}

/// The 1 Hz decision pass on the world itself: what the source runs once
/// per second. Returns whether the daily task-reward clear is due and the minute script's
/// `AddExpToAll` value, if any.
pub(crate) fn decision_tick_in(w: &mut World) -> (bool, Option<i32>) {
    team_projection::pass_time_for_teams(w);
    w.expire_open_requests();
    w.save_changed_teams();
    w.count_down_to_the_restart();
    w.source_reward_timer_ticks = (w.source_reward_timer_ticks + 1) % 86_400;
    let run_source_minute_script = w.source_reward_timer_ticks % 60 == 0;
    let reset_source_rewards = w.source_reward_timer_ticks == 0;

    // `DelSpcHurt` runs before the next `ProcessActNpc` pass. Attacks queued
    // with source delay 1 therefore resolve on this boundary, before target
    // loss and the next attack decision.
    let mut retained_hits = Vec::new();
    let mut due_hits = Vec::new();
    for mut pending in std::mem::take(&mut w.pending_npc_hits) {
        pending.remaining_ticks = pending.remaining_ticks.saturating_sub(1);
        if pending.remaining_ticks == 0 {
            due_hits.push(pending.hit);
        } else {
            retained_hits.push(pending);
        }
    }
    w.pending_npc_hits = retained_hits;
    // Source `SpcOnTimer` runs `DelSpcHurt` once a second for each player.
    w.resolve_due_pvp_hurts(&mut rand::thread_rng());
    // The shared game data, not a deep copy of the skill catalogue: copying
    // it every second was most of an idle tick (the Android 单机版's phone
    // held the world ~100 ms a second).
    let data = Arc::clone(&w.data);
    let skills = &data.skills;
    let mut impact_rng = rand::thread_rng();
    for hit in &due_hits {
        if let Some(map) = w.maps.get(&hit.map_id) {
            npc_magic_presentation::broadcast_retired(map, skills, hit);
        }
    }
    for hit in due_hits {
        match hit.target_kind {
            NpcTargetKind::Player | NpcTargetKind::Pet => {
                let target = hit.target_player.clone();
                w.mailboxes.npc_hits.post(&target, hit);
            }
            NpcTargetKind::Summon => {
                if let Some(map) = w.maps.get_mut(&hit.map_id) {
                    map.apply_owned_entity_hit(&hit, skills, &mut impact_rng);
                }
            }
        }
    }

    w.forget_dead_combat_objects();
    let players: HashMap<String, NpcPlayerSnapshot> = w
        .online
        .values()
        .map(|player| {
            let stats = crate::effects::effective_player_stats(player, &w.data.skills);
            (
                player.name.clone(),
                NpcPlayerSnapshot {
                    name: player.name.clone(),
                    map: player.map.clone(),
                    x: player.x,
                    y: player.y,
                    direction: player.move_direction,
                    basic_attack_target: source_combat_object(player, w.maps.get(&player.map)).into(),
                    life: player.life,
                    life_max: stats.life_max,
                    dead: player.dead,
                    hidden: player.effects.timers[crate::effects::TIMER_HIDE] > 0
                        || crate::source_flags::active(player, crate::source_flags::HIDE),
                },
            )
        })
        .collect();
    let due_players = w.advance_npc_detection_players();
    // Selected clients report their one-second aggro in connection order.
    let client_aggro_players: Vec<NpcPlayerSnapshot> = w
        .npc_detection_order
        .iter()
        .filter_map(|name| players.get(name).cloned())
        .collect();
    w.npc_map_ticks = (w.npc_map_ticks + 1) % 10;
    let process_map_npcs = w.npc_map_ticks == 0;
    w.npc_random_run_ticks =
        (w.npc_random_run_ticks + 1) % npc_wander::SOURCE_NPC_RANDOM_RUN_SECONDS;
    let random_run = w.npc_random_run && w.npc_random_run_ticks == 0;
    let find_players = w.npc_find_players;
    let mut new_hits = Vec::new();
    let mut summon_attacks = Vec::new();
    let mut reset_npc_ids = HashSet::new();
    let mut allowed_summon_pvp_pairs = HashSet::new();
    for owner in w.online.values() {
        let Some(map) = w.maps.get(&owner.map) else {
            continue;
        };
        for target in w
            .online
            .values()
            .filter(|target| target.map == owner.map && target.name != owner.name)
        {
            let same_party = w.players_share_party(&owner.name, &target.name);
            if crate::social::can_pk(target, owner, map.pk_mode, &w.data.pk_rules, same_party) {
                allowed_summon_pvp_pairs.insert((owner.name.clone(), target.name.clone()));
            }
        }
    }
    let mut maps = std::mem::take(&mut w.maps);
    let mut rng = rand::thread_rng();

    let occupied: HashSet<&str> = players.values().map(|player| player.map.as_str()).collect();
    let tide = elite_tide::current(w.simulation_clock.unix_time_ms());
    for (map_name, map) in maps.iter_mut() {
        map.motion_time_ms = w.simulation_clock.unix_time_ms();
        map.motion_clock = w.simulation_clock.now();
        let occupied = occupied.contains(map_name.as_str());
        // A settled map without players skips the per-second steps (they
        // would change nothing); the ten-second lifecycle pass still runs
        // and checks again, so whatever else changes its NPCs (a respawn, a
        // minute event) is picked up within ten seconds, unseen by anyone.
        if !occupied && map.quiet_without_players && !process_map_npcs {
            continue;
        }
        map.tick_realtime(1);

        // `ProcessActNpcAI` validates an existing target every timer pass.
        map.maintain_npc_targets(&players);
        if process_map_npcs {
            map.process_source_floor_lifecycle(10);
            map.hasten_dead_elites(&tide, map.motion_time_ms, 10);
            reset_npc_ids.extend(map.process_source_npc_lifecycle(
                10,
                &w.data.passability,
                &mut rng,
            ));
            map.process_idle_npcs();
        }
        if find_players {
            for player in due_players.iter().filter(|player| player.map == *map_name) {
                map.acquire_active_npcs_for_player(player);
            }
        }
        if random_run {
            for player in client_aggro_players
                .iter()
                .filter(|player| player.map == *map_name)
            {
                map.source_npc_random_run(player.x, player.y, &w.data.passability, &mut rng);
            }
        }
        map.acquire_npcs_by_client_aggro(&client_aggro_players);
        // The active-AI pass follows player scans in the source timer. This
        // matters at Y=200: acquisition succeeds, then the inclusive loss
        // boundary immediately stops it.
        map.maintain_npc_targets(&players);
        summon_attacks.extend(map.process_owned_summon_ai(
            &players,
            &allowed_summon_pvp_pairs,
            &w.data.passability,
            &mut rng,
        ));
        let started = map.process_active_npcs(&players, &w.data.passability, &mut rng);
        npc_magic_presentation::broadcast_released(map, &w.data.skills, &started);
        new_hits.extend(started);
        map.quiet_without_players = !occupied && map.settled_without_players();
    }
    w.maps = maps;
    let dungeon_now = w.simulation_clock.now();
    crate::dungeon::tick(w, dungeon_now);
    crate::pet_mount::trials::tick(w, dungeon_now);
    crate::v3_service::tick_timed_realms(w);
    w.settle_run_fees();
    crate::holiday_gifts::tick(w);
    for attack in summon_attacks {
        match attack.target_kind {
            EntityKind::Player => {
                if let Some(hit) = crate::combat::prepare_owned_summon_pvp_hit(&w, &attack) {
                    w.mailboxes
                        .combat
                        .post(&attack.target_player, CombatSessionEvent::PlayerHit(hit));
                }
            }
            EntityKind::Summon => {
                crate::combat::apply_owned_summon_target_hit(w, &attack);
            }
            EntityKind::Enemy => {
                let owner = attack.owner_name.clone();
                w.mailboxes
                    .combat
                    .post(&owner, CombatSessionEvent::OwnedSummonAttack(attack));
            }
            _ => {}
        }
    }
    w.pending_npc_hits
        .retain(|pending| !reset_npc_ids.contains(&pending.hit.npc_id));
    w.pending_npc_hits
        .extend(new_hits.into_iter().map(|hit| PendingNpcHit {
            remaining_ticks: 1,
            hit,
        }));
    // Belt-and-suspenders: ensure any map currently occupied by an online
    // player is populated, then evict public maps that have been empty past
    // the idle threshold.
    let occupied_maps: Vec<String> = w.online.values().map(|player| player.map.clone()).collect();
    for map_id in occupied_maps {
        w.ensure_map_populated(&map_id);
    }
    w.evict_idle_public_maps(Instant::now());
    if run_source_minute_script {
        let source_local_datetime =
            crate::inventory::source_local_datetime_at(w.simulation_clock.unix_time_ms());
        // Selected minute-script `Main` order (ChuXie, QiXingDong, the
        // town procedures, GongCheng, MiGong, SLHJ/HuaYu2/NewShen, the
        // knowledge contest, WuDuChongWang/WuYi, 全服经验; PvP BiWu/Geren
        // are not ported), each gated by the event calendar and the GM
        // start/stop overrides (`operations`).
        let source_global_experience = w.run_source_minute_events(source_local_datetime);
        (reset_source_rewards, source_global_experience)
    } else {
        (reset_source_rewards, None)
    }
}

pub(super) fn source_time_between(
    time: chrono::NaiveTime,
    start_hour: u32,
    start_minute: u32,
    end_hour: u32,
    end_minute: u32,
) -> bool {
    let start = chrono::NaiveTime::from_hms_opt(start_hour, start_minute, 0)
        .expect("valid selected source start time");
    let end = chrono::NaiveTime::from_hms_opt(end_hour, end_minute, 0)
        .expect("valid selected source end time");
    (start..=end).contains(&time)
}

/// The selected minute script's single deployed `AddExpToAll(100)` branch.
/// `CheckTime` includes both endpoints; the caller enforces the 60-second
/// process-uptime cadence.
pub(crate) fn source_global_experience_at(time: chrono::NaiveTime) -> Option<i32> {
    let start = chrono::NaiveTime::from_hms_opt(20, 0, 0).expect("valid source time");
    let end = chrono::NaiveTime::from_hms_opt(22, 0, 0).expect("valid source time");
    (start..=end).contains(&time).then_some(100)
}

#[cfg(test)]
pub(crate) async fn tick_npc_movement(world: &SharedWorld) {
    tick_npc_movement_in(&mut *world.lease().await);
}

/// One frame of NPC route movement on the world itself.
pub(crate) fn tick_npc_movement_in(w: &mut World) {
    let now_ms = w.simulation_clock.unix_time_ms();
    let now = w.simulation_clock.now();
    let mut owners_by_map: HashMap<&str, HashSet<String>> = HashMap::new();
    let mut followed_by_map: HashMap<&str, HashMap<&str, owned_follow::FollowOwner>> =
        HashMap::new();
    for player in w.online.values() {
        let map = player.map.as_str();
        owners_by_map
            .entry(map)
            .or_default()
            .insert(player.name.clone());
        followed_by_map.entry(map).or_default().insert(
            &player.name,
            owned_follow::FollowOwner {
                x: player.x,
                y: player.y,
                direction: player.move_direction,
                dest: player.move_run_dest.filter(|_| player.move_running),
                speed: crate::movement::authoritative_speed(player),
            },
        );
    }
    let no_owners = HashSet::new();
    let mut maps = std::mem::take(&mut w.maps);
    for (name, map) in &mut maps {
        map.advance_npc_routes(
            now,
            now_ms,
            &w.data.passability,
            owners_by_map.get(name.as_str()).unwrap_or(&no_owners),
        );
        // Only maps with players: elsewhere no companion has an owner.
        if let Some(owners) = followed_by_map.get(name.as_str()) {
            map.follow_owners(owners, &w.data.passability);
        }
    }
    let mut strikes = Vec::new();
    for owner in w.online.values() {
        if let Some(map) = maps.get_mut(&owner.map) {
            map.drive_companions(owner, &w.data.passability, &mut strikes);
        }
    }
    w.maps = maps;
    for strike in strikes {
        let owner = strike.owner_name.clone();
        w.mailboxes
            .combat
            .post(&owner, CombatSessionEvent::OwnedSummonAttack(strike));
    }
}

/// The source server's 25 Hz world frame. Like its frame loop, which never
/// replayed lost frames, the system clock catches up at most two frames
/// after a stall and drops the rest (stage 3a, §4.10 of
/// docs/design/engine-framework.md); a longer catch-up ran up to 25 passes
/// back to back and stretched the stall it was recovering from.
pub(crate) const SOURCE_WORLD_PACING: engine_clock::pacing::Pacing =
    engine_clock::pacing::Pacing::new(
        std::time::Duration::from_millis(40),
        std::time::Duration::from_millis(80),
    );

/// Storage work the world tick hands to its helper task: the tick runs on
/// the world owner and never waits for storage (stage 3a-5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TickStorage {
    /// Reload rankings, level ranks, and #1 crown titles (every 15 minutes).
    RefreshRanks,
    /// Commit the minute script's `AddExpToAll` value to every player.
    GlobalExperience(i32),
}

/// Aborts a task when dropped, so the world tick's tasks end with it.
struct AbortOnDrop(tokio::task::AbortHandle);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// The source server's frame loop, run by the world owner (stage 3a-5):
/// NPC movement every 40 ms frame and the 1 Hz decision pass once a second
/// ([`world_frame`]); the storage work they ask for runs on a helper task.
/// Runs until aborted (at shutdown, after every session has saved), which
/// also stops the owner's task and the helper; leases keep working.
/// A pass the world tick runs through its storage helper; resolves to how
/// many characters took part.
pub type TickPass = std::pin::Pin<Box<dyn std::future::Future<Output = Result<usize>> + Send>>;

/// What the world tick asks of the rest of the game, given by whoever starts
/// it (`crate::session::tick_hooks`), so the world names no session code.
#[derive(Clone, Copy)]
pub struct TickHooks {
    /// The minute script's `AddExpToAll(value)` for every owned character.
    pub global_experience: fn(SharedWorld, i32) -> TickPass,
}

const TICK_STORAGE_CHANNEL_CAPACITY: usize = 64;

pub async fn tick_loop(world: SharedWorld, storage_url: String, hooks: TickHooks) {
    let (clock, debug_simulation) = {
        let mut world = world.lease().await;
        if std::mem::replace(&mut world.ticking, true) {
            tracing::error!("the world tick already runs; it did not start again");
            return;
        }
        world.tick_coalesces_map_events = !world.debug_simulation;
        (world.simulation_clock.clone(), world.debug_simulation)
    };
    // Refresh rankings, level ranks, and #1 crowns at start-up and every 900 s (15 min).
    crate::ranking::refresh_rankings(&world, &storage_url).await;
    let (storage, requests) = tokio::sync::mpsc::channel(TICK_STORAGE_CHANNEL_CAPACITY);
    let mut helper = tokio::spawn(tick_storage(world.clone(), storage_url, hooks, requests));
    let _helper = AbortOnDrop(helper.abort_handle());
    let _stats = AbortOnDrop(tokio::spawn(log_work_stats(world.clone())).abort_handle());
    let mut answers = tokio::spawn(worker_steps::answer_loop(world.clone()));
    let _answers = AbortOnDrop(answers.abort_handle());
    // Without its helpers the world does not go on either.
    tokio::select! {
        () = frames(&world, clock.as_ref(), debug_simulation, storage) => {}
        _ = &mut helper => tracing::error!("the world tick's storage helper has ended"),
        _ = &mut answers => tracing::error!("nobody takes the workers' answers any more"),
    }
}

/// The frames of the world tick, for good.
async fn frames(
    world: &SharedWorld,
    clock: &dyn engine_clock::SimulationClock,
    debug_simulation: bool,
    storage: tokio::sync::mpsc::Sender<TickStorage>,
) {
    let mut frame = world_frame(storage);
    let mut due = clock.now();
    loop {
        clock.sleep_until(due).await;
        {
            let mut world = world.lease().await;
            let now = clock.now();
            // The controlled debug clock replays every frame of an advance;
            // the system clock drops a backlog (engine_clock::pacing).
            let (next, dropped) = SOURCE_WORLD_PACING.next_deadline(due, now, !debug_simulation);
            if dropped > 0 {
                tracing::warn!(dropped, "the world tick fell behind; dropped frames");
            }
            world
                .work_stats
                .add_frame(now.saturating_duration_since(due));
            frame(&mut world, Frame { due, next });
            due = next;
        }
        if debug_simulation {
            worker_steps::wait_for_answers(&world).await;
        }
        // Players take their turn even while frames are being caught up.
        tokio::task::yield_now().await;
    }
}

/// When a frame of the world tick and the one after it are due.
#[derive(Debug, Clone, Copy)]
struct Frame {
    due: Instant,
    next: Instant,
}

/// How often the game thread's numbers are logged.
const WORK_STATS_PERIOD: std::time::Duration = std::time::Duration::from_secs(60);

/// Log once a period how much the game thread did, its longest piece of
/// work (which everyone else waits for) and its latest frame.
async fn log_work_stats(world: SharedWorld) {
    let mut every = tokio::time::interval(WORK_STATS_PERIOD);
    every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    every.tick().await;
    world.lease().await.work_stats.take();
    loop {
        every.tick().await;
        let mut world = world.lease().await;
        let stats = world.work_stats.take();
        let turn = LongestTurn::take();
        tracing::info!(
            works = stats.works,
            frames = stats.frames,
            longest_work_us = stats.longest_work.as_micros() as u64,
            latest_frame_us = stats.latest_frame.as_micros() as u64,
            longest_turn_us = turn.took.as_micros() as u64,
            longest_turn = turn.what,
            maps = world.maps.len(),
            online = world.online.len(),
            npcs = world.maps.values().map(|m| m.npcs.len()).sum::<usize>(),
            floor_items = world
                .maps
                .values()
                .map(|m| m.floor_items.len())
                .sum::<usize>(),
            instances = world.dungeons.instances.len(),
            worker_jobs = world.workers.open_count(),
            npc_routes = world
                .maps
                .values()
                .map(|m| m.npc_routes.len())
                .sum::<usize>(),
            "game thread stats for the last period"
        );
    }
}

/// One frame of the world tick: NPC movement, then the decision pass when
/// a second has passed since the last one.
fn world_frame(
    storage: tokio::sync::mpsc::Sender<TickStorage>,
) -> impl FnMut(&mut World, Frame) + Send {
    // The 1 Hz decision pass is due by clock time, so frames dropped after
    // a stall do not delay it: on schedule it still falls on every 25th
    // frame, and a replayed debug advance runs it exactly as often.
    let mut next_decision: Option<Instant> = None;
    let mut rank_refresh_passes = 0_u32;
    move |world, frame| {
        world.end_turn();
        world.use_worker_answers();
        tick_npc_movement_in(world);
        world.ask_npc_routes();
        world.deliver_map_events_now();
        let decision_due = next_decision.is_none_or(|due| frame.due >= due);
        if decision_due {
            next_decision = Some(frame.due + std::time::Duration::from_secs(1));
            rank_refresh_passes = (rank_refresh_passes + 1) % 900;
            if rank_refresh_passes == 0 {
                request_tick_storage(world, &storage, TickStorage::RefreshRanks);
            }
            world.give_up_late_workers();
            let (reset_source_rewards, global_experience) = decision_tick_in(world);
            world.ask_npc_routes();
            for announcement in world.tick_v3_world() {
                let msg = xlqy3_shared::chat_channel::announcement(announcement);
                for map in world.maps.values() {
                    map.broadcast(msg.clone());
                }
            }
            if reset_source_rewards {
                world.source_death_scripts.clear_task_rewards();
            }
            if let Some(value) = global_experience {
                request_tick_storage(world, &storage, TickStorage::GlobalExperience(value));
            }
        }
        if world.debug_simulation {
            // Acknowledged once movement, the ordinary 1 Hz AI pass, and any
            // resulting transaction are done. Direct debug tick_once calls
            // cannot advance this marker or manufacture natural timer evidence.
            world
                .debug_world_tick_phase
                .frame_ran(frame.next, next_decision, decision_due);
        }
    }
}

/// Hand `request` to the tick's storage helper; in debug simulation the
/// frames are acknowledged once it is done.
fn request_tick_storage(
    world: &mut World,
    storage: &tokio::sync::mpsc::Sender<TickStorage>,
    request: TickStorage,
) {
    match storage.try_send(request) {
        Ok(()) => {
            if world.debug_simulation {
                world.debug_world_tick_phase.work_started();
            }
        }
        Err(tokio::sync::mpsc::error::TrySendError::Full(_)) => {
            tracing::warn!("the world tick's storage queue is full; dropping request");
        }
        Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => {}
    }
}

/// The world tick's storage work, in the order the frames asked for it.
async fn tick_storage(
    world: SharedWorld,
    storage_url: String,
    hooks: TickHooks,
    mut requests: tokio::sync::mpsc::Receiver<TickStorage>,
) {
    while let Some(request) = requests.recv().await {
        match request {
            TickStorage::RefreshRanks => {
                crate::ranking::refresh_rankings(&world, &storage_url).await;
            }
            TickStorage::GlobalExperience(value) => {
                match (hooks.global_experience)(world.clone(), value).await {
                    Ok(recipients) => {
                        tracing::info!(
                            value,
                            recipients,
                            "Committed source AddExpToAll minute-script pass"
                        );
                    }
                    Err(error) => {
                        tracing::warn!(
                            value,
                            %error,
                            "Source AddExpToAll minute-script pass rolled back"
                        );
                    }
                }
            }
        }
        let mut world = world.lease().await;
        if world.debug_simulation {
            world.debug_world_tick_phase.work_finished();
        }
    }
}
