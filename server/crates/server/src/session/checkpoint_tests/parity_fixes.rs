//! Parity review M1 and M8: the rejected-checkpoint stand round trip, the
//! source's missing map-obstacle check for manual checkpoints, and map traps
//! reached by an accepted path point (KmNpc::OnRun / KmMapTrap::Get).

use super::*;
use crate::{passability::MAP_OBST, teleport::SourcePortalCatalogue};

const TRAP_POINT: (u16, u16) = (704, 320);
const TRAP_DESTINATION_MAP: &str = "checkpoint-trap-destination";

async fn install_trap(fixture: &Fixture) {
    // The selected client's own .map trap decides the hit (RecvRunScript); a
    // server region with the same script keeps the typed transition.
    const QUAD: [[i32; 2]; 4] = [[704, 288], [672, 320], [704, 352], [736, 320]];
    const SCRIPT: &str = "\\trap\\test\\checkpoint-trap.txt";
    let mut world = fixture.world.lease().await;
    world.data_mut().source_portals = SourcePortalCatalogue::test_region(
        "portal/region/checkpoint-trap",
        MAP,
        QUAD,
        TRAP_DESTINATION_MAP,
        1_000,
        900,
        3,
        0,
    )
    .with_region_script(SCRIPT);
    world
        .data_mut()
        .passability
        .insert_test_client_trap(MAP, QUAD, SCRIPT);
    world.maps.insert(
        TRAP_DESTINATION_MAP.into(),
        MapInstance::new(TRAP_DESTINATION_MAP.into()),
    );
}

fn drain_player_stands(receiver: &mut tokio::sync::broadcast::Receiver<S2cMsg>) -> Vec<(u16, u16)> {
    let mut stands = Vec::new();
    while let Ok(message) = receiver.try_recv() {
        if let S2cMsg::PlayerStand { x, y, .. } = message {
            stands.push((x, y));
        }
    }
    stands
}

#[tokio::test]
async fn manual_rejected_checkpoint_leaves_the_stand_broadcast_to_the_client_dostand() {
    // Arrange
    let mut f = fixture();
    start_run(&mut f).await;
    let mut observer = f.world.lease().await.maps[MAP].observe();

    // Act
    let frames = move_to(&mut f, FAR.0, FAR.1).await;

    // Assert: RecvSpcPos only corrects; the client's DoStand sends the stand.
    assert_eq!(move_result(&frames), Some((START.0, START.1, false)));
    assert!(f.player.move_running);
    assert!(drain_player_stands(&mut observer).is_empty());
}

#[tokio::test]
async fn client_stand_after_rejected_checkpoint_stops_the_run_and_broadcasts_player_stand() {
    // Arrange
    let mut f = fixture();
    start_run(&mut f).await;
    let rejected = move_result(&move_to(&mut f, FAR.0, FAR.1).await);
    assert_eq!(rejected, Some((START.0, START.1, false)));
    let mut observer = f.world.lease().await.maps[MAP].observe();

    // Act
    let _ = send(
        &mut f,
        C2sMsg::Stand {
            x: START.0,
            y: START.1,
            direction: 2,
            appearance_action: 0,
            contact_name: String::new(),
        },
    )
    .await;

    // Assert
    assert!(!f.player.move_running);
    assert_eq!(f.player.entity_state, EntityState::Stand);
    assert_eq!((f.player.x, f.player.y), START);
    assert_eq!(drain_player_stands(&mut observer), vec![START]);
    let world = f.world.lease().await;
    assert!(!world.online[&f.player.name].move_running);
    assert_eq!(
        world.online[&f.player.name].entity_state,
        EntityState::Stand
    );
}

#[tokio::test]
async fn manual_checkpoint_on_a_map_obstacle_is_accepted_like_source_recv_spc_pos() {
    // Arrange
    let mut f = fixture();
    let mut values = vec![0; 64 * 64];
    values[usize::from(START.1 / 32) * 64 + usize::from((START.0 + 64) / 64)] = MAP_OBST;
    f.world
        .lease()
        .await
        .data_mut()
        .passability
        .insert_test_map(MAP, 64, 64, values);
    assert!(!f
        .world
        .lease()
        .await
        .data
        .passability
        .is_passable(MAP, START.0 + 64, START.1, false));
    start_run(&mut f).await;

    // Act
    let frames = move_to(&mut f, START.0 + 64, START.1).await;

    // Assert
    assert_eq!(move_result(&frames), Some((START.0 + 64, START.1, true)));
    assert_eq!((f.player.x, f.player.y), (START.0 + 64, START.1));
}

#[tokio::test]
async fn accepted_checkpoint_inside_a_transition_trap_stands_and_teleports() {
    // Arrange
    let mut f = fixture();
    install_trap(&f).await;
    start_run(&mut f).await;

    // Act
    let frames = move_to(&mut f, TRAP_POINT.0, TRAP_POINT.1).await;

    // Assert
    let move_results = frames
        .iter()
        .filter_map(|frame| match frame {
            S2cMsg::MoveResult { x, y, accepted } => Some((*x, *y, *accepted)),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        move_results,
        vec![
            (TRAP_POINT.0, TRAP_POINT.1, true),
            (TRAP_POINT.0, TRAP_POINT.1, false),
        ]
    );
    assert!(frames.iter().any(|frame| matches!(
        frame,
        S2cMsg::EnterMap { map_id, .. } if map_id == TRAP_DESTINATION_MAP
    )));
    assert_eq!(f.player.map, TRAP_DESTINATION_MAP);
    assert_eq!((f.player.x, f.player.y), (1_000, 900));
}

#[tokio::test]
async fn accepted_checkpoint_outside_every_trap_keeps_the_player_on_the_map() {
    // Arrange
    let mut f = fixture();
    install_trap(&f).await;
    start_run(&mut f).await;

    // Act
    let frames = move_to(&mut f, START.0 + 16, START.1).await;

    // Assert
    assert_eq!(move_result(&frames), Some((START.0 + 16, START.1, true)));
    assert!(!frames
        .iter()
        .any(|frame| matches!(frame, S2cMsg::EnterMap { .. })));
    assert_eq!(f.player.map, MAP);
}

#[tokio::test]
async fn a_portal_ends_the_open_dialogue() {
    // Arrange
    let mut f = fixture();
    install_trap(&f).await;
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    f.world.lease().await.data_mut().task_ir =
        Some(crate::task_ir::TaskIrCatalogue::load(&data).expect("selected task IR"));
    (f.player.x, f.player.y) = TRAP_POINT;
    let life = f.player.life;
    (f.player.dead, f.player.life) = (true, 0);
    f.world
        .lease()
        .await
        .online
        .insert(f.player.name.clone(), f.player.clone());
    let (publication, _) = begin_source_player_death_dialogue(&mut f.player, &f.world)
        .await
        .expect("a dialogue");
    publication.publish(&f.world).await;
    (f.player.dead, f.player.life) = (false, life);
    f.world
        .lease()
        .await
        .online
        .insert(f.player.name.clone(), f.player.clone());

    // Act
    let portal_id = "portal/region/checkpoint-trap".into();
    let _ = send(&mut f, C2sMsg::UsePortal { portal_id }).await;

    // Assert
    assert_eq!(f.player.map, TRAP_DESTINATION_MAP);
    assert!(!f
        .world
        .lease()
        .await
        .task_dialogues
        .contains_key(&f.player.name));
}
