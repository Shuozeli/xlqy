//! The players and drops around a login, once more after its snapshot.
//!
//! A login sends `EnterMap` and then the `WorldSnapshot`, and the client
//! starts from the snapshot. A row of the snapshot names no guild, clients up
//! to 3.0.6 leave the open stall in it out, and drops have no row. Whoever came later therefore saw a
//! seller who only sits there (2026-12-29). The refresh of the near list,
//! which clients know from walking, carries everything `EnterMap` did.

use xlqy3_shared::models::{EntityKind, FloorItemView, NpcView, PlayerState, S2cMsg};

/// Nothing when only monsters and NPCs are near: the snapshot has them whole.
pub(super) fn after_snapshot(
    player: &PlayerState,
    npcs: &[NpcView],
    items: &[FloorItemView],
) -> Option<S2cMsg> {
    let players = npcs.iter().any(|npc| npc.entity_kind == EntityKind::Player);
    (players || !items.is_empty()).then(|| S2cMsg::NpcVisibility {
        map_id: player.map.clone(),
        origin_x: player.x,
        origin_y: player.y,
        npcs: npcs.to_vec(),
        items: items.to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use xlqy3_shared::models::ItemSlot;

    fn near(entity_kind: EntityKind) -> NpcView {
        NpcView {
            entity_kind,
            guild_name: "临安盟".into(),
            on_sale: true,
            ..NpcView::default()
        }
    }

    #[test]
    fn a_player_nearby_brings_the_whole_near_list_again() {
        // Arrange
        let npcs = [near(EntityKind::FriendlyNpc), near(EntityKind::Player)];

        // Act
        let again = after_snapshot(&PlayerState::default(), &npcs, &[]);

        // Assert
        let Some(S2cMsg::NpcVisibility { npcs: sent, .. }) = again else {
            panic!("{again:?}");
        };
        assert_eq!(sent, npcs);
    }

    #[test]
    fn a_drop_alone_is_enough_and_npcs_alone_are_not() {
        // Arrange
        let npcs = [near(EntityKind::FriendlyNpc)];
        let drops = [FloorItemView {
            id: "drop/1".into(),
            name: "止血散".into(),
            x: 7_900,
            y: 7_600,
            owner: String::new(),
            item: ItemSlot::default(),
        }];

        // Act
        let with_drop = after_snapshot(&PlayerState::default(), &npcs, &drops);
        let without = after_snapshot(&PlayerState::default(), &npcs, &[]);

        // Assert
        assert!(matches!(
            with_drop,
            Some(S2cMsg::NpcVisibility { ref items, .. }) if items.len() == 1
        ));
        assert!(without.is_none(), "{without:?}");
    }
}
