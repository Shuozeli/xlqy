//! Act: admit real sessions and dispatch the production callbacks under a
//! controlled clock, recording a readable trace of what the assistant did.
#![cfg(test)]

use super::{
    schema::{Expectation, IntentKind, NoAttack, Scenario},
    setup, IntentRecorder,
};
use crate::{
    assistant::Intent,
    session::{loop_hooks::SessionLoopHooks, SessionChannelEvent, SessionChannels},
    world::{SessionVisibility, SharedWorld},
};
use anyhow::{bail, ensure, Context, Result};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};
use xlqy3_shared::models::{
    ActionKind, ActionResultKind, AssistantControlResultKind, AssistantRuntimePhase,
    AssistantRuntimeStopReason, C2sMsg, EntityKind, PlayerState, S2cMsg, SkillCommandKind,
    ASSISTANT_CONFIG_SCHEMA_VERSION,
};

#[derive(Debug, Clone)]
pub(super) struct Target {
    pub label: String,
    pub name: String,
}

#[derive(Debug, Clone)]
pub(super) enum TraceEvent {
    Control {
        kind: AssistantControlResultKind,
        reason: String,
    },
    Intent {
        kind: IntentKind,
        target: Option<Target>,
        detail: String,
    },
    ItemDelta {
        item: String,
        delta: i64,
    },
    NpcDied {
        npc: Target,
    },
    NpcRevived {
        npc: Target,
    },
    NpcMoved {
        npc: Target,
        x: u16,
        y: u16,
        distance: u64,
    },
    ResourceFinished {
        npc: Target,
        hit: bool,
        item: String,
    },
    ActionRejected {
        kind: ActionKind,
        target: String,
        reason: String,
    },
    Phase {
        phase: AssistantRuntimePhase,
    },
    Stopped {
        reason: AssistantRuntimeStopReason,
    },
    Chat {
        text: String,
    },
    Pools {
        life: i32,
        life_max: i32,
        mana: i32,
        mana_max: i32,
    },
    Position {
        x: u16,
        y: u16,
    },
}

#[derive(Debug, Clone)]
pub(super) struct TraceEntry {
    pub at_ms: u64,
    pub event: TraceEvent,
}

pub(super) struct Outcome {
    pub trace: Vec<TraceEntry>,
    pub final_phase: AssistantRuntimePhase,
    pub final_items: HashMap<String, u32>,
    /// `final - start` life and mana of the observed character.
    pub life_gain: i32,
    pub mana_gain: i32,
    /// Skill ids behind the saved, switched-on attack rows.
    pub saved_attacks: Vec<String>,
}

/// One authenticated connection, mirroring the `ws::game_loop` locals.
pub(in crate::session) struct Session {
    account: String,
    pub(in crate::session) player: PlayerState,
    revision: i64,
    visibility: SessionVisibility,
    map_rx: Option<crate::world::MapSubscription>,
    channels: SessionChannels,
    hooks: SessionLoopHooks,
    assistant_deadline: Instant,
    effect_deadline: Instant,
}

fn decode(bytes: &crate::session::Out) -> Vec<S2cMsg> {
    crate::session::outgoing::game_messages(bytes)
}

fn try_channel(channels: &mut SessionChannels) -> Option<SessionChannelEvent> {
    use SessionChannelEvent as E;
    if let Ok(event) = channels.npc_hit_rx.try_recv() {
        return Some(E::NpcHit(event));
    }
    if let Ok(event) = channels.combat_reward_rx.try_recv() {
        return Some(E::CombatReward(event));
    }
    if let Ok(event) = channels.gold_update_rx.try_recv() {
        return Some(E::GoldUpdate(event));
    }
    if let Ok(event) = channels.remote_recall_rx.try_recv() {
        return Some(E::RemoteRecall(event));
    }
    if let Ok(event) = channels.friend_list_rx.try_recv() {
        return Some(E::FriendList(event));
    }
    if let Ok(event) = channels.session_message_rx.try_recv() {
        return Some(E::SessionMessage(event));
    }
    if let Ok(event) = channels.map_event_rx.try_recv() {
        return Some(channels.map_event_batch(event));
    }
    None
}

impl Session {
    pub(in crate::session) async fn admit(
        world: &SharedWorld,
        storage_url: &str,
        account: String,
        player: PlayerState,
    ) -> Result<Self> {
        crate::db::save_player(storage_url, &account, &player)?;
        let clock = crate::session::world_job::on_world(world, |job_world| {
            job_world.simulation_clock.clone()
        })
        .await;
        let ownership = crate::session::admit_character_session(
            world,
            storage_url,
            &account,
            player,
            0,
            clock.now(),
            xlqy3_shared::models::ClientKind::Desktop,
        )
        .await?;
        let friend_list_rx = crate::session::take_friend_list_receiver(
            world,
            &account,
            &ownership.player,
            &ownership.session_token,
        )
        .await?;
        let mut player = ownership.player;
        let map_event_rx = world
            .lease()
            .await
            .mailboxes
            .map_events
            .take_receiver(&player.name)
            .expect("map event receiver");
        let channels = SessionChannels {
            npc_hit_rx: ownership.npc_hit_rx,
            combat_reward_rx: ownership.combat_reward_rx,
            gold_update_rx: ownership.gold_update_rx,
            remote_recall_rx: ownership.remote_recall_rx,
            friend_list_rx,
            session_message_rx: ownership.session_message_rx,
            later_rx: tokio::sync::mpsc::channel(crate::world::mailboxes::LANE_CAPACITY).1,
            map_event_rx,
        };
        let effect_deadline =
            crate::session::next_effect_tick_deadline(world, clock.as_ref()).await;
        let hooks = {
            let data = crate::session::world_job::on_world(world, |job_world| {
                std::sync::Arc::clone(&job_world.data)
            })
            .await;
            SessionLoopHooks::new(&mut player, &data, storage_url).await?
        };
        let visibility = SessionVisibility::new(&player.name, &player.map, player.x, player.y, &[]);
        Ok(Self {
            account,
            player,
            revision: ownership.revision,
            visibility,
            map_rx: None,
            channels,
            hooks,
            assistant_deadline: clock.now() + Duration::from_millis(100),
            effect_deadline,
        })
    }

    /// The `EnterMap` projection and map subscription `ws::game_loop` builds.
    pub(in crate::session) async fn enter_map(&mut self, world: &SharedWorld) {
        let mut w = world.lease().await;
        let player = &self.player;
        w.ensure_map_populated(&player.map);
        let map = w.maps.get(&player.map).expect("scenario map is loaded");
        let npcs = w.visible_entities_at(&player.map, player.x, player.y, &player.name);
        let items = map.floor_item_views_in(&crate::world::ClientView::player_centred(
            player.x, player.y,
        ));
        self.map_rx = Some(map.subscribe());
        self.visibility = SessionVisibility::new_with_items(
            &player.name,
            &player.map,
            crate::world::ClientView::player_centred(player.x, player.y),
            &npcs,
            &items,
        );
    }

    pub(in crate::session) async fn send(
        &mut self,
        world: &SharedWorld,
        storage: &str,
        msg: C2sMsg,
    ) -> Result<Vec<S2cMsg>> {
        let mut bytes = crate::session::Out::new();
        crate::session::handle_authenticated_msg(
            msg,
            &self.account,
            &mut self.revision,
            &mut self.player,
            world,
            storage,
            &mut bytes,
            &mut self.map_rx,
            &mut self.visibility,
        )
        .await?;
        Ok(decode(&bytes))
    }

    /// Wait out the `Sleep` of a script that stands still, as `ws::game_loop`
    /// does, by the clock on the wall: how long it was, and what came then.
    pub(in crate::session) async fn wait_for_script(
        &mut self,
        world: &SharedWorld,
        storage: &str,
    ) -> Result<Option<(Duration, Vec<S2cMsg>)>> {
        let name = &self.player.name;
        let Some(until) = crate::session::next_source_sleep_deadline(world, name).await else {
            return Ok(None);
        };
        let pause = until.saturating_duration_since(Instant::now());
        tokio::time::sleep(pause).await;
        let mut bytes = crate::session::Out::new();
        crate::session::handle_source_sleep_timer(
            &self.account,
            &mut self.revision,
            &mut self.player,
            world,
            storage,
            &mut bytes,
            &mut self.map_rx,
            &mut self.visibility,
        )
        .await?;
        Ok(Some((pause, decode(&bytes))))
    }

    /// Run every event due at `now`, one per loop iteration, in the biased
    /// `tokio::select!` order of `ws::game_loop`.
    pub(in crate::session) async fn pump(
        &mut self,
        world: &SharedWorld,
        storage: &str,
        now: Instant,
    ) -> Result<Vec<S2cMsg>> {
        let mut bytes = crate::session::Out::new();
        for _ in 0..10_000 {
            self.hooks
                .before_event(world, &mut self.player, &mut bytes)
                .await?;
            if let Some(event) = try_channel(&mut self.channels) {
                crate::session::deliver_session_channel_event(
                    event,
                    &self.account,
                    &mut self.revision,
                    &mut self.player,
                    world,
                    storage,
                    &mut bytes,
                    &mut self.map_rx,
                    &mut self.visibility,
                )
                .await?;
                continue;
            }
            if crate::session::next_basic_attack_deadline(&self.player).is_some_and(|at| at <= now)
            {
                crate::session::advance_basic_attack(
                    &self.account,
                    &mut self.revision,
                    &mut self.player,
                    world,
                    storage,
                    &mut bytes,
                )
                .await?;
                continue;
            }
            if crate::session::next_skill_deadline(&self.player).is_some_and(|at| at <= now) {
                crate::session::advance_skill_deadline(
                    &self.account,
                    &mut self.revision,
                    &mut self.player,
                    world,
                    storage,
                    &mut bytes,
                    &mut self.map_rx,
                    &mut self.visibility,
                )
                .await?;
                continue;
            }
            if self.assistant_deadline <= now {
                self.assistant_deadline += Duration::from_millis(100);
                crate::session::handle_assistant_tick(
                    &self.account,
                    &mut self.revision,
                    &mut self.player,
                    world,
                    storage,
                    &mut bytes,
                    &mut self.map_rx,
                    &mut self.visibility,
                )
                .await?;
                continue;
            }
            if self.effect_deadline <= now {
                self.effect_deadline += Duration::from_secs(1);
                self.hooks.effect_tick_ran();
                crate::session::advance_effect_tick(
                    &self.account,
                    &mut self.revision,
                    &mut self.player,
                    world,
                    storage,
                    &mut bytes,
                    &mut self.map_rx,
                    &mut self.visibility,
                )
                .await?;
                continue;
            }
            return Ok(decode(&bytes));
        }
        bail!("session events did not quiesce at one instant")
    }
}

/// Resolve runtime ids to scenario labels and catalogue names.
struct Names {
    labels: HashMap<String, String>,
}

impl Names {
    fn target(&self, world: &crate::world::World, map: &str, id: &str) -> Target {
        let name = world
            .maps
            .get(map)
            .and_then(|instance| {
                instance
                    .npcs
                    .iter()
                    .find(|npc| npc.id == id)
                    .map(|npc| npc.template.name.clone())
                    .or_else(|| {
                        instance
                            .floor_items
                            .iter()
                            .find(|item| item.id == id)
                            .map(|item| item.item.name.clone())
                    })
            })
            .or_else(|| {
                world
                    .online
                    .keys()
                    .find(|name| crate::world::player_entity_id(name) == id)
                    .cloned()
            })
            .unwrap_or_else(|| id.to_string());
        Target {
            label: self.labels.get(id).cloned().unwrap_or_else(|| name.clone()),
            name,
        }
    }
}

fn describe(intent: &Intent) -> Option<(IntentKind, Option<&str>, String)> {
    use Intent as I;
    Some(match intent {
        I::StateChanged { .. } => return None,
        I::Protection { token } => (IntentKind::Protection, None, format!("{token:?}")),
        I::NavigateToEntity {
            activity,
            target_entity_id,
            desired_range_x,
            desired_range_y,
            ..
        } => (
            IntentKind::NavigateToEntity,
            Some(target_entity_id),
            format!("{activity:?} range {desired_range_x}x{desired_range_y}"),
        ),
        I::NavigateToRoam { .. } => (IntentKind::NavigateToRoam, None, String::new()),
        I::PrepareCombat { token } => (IntentKind::PrepareCombat, None, format!("{token:?}")),
        I::CoordinateCompanions { token } => {
            (IntentKind::CoordinateCompanions, None, format!("{token:?}"))
        }
        I::ReleaseCompanions { token } => {
            (IntentKind::ReleaseCompanions, None, format!("{token:?}"))
        }
        I::OpenPackage { selection, .. } => {
            (IntentKind::OpenPackage, None, format!("{selection:?}"))
        }
        I::UseEfficiencyCharm { selection, .. } => (
            IntentKind::UseEfficiencyCharm,
            None,
            format!("{selection:?}"),
        ),
        I::UseSkill {
            target_entity_id,
            skill_id,
            ..
        } => (
            IntentKind::UseSkill,
            Some(target_entity_id),
            skill_id.clone(),
        ),
        I::BasicAttack {
            target_entity_id, ..
        } => (
            IntentKind::BasicAttack,
            Some(target_entity_id),
            String::new(),
        ),
        I::StandForResourceCounterattack { .. } => (
            IntentKind::StandForResourceCounterattack,
            None,
            String::new(),
        ),
        I::ResourceAction {
            activity,
            target_entity_id,
            ..
        } => (
            IntentKind::ResourceAction,
            Some(target_entity_id),
            format!("{activity:?}"),
        ),
        I::PickupItem { drop_id, .. } => (IntentKind::PickupItem, Some(drop_id), String::new()),
        I::CancelNavigation { .. } => (IntentKind::CancelNavigation, None, String::new()),
        I::CancelResourceAction { .. } => (IntentKind::CancelResourceAction, None, String::new()),
    })
}

struct Observer {
    names: Names,
    trace: Vec<TraceEntry>,
    items: HashMap<String, u32>,
    npcs: HashMap<String, (bool, u16, u16, bool)>,
    phase: Option<AssistantRuntimePhase>,
    reason: Option<AssistantRuntimeStopReason>,
    pools: (i32, i32),
    position: (u16, u16),
}

impl Observer {
    fn push(&mut self, at_ms: u64, event: TraceEvent) {
        self.trace.push(TraceEntry { at_ms, event });
    }

    fn messages(
        &mut self,
        at_ms: u64,
        world: &crate::world::World,
        player: &PlayerState,
        messages: &[S2cMsg],
    ) {
        let actor = crate::world::player_entity_id(&player.name);
        for message in messages {
            match message {
                S2cMsg::AssistantSnapshot { phase, .. } if self.phase != Some(*phase) => {
                    self.phase = Some(*phase);
                    self.push(at_ms, TraceEvent::Phase { phase: *phase });
                }
                S2cMsg::AssistantStateChanged { phase, reason, .. } => {
                    if self.phase != Some(*phase) {
                        self.phase = Some(*phase);
                        self.push(at_ms, TraceEvent::Phase { phase: *phase });
                    }
                    // StateChanged repeats its reason every callback while
                    // suspended; record each distinct stop reason once.
                    if *reason != AssistantRuntimeStopReason::None && self.reason != Some(*reason) {
                        self.push(at_ms, TraceEvent::Stopped { reason: *reason });
                    }
                    self.reason = Some(*reason);
                }
                S2cMsg::AssistantControlResult { kind, reason, .. } => self.push(
                    at_ms,
                    TraceEvent::Control {
                        kind: *kind,
                        reason: reason.clone(),
                    },
                ),
                S2cMsg::ActionResult {
                    kind,
                    result,
                    actor_id,
                    target_id,
                    item_name,
                    reason,
                    ..
                } if actor_id == &actor => match (kind, result) {
                    (ActionKind::Interact, ActionResultKind::Hit | ActionResultKind::Miss) => {
                        let npc = self.names.target(world, &player.map, target_id);
                        self.push(
                            at_ms,
                            TraceEvent::ResourceFinished {
                                npc,
                                hit: *result == ActionResultKind::Hit,
                                item: item_name.clone(),
                            },
                        );
                    }
                    (_, ActionResultKind::Rejected) => {
                        let target = self.names.target(world, &player.map, target_id).label;
                        self.push(
                            at_ms,
                            TraceEvent::ActionRejected {
                                kind: *kind,
                                target,
                                reason: reason.clone(),
                            },
                        );
                    }
                    _ => {}
                },
                S2cMsg::SystemLine { text, .. } => {
                    self.push(at_ms, TraceEvent::Chat { text: text.clone() });
                }
                S2cMsg::Chat { from, text, .. } if from.is_empty() => {
                    self.push(at_ms, TraceEvent::Chat { text: text.clone() });
                }
                _ => {}
            }
        }
    }

    fn state(&mut self, at_ms: u64, world: &crate::world::World, player: &PlayerState) {
        let items = setup::item_counts(player);
        let mut names: Vec<_> = items.keys().chain(self.items.keys()).cloned().collect();
        names.sort();
        names.dedup();
        for name in names {
            let delta = i64::from(items.get(&name).copied().unwrap_or(0))
                - i64::from(self.items.get(&name).copied().unwrap_or(0));
            if delta != 0 {
                self.push(at_ms, TraceEvent::ItemDelta { item: name, delta });
            }
        }
        self.items = items;
        if let Some(map) = world.maps.get(&player.map) {
            for npc in &map.npcs {
                let alive = npc.is_alive() && npc.state != xlqy3_shared::models::EntityState::Dead;
                let resource = npc.entity_kind == EntityKind::TaskObject;
                let Some(&(was_alive, x, y, _)) = self.npcs.get(&npc.id) else {
                    self.npcs
                        .insert(npc.id.clone(), (alive, npc.x, npc.y, resource));
                    continue;
                };
                // Walking NPCs are sampled once per simulated second.
                let sampled = resource || at_ms % 1_000 == 0;
                let (x_seen, y_seen) = if sampled { (npc.x, npc.y) } else { (x, y) };
                self.npcs
                    .insert(npc.id.clone(), (alive, x_seen, y_seen, resource));
                if was_alive && !alive {
                    let npc = self.names.target(world, &player.map, &npc.id);
                    self.push(at_ms, TraceEvent::NpcDied { npc });
                } else if !was_alive && alive {
                    let npc = self.names.target(world, &player.map, &npc.id);
                    self.push(at_ms, TraceEvent::NpcRevived { npc });
                } else if (x, y) != (npc.x, npc.y) && sampled {
                    let moved = self.names.target(world, &player.map, &npc.id);
                    // Source KmNpc::GetDistance: sqrt(dx^2 + (2 dy)^2).
                    let dx = u64::from(player.x.abs_diff(npc.x));
                    let dy = u64::from(player.y.abs_diff(npc.y));
                    let distance = (dx * dx + 4 * dy * dy).isqrt();
                    self.push(
                        at_ms,
                        TraceEvent::NpcMoved {
                            npc: moved,
                            x: npc.x,
                            y: npc.y,
                            distance,
                        },
                    );
                }
            }
        }
        // Whole percent buckets, plus an exact zero so a death always shows.
        let percent = |current: i32, max: i32| {
            if current <= 0 {
                -1
            } else {
                current * 100 / max.max(1)
            }
        };
        let pools = (
            percent(player.life, player.life_max),
            percent(player.mana, player.mana_max),
        );
        if pools != self.pools {
            self.pools = pools;
            self.push(
                at_ms,
                TraceEvent::Pools {
                    life: player.life,
                    life_max: player.life_max,
                    mana: player.mana,
                    mana_max: player.mana_max,
                },
            );
        }
        // One position sample per simulated second keeps routes readable.
        let position = (player.x, player.y);
        if at_ms % 1_000 == 0 && position != self.position {
            self.position = position;
            self.push(
                at_ms,
                TraceEvent::Position {
                    x: player.x,
                    y: player.y,
                },
            );
        }
    }
}

pub(super) async fn run(scenario: &Scenario) -> Result<Outcome> {
    // World and characters.
    let (test_world, mut player, fresh_world) = match &scenario.world.fresh {
        Some(fresh) => {
            let location = scenario
                .state
                .location
                .as_ref()
                .expect("validated location");
            let mut world = setup::build_world(std::slice::from_ref(&location.map))?;
            let player = setup::fresh_character(&mut world, fresh, &scenario.world.character)?;
            (None, player, Some(world))
        }
        None => {
            let test_world = setup::load_test_world(&scenario.world)?;
            let player = setup::materialize(&test_world, &scenario.world.character)?;
            (Some(test_world), player, None)
        }
    };
    if let Some(location) = &scenario.state.location {
        player.map = location.map.clone();
        player.x = location.x;
        player.y = location.y;
    }
    match scenario.state.no_attack {
        Some(NoAttack::EmptyBar) => player.quick_skill_ids.iter_mut().for_each(String::clear),
        Some(NoAttack::RowsOff) => {
            for row in &mut player.assistant_profile.config.attack_skills {
                row.disabled = true;
            }
        }
        Some(NoAttack::EmptyBarWhileRunning) | None => {}
    }
    let mut others = Vec::new();
    for other in &scenario.state.other_players {
        let test_world = test_world.as_ref().expect("validated: fresh has no others");
        let mut state = setup::materialize(test_world, &other.character)?;
        state.map = player.map.clone();
        state.x = other.x;
        state.y = other.y;
        others.push((state, other));
    }
    let mut world = match fresh_world {
        Some(world) => world,
        None => setup::build_world(std::slice::from_ref(&player.map))?,
    };
    setup::ensure_passable(&world, &player.map, player.x, player.y, &player.name)?;
    for (other, _) in &others {
        setup::ensure_passable(&world, &other.map, other.x, other.y, &other.name)?;
    }
    let mut labels = HashMap::new();
    for spec in &scenario.state.npcs {
        let (id, label) = setup::spawn_npc(&mut world, &player.map, spec, &player.name)?;
        labels.insert(id, label);
    }
    for ground in &scenario.state.ground_items {
        setup::ensure_passable(&world, &player.map, ground.x, ground.y, &ground.item)?;
        let item = world
            .data
            .items
            .new_slot(&ground.item, ground.quantity)
            .with_context(|| format!("unknown ground item {}", ground.item))?;
        let map = world.maps.get_mut(&player.map).expect("scenario map");
        let owner = ground.owner.clone().unwrap_or_default();
        let id = map.drop_item(item, ground.x, ground.y, owner);
        labels.insert(
            id,
            ground.label.clone().unwrap_or_else(|| ground.item.clone()),
        );
    }
    let clock = world.simulation_clock.clone();
    let world: SharedWorld = crate::world::share(world);

    // A private SQLite save stands in for the account database.
    let storage_dir = std::env::temp_dir().join(format!(
        "xlqy3-assistant-scenario-{}",
        uuid::Uuid::new_v4().simple()
    ));
    std::fs::create_dir_all(&storage_dir)?;
    let storage = format!("sqlite://{}", storage_dir.join("save.sqlite3").display());
    crate::db::init_schema(&storage)?;
    // Only a scenario that reads the save back needs the storage mirror.
    let mirror = scenario
        .expect
        .iter()
        .any(|expected| {
            matches!(
                expected,
                Expectation::Final {
                    saved_attacks: Some(_),
                    ..
                }
            )
        })
        .then(|| {
            crate::storage_snapshot::SnapshotSink::start(storage.clone(), &Default::default())
        });
    if let Some(mirror) = &mirror {
        world.lease().await.set_snapshot_sink(mirror.clone());
    }

    let mut main = Session::admit(&world, &storage, "scenario-main".into(), player).await?;
    let mut other_sessions = Vec::new();
    for (index, (state, other)) in others.into_iter().enumerate() {
        let session =
            Session::admit(&world, &storage, format!("scenario-other-{index}"), state).await?;
        other_sessions.push((session, other, 0_usize));
    }

    // Post-admission state overrides (admission recomputes pools).
    {
        let w = world.lease().await;
        let state = &scenario.state;
        let p = &mut main.player;
        setup::apply_pool(&mut p.life, p.life_max, state.life_percent, "life")?;
        setup::apply_pool(&mut p.mana, p.mana_max, state.mana_percent, "mana")?;
        setup::apply_pool(&mut p.thew, p.thew_max, state.thew_percent, "thew")?;
        setup::add_bag_items(p, &w, state)?;
    }
    let (start_life, start_mana) = (main.player.life, main.player.mana);
    {
        let mut w = world.lease().await;
        w.online
            .insert(main.player.name.clone(), main.player.clone());
    }
    main.enter_map(&world).await;
    for (session, _, _) in &mut other_sessions {
        session.enter_map(&world).await;
    }

    let mut observer = Observer {
        names: Names { labels },
        trace: Vec::new(),
        items: setup::item_counts(&main.player),
        npcs: HashMap::new(),
        phase: None,
        reason: None,
        pools: (-2, -2),
        position: (main.player.x, main.player.y),
    };
    {
        let w = world.lease().await;
        observer.state(0, &w, &main.player);
        observer.trace.clear();
    }

    // Start through the ordinary assistant controls.
    let recorder = IntentRecorder::install(&main.player.name);
    let config = {
        let w = world.lease().await;
        setup::stored_config(&w, &main.player, &scenario.assistant)?
    };
    let (runtime_revision, config_revision) = {
        let w = world.lease().await;
        (
            w.assistant_runtimes
                .get(&main.player.name)
                .map_or(0, |runtime| runtime.revision),
            main.player.assistant_profile.config_revision,
        )
    };
    let replies = main
        .send(
            &world,
            &storage,
            C2sMsg::AssistantUpdateConfig {
                client_request_id: 1,
                run_id: 0,
                expected_runtime_revision: runtime_revision,
                expected_config_revision: config_revision,
                config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
                config,
            },
        )
        .await?;
    {
        let w = world.lease().await;
        observer.messages(0, &w, &main.player, &replies);
    }
    let update_accepted = replies.iter().any(|reply| {
        matches!(
            reply,
            S2cMsg::AssistantControlResult {
                kind: AssistantControlResultKind::Accepted,
                ..
            }
        )
    });
    if update_accepted && scenario.run.start {
        let runtime_revision = world
            .lease()
            .await
            .assistant_runtimes
            .get(&main.player.name)
            .map_or(0, |runtime| runtime.revision);
        let replies = main
            .send(
                &world,
                &storage,
                C2sMsg::AssistantStart {
                    client_request_id: 2,
                    expected_runtime_revision: runtime_revision,
                    expected_config_revision: main.player.assistant_profile.config_revision,
                },
            )
            .await?;
        let w = world.lease().await;
        observer.messages(0, &w, &main.player, &replies);
    }

    // Drive the world and every session on the controlled clock.
    let step = scenario.run.step_ms;
    let start = clock.now();
    let mut frame = 0_u64;
    let mut elapsed = 0;
    loop {
        if elapsed % 40 == 0 {
            crate::world::tick_npc_movement(&world).await;
            if frame % 25 == 0 {
                if let Some(value) = crate::world::tick_once(&world).await {
                    crate::session::commit_global_experience_to_all(&world, value).await?;
                }
            }
            frame += 1;
        }
        let now = start + Duration::from_millis(elapsed);
        ensure!(clock.now() == now, "controlled clock drifted");
        for (session, other, next) in &mut other_sessions {
            while let Some(command) = other.commands.get(*next).filter(|c| c.at_ms <= elapsed) {
                let id = observer
                    .names
                    .labels
                    .iter()
                    .find(|(_, label)| *label == &command.resource_action)
                    .map(|(id, _)| id.clone())
                    .with_context(|| format!("unknown NPC label {}", command.resource_action))?;
                let interaction = {
                    let w = world.lease().await;
                    w.maps[&session.player.map]
                        .find_npc(&id)
                        .map(|npc| npc.interaction)
                        .context("commanded NPC is gone")?
                };
                session
                    .send(
                        &world,
                        &storage,
                        C2sMsg::ResourceAction {
                            npc_id: id,
                            interaction,
                        },
                    )
                    .await?;
                *next += 1;
            }
            session.pump(&world, &storage, now).await?;
        }
        if elapsed == 5_000 && scenario.state.no_attack == Some(NoAttack::EmptyBarWhileRunning) {
            for skill_id in main.player.quick_skill_ids.clone() {
                main.send(
                    &world,
                    &storage,
                    C2sMsg::SkillCommand {
                        kind: SkillCommandKind::ClearQuick,
                        skill_id,
                        slot: 0,
                    },
                )
                .await?;
            }
        }
        let messages = main.pump(&world, &storage, now).await?;
        {
            let w = world.lease().await;
            for intent in recorder.drain() {
                if let Some((kind, target, detail)) = describe(&intent) {
                    let target = target.map(|id| observer.names.target(&w, &main.player.map, id));
                    let detail = format!("{detail} @({}, {})", main.player.x, main.player.y);
                    observer.push(
                        elapsed,
                        TraceEvent::Intent {
                            kind,
                            target,
                            detail,
                        },
                    );
                }
            }
            observer.messages(elapsed, &w, &main.player, &messages);
            observer.state(elapsed, &w, &main.player);
        }
        if elapsed >= scenario.run.duration_ms {
            break;
        }
        elapsed += step;
        clock.advance(Duration::from_millis(step))?;
    }

    let final_phase = {
        let w = world.lease().await;
        match w
            .assistant_runtimes
            .get(&main.player.name)
            .map(|runtime| crate::assistant::snapshot(runtime, &main.player.assistant_profile))
        {
            Some(S2cMsg::AssistantSnapshot { phase, .. }) => phase,
            _ => AssistantRuntimePhase::Idle,
        }
    };
    if let Some(mirror) = &mirror {
        mirror.flush().await?;
    }
    let saved_attacks = crate::db::load_player(&storage, &main.account, &main.player.name)?
        .map(|saved| {
            let rows = &saved.assistant_profile.config.attack_skills;
            rows.iter()
                .filter(|row| !row.disabled)
                .filter_map(|row| row.quick_slot)
                .map(|key| saved.quick_skill_ids[usize::from(key)].clone())
                .collect()
        })
        .unwrap_or_default();
    let _ = std::fs::remove_dir_all(&storage_dir);
    Ok(Outcome {
        saved_attacks,
        trace: observer.trace,
        final_phase,
        final_items: setup::item_counts(&main.player),
        life_gain: main.player.life - start_life,
        mana_gain: main.player.mana - start_mana,
    })
}
