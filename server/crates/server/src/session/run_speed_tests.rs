//! The owner's claimed Run speed must equal the server's `m_Speed`.
//!
//! Regression for a mounted level-80 character on 试炼幻境 whose client kept
//! claiming speed 1 while the server expected 4: every Run was refused
//! (`RecvSpcRun` speed check) and the local walker rubber-banded.

use super::*;
use crate::world::{MapInstance, World};
use std::path::Path;
use xlqy3_shared::proto::wrapper::xlqy3::proto::S2cWrapper;

const MAP: &str = "试炼幻境";
const POSITION: (u16, u16) = (6144, 7556);

fn data_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

fn starter_world() -> World {
    let data = data_dir();
    let skills = crate::skills::SkillCatalogue::load_required(&data).expect("skills");
    let mounts = crate::mounts::MountCatalogue::load(&data).expect("mounts");
    let task_ir = crate::task_ir::TaskIrCatalogue::load(&data).expect("task IR");
    let task_objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load_with_ir(&data, &task_ir)
            .expect("task objectives");
    let mut world = World::new(
        HashMap::new(),
        skills,
        crate::passability::PassabilityMap::new(),
        mounts,
    );
    world.data_mut().items = crate::items::ItemCatalogue::load(&data).expect("items");
    world.data_mut().task_ir = Some(task_ir);
    world.data_mut().task_objectives = task_objectives;
    crate::starter_pack::mount::install_test_rules(&mut world);
    let clock = engine_clock::controlled_clock_at(1_000_000);
    clock.pause().expect("pause clock");
    world.set_simulation_clock(clock);
    world.maps.insert(MAP.into(), MapInstance::new(MAP.into()));
    world
}

/// The real character-creation path (source newcomer script, starter pack
/// swap), then the opened 新手大礼包 with its 神器 mount and 雪刃虎 worn by a
/// level-80 三转 character, and mount sync.
fn new_starter(world: &World, mounted: bool) -> PlayerState {
    let spec = db::SourceCharacterCreationSpec {
        name: "afasdf".into(),
        source_gender: 0,
        source_portrait: 0,
        source_profession: 1,
        spawn_index: 0,
    };
    // Same steps as `db::prepare_source_character_with_onboarding` in
    // character creation.
    let mut player = db::build_source_character(&spec).expect("source constructor");
    apply_source_newcomer_onboarding(world, &mut player).expect("newcomer script");
    crate::starter_pack::replace_source_newcomer_equipment(&mut player).expect("starter swap");
    open_pack_and_wear_mount_and_pet(world, &mut player);
    world.data.mounts.synchronize_player(&mut player);
    // Login (`restore_player_for_session`) then the 试炼幻境 entry.
    crate::session::lifecycle::restore_player_for_session(
        world,
        &mut player,
        world.simulation_clock.now(),
    );
    player.map = MAP.into();
    (player.x, player.y) = POSITION;
    if mounted {
        // The outcome of an accepted SetMount on a standing player.
        player.mount_active = true;
        world.data.mounts.synchronize_player(&mut player);
        assert!(player.is_mounted(), "the starter mount must be rideable");
    }
    assert!(
        player.inventory.equip[9].is_some(),
        "the starter pet is worn"
    );
    player
}

fn open_pack_and_wear_mount_and_pet(world: &World, player: &mut PlayerState) {
    let slot = player
        .inventory
        .bag
        .iter()
        .position(|item| {
            item.as_ref()
                .is_some_and(|item| item.name == crate::starter_pack::PACK_ITEM)
        })
        .expect("starter pack") as u8;
    let intent = crate::inventory::ItemScriptUse {
        container: xlqy3_shared::models::ItemContainer::Bag,
        slot,
        selected_item: player.inventory.bag[usize::from(slot)].clone().unwrap(),
        script_file: r"\task\物品\新手大礼包.txt".into(),
        delay_ticks: 0,
    };
    let rules = crate::starter_pack::mount::MountRules::from_world(world).expect("mount rules");
    crate::starter_pack::open::open(player, &rules, &intent, &mut rand::thread_rng())
        .expect("open pack")
        .expect("room for the pack");
    // XLQY 3.0 starter pack no longer grants a free mount; grant a test mount
    // directly so mounted run-speed physics remain fully covered.
    let mount = rules.new_maxed(player.profession).expect("test mount");
    crate::inventory::receive_source_item(&mut player.inventory, rules.items, mount)
        .expect("place test mount in bag");
    player.asc_class = xlqy3_shared::models::AscClass::Third;
    let exp = xlqy3_shared::formulas::exp_for_next_level_at_class(79, 3);
    xlqy3_shared::formulas::add_exp(player, exp);
    assert_eq!(player.level, 80);
    for kind in [7, 8] {
        let slot = player
            .inventory
            .bag
            .iter()
            .position(|item| item.as_ref().is_some_and(|item| item.kind == kind))
            .expect("pack mount and pet") as u8;
        crate::equipment::equip_from_bag(
            player,
            &world.data.items,
            slot,
            crate::inventory::source_local_day(),
        )
        .expect("wear pack mount/pet");
    }
}

fn snapshot_speed(player: &PlayerState, world: &World) -> u8 {
    let frame = crate::snapshot::encode_world_snapshot(player, &[], None, &world.data, &[]);
    let wrapper = flatbuffers::size_prefixed_root::<S2cWrapper>(&frame).expect("wrapper");
    let speed = wrapper
        .msg_as_s2c_world_snapshot()
        .and_then(|snapshot| snapshot.char())
        .expect("snapshot char")
        .speed();
    u8::try_from(speed).expect("speed fits the Run field")
}

async fn state_update_speed(player: &PlayerState, world: &SharedWorld) -> u8 {
    match state_update(player, world).await {
        S2cMsg::StateUpdate { speed, .. } => speed,
        other => panic!("unexpected projection {other:?}"),
    }
}

async fn run(player: &mut PlayerState, world: &SharedWorld, speed: u8) -> Vec<S2cMsg> {
    let mut visibility = SessionVisibility::new(&player.name, MAP, player.x, player.y, &[]);
    let mut bytes = crate::session::Out::new();
    handle_msg(
        C2sMsg::Run {
            x: player.x,
            y: player.y,
            dest_x: 6368,
            dest_y: 7536,
            speed,
        },
        player,
        world,
        "invalid://no-storage",
        &mut bytes,
        &mut None,
        &mut visibility,
    )
    .await
    .expect("handle Run");
    let frames = crate::session::outgoing::game_messages(&bytes);
    frames
}

fn shared(world: World, player: &PlayerState) -> SharedWorld {
    let mut world = world;
    let now = world.simulation_clock.now();
    let epoch = world.movement_timer_epoch;
    let mut online = player.clone();
    movement::reset_runtime(&mut online, epoch, now);
    world.online.insert(player.name.clone(), online);
    crate::world::share(world)
}

async fn assert_client_speed_matches_server_and_run_is_accepted(mounted: bool) {
    // Arrange
    let world = starter_world();
    let mut player = new_starter(&world, mounted);
    movement::reset_runtime(
        &mut player,
        world.movement_timer_epoch,
        world.simulation_clock.now(),
    );
    let login_speed = snapshot_speed(&player, &world);
    let world = shared(world, &player);
    let projected_speed = state_update_speed(&player, &world).await;
    let authoritative = movement::authoritative_speed(&player);

    // Act: the client claims what the server projected to it.
    let frames = run(&mut player, &world, projected_speed).await;

    // Assert
    assert_eq!(login_speed, authoritative, "login snapshot speed");
    assert_eq!(projected_speed, authoritative, "StateUpdate speed");
    assert!(player.move_running, "Run refused: {frames:?}");
    assert_eq!(player.entity_state, EntityState::Run);
    assert!(
        !frames
            .iter()
            .any(|frame| matches!(frame, S2cMsg::MoveResult { accepted: false, .. })),
        "{frames:?}"
    );
}

#[tokio::test]
async fn unmounted_starter_on_trial_map_claims_the_server_speed_and_runs() {
    assert_client_speed_matches_server_and_run_is_accepted(false).await;
}

#[tokio::test]
async fn mounted_starter_on_trial_map_claims_the_server_speed_and_runs() {
    assert_client_speed_matches_server_and_run_is_accepted(true).await;
}

#[tokio::test]
async fn login_snapshot_carries_an_active_skill_speed_not_the_equipment_base() {
    // Arrange: a 减速 state (resulting speed 1) is live on the server.
    let world = starter_world();
    let mut player = new_starter(&world, false);
    player.effects.timers[crate::effects::TIMER_SPEED] = 1;
    player.effects.timers[crate::effects::TIMER_SPEED_TIME] = 5;

    // Act
    let speed = snapshot_speed(&player, &world);

    // Assert
    assert_eq!(speed, movement::authoritative_speed(&player));
    assert_eq!(speed, 1);
}

#[tokio::test]
async fn stale_speed_run_is_corrected_once_and_resyncs_the_owner_position() {
    // Arrange: the client still claims the expired slow's speed 1.
    let world = starter_world();
    let mut player = new_starter(&world, false);
    movement::reset_runtime(
        &mut player,
        world.movement_timer_epoch,
        world.simulation_clock.now(),
    );
    let world = shared(world, &player);

    // Act
    let frames = run(&mut player, &world, 1).await;

    // Assert: 速度 correction, then one authoritative position resync.
    assert!(!player.move_running);
    assert_eq!((player.x, player.y), POSITION);
    let speed = frames.iter().find_map(|frame| match frame {
        S2cMsg::StateUpdate { speed, .. } => Some(*speed),
        _ => None,
    });
    assert_eq!(speed, Some(movement::authoritative_speed(&player)));
    let resync = frames.iter().find_map(|frame| match frame {
        S2cMsg::MoveResult { x, y, accepted } => Some((*x, *y, *accepted)),
        _ => None,
    });
    assert_eq!(resync, Some((POSITION.0, POSITION.1, false)));
    let state_index = frames
        .iter()
        .position(|frame| matches!(frame, S2cMsg::StateUpdate { .. }))
        .unwrap();
    let resync_index = frames
        .iter()
        .position(|frame| matches!(frame, S2cMsg::MoveResult { .. }))
        .unwrap();
    assert!(
        state_index < resync_index,
        "speed must be adopted before the client re-plans"
    );
}
