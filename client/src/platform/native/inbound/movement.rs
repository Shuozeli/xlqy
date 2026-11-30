//! Source-compatible Run/Stand/Sit projection for the native actor renderer.

use bevy::prelude::Vec2;
use xlqy_core::{MapCoord, WorldSnapshot};

use crate::{
    MovementTransportEvent, PendingActorAction, FBS_WORLD, MOVEMENT_TRANSPORT_INBOX, PENDING_ANIM,
};

use super::world;

fn project(
    world: &WorldSnapshot,
    event: &xlqy_wire::S2cKind,
) -> (Option<PendingActorAction>, Option<MovementTransportEvent>) {
    let local_id = format!("entity/player/{}", world.char.name);
    let animation = match event {
        xlqy_wire::S2cKind::PlayerSit { id } if id == &local_id => Some(PendingActorAction {
            action: "打坐".into(),
            direction: None,
        }),
        xlqy_wire::S2cKind::PlayerRun { id, .. } | xlqy_wire::S2cKind::PlayerStand { id, .. }
            if id == &local_id =>
        {
            Some(PendingActorAction {
                action: String::new(),
                direction: None,
            })
        }
        _ => None,
    };
    let movement = match event {
        xlqy_wire::S2cKind::PlayerRun {
            id, dest_x, dest_y, ..
        } if id == &local_id => Some(MovementTransportEvent::LocalRun {
            destination: Vec2::new(f32::from(*dest_x), f32::from(*dest_y)),
        }),
        xlqy_wire::S2cKind::PlayerRun {
            id,
            dest_x,
            dest_y,
            speed,
            ..
        } => crate::movement_sync::peer_manual_path::run_event(
            world,
            id,
            MapCoord {
                x: i32::from(*dest_x),
                y: i32::from(*dest_y),
            },
            *speed,
        )
        .map(MovementTransportEvent::PeerManual),
        xlqy_wire::S2cKind::PlayerStand { id, x, y, .. } => {
            crate::movement_sync::peer_manual_path::stand_event(
                world,
                id,
                MapCoord {
                    x: i32::from(*x),
                    y: i32::from(*y),
                },
            )
            .map(MovementTransportEvent::PeerManual)
        }
        _ => None,
    };
    (animation, movement)
}

pub(super) fn dispatch(event: &xlqy_wire::S2cKind) {
    // Project from the pre-event state: peer routing needs the previous
    // placement and mount state before applying the authoritative update.
    let projection = FBS_WORLD
        .lock()
        .unwrap()
        .as_ref()
        .map(|world| project(world, event));
    if let Some((animation, movement)) = projection {
        if let Some(animation) = animation {
            *PENDING_ANIM.lock().unwrap() = Some(animation);
        }
        world::apply_without_screen_revision(event);
        if let Some(movement) = movement {
            MOVEMENT_TRANSPORT_INBOX.lock().unwrap().push(movement);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use xlqy_core::Entity;

    fn world() -> WorldSnapshot {
        let mut world = WorldSnapshot::default();
        world.char.name = "少侠".into();
        world.char.map = "杭州城".into();
        world.entities.push(Entity {
            id: "entity/player/同伴".into(),
            kind: "player".into(),
            x: 90,
            y: 80,
            state: 4,
            ..Default::default()
        });
        world
    }

    #[test]
    fn local_run_reaches_prediction_and_clears_a_prior_sit_pose() {
        // Arrange
        let source = world();
        let event = xlqy_wire::S2cKind::PlayerRun {
            id: "entity/player/少侠".into(),
            x: 10,
            y: 20,
            dest_x: 210,
            dest_y: 220,
            speed: 5,
        };

        // Act
        let (animation, movement) = project(&source, &event);

        // Assert
        assert_eq!(animation.unwrap().action, "");
        assert!(
            matches!(movement, Some(MovementTransportEvent::LocalRun { destination })
            if destination == Vec2::new(210.0, 220.0))
        );
    }

    #[test]
    fn remote_mounted_run_preserves_speed_and_destination() {
        // Arrange
        let source = world();
        let event = xlqy_wire::S2cKind::PlayerRun {
            id: "entity/player/同伴".into(),
            x: 90,
            y: 80,
            dest_x: 410,
            dest_y: 420,
            speed: 7,
        };

        // Act
        let (animation, movement) = project(&source, &event);

        // Assert
        assert!(animation.is_none());
        assert!(matches!(movement, Some(MovementTransportEvent::PeerManual(
            crate::movement_sync::peer_manual_path::PeerManualEvent::Run(run)))
            if run.destination == MapCoord { x: 410, y: 420 } && run.speed == 7 && run.mounted));
    }

    #[test]
    fn local_sit_requests_the_original_meditation_action() {
        // Arrange
        let source = world();
        let event = xlqy_wire::S2cKind::PlayerSit {
            id: "entity/player/少侠".into(),
        };

        // Act
        let (animation, movement) = project(&source, &event);

        // Assert
        assert_eq!(animation.unwrap().action, "打坐");
        assert!(movement.is_none());
    }
}
