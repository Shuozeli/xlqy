use super::*;
use std::collections::HashSet;
use xlqy3_shared::models::{ActionResultKind, C2sMsg};

async fn command(f: &mut Fixture, msg: C2sMsg) -> Vec<u8> {
    let mut response = crate::session::Out::new();
    let mut visibility = crate::world::SessionVisibility::new(
        &f.player.name,
        &f.player.location.map,
        f.player.location.x,
        f.player.location.y,
        &[],
    );
    session::handle_msg_inner(
        msg,
        session::CommandOrigin::Client,
        &mut f.player,
        &f.world,
        &mut response,
        &mut None,
        &mut visibility,
        &mut vec![],
        &mut vec![],
        &mut vec![],
        &mut vec![],
        &mut vec![],
        &mut vec![],
        &mut vec![],
        &HashMap::new(),
        &HashSet::new(),
        &mut vec![],
    )
    .await
    .unwrap();
    crate::session::outgoing::wire_bytes(&response)
}

#[tokio::test]
async fn ordinary_commands_cannot_run_attack_or_recast_during_the_actor_tail() {
    for operation in ["run", "attack", "skill"] {
        // Arrange
        let mut f = fixture();
        release(&mut f).await;
        let msg = match operation {
            "run" => C2sMsg::Run {
                x: 100,
                y: 100,
                dest_x: 200,
                dest_y: 100,
                speed: crate::movement::authoritative_speed(&f.player),
            },
            "attack" => C2sMsg::Attack {
                target_id: "not-required-before-state-gate".into(),
            },
            _ => C2sMsg::UseSkill {
                skill_id: f.cast.skill_id.clone(),
                skill_name: String::new(),
                target_type: 0,
                target_id: String::new(),
                target_x: 100,
                target_y: 100,
                client_action_id: 12,
            },
        };
        // Act
        let response = command(&mut f, msg).await;
        // Assert
        let size = u32::from_le_bytes(response[..4].try_into().unwrap()) as usize;
        let message = decode_s2c(&response[..size + 4]).unwrap();
        assert!(
            matches!(
                message,
                S2cMsg::MoveResult {
                    accepted: false,
                    ..
                } | S2cMsg::ActionResult {
                    result: ActionResultKind::Rejected,
                    ..
                }
            ),
            "{message:?}"
        );
        assert_eq!(f.player.actor.entity_state, EntityState::Magic);
        assert!(!f.player.motion.move_running);
        assert!(f.player.cast.skill_release_tail.is_some());
        assert_eq!(f.player.pools.mana, 986);
        assert_eq!(f.player.skills[0].cooldown_ticks, 150);
    }
}

#[tokio::test]
async fn normal_stand_handler_is_an_explicit_source_override_not_a_rejected_run() {
    // Arrange
    let mut f = fixture();
    release(&mut f).await;
    let msg = C2sMsg::Stand {
        x: 100,
        y: 100,
        direction: 2,
        appearance_action: 0,
        contact_name: String::new(),
    };
    // Act
    command(&mut f, msg).await;
    // Assert
    assert_eq!(f.player.actor.entity_state, EntityState::Stand);
    assert!(f.player.cast.skill_release_tail.is_none());
    assert_eq!(f.player.pools.mana, 986);
}

#[tokio::test]
async fn original_on_normal_observes_released_magic_as_busy_not_as_idle() {
    // Arrange
    let mut f = fixture();
    release(&mut f).await;
    // Act
    let world = f.world.lease().await;
    let observation = crate::assistant::observe_world(&f.player, &world);
    // Assert
    assert!(observation.player.casting_or_gathering);
    assert!(!observation.player.cast_prepared);
}
