use anyhow::{Context, Result};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use crate::game_thread::GameThread;
use crate::live_file::{LiveFile, LiveRules};
use crate::{
    crafting, db, death_scripts, dungeon, equipment_lines, flowers, gathering, items, loot,
    mount_render, mounts, passability, pets, shop, skills, snapshot, storage_snapshot, task_ir,
    task_objectives, teleport,
    world::{self, SharedWorld, World},
    ws,
};

mod panic_log;
mod watchdog;

/// Maximum concurrent blocking SQLite calls allowed on the blocking thread
/// pool. Prevents login/reconnect bursts from spawning hundreds of OS threads.
pub(crate) const MAX_CONCURRENT_STORAGE_BLOCKING: usize = 16;

/// Maximum concurrent Argon2id password-hashing/verification calls. Each
/// Argon2id hash allocates ~19 MiB; capping concurrency at 4 bounds peak auth
/// RAM to ~76 MiB even under a 1,000-connection login burst.
pub(crate) const MAX_CONCURRENT_AUTH_HASHES: usize = 4;

fn storage_semaphore() -> &'static tokio::sync::Semaphore {
    static SEM: std::sync::OnceLock<tokio::sync::Semaphore> = std::sync::OnceLock::new();
    SEM.get_or_init(|| tokio::sync::Semaphore::new(MAX_CONCURRENT_STORAGE_BLOCKING))
}

fn auth_semaphore() -> &'static tokio::sync::Semaphore {
    static SEM: std::sync::OnceLock<tokio::sync::Semaphore> = std::sync::OnceLock::new();
    SEM.get_or_init(|| tokio::sync::Semaphore::new(MAX_CONCURRENT_AUTH_HASHES))
}

/// Runs blocking storage work (SQLite) on the blocking thread pool with
/// bounded concurrency so it never stalls an async worker or spawns hundreds
/// of OS threads.
pub(crate) async fn storage_blocking<T: Send + 'static>(
    work: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
) -> anyhow::Result<T> {
    let _permit = storage_semaphore()
        .acquire()
        .await
        .map_err(|error| anyhow::anyhow!("storage semaphore closed: {error}"))?;
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| anyhow::anyhow!("storage task failed: {error}"))?
}

/// Runs blocking authentication work (Argon2id password hashing/verification)
/// on the blocking thread pool with strict concurrency bounds
/// ([`MAX_CONCURRENT_AUTH_HASHES`]) so a login burst cannot OOM the server.
pub(crate) async fn auth_blocking<T: Send + 'static>(
    work: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
) -> anyhow::Result<T> {
    let _permit = auth_semaphore()
        .acquire()
        .await
        .map_err(|error| anyhow::anyhow!("auth semaphore closed: {error}"))?;
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| anyhow::anyhow!("auth task failed: {error}"))?
}

pub struct ServerConfig {
    pub ws_plain_bind: String,
    #[cfg(unix)]
    pub ws_unix_socket: Option<PathBuf>,
    /// Where the admin tool ([`crate::admin`]) reaches this server.
    #[cfg(unix)]
    pub admin_socket: Option<PathBuf>,
    pub data: PathBuf,
    /// `sqlite:/absolute/path/save.sqlite3`.
    pub storage_url: String,
    pub desktop_local: bool,
    pub debug_simulation: bool,
    pub debug_clock_unix_ms: Option<u64>,
    pub debug_start_paused: bool,
    pub debug_random_seed: Option<u64>,
}

pub async fn run_server(args: ServerConfig) -> Result<()> {
    run_server_with(args, None).await
}

/// What an in-process host (`crate::embedded`) gives the desktop-local
/// server instead of the desktop shell's stdin protocol and `--ws-plain-bind`.
pub(crate) struct EmbeddedHooks {
    /// Already bound to 127.0.0.1, so the host knows the port at once.
    pub listener: std::net::TcpListener,
    /// Fires once: save every session, stop serving, flush, return.
    pub shutdown: tokio::sync::oneshot::Receiver<()>,
    /// Checkpoint-save every session and flush the storage mirror now.
    pub flush: tokio::sync::mpsc::Receiver<
        tokio::sync::oneshot::Sender<std::result::Result<(), String>>,
    >,
    /// Told once the world is loaded and the listener accepts players.
    pub ready: tokio::sync::oneshot::Sender<()>,
}

pub(crate) async fn run_server_with(
    args: ServerConfig,
    embedded: Option<EmbeddedHooks>,
) -> Result<()> {
    panic_log::install();
    #[cfg(unix)]
    anyhow::ensure!(
        args.desktop_local || args.ws_unix_socket.is_none(),
        "--ws-unix-socket requires --desktop-local"
    );
    #[cfg(unix)]
    anyhow::ensure!(
        !args.desktop_local || args.admin_socket.is_none(),
        "--admin-socket is only for a dedicated server, not --desktop-local"
    );
    let simulation_clock = if args.debug_simulation {
        if args.debug_start_paused {
            engine_clock::controlled_clock_start_paused(args.debug_clock_unix_ms)
        } else {
            args.debug_clock_unix_ms.map_or_else(
                engine_clock::controlled_clock,
                engine_clock::controlled_clock_at,
            )
        }
    } else {
        if args.debug_start_paused {
            anyhow::bail!("--debug-start-paused requires --debug-simulation");
        }
        if args.debug_clock_unix_ms.is_some() {
            anyhow::bail!("--debug-clock-unix-ms requires --debug-simulation");
        }
        if args.debug_random_seed.is_some() {
            anyhow::bail!("--debug-random-seed requires --debug-simulation");
        }
        engine_clock::system_clock()
    };

    if args.data.join("world_tables.fbs").is_file() {
        crate::v3_config::init_global(&args.data)
            .map_err(|e| anyhow::anyhow!("load v3 dynamic configs: {e}"))?;
        tracing::info!(dir = %args.data.display(), "XLQY 3.0 rules loaded from world_tables.fbs");
    }

    let actor_sprites = snapshot::load_sprite_catalogue(&args.data)?;
    tracing::info!(
        entries = actor_sprites.entry_count(),
        "Loaded actor sprite catalogue"
    );
    // The server never reads or serves `assets/`: clients render from their
    // own package and every runtime declaration lives under `--data`.
    let mount_renderer = mount_render::MountRenderer::load(&args.data)?;

    let storage_url = args.storage_url;
    db::init_schema(&storage_url)?;
    db::check_writable(&storage_url).context("the save database cannot be written")?;
    db::legacy_lost_keys::run_once(&storage_url)
        .context("one-time wipe of legacy lost chest keys")?;
    let loaded_guilds = db::load_guild_registry(&storage_url)?;
    tracing::info!(
        guilds = loaded_guilds.registry.guilds.len(),
        revision = loaded_guilds.revision,
        "Recovered authoritative guild registry"
    );
    let restored = db::drain_character_commands(&storage_url).context("bring back characters")?;
    if restored.completed > 0 || restored.ambiguous > 0 {
        tracing::info!(
            completed = restored.completed,
            ambiguous = restored.ambiguous,
            "Drained durable character restoration commands"
        );
    }
    tracing::info!("Using SQLite player state storage");

    let npc_templates = world::load_npc_templates(&args.data)?;
    tracing::info!("Loaded {} NPC templates", npc_templates.len());
    // The selected-source task IR is the only task authority; NPCs without an
    // exact source dialogue script fail closed to the ordinary greeting.
    let task_ir = task_ir::TaskIrCatalogue::load(&args.data)?;
    let task_objectives =
        task_objectives::TaskObjectiveCatalogue::load_with_ir(&args.data, &task_ir)?;
    tracing::info!(
        client_scripts = task_ir.summary.client_script_count,
        server_scripts = task_ir.summary.server_script_count,
        instructions = task_ir.summary.instruction_count,
        "Loaded authoritative selected-source task IR"
    );
    tracing::info!(
        tasks = task_objectives.len(),
        steps = task_objectives.step_count(),
        requirements = task_objectives.requirement_count(),
        "Loaded authoritative selected-source task objective catalogue"
    );
    let skills = skills::SkillCatalogue::load_required(&args.data)?;
    let source_drops = loot::SourceDropCatalogue::load(&args.data)?;
    tracing::info!(
        item_sections = source_drops.drop_section_count(),
        task_sections = source_drops.task_section_count(),
        "Loaded source NPC drop tables"
    );
    let source_death_scripts = death_scripts::SourceDeathScriptCatalogue::load(&args.data)?;
    tracing::info!(
        resolved = source_death_scripts.resolved_count(),
        missing = source_death_scripts.missing_count(),
        "Loaded source NPC death scripts"
    );
    let mut items = items::ItemCatalogue::load(&args.data)?;
    tracing::info!(
        items = items.len(),
        scaled_potions = items.potion_scaling().len(),
        "Loaded source item catalogue and potion scaling"
    );
    let pets = pets::PetCatalogue::load(&args.data, &items)?;
    tracing::info!(
        entries = pets.len(),
        pets = pets.true_pet_count(),
        characters = pets.resolved_character_count(),
        "Loaded source pet catalogue"
    );
    let shops = shop::ShopCatalogue::load(&args.data, &items)?;
    tracing::info!(shops = shops.len(), "Loaded source shop catalogue");
    let crafting = crafting::CraftingCatalogue::load(&args.data, &items)?;
    tracing::info!(rules = crafting.len(), "Loaded source crafting catalogue");
    let pet_mount_rules = crate::pet_mount::PetMountRules::load(&args.data, &items)?;
    let mut equipment_lines = equipment_lines::EquipmentLineCatalogue::load(&args.data, &items)?;
    // 坐骑升级 60→90 (pet/mount progression) rides the same line mechanism.
    equipment_lines.install_mount_lines(&pet_mount_rules, &items)?;
    let gear = crate::v3_service::GearTable::new(&items, &equipment_lines);
    crate::pet_mount::publish_spring_display(&pet_mount_rules);
    items.attach_pet_mount_rules(std::sync::Arc::new(pet_mount_rules));
    // Item frames date timed effects (有效期至) in the server's local calendar.
    xlqy3_shared::equipment_progression::install_local_day(|unix_secs| {
        crate::inventory::source_local_day_at(unix_secs.saturating_mul(1_000))
    });
    // Load inlay rules before GoalRules::load so RewardEntry::validate sees
    // the `--data` world_tables.fbs even when cwd is not the data parent
    // (e.g. desktop single-player / Android offline server).
    let equipment_inlay =
        crate::equipment_progression::inlay::InlayRules::load(&args.data, &items)?;
    tracing::info!(
        stats = equipment_inlay.stats.len(),
        "Loaded equipment inlay declaration"
    );
    // Batch 4: 周活跃 chests, 赛季 track and 成就 (fail closed).
    let goal_rules = crate::goals::GoalRules::load(&args.data, &items)?;
    tracing::info!(
        seasons = goal_rules.seasons.len(),
        achievements = goal_rules.achievements.len(),
        "Loaded weekly/season/achievement declarations"
    );
    // TaskNPC.ini / VIP.ini / Task\*.txt / .npc tables behind the ! and ?
    // marks over NPC heads (fail closed).
    let npc_task_marks = crate::npc_task_marks::MarkCatalogue::load(&args.data)?;
    tracing::info!(
        offer_npcs = npc_task_marks.offers.len(),
        vip_npcs = npc_task_marks.vips.len(),
        "Loaded NPC task mark tables"
    );
    // Operations: the event calendar gating the minute-script events.
    let event_calendar = crate::operations::calendar::EventCalendar::load(&args.data)?;
    let pk_rules = crate::social::PkRules::load(&args.data)?;
    tracing::info!(
        allow_feud = pk_rules.allow_feud,
        red_name_value = pk_rules.red_name_value,
        prison_pk_value = pk_rules.prison_pk_value,
        "Loaded PK rules declaration"
    );
    tracing::info!(
        multipliers = event_calendar.multipliers.len(),
        "Loaded event calendar declaration"
    );
    tracing::info!(
        lines = equipment_lines.len(),
        "Loaded equipment line declaration"
    );
    let equipment_refine =
        crate::equipment_progression::refine::RefineRules::load(&args.data, &items)?;
    tracing::info!(
        stats = equipment_refine.stats.len(),
        "Loaded 洗练 declaration"
    );
    let equipment_recycle =
        crate::equipment_progression::recycle::RecycleRules::load(&args.data, &items)?;
    tracing::info!(
        classes = equipment_recycle.classes.len(),
        "Loaded equipment recycle declaration"
    );
    let source_gathering = gathering::SourceGatheringCatalogue::load(&args.data, &items)?;
    tracing::info!(
        tables = source_gathering.len(),
        "Loaded source mining and gathering tables"
    );
    let source_flowers = flowers::SourceFlowerCatalogue::load(&args.data)?;
    tracing::info!(
        names = source_flowers.len(),
        "Loaded source flower catalogue"
    );

    let passability = passability::PassabilityMap::load(&args.data);
    let source_portals = teleport::SourcePortalCatalogue::load(&args.data)?;
    tracing::info!(
        maps = source_portals.map_count(),
        regions = source_portals.region_count(),
        portals = source_portals.portal_count(),
        "Loaded source map regions and portals"
    );
    let mounts = mounts::MountCatalogue::load(&args.data)?;
    mounts.validate_against_items(&items)?;

    // 活跃度 chest account limit (decision 5) survives a restart: today's
    // claimers come back from the reward ledger.
    let reward_day = crate::inventory::source_local_day_at(simulation_clock.unix_time_ms());
    let reward_claimers = crate::db::reward_chest_claimers(&storage_url, reward_day)?;
    tracing::info!(
        claimers = reward_claimers.len(),
        "Loaded today's 活跃度 chest claimers from the reward ledger"
    );
    let character_names = crate::character_names::CharacterNames::load(&storage_url)?;
    let tower_history = crate::db::load_tower_history(&storage_url)?;
    let gift_rules = crate::gift_codes::GiftRules::load(&args.data, &items)?;
    let gift_codes =
        crate::gift_codes::GiftCodes::new(gift_rules, crate::db::gift_codes::load(&storage_url)?);
    let mut holiday_gifts = crate::holiday_gifts::HolidayGifts::load(&args.data, &items)?;
    if args.debug_simulation && args.debug_clock_unix_ms.is_none() {
        // What an E2E world has does not depend on the day it runs.
        holiday_gifts = Default::default();
    }
    tracing::info!(
        codes = gift_codes.len(),
        holidays = holiday_gifts.len(),
        "Loaded gifts"
    );
    let feedback = if args.desktop_local {
        Default::default()
    } else {
        crate::feedback::FeedbackDesk::beside_the_save(&args.data, &storage_url)?
    };
    let (kept_teams, kept_bosses, run_seats) = match args.desktop_local {
        true => Default::default(),
        false => (
            crate::db::kept_teams::load(&storage_url)?,
            crate::db::kept_bosses::load(&storage_url)?,
            crate::db::run_seats::load(&storage_url)?,
        ),
    };
    let saving_rules = storage_snapshot::SavingRules::load(&args.data)?;
    let stop_limit = saving_rules.stop_limit;
    let worker_rules = crate::workers::WorkerRules::load(&args.data)?;
    let keep_addresses = crate::login_addresses::KeepAddresses::load(&args.data)?;
    let trading_file = std::env::var_os("XLQY_TRADING_RULES").map(std::path::PathBuf::from);
    // E2E worlds trade with new characters, unless they name their own rules.
    let trading = (trading_file.is_some() || !args.debug_simulation)
        .then(|| LiveFile::<crate::trading::TradingRules>::open(&args.data, trading_file))
        .transpose()?;
    let sight = LiveFile::<crate::assistant::sight::Sight>::open(&args.data, None)?;
    let ring_file = std::env::var_os("XLQY_QUEST_RING_RULES").map(std::path::PathBuf::from);
    let quest_ring = LiveFile::<crate::quest_ring::QuestRingRules>::open(&args.data, ring_file)?;
    let pet_rules_file = std::env::var_os("XLQY_PET_RULES").map(std::path::PathBuf::from);
    let pet_rules = LiveFile::<crate::pet_rules::PetRules>::open(&args.data, pet_rules_file)?;
    let couple_file = std::env::var_os("XLQY_COUPLE_RULES").map(std::path::PathBuf::from);
    let couples = LiveFile::<crate::couple_rules::CoupleRules>::open(&args.data, couple_file)?;
    let travel_file = std::env::var_os("XLQY_TRAVEL_SCROLL_RULES").map(std::path::PathBuf::from);
    let travel = LiveFile::<crate::travel_scrolls::TravelRules>::open(&args.data, travel_file)?;
    // Before the first save. The staff of a single-player world is its player.
    let ledger = match args.desktop_local {
        true => None,
        false => {
            let rules = crate::item_ledger::LedgerRules::load(&args.data)?;
            // A broken ledger is no reason to keep the players out.
            crate::item_ledger::start(&storage_url, rules).unwrap_or_else(|error| {
                tracing::error!(error = %format!("{error:#}"), "there is no item ledger");
                None
            })
        }
    };
    let snapshot_sink = storage_snapshot::SnapshotSink::start(storage_url.clone(), &saving_rules);
    let world: SharedWorld = crate::world::share({
        let mut runtime = World::new(npc_templates, skills, passability, mounts);
        runtime.v3 =
            crate::v3_service::V3RuntimeService::with_storage(tower_history).with_gear(gear);
        runtime.debug_simulation = args.debug_simulation;
        // Deterministic E2E worlds keep monsters on their spawn cells.
        runtime.npc_random_run = !args.debug_simulation;
        runtime.debug_random_seed = args.debug_random_seed;
        runtime.set_simulation_clock(simulation_clock.clone());
        runtime.set_recovered_guild_registry(loaded_guilds);
        runtime.bring_run_seats_back(run_seats);
        runtime.returns_run_fees = (!args.desktop_local).then(rand::random);
        let now_ms = simulation_clock.unix_time_ms();
        runtime.started_at_ms = (!args.desktop_local).then_some(now_ms);
        runtime.v3.bring_bosses_back(kept_bosses, now_ms);
        runtime.saving_rules = saving_rules;
        runtime.workers = crate::world::worker_steps::Workers::start(worker_rules)?;
        runtime.set_snapshot_sink(snapshot_sink.clone());
        runtime.character_names = character_names;
        runtime.bring_teams_back(kept_teams);
        runtime.gift_codes = gift_codes;
        runtime.holiday_gifts = holiday_gifts;
        runtime.feedback = feedback;
        runtime.trading = trading.as_ref().map(|file| *file.rules()).unwrap_or_default();
        runtime.couples = *couples.rules();
        runtime.travel.rules = *travel.rules();
        runtime.quest_ring = Arc::new(quest_ring.rules().clone());
        runtime.assistant_sight = *sight.rules();
        runtime.reward_claims.seed(reward_day, reward_claimers);
        runtime.data_mut().event_calendar = event_calendar;
        runtime.data_mut().goals = Some(std::sync::Arc::new(goal_rules));
        runtime.data_mut().npc_task_marks = Some(std::sync::Arc::new(npc_task_marks));
        runtime.data_mut().sprites = std::sync::Arc::new(actor_sprites);
        runtime.data_mut().mount_render = Some(std::sync::Arc::new(mount_renderer));
        runtime.data_mut().pk_rules = pk_rules;
        runtime.snapshot_guilds_nonblocking();
        runtime.data_mut().task_ir = Some(task_ir);
        runtime.data_mut().task_objectives = task_objectives;
        runtime.data_mut().source_portals = source_portals;
        runtime.source_drops = source_drops;
        runtime.source_death_scripts = source_death_scripts;
        runtime.data_mut().items = items;
        runtime.data_mut().pets = pets;
        runtime.data_mut().shops = shops;
        runtime.data_mut().crafting = crafting;
        pet_rules.rules().install(&mut runtime);
        runtime.data_mut().equipment_lines = equipment_lines;
        runtime.data_mut().equipment_refine = equipment_refine;
        runtime.data_mut().equipment_inlay = equipment_inlay;
        runtime.data_mut().equipment_recycle = equipment_recycle;
        runtime.source_gathering = source_gathering;
        runtime.data_mut().source_flowers = source_flowers;
        world::load_maps_lazy(&mut runtime, &args.data)?;
        let public_maps = runtime.maps.keys().map(String::as_str);
        let checked = runtime.v3.check_drop_levels(public_maps);
        checked.map_err(|error| anyhow::anyhow!("map_policy: {error}"))?;
        let tower = dungeon::TowerCatalogue::load(
            &args.data,
            &runtime.data.npc_templates,
            &runtime.data.items,
        )?;
        anyhow::ensure!(
            runtime.maps.contains_key(&tower.base_map)
                && runtime.maps.contains_key(&tower.return_point.map),
            "tower base or return map is not loaded"
        );
        tracing::info!(floors = tower.floors.len(), "Loaded 通天塔 declaration");
        runtime.dungeons.tower = Some(tower);
        let trials = crate::pet_mount::TrialCatalogue::load(
            &args.data,
            &runtime.data.npc_templates,
            &runtime.data.items,
        )?;
        for decl in &trials.trials {
            anyhow::ensure!(
                runtime.maps.contains_key(&decl.base_map),
                "trial base map {} is not loaded",
                decl.base_map
            );
        }
        tracing::info!(
            trials = trials.trials.len(),
            "Loaded 灵兽谷/御风台 declaration"
        );
        runtime.dungeons.trials = Some(trials);
        runtime.dungeons.storage_url = Some(storage_url.clone());
        crate::afk::load(&mut runtime, &args.data)?;
        runtime.data_mut().login_catalogues = crate::login_catalogue::LoginCatalogues::build(
            &runtime.data.items,
            &runtime.data.skills,
            &runtime.data.crafting,
            &runtime.data.npc_templates,
            runtime
                .data
                .task_ir
                .as_ref()
                .expect("task IR is loaded above"),
            &runtime.data.sprites,
        );
        for locale in xlqy3_shared::catalogue_asset::LOCALES {
            if let Some(catalogue) = runtime.data.login_catalogues.get(locale) {
                tracing::info!(
                    locale = locale.wire_value(),
                    bytes = catalogue.frame.len(),
                    hash = format!("{:016x}", catalogue.hash),
                    "Encoded static login catalogue"
                );
            }
        }
        runtime
    });
    // The first save, the guilds, is written before anybody plays.
    snapshot_sink.flush().await?;
    let game_thread = GameThread::start()?;
    let game = game_thread.handle().clone();
    let watchdog = tokio::spawn(watchdog::run(game.clone()));
    tokio::spawn(crate::login_addresses::forget_regularly(
        keep_addresses,
        storage_url.clone(),
    ));
    if let Some(file) = trading {
        tokio::spawn(file.follow(world.clone(), game.clone()));
    }
    tokio::spawn(quest_ring.follow(world.clone(), game.clone()));
    tokio::spawn(pet_rules.follow(world.clone(), game.clone()));
    tokio::spawn(couples.follow(world.clone(), game.clone()));
    tokio::spawn(travel.follow(world.clone(), game.clone()));
    tokio::spawn(sight.follow(world.clone(), game.clone()));
    let ticking = world::tick_loop(
        world.clone(),
        storage_url.clone(),
        crate::session::tick_hooks(),
    );
    let (tick_task, world_stopped) = spawn_watched(&game, ticking);
    let saving = WhileTheGameWorks {
        saves: snapshot_sink.clone(),
        world_stopped,
        world: world.clone(),
        game: game.clone(),
        stop_limit,
    };
    if let Some(hooks) = embedded {
        anyhow::ensure!(args.desktop_local, "an embedded server is desktop-local");
        let EmbeddedHooks {
            listener,
            shutdown,
            flush,
            ready,
        } = hooks;
        let flush_task = tokio::spawn(serve_flush_requests(
            game.clone(),
            world.clone(),
            flush,
        ));
        let stopping = world.clone();
        let stopping_game = game.clone();
        let shutdown = async move {
            // A dropped handle stops the server too.
            let _ = shutdown.await;
            let saved = stopping_game
                .run(async move { ws::save_everyone(&stopping).await })
                .await;
            if let Err(error) = saved {
                tracing::error!(%error, "saving every session before the stop failed");
            }
        };
        listener.set_nonblocking(true)?;
        let listener = tokio::net::TcpListener::from_std(listener)?;
        let serving = ws::serve_listener_desktop(
            listener,
            world.clone(),
            game.clone(),
            storage_url,
            args.debug_simulation,
            shutdown,
            Some(ready),
        );
        let listener_result = saving.serve(serving).await;
        flush_task.abort();
        tick_task.abort();
        watchdog.abort();
        let _ = tick_task.await;
        let flush_result = snapshot_sink.finish().await;
        listener_result?;
        flush_result?;
        let released = game.run(async move { nobody_left(&world) }).await?;
        anyhow::ensure!(
            released,
            "embedded world retains a live or parked character; save not confirmed"
        );
        tracing::info!("embedded server stopped after saving every session");
        return Ok(());
    }
    if args.desktop_local {
        // The native client uses this same authoritative FlatBuffers session
        // and typed map/asset router. A private stdin command is the only
        // successful shutdown path; the parent waits for exit 0 as its save
        // acknowledgement. EOF or a malformed command still drains, but fails.
        let request_result = Arc::new(std::sync::Mutex::new(
            None::<std::result::Result<(), String>>,
        ));
        let request_result_for_reader = Arc::clone(&request_result);
        let shutdown = async move {
            let result = tokio::task::spawn_blocking(|| {
                let mut command = String::new();
                let read = std::io::stdin()
                    .read_line(&mut command)
                    .map_err(|error| format!("read desktop shutdown command: {error}"))?;
                if read == 0 {
                    return Err("desktop launcher stdin closed without shutdown request".into());
                }
                if command.trim_end_matches(&['\r', '\n'][..]) != "shutdown" {
                    return Err("invalid desktop shutdown command".into());
                }
                Ok(())
            })
            .await
            .unwrap_or_else(|error| Err(format!("desktop shutdown reader failed: {error}")));
            *request_result_for_reader.lock().unwrap() = Some(result);
        };
        #[cfg(unix)]
        let listener_result = if let Some(socket) = args.ws_unix_socket.as_deref() {
            let serving = ws::serve_unix_desktop(
                socket,
                world.clone(),
                game.clone(),
                storage_url,
                args.debug_simulation,
                shutdown,
            );
            saving.serve(serving).await
        } else {
            let serving = ws::serve_plain_desktop(
                &args.ws_plain_bind,
                world.clone(),
                game.clone(),
                storage_url,
                args.debug_simulation,
                shutdown,
            );
            saving.serve(serving).await
        };
        #[cfg(not(unix))]
        let listener_result = saving
            .serve(ws::serve_plain_desktop(
                &args.ws_plain_bind,
                world.clone(),
                game.clone(),
                storage_url,
                args.debug_simulation,
                shutdown,
            ))
            .await;
        tick_task.abort();
        watchdog.abort();
        let _ = tick_task.await;
        // The worker may still be writing guild/player mirrors after all WS
        // sessions close. An exit-0 acknowledgement requires its real barrier.
        let flush_result = snapshot_sink.finish().await;
        listener_result?;
        flush_result?;
        {
            let released = game.run(async move { nobody_left(&world) }).await?;
            anyhow::ensure!(
                released,
                "desktop-local world retains a live or parked character; save not confirmed"
            );
        }
        request_result
            .lock()
            .unwrap()
            .take()
            .ok_or_else(|| anyhow::anyhow!("desktop shutdown request was not observed"))?
            .map_err(anyhow::Error::msg)?;
        return Ok(());
    }
    // Dedicated (multi-player) server: one plain HTTP + binary WebSocket
    // listener. It is the only game transport; a listener failure ends the
    // process instead of leaving a server that accepts no players.
    #[cfg(unix)]
    let admin = match &args.admin_socket {
        Some(path) => {
            let socket = crate::admin::AdminSocket::open(path, &storage_url)?;
            let serving = socket.serve(world.clone(), game.clone(), storage_url.clone());
            Some(tokio::spawn(serving))
        }
        None => None,
    };
    let player_log = crate::player_log::EventLogStore::for_storage_url(&storage_url);
    // Never given back: the process ends with it. Taking a large world apart,
    // some of it swapped out, kept the players waiting for up to two seconds.
    std::mem::forget(world.clone());
    let serving = ws::serve_plain(
        &args.ws_plain_bind,
        world,
        game,
        storage_url,
        args.debug_simulation,
    );
    let served = saving.serve(serving).await;
    // A graceful stop saved every session; make the background saver
    // finish too before the process exits.
    #[cfg(unix)]
    if let Some(admin) = admin {
        // This also removes the socket.
        admin.abort();
        let _ = admin.await;
    }
    tick_task.abort();
    watchdog.abort();
    let _ = tick_task.await;
    let flushed = snapshot_sink.finish().await;
    player_log.flush();
    if ledger.is_some_and(|ledger| !ledger.written(LEDGER_PATIENCE)) {
        tracing::warn!("the item ledger is not complete; the next logins show the gap");
    }
    served?;
    flushed?;
    tracing::info!("server stopped after saving every session");
    Ok(())
}

/// How long a stopping server waits for the item ledger.
const LEDGER_PATIENCE: Duration = Duration::from_secs(5);

/// Start `work` on the game thread. The receiver closes when it has ended,
/// also by a panic.
fn spawn_watched(
    game: &crate::game_thread::GameHandle,
    work: impl std::future::Future<Output = ()> + Send + 'static,
) -> (
    tokio::task::JoinHandle<()>,
    tokio::sync::oneshot::Receiver<()>,
) {
    let (running, ended) = tokio::sync::oneshot::channel();
    let task = game.spawn(async move {
        let _running = running;
        work.await;
    });
    (task, ended)
}

/// Serving players ends with the first save that fails, and when the world
/// stands still.
struct WhileTheGameWorks {
    saves: storage_snapshot::SnapshotSink,
    /// Closed when the world tick has ended.
    world_stopped: tokio::sync::oneshot::Receiver<()>,
    world: SharedWorld,
    game: crate::game_thread::GameHandle,
    /// How long everybody is told and disconnected before the server ends
    /// anyway.
    stop_limit: Duration,
}

impl WhileTheGameWorks {
    async fn serve(mut self, serving: impl std::future::Future<Output = Result<()>>) -> Result<()> {
        tokio::pin!(serving);
        let reason = tokio::select! {
            served = &mut serving => return served,
            reason = self.saves.failure() => reason,
            _ = &mut self.world_stopped => return self.stop_without_world().await,
        };
        if tokio::time::timeout(self.stop_limit, self.send_everybody_away())
            .await
            .is_err()
        {
            tracing::error!("not everybody has left; the server stops anyway");
        }
        anyhow::bail!("saving failed: {reason}")
    }

    /// The world tick has broken off, and nothing moves any more. Saving
    /// still works: keep what everybody has and end, so that whoever watches
    /// the server starts it again.
    async fn stop_without_world(&self) -> Result<()> {
        tracing::error!("the world tick has ended; the server stops");
        let world = self.world.clone();
        let saving = async move { ws::save_everyone(&world).await };
        if let Err(error) = self.game.run(saving).await {
            tracing::error!(%error, "saving every session before the stop failed");
        }
        anyhow::bail!("the world tick has ended")
    }

    async fn send_everybody_away(&self) {
        let world = self.world.clone();
        let hang_up = async move { world.open().hang_up_without_saves() };
        let _ = self.game.run(hang_up).await;
        loop {
            let world = self.world.clone();
            let left = async move { world.open().owners.linked.is_empty() };
            // No answer: the game thread has ended.
            if self.game.run(left).await.unwrap_or(true) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}

/// Whether every character left the world.
fn nobody_left(world: &SharedWorld) -> bool {
    let world = world.open();
    world.owners.linked.is_empty() && world.owners.parked.is_empty() && world.online.is_empty()
}

/// Answer embedded flush requests until the server stops: a checkpoint
/// save of every live session, written to storage.
async fn serve_flush_requests(
    game: crate::game_thread::GameHandle,
    world: SharedWorld,
    mut requests: tokio::sync::mpsc::Receiver<
        tokio::sync::oneshot::Sender<std::result::Result<(), String>>,
    >,
) {
    while let Some(reply) = requests.recv().await {
        let started = std::time::Instant::now();
        let result = async {
            let world = world.clone();
            game.run(async move {
                crate::session::checkpoint::checkpoint_all(&world, Duration::from_secs(5)).await
            })
            .await?
        }
        .await;
        match &result {
            Ok(saved) => tracing::info!(
                saved,
                elapsed_ms = started.elapsed().as_millis() as u64,
                "embedded flush: every session saved"
            ),
            Err(error) => tracing::warn!("embedded flush failed: {error:#}"),
        }
        let _ = reply.send(result.map(|_| ()).map_err(|error| format!("{error:#}")));
    }
}

#[cfg(test)]
#[path = "runtime_watch_tests.rs"]
mod watch_tests;

#[cfg(test)]
mod debug_clock_tests {
    use super::*;

    #[tokio::test]
    async fn start_paused_is_rejected_before_production_server_initialization() {
        // Arrange: empty addresses/data must never be inspected by this gate.
        let config = ServerConfig {
            ws_plain_bind: String::new(),
            #[cfg(unix)]
            ws_unix_socket: None,
            #[cfg(unix)]
            admin_socket: None,
            data: PathBuf::new(),
            storage_url: String::new(),
            desktop_local: false,
            debug_simulation: false,
            debug_clock_unix_ms: None,
            debug_start_paused: true,
            debug_random_seed: None,
        };

        // Act
        let error = run_server(config).await.unwrap_err();

        // Assert
        assert_eq!(
            error.to_string(),
            "--debug-start-paused requires --debug-simulation"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn auth_blocking_caps_concurrent_password_hashes() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let active = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let mut handles = Vec::new();
        for _ in 0..32 {
            let active = Arc::clone(&active);
            let peak = Arc::clone(&peak);
            handles.push(tokio::spawn(async move {
                auth_blocking(move || {
                    let cur = active.fetch_add(1, Ordering::SeqCst) + 1;
                    peak.fetch_max(cur, Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(15));
                    active.fetch_sub(1, Ordering::SeqCst);
                    Ok(())
                })
                .await
            }));
        }
        for h in handles {
            h.await.unwrap().unwrap();
        }
        let max_seen = peak.load(Ordering::SeqCst);
        assert!(
            max_seen <= MAX_CONCURRENT_AUTH_HASHES,
            "auth_blocking exceeded concurrency cap: peak={max_seen}, cap={MAX_CONCURRENT_AUTH_HASHES}"
        );
        assert!(max_seen >= 2, "expected parallel execution up to cap");
    }
}
