use bevy::prelude::Vec2;

use crate::{ui, Actions, Walker};

/// GameMain.cpp `AutoPickItem`: Space picks up a ground item within 200
/// source units of the player, measured with `KmObj::GetDistance`
/// (`sqrt(dx^2 + 4 dy^2)`, the isometric half-height weighting). The nearest
/// one wins so the choice never depends on snapshot order.
pub(super) const AUTO_PICK_RANGE: f32 = 200.0;

pub(super) fn auto_pick_target(entities: &[ui::Entity], player: Vec2) -> Option<&str> {
    entities
        .iter()
        .filter(|entity| crate::entity_interaction(entity) == Some("pickup"))
        .map(|entity| {
            let dx = entity.x as f32 - player.x;
            let dy = entity.y as f32 - player.y;
            (entity, dx * dx + 4.0 * dy * dy)
        })
        .filter(|(_, weighted)| *weighted <= AUTO_PICK_RANGE * AUTO_PICK_RANGE)
        .min_by(|left, right| left.1.total_cmp(&right.1))
        .map(|(entity, _)| entity.id.as_str())
}

/// Send the existing ground-item `pickup` command (the same verb a click on
/// the item sends). Like the source, nothing happens with no item in range.
pub(super) fn pick_up_ground(walker: &Walker, actions: &mut Actions) {
    if !walker.have_pos {
        return;
    }
    let world = crate::FBS_WORLD.lock().unwrap();
    let Some(world) = world.as_ref() else {
        return;
    };
    if let Some(target) = auto_pick_target(&world.entities, walker.pos) {
        actions.push("pickup", target, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entity(id: &str, kind: &str, x: i64, y: i64) -> ui::Entity {
        ui::Entity {
            id: id.into(),
            kind: kind.into(),
            x,
            y,
            ..Default::default()
        }
    }

    #[test]
    fn space_picks_the_nearest_ground_item_inside_the_source_range() {
        // Arrange
        let entities = [
            entity("npc", "npc", 1000, 1000),
            entity("far", "item", 1150, 1000),
            entity("near", "floor_item", 1000, 1040),
        ];

        // Act
        let target = auto_pick_target(&entities, Vec2::new(1000.0, 1000.0));

        // Assert: (0, 40) weighs 80 units, (150, 0) weighs 150.
        assert_eq!(target, Some("near"));
    }

    #[test]
    fn vertical_distance_counts_double_like_kmobj_get_distance() {
        for (y, expected) in [(1100, Some("item")), (1101, None)] {
            // Arrange
            let entities = [entity("item", "item", 1000, y)];

            // Act
            let target = auto_pick_target(&entities, Vec2::new(1000.0, 1000.0));

            // Assert
            assert_eq!(target, expected);
        }
    }

    #[test]
    fn space_ignores_non_item_entities_even_when_adjacent() {
        // Arrange
        let entities = [
            entity("npc", "npc", 1000, 1000),
            entity("enemy", "enemy", 1001, 1000),
            entity("corpse", "corpse", 1000, 1001),
        ];

        // Act
        let target = auto_pick_target(&entities, Vec2::new(1000.0, 1000.0));

        // Assert
        assert_eq!(target, None);
    }
}
