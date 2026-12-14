//! 自动强化 frame step: one normal 强化 step per authoritative result
//! (`xlqy_core::auto_enhance`), driven from the UI state system.

/// Advance the run for this frame; `true` when the next step must be sent.
/// The run lives in the 生活技能 window or in 欧冶子's 神兵工坊; with both
/// closed it ends.
pub fn tick(world: &mut xlqy_core::WorldSnapshot, life_skill_open: bool, now_ms: u64) -> bool {
    if world.equipment_upgrade.open {
        // The box fills after the window opens, so the target follows it here.
        xlqy_core::equipment_workshop::aim_auto_enhance(world);
    }
    let mut lines = Vec::new();
    let step = if life_skill_open || world.equipment_upgrade.open {
        let tick = world.auto_enhance.tick(
            now_ms,
            &world.craft,
            world.craft_result_serial,
            world.craft_result.as_ref(),
        );
        lines = tick.lines;
        tick.step
    } else {
        lines.extend(world.auto_enhance.window_closed());
        false
    };
    for line in lines {
        xlqy_core::action_feedback::push_system_line(world, line);
    }
    step
}

#[cfg(test)]
mod tests {
    use super::*;
    use xlqy_core::auto_enhance::AutoEnhanceUiEvent;
    use xlqy_core::{ItemInstance, WorldSnapshot};

    fn started(workshop_open: bool) -> WorldSnapshot {
        let mut world = WorldSnapshot::default();
        world.craft.push(ItemInstance { name: "虎影刀".into(), equippable: true, ..Default::default() });
        world.equipment_upgrade.open = workshop_open;
        world.auto_enhance.offer(&world.craft);
        world.auto_enhance.apply_ui(AutoEnhanceUiEvent::Start, &world.craft, 0);
        world
    }

    #[test]
    fn the_workshop_runs_auto_enhance_without_the_life_skill_window() {
        // Arrange
        let mut world = started(true);

        // Act
        let step = tick(&mut world, false, 0);

        // Assert
        assert!(step);
        assert!(world.auto_enhance.available);
    }

    #[test]
    fn the_workshop_aims_at_the_next_star_of_the_item_in_its_box() {
        // Arrange
        let mut world = started(true);
        world.auto_enhance = Default::default();
        world.craft[0].enchant = 2;
        world.craft[0].item_class = 4;

        // Act
        tick(&mut world, false, 0);

        // Assert
        assert_eq!(world.auto_enhance.target_star, 3);
    }

    #[test]
    fn closing_both_windows_ends_the_run() {
        // Arrange
        let mut world = started(false);

        // Act
        let step = tick(&mut world, false, 0);

        // Assert
        assert!(!step);
        assert!(world.auto_enhance.run.is_none());
    }
}
