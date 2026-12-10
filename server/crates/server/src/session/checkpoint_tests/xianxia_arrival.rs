//! 杭州城→仙霞岭 places the player at 25247,11263 (Trap/华东/杭州城/仙霞岭.txt
//! `Stand(25247,11263,1)`), inside 仙霞岭 Trap2 (Trap/华东/仙霞岭/杭州城.txt).
//!
//! Source trap rule (blade2/src/KmNpc.cpp:662-678, KmNpc::OnRun): the client
//! tests `KmMapTrap::Get(m_X, m_Y)` only when it has *reached* a path point;
//! the standing/arrival position is never tested. `KmMapPath::PlotRoute`
//! (blade2/src/KmMapPath.cpp:383-470) leaves the start cell out of the path, so
//! the first tested point is the centre of the first neighbouring 64x32 cell.
//! There is no edge detection and no arrival protection: a first step whose
//! cell centre is still inside the quad runs the trap, one whose centre is
//! outside does not. These tests take one step in each of the eight source
//! path directions from the real arrival point against the real catalogues.

use super::*;
use crate::teleport::SourcePortalCatalogue;
use std::path::Path;

const HANGZHOU: &str = "杭州城";
const XIANXIA: &str = "仙霞岭";
const HANGZHOU_TO_XIANXIA: &str = "portal/region/4405924c28bc4538fd87";
/// Inside 杭州城 Trap (portal/region/4405924c28bc4538fd87).
const HANGZHOU_PORTAL_POINT: (u16, u16) = (270, 19_038);
const XIANXIA_ARRIVAL: (u16, u16) = (25_247, 11_263);
/// Trap/华东/仙霞岭/杭州城.txt `Stand(436,18870,5)`.
const HANGZHOU_RETURN: (u16, u16) = (436, 18_870);

async fn arrive_at_xianxia_from_hangzhou() -> Fixture {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::load(&data),
        crate::mounts::MountCatalogue::default(),
    );
    world.data_mut().source_portals = SourcePortalCatalogue::load(&data).expect("source portals");
    let clock = controlled_clock_at(1_000_000);
    clock.pause().expect("pause arrival fixture clock");
    world.set_simulation_clock(clock.clone());
    for map in [HANGZHOU, XIANXIA] {
        world.maps.insert(map.into(), MapInstance::new(map.into()));
    }
    let mut player = PlayerState {
        name: "仙霞到达者".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: HANGZHOU.into(),
            x: HANGZHOU_PORTAL_POINT.0,
            y: HANGZHOU_PORTAL_POINT.1,
            ..Default::default()
        },
        derived: xlqy3_shared::models::DerivedStats {
            speed: 4,
            life_max: 100,
            ..Default::default()
        },
        pools: xlqy3_shared::models::PlayerPools {
            life: 100,
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: 10,
            ..Default::default()
        },
        actor: xlqy3_shared::models::ActorState {
            entity_state: EntityState::Stand,
            ..Default::default()
        },
        ..PlayerState::default()
    };
    movement::reset_runtime(&mut player, world.movement_timer_epoch, clock.now());
    world.online.insert(player.name.clone(), player.clone());
    let visibility = SessionVisibility::new(
        &player.name,
        HANGZHOU,
        player.location.x,
        player.location.y,
        &[],
    );
    let mut fixture = Fixture {
        player,
        world: crate::world::share(world),
        visibility,
    };
    let _ = send(
        &mut fixture,
        C2sMsg::UsePortal {
            portal_id: HANGZHOU_TO_XIANXIA.into(),
        },
    )
    .await;
    assert_eq!(
        (
            fixture.player.location.map.as_str(),
            fixture.player.location.x,
            fixture.player.location.y
        ),
        (XIANXIA, XIANXIA_ARRIVAL.0, XIANXIA_ARRIVAL.1),
        "杭州城→仙霞岭 arrival"
    );
    fixture
}

/// Source path point for the first neighbouring cell (`m_TileW/2`,
/// `m_TileH/2` of the 64x32 KmMapPath grid).
fn first_path_point(dx: i32, dy: i32) -> (u16, u16) {
    let cell_x = i32::from(XIANXIA_ARRIVAL.0) / 64 + dx;
    let cell_y = i32::from(XIANXIA_ARRIVAL.1) / 32 + dy;
    (
        u16::try_from(cell_x * 64 + 32).unwrap(),
        u16::try_from(cell_y * 32 + 16).unwrap(),
    )
}

/// Arrive, start a run toward a far point in that direction, and report the
/// first reached path point. Returns the map and position afterwards.
async fn first_step(dx: i32, dy: i32) -> (String, u16, u16) {
    let mut f = arrive_at_xianxia_from_hangzhou().await;
    let point = first_path_point(dx, dy);
    let speed = movement::authoritative_speed(&f.player);
    let far = |origin: u16, delta: i32| u16::try_from(i32::from(origin) + delta * 640).unwrap();
    let _ = send(
        &mut f,
        C2sMsg::Run {
            x: XIANXIA_ARRIVAL.0,
            y: XIANXIA_ARRIVAL.1,
            dest_x: far(XIANXIA_ARRIVAL.0, dx),
            dest_y: far(XIANXIA_ARRIVAL.1, dy),
            speed,
        },
    )
    .await;
    assert!(f.player.motion.move_running, "arrival run starts");
    let _ = move_to(&mut f, point.0, point.1).await;
    (
        f.player.location.map.clone(),
        f.player.location.x,
        f.player.location.y,
    )
}

async fn assert_first_step_stays(dx: i32, dy: i32) {
    // Act
    let after = first_step(dx, dy).await;

    // Assert
    let point = first_path_point(dx, dy);
    assert_eq!(after, (XIANXIA.to_string(), point.0, point.1));
}

async fn assert_first_step_returns_to_hangzhou(dx: i32, dy: i32) {
    // Act
    let after = first_step(dx, dy).await;

    // Assert
    assert_eq!(
        after,
        (HANGZHOU.to_string(), HANGZHOU_RETURN.0, HANGZHOU_RETURN.1)
    );
}

#[test]
fn xianxia_arrival_point_lies_inside_the_return_to_hangzhou_trap() {
    // Arrange
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let passability = crate::passability::PassabilityMap::load(&data);

    // Act
    let script = passability.client_trap_script_at(XIANXIA, XIANXIA_ARRIVAL.0, XIANXIA_ARRIVAL.1);

    // Assert
    assert_eq!(script, Some(r"\trap\华东\仙霞岭\杭州城.txt"));
}

#[tokio::test]
async fn first_step_north_west_from_xianxia_arrival_stays_on_xianxia() {
    assert_first_step_stays(-1, -1).await;
}

#[tokio::test]
async fn first_step_north_from_xianxia_arrival_stays_on_xianxia() {
    assert_first_step_stays(0, -1).await;
}

#[tokio::test]
async fn first_step_west_from_xianxia_arrival_stays_on_xianxia() {
    assert_first_step_stays(-1, 0).await;
}

#[tokio::test]
async fn first_step_south_west_from_xianxia_arrival_stays_on_xianxia() {
    assert_first_step_stays(-1, 1).await;
}

#[tokio::test]
async fn first_step_north_east_from_xianxia_arrival_returns_to_hangzhou() {
    assert_first_step_returns_to_hangzhou(1, -1).await;
}

#[tokio::test]
async fn first_step_east_from_xianxia_arrival_returns_to_hangzhou() {
    assert_first_step_returns_to_hangzhou(1, 0).await;
}

#[tokio::test]
async fn first_step_south_from_xianxia_arrival_returns_to_hangzhou() {
    assert_first_step_returns_to_hangzhou(0, 1).await;
}

#[tokio::test]
async fn first_step_south_east_from_xianxia_arrival_returns_to_hangzhou() {
    assert_first_step_returns_to_hangzhou(1, 1).await;
}
