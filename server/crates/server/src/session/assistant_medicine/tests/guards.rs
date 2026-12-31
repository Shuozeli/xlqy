use super::fixture::Fixture;
use crate::world::SessionVisibility;
use xlqy3_shared::models::*;

#[tokio::test]
async fn assistant_use_and_dismount_obey_the_same_active_trade_barrier_as_client_commands() {
    for command in [
        C2sMsg::UseItem {
            container: ItemContainer::Bag,
            slot: 0,
        },
        C2sMsg::SetMount { mounted: false },
    ] {
        // Arrange
        let mut fixture = Fixture::new().await;
        {
            let mut world = fixture.world.lease().await;
            world
                .direct_trades
                .invite(fixture.player.name.clone(), "trade-partner".into())
                .unwrap();
            world
                .direct_trades
                .accept_invite(&"trade-partner".to_string(), &fixture.player.name)
                .unwrap();
        }
        let before = fixture.player.clone();
        let mut visibility =
            SessionVisibility::new(&fixture.player.name, &fixture.player.map, 100, 100, &[]);
        // Act
        let bytes = crate::session::handle_assistant_command(
            command,
            "medicine-test",
            &mut fixture.revision,
            &mut fixture.player,
            &fixture.world,
            "invalid://no-storage",
            &mut None,
            &mut visibility,
        )
        .await
        .unwrap();
        // Assert
        assert!(
            !bytes.is_empty(),
            "must return the ordinary trade rejection"
        );
        assert_eq!(fixture.player.inventory.bag, before.inventory.bag);
        assert_eq!(fixture.player.inventory.quick, before.inventory.quick);
        assert_eq!(fixture.player.inventory.equip, before.inventory.equip);
        assert_eq!(fixture.player.mount_active, before.mount_active);
        assert_eq!(fixture.player.effects, before.effects);
    }
}

#[tokio::test]
async fn unsupported_profile_cannot_activate_its_medicine_fields() {
    // Arrange
    let mut fixture = Fixture::new().await;
    fixture.player.assistant_profile.schema_version = 99;
    fixture.step(0).await;
    // Act
    let messages = fixture.step(5_000).await;
    // Assert
    assert!(messages.is_empty());
    assert_eq!(
        fixture.player.inventory.bag[0].as_ref().unwrap().quantity,
        2
    );
    assert_eq!(fixture.player.effects.food_total, [0; 3]);
}
