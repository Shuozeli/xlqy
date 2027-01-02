//! 跳杀: a jump only moves the jumper through its checkpoints, which is what
//! makes a queued monster hit (snapshotted at the old position) miss.

use super::*;
use crate::effects::{TIMER_FAINT, TIMER_FIXUP};
use crate::session::{advance_npc_hit, handle_msg};
use crate::skills::{SkillCatalogue, SkillLevel, SkillTemplate};
use crate::world::{NpcAggroHit, NpcAttackKind, SessionVisibility};
use std::{collections::HashMap, sync::Arc};
use xlqy3_shared::models::*;

const MAP: &str = "跳跃测试地图";
const BOLT: &str = "怪物/雷击";
const COLS: usize = 40;
const ROWS: usize = 40;

fn bolt_skill() -> SkillTemplate {
    SkillTemplate {
        id: BOLT.into(),
        name: "雷击".into(),
        description: String::new(),
        profession: String::new(),
        school: String::new(),
        func: "1".into(),
        func_name: String::new(),
        kind: 0,
        target: String::new(),
        target_code: String::new(),
        wu_xing: "NONE".into(),
        req_profession: String::new(),
        max_level: 10,
        damage_cap: 0,
        damage_hits: 0,
        attack_range: 128,
        move_code: 0,
        move_type: String::new(),
        direction: 1,
        position: 0,
        follow: 0,
        cast_action: 0,
        appendable: 0,
        unlock: Default::default(),
        runtime_base: SkillLevel::default(),
        levels: vec![SkillLevel::default()],
        anim_timing: Default::default(),
        semantic: Default::default(),
    }
}

fn player() -> PlayerState {
    PlayerState {
        name: "跳杀者".into(),
        map: MAP.into(),
        x: 320,
        y: 320,
        speed: 5,
        life: 1_000,
        life_max: 1_000,
        thew: 100,
        thew_max: 100,
        mana: 100,
        mana_max: 100,
        entity_state: EntityState::Stand,
        ..Default::default()
    }
}

/// Open 40x40-cell map; `wall` marks one map-obstacle cell (col, row).
async fn world(player: &PlayerState, wall: Option<(usize, usize)>) -> SharedWorld {
    let mut skills = SkillCatalogue::default();
    let bolt = bolt_skill();
    skills.by_id.insert(bolt.id.clone(), bolt);
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let mut grid = vec![0u16; COLS * ROWS];
    if let Some((col, row)) = wall {
        grid[row * COLS + col] = crate::passability::MAP_OBST;
    }
    let mut passability = crate::passability::PassabilityMap::new();
    passability.insert_test_map(MAP, COLS, ROWS, grid);
    let mut world = World::new(
        HashMap::new(),
        skills,
        passability,
        crate::mounts::MountCatalogue::load(&data).unwrap(),
    );
    world.data_mut().items = crate::items::ItemCatalogue::load(&data).unwrap();
    let clock = engine_clock::controlled_clock_at(1_000_000);
    clock.pause().unwrap();
    world.set_simulation_clock(clock);
    world.data_mut().npc_templates.insert(
        "首领".into(),
        Arc::new(NpcTemplate {
            name: "首领".into(),
            source_class: 4,
            life_max: 10_000,
            level: 30,
            phys_atk: 200,
            accuracy: 50,
            magic_level: 1,
            ..Default::default()
        }),
    );
    world.spawn_map(MAP, &[("首领".into(), 1, 400, 320)]);
    let mut online = player.clone();
    let (epoch, now) = (world.movement_timer_epoch, world.simulation_clock.now());
    crate::movement::reset_runtime(&mut online, epoch, now);
    world.online.insert(player.name.clone(), online);
    crate::world::share(world)
}

/// The boss hit as queued at its start: the target position is snapshotted.
async fn queued_hit(player: &PlayerState, world: &SharedWorld, kind: NpcAttackKind) -> NpcAggroHit {
    let npc_id = world.lease().await.maps[MAP].npcs[0].id.clone();
    NpcAggroHit {
        map_id: MAP.into(),
        npc_id,
        npc_name: "首领".into(),
        target_player: player.name.clone(),
        target_kind: NpcTargetKind::Player,
        target_entity_id: crate::world::player_entity_id(&player.name),
        attack_kind: kind,
        ability: if kind == NpcAttackKind::Magic {
            BOLT.into()
        } else {
            String::new()
        },
        target_origin_x: player.x,
        target_origin_y: player.y,
    }
}

async fn resolve(player: &mut PlayerState, world: &SharedWorld, hit: NpcAggroHit) -> i32 {
    let before = player.life;
    let mut revision = 0;
    advance_npc_hit("jump-test", &mut revision, player, world, "", hit)
        .await
        .unwrap();
    before - player.life
}

async fn send(player: &mut PlayerState, world: &SharedWorld, msg: C2sMsg) -> Vec<S2cMsg> {
    let mut visibility = SessionVisibility::new(&player.name, MAP, player.x, player.y, &[]);
    let mut bytes = crate::session::Out::new();
    handle_msg(
        msg,
        player,
        world,
        "invalid://no-storage",
        &mut bytes,
        &mut None,
        &mut visibility,
    )
    .await
    .unwrap();
    decode_frames(&bytes)
}

fn decode_frames(bytes: &crate::session::Out) -> Vec<S2cMsg> {
    crate::session::outgoing::game_messages(bytes)
}

fn drain(receiver: &mut tokio::sync::broadcast::Receiver<S2cMsg>) -> Vec<S2cMsg> {
    std::iter::from_fn(|| receiver.try_recv().ok()).collect()
}

fn jump(dest_x: u16, dest_y: u16) -> C2sMsg {
    C2sMsg::Jump {
        x: 320,
        y: 320,
        dest_x,
        dest_y,
    }
}

fn checkpoint(dest_x: u16, dest_y: u16) -> C2sMsg {
    C2sMsg::Move { dest_x, dest_y }
}

fn rejected(messages: &[S2cMsg]) -> bool {
    messages.iter().any(|message| {
        matches!(
            message,
            S2cMsg::MoveResult {
                accepted: false,
                ..
            }
        )
    })
}

/// Jump 200 units east with the source 64-unit checkpoint cadence.
async fn jump_east(player: &mut PlayerState, world: &SharedWorld) {
    send(player, world, jump(520, 320)).await;
    for x in [395, 470, 495] {
        send(player, world, checkpoint(x, 320)).await;
    }
}

#[tokio::test]
async fn jumping_out_of_a_queued_physical_hit_avoids_its_damage() {
    // Arrange
    let mut player = player();
    let world = world(&player, None).await;
    let hit = queued_hit(&player, &world, NpcAttackKind::Physical).await;
    jump_east(&mut player, &world).await;

    // Act
    let damage = resolve(&mut player, &world, hit).await;

    // Assert
    assert_eq!((player.x, player.y), (495, 320));
    assert_eq!(damage, 0);
}

#[tokio::test]
async fn standing_still_takes_the_same_queued_physical_hit() {
    // Arrange
    let mut player = player();
    let world = world(&player, None).await;
    let hit = queued_hit(&player, &world, NpcAttackKind::Physical).await;

    // Act
    let damage = resolve(&mut player, &world, hit).await;

    // Assert
    assert!(damage > 0);
}

#[tokio::test]
async fn jumping_beyond_the_skill_range_avoids_a_queued_magic_hit() {
    // Arrange: the bolt reaches 128 x / 64 y from its snapshot.
    let mut player = player();
    let world = world(&player, None).await;
    let hit = queued_hit(&player, &world, NpcAttackKind::Magic).await;
    jump_east(&mut player, &world).await;

    // Act
    let damage = resolve(&mut player, &world, hit).await;

    // Assert
    assert_eq!(damage, 0);
}

#[tokio::test]
async fn jumping_inside_the_skill_range_still_takes_a_queued_magic_hit() {
    // Arrange
    let mut player = player();
    let world = world(&player, None).await;
    let hit = queued_hit(&player, &world, NpcAttackKind::Magic).await;
    send(&mut player, &world, jump(420, 320)).await;
    send(&mut player, &world, checkpoint(420, 320)).await;

    // Act
    let damage = resolve(&mut player, &world, hit).await;

    // Assert
    assert_eq!(player.x, 420);
    assert!(damage > 0);
}

#[tokio::test]
async fn accepted_jump_spends_stamina_broadcasts_and_does_not_teleport() {
    // Arrange
    let mut player = player();
    let world = world(&player, None).await;
    let mut broadcasts = world.lease().await.maps[MAP].observe();

    // Act
    send(&mut player, &world, jump(520, 320)).await;

    // Assert
    assert_eq!(player.entity_state, EntityState::Jump);
    assert_eq!(player.thew, 80);
    assert_eq!((player.x, player.y), (320, 320));
    assert!(drain(&mut broadcasts).iter().any(|message| matches!(
        message,
        S2cMsg::PlayerJump {
            from_x: 320,
            from_y: 320,
            to_x: 520,
            to_y: 320,
            ..
        }
    )));
}

#[tokio::test]
async fn jump_requests_breaking_a_source_rule_are_refused() {
    let cases: [(&str, fn(&mut PlayerState), C2sMsg); 6] = [
        ("beyond 500", |_| {}, jump(320, 600)),
        ("low stamina", |p| p.thew = 19, jump(520, 320)),
        (
            "rooted",
            |p| p.effects.timers[TIMER_FIXUP] = 2,
            jump(520, 320),
        ),
        (
            "stunned",
            |p| p.effects.timers[TIMER_FAINT] = 2,
            jump(520, 320),
        ),
        (
            "transformed",
            |p| p.cloth_appearance = 0x0300,
            jump(520, 320),
        ),
        (
            "sitting",
            |p| p.entity_state = EntityState::Sit,
            jump(520, 320),
        ),
    ];
    for (label, setup, request) in cases {
        // Arrange
        let mut player = player();
        setup(&mut player);
        let world = world(&player, None).await;

        // Act
        let messages = send(&mut player, &world, request).await;

        // Assert
        assert_ne!(player.entity_state, EntityState::Jump, "{label}");
        assert!(rejected(&messages), "{label}");
    }
}

#[tokio::test]
async fn low_stamina_refusal_uses_the_source_text() {
    // Arrange
    let mut player = player();
    player.thew = 5;
    let world = world(&player, None).await;

    // Act
    let messages = send(&mut player, &world, jump(520, 320)).await;

    // Assert
    assert!(messages
        .iter()
        .any(|m| matches!(m, S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. } if text == "体力不足")));
    assert_eq!(player.thew, 5);
}

#[tokio::test]
async fn mounted_players_cannot_jump() {
    // Arrange
    let mut player = player();
    player.mount_active = true;
    player.mount_id = 1;
    player.inventory.equip[8] = Some(Default::default());
    let world = world(&player, None).await;
    let now = world.lease().await.simulation_clock.now();

    // Act
    let decision = validate(&player, &*world.lease().await, (320, 320), (520, 320), now);

    // Assert
    assert_eq!(decision, Err(Rejection::Mounted));
}

#[tokio::test]
async fn a_second_jump_inside_three_seconds_is_refused() {
    // Arrange
    let mut player = player();
    let world = world(&player, None).await;
    jump_east(&mut player, &world).await;
    world
        .lease()
        .await
        .simulation_clock
        .advance(Duration::from_millis(1_500))
        .unwrap();
    send(&mut player, &world, checkpoint(495, 320)).await;
    player.entity_state = EntityState::Stand;

    // Act
    let messages = send(
        &mut player,
        &world,
        C2sMsg::Jump {
            x: 495,
            y: 320,
            dest_x: 620,
            dest_y: 320,
        },
    )
    .await;

    // Assert
    assert!(rejected(&messages));
    assert_eq!((player.x, player.thew), (495, 80));
}

#[tokio::test]
async fn a_wall_on_the_path_refuses_the_jump() {
    // Arrange: cell (6, 10) covers x 384..448, y 320..352.
    let mut player = player();
    let world = world(&player, Some((6, 10))).await;

    // Act
    let messages = send(&mut player, &world, jump(520, 320)).await;

    // Assert
    assert!(rejected(&messages));
    assert_eq!(player.entity_state, EntityState::Stand);
}

#[tokio::test]
async fn an_off_line_checkpoint_stands_the_jumper_and_broadcasts_it() {
    // Arrange
    let mut player = player();
    let world = world(&player, None).await;
    send(&mut player, &world, jump(520, 320)).await;
    let mut broadcasts = world.lease().await.maps[MAP].observe();

    // Act
    let messages = send(&mut player, &world, checkpoint(395, 360)).await;

    // Assert
    assert!(rejected(&messages));
    assert_eq!((player.x, player.y), (320, 320));
    assert_eq!(player.entity_state, EntityState::Stand);
    assert!(drain(&mut broadcasts)
        .iter()
        .any(|message| matches!(message, S2cMsg::PlayerStand { x: 320, y: 320, .. })));
}

#[tokio::test]
async fn a_checkpoint_delayed_by_a_slow_frame_still_lands() {
    // Arrange
    let mut player = player();
    let world = world(&player, None).await;
    send(&mut player, &world, jump(520, 320)).await;
    send(&mut player, &world, checkpoint(395, 320)).await;
    world
        .lease()
        .await
        .simulation_clock
        .advance(Duration::from_millis(1_100))
        .unwrap();

    // Act
    let messages = send(&mut player, &world, checkpoint(470, 320)).await;

    // Assert
    assert!(!rejected(&messages));
    assert_eq!(player.x, 470);
}

#[test]
fn a_landed_flight_stands_one_second_after_take_off() {
    // Arrange
    let now = Instant::now();
    let mut player = player();
    begin(&mut player, (320, 320), (520, 320), 200, now);
    player.x = 495;

    // Act
    let correction = expire_on_open_ground(&mut player, now + Duration::from_millis(1_001));

    // Assert
    assert_eq!(player.entity_state, EntityState::Stand);
    assert!(correction.is_none());
}

#[tokio::test]
async fn a_late_checkpoint_is_rolled_back() {
    // Arrange
    let mut player = player();
    let world = world(&player, None).await;
    send(&mut player, &world, jump(520, 320)).await;
    send(&mut player, &world, checkpoint(395, 320)).await;
    world
        .lease()
        .await
        .simulation_clock
        .advance(Duration::from_millis(2_100))
        .unwrap();

    // Act
    let messages = send(&mut player, &world, checkpoint(470, 320)).await;

    // Assert
    assert!(rejected(&messages));
    assert_eq!(player.x, 395);
}

#[tokio::test]
async fn a_checkpoint_past_the_landing_point_is_rolled_back() {
    // Arrange
    let mut player = player();
    let world = world(&player, None).await;
    send(&mut player, &world, jump(420, 320)).await;

    // Act
    let messages = send(&mut player, &world, checkpoint(440, 320)).await;

    // Assert
    assert!(rejected(&messages));
    assert_eq!(player.x, 320);
}

#[test]
fn the_flight_ends_in_stand_after_its_deadline() {
    // Arrange
    let now = Instant::now();
    let mut player = player();
    begin(&mut player, (320, 320), (520, 320), 200, now);
    accept_checkpoint(&mut player, (395, 320), now).unwrap();
    player.x = 395;

    // Act
    let correction = expire_on_open_ground(
        &mut player,
        now + FLIGHT_DEADLINE + Duration::from_millis(1),
    );

    // Assert
    assert_eq!(player.entity_state, EntityState::Stand);
    assert!(player.jump.flight.is_none());
    assert!(matches!(
        correction,
        Some(S2cMsg::MoveResult {
            x: 395,
            accepted: false,
            ..
        })
    ));
}

#[test]
fn a_landed_flight_ends_without_a_correction() {
    // Arrange
    let now = Instant::now();
    let mut player = player();
    begin(&mut player, (320, 320), (520, 320), 200, now);
    player.x = 495;

    // Act
    let correction = expire_on_open_ground(
        &mut player,
        now + FLIGHT_DEADLINE + Duration::from_millis(1),
    );

    // Assert
    assert_eq!(player.entity_state, EntityState::Stand);
    assert!(correction.is_none());
}

#[test]
fn the_flight_continues_before_its_deadline() {
    // Arrange
    let now = Instant::now();
    let mut player = player();
    begin(&mut player, (320, 320), (520, 320), 200, now);

    // Act
    let correction = expire_on_open_ground(&mut player, now + Duration::from_millis(500));

    // Assert
    assert_eq!(player.entity_state, EntityState::Jump);
    assert!(correction.is_none());
}

#[tokio::test]
async fn a_refused_jump_while_running_stands_and_broadcasts_it() {
    // Arrange
    let mut player = player();
    player.thew = 0;
    let world = world(&player, None).await;
    let speed = crate::movement::authoritative_speed(&player);
    let run = C2sMsg::Run {
        x: 320,
        y: 320,
        dest_x: 700,
        dest_y: 320,
        speed,
    };
    send(&mut player, &world, run).await;
    let mut broadcasts = world.lease().await.maps[MAP].observe();

    // Act
    let messages = send(&mut player, &world, jump(520, 320)).await;

    // Assert
    assert!(rejected(&messages));
    assert_eq!(player.entity_state, EntityState::Stand);
    assert!(drain(&mut broadcasts)
        .iter()
        .any(|message| matches!(message, S2cMsg::PlayerStand { x: 320, .. })));
}

#[tokio::test]
async fn jump_checks_actual_landing_but_allows_leaving_an_isolated_cell() {
    let shared = world(&player(), None).await;
    let mut world = shared.lease().await;
    let mut grid = vec![0; COLS * ROWS];
    for row in 9..=11 {
        for col in 7..=9 {
            if (col, row) != (8, 10) {
                grid[row * COLS + col] = crate::passability::LOW_OBST;
            }
        }
    }
    world.data_mut().passability.insert_test_map(MAP, COLS, ROWS, grid);
    let blocked = |from, to| path_blocked(&world, MAP, (from, 320), (to, 320));
    assert!(blocked(320, 640)); // cursor on shore, actual landing in water
    assert!(blocked(320, 570)); // isolated cell
    assert!(!blocked(570, 320));
    assert!(!blocked(320, 720)); // clears the entire barrier
}

fn expire_on_open_ground(player: &mut PlayerState, now: Instant) -> Option<S2cMsg> {
    expire(player, now, &crate::passability::PassabilityMap::new())
}

#[test]
fn a_lost_landing_checkpoint_cannot_leave_the_jumper_on_water() {
    let mut grid = vec![0; COLS * ROWS];
    grid[10 * COLS + 6] = crate::passability::LOW_OBST;
    let mut map = crate::passability::PassabilityMap::new();
    map.insert_test_map(MAP, COLS, ROWS, grid);
    let now = Instant::now();
    let mut player = player();
    begin(&mut player, (320, 320), (520, 320), 200, now);
    accept_checkpoint(&mut player, (395, 320), now).unwrap();
    player.x = 395;
    let reply = expire(&mut player, now + FLIGHT_DEADLINE + Duration::from_millis(1), &map);
    assert_eq!((player.x, player.y), (320, 320));
    assert!(matches!(reply, Some(S2cMsg::MoveResult { x: 320, y: 320, accepted: false })));
}

#[tokio::test]
async fn saving_mid_jump_does_not_strand_the_player_or_interrupt_the_live_flight() {
    let mut actor = player();
    let shared = world(&actor, None).await;
    let mut grid = vec![0; COLS * ROWS];
    grid[10 * COLS + 6] = crate::passability::LOW_OBST;
    shared.lease().await.data_mut().passability.insert_test_map(MAP, COLS, ROWS, grid);
    send(&mut actor, &shared, jump(520, 320)).await;
    send(&mut actor, &shared, checkpoint(395, 320)).await;
    let saved = crate::session::lifecycle::player_for_disconnect_save(&*shared.lease().await, &actor);
    assert_eq!((saved.x, saved.y), (320, 320));
    assert_eq!((actor.x, actor.y), (395, 320));
    send(&mut actor, &shared, checkpoint(470, 320)).await;
    send(&mut actor, &shared, checkpoint(495, 320)).await;
    assert_eq!((actor.x, actor.y), (495, 320));
}

#[tokio::test]
async fn server_validates_the_same_island_routes_as_client_prediction() {
    mod cases {
        include!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tools/test_fixtures/jump_routes.rs"));
    }
    let shared = world(&player(), None).await;
    let mut world = shared.lease().await;
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    world.data_mut().passability = crate::passability::PassabilityMap::load(&data);
    assert_eq!(cases::ROUTES.len(), 31);
    for &(name, _, _, _, from, bank, aim) in cases::ROUTES {
        assert_eq!(path_blocked(&world, name, from, bank), bank != aim, "{name}");
        assert!(!path_blocked(&world, name, from, aim), "{name}");
        let (x, y) = xlqy3_shared::jump::source_landing(from, aim);
        assert_eq!((x / 64, y / 32), (bank.0 / 64, bank.1 / 32), "{name}");
    }
}
