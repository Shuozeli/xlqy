use super::super::use_item::{self, Port};
use crate::assistant::medicine::ItemUse;
use xlqy3_shared::models::*;

struct FakePort {
    player: PlayerState,
    commands: Vec<C2sMsg>,
    reject_mount: bool,
    replace_item: bool,
}
impl Port for FakePort {
    fn player(&self) -> &PlayerState {
        &self.player
    }
    async fn execute(&mut self, command: C2sMsg) -> anyhow::Result<()> {
        match &command {
            C2sMsg::Stand { .. } => {
                self.player.actor.entity_state = EntityState::Stand;
                self.player.motion.move_running = false;
            }
            C2sMsg::SetMount { .. } if !self.reject_mount => self.player.mount_active = false,
            _ => {}
        }
        if self.replace_item {
            self.player.inventory.bag[0]
                .as_mut()
                .unwrap()
                .source_instance_id = 999;
        }
        self.commands.push(command);
        Ok(())
    }
}

#[tokio::test]
async fn charm_preparation_reads_results_and_attempts_use_even_when_dismount_is_rejected() {
    for reject_mount in [false, true] {
        // Arrange
        let mut player = PlayerState::default();
        player.motion.move_running = true;
        player.mount_active = true;
        player.derived.mount_id = 1;
        player.inventory.equip[8] = Some(ItemSlot::default());
        player.inventory.bag[0] = Some(ItemSlot {
            source_instance_id: 123,
            name: "测试符".into(),
            quantity: 1,
            ..Default::default()
        });
        let request = ItemUse {
            container: ItemContainer::Bag,
            slot: 0,
            item_name: "测试符".into(),
            source_instance_id: 123,
        };
        let mut port = FakePort {
            player,
            commands: vec![],
            reject_mount,
            replace_item: false,
        };
        // Act
        let attempted = use_item::execute(&mut port, &request).await.unwrap();
        // Assert
        assert!(attempted);
        assert!(matches!(
            port.commands.as_slice(),
            [
                C2sMsg::Stand { .. },
                C2sMsg::SetMount { mounted: false },
                C2sMsg::UseItem { .. }
            ]
        ));
        assert_eq!(port.player.is_mounted(), reject_mount);
    }
}

#[tokio::test]
async fn preparation_never_uses_a_replacement_item_at_the_old_slot() {
    // Arrange
    let mut player = PlayerState::default();
    player.motion.move_running = true;
    player.inventory.bag[0] = Some(ItemSlot {
        source_instance_id: 123,
        name: "测试符".into(),
        quantity: 1,
        ..Default::default()
    });
    let request = ItemUse {
        container: ItemContainer::Bag,
        slot: 0,
        item_name: "测试符".into(),
        source_instance_id: 123,
    };
    let mut port = FakePort {
        player,
        commands: vec![],
        reject_mount: false,
        replace_item: true,
    };
    // Act
    let attempted = use_item::execute(&mut port, &request).await.unwrap();
    // Assert
    assert!(!attempted);
    assert!(matches!(port.commands.as_slice(), [C2sMsg::Stand { .. }]));
}
