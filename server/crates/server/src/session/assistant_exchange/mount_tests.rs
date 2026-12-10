use super::*;
use xlqy3_shared::models::{ItemSlot, PlayerState};

#[derive(Default)]
struct FakePort {
    player: PlayerState,
    commands: Vec<C2sMsg>,
}

impl Port for FakePort {
    fn player(&self) -> &PlayerState {
        &self.player
    }

    async fn execute(&mut self, command: C2sMsg) -> anyhow::Result<()> {
        match command {
            C2sMsg::Stand { .. } => {
                self.player.actor.entity_state = EntityState::Stand;
                self.player.motion.move_running = false;
            }
            C2sMsg::SetMount { mounted } => self.player.mount_active = mounted,
            _ => panic!("unexpected command"),
        }
        self.commands.push(command);
        Ok(())
    }
}

fn rider(auto_mount: bool, mounted: bool, state: EntityState) -> FakePort {
    let mut player = PlayerState {
        mount_active: mounted,
        derived: xlqy3_shared::models::DerivedStats {
            mount_id: 3,
            ..Default::default()
        },
        actor: xlqy3_shared::models::ActorState {
            entity_state: state,
            ..Default::default()
        },
        ..PlayerState::default()
    };
    player.inventory.equip[8] = Some(ItemSlot::default());
    player.assistant_profile.config.auto_mount = auto_mount;
    FakePort {
        player,
        commands: Vec::new(),
    }
}

#[tokio::test]
async fn auto_mount_stands_then_mounts_when_the_option_is_on() {
    // Arrange
    let mut port = rider(true, false, EntityState::Sit);

    // Act
    auto_mount(&mut port).await.unwrap();

    // Assert
    assert!(matches!(
        port.commands.as_slice(),
        [C2sMsg::Stand { .. }, C2sMsg::SetMount { mounted: true }]
    ));
    assert!(port.player.is_mounted());
}

#[tokio::test]
async fn auto_mount_does_nothing_when_the_option_is_off_or_already_riding() {
    for mut port in [
        rider(false, false, EntityState::Stand),
        rider(true, true, EntityState::Stand),
    ] {
        // Act
        auto_mount(&mut port).await.unwrap();

        // Assert
        assert!(port.commands.is_empty());
    }
}

#[tokio::test]
async fn a_walk_that_does_not_start_stands_and_dismounts() {
    // Arrange
    let mut port = rider(true, true, EntityState::Stand);

    // Act
    get_down_mount(&mut port).await.unwrap();

    // Assert
    assert!(matches!(
        port.commands.as_slice(),
        [C2sMsg::SetMount { mounted: false }]
    ));
    assert!(!port.player.is_mounted());
}
