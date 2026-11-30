//! Original `Assistant.cpp::AutoRandom` efficiency protection.
//!
//! Two source-static counters independently detect unchanged coordinates and
//! absence of attack/resource actions. They advance only when OnNormal reaches
//! AutoRandom, and persist across Run/Stop and configuration edits.

use super::{item_use::Selection, ActivityKind, PlayerObservation, Runtime};

fn elapsed(counter: &mut i64, interval_seconds: i32) -> bool {
    let current = *counter;
    *counter = counter.saturating_add(1);
    if current >= i64::from(interval_seconds) {
        *counter = 0;
        true
    } else {
        false
    }
}

impl Runtime {
    pub(super) fn efficiency_tick(&mut self, player: &PlayerObservation) -> Option<Selection> {
        let combat_enabled = self.config.as_ref().is_some_and(|config| {
            config
                .activities
                .iter()
                .any(|activity| activity.enabled && activity.kind == ActivityKind::Combat)
        });
        if !combat_enabled || !player.efficiency.enabled {
            return None;
        }

        if self.efficiency_position_ticks == 0 {
            self.efficiency_old_position = (player.x, player.y);
        }
        if self.efficiency_action_ticks == 0 {
            self.efficiency_valid_action = false;
        }

        if elapsed(
            &mut self.efficiency_position_ticks,
            player.efficiency.interval_seconds,
        ) && self.efficiency_old_position == (player.x, player.y)
        {
            // Source returns AutoUseItem's result immediately, even when no
            // 随机传送符 is carried (Assistant.cpp:1945-1951), so the second
            // counter is not incremented on this callback.
            return player.random_charm.clone();
        }

        if elapsed(
            &mut self.efficiency_action_ticks,
            player.efficiency.interval_seconds,
        ) && !self.efficiency_valid_action
        {
            return player.random_charm.clone();
        }
        None
    }

    pub(super) fn record_efficiency_action(&mut self) {
        self.efficiency_valid_action = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assistant::{ActivityConfig, Config, Phase, SkillSlot, TargetFilter};
    use std::path::Path;
    use xlqy3_shared::models::{ItemContainer, StoredAssistantEfficiencyConfig};

    fn combat_config(enabled: bool) -> Config {
        Config {
            activities: vec![ActivityConfig {
                kind: ActivityKind::Combat,
                enabled,
                filter: TargetFilter::default(),
            }],
            attack_skills: vec![SkillSlot {
                disabled: false,
                quick_slot: Some(0),
                min_interval_ms: 0,
                min_nearby_targets: 1,
                target_life_below_percent: 100,
                actor_life_above_percent: 0,
                actor_mana_above_percent: 0,
                actor_thew_above_percent: 0,
                boss_only: false,
                require_buff_absent: String::new(),
            }],
            support_skills: Vec::new(),
        }
    }

    fn player() -> PlayerObservation {
        let mut player = crate::assistant::tests::player();
        player.efficiency = StoredAssistantEfficiencyConfig {
            enabled: true,
            interval_seconds: 2,
        };
        player.random_charm = Some(Selection {
            container: ItemContainer::Bag,
            slot: 3,
            item_name: "随机传送符".into(),
            source_instance_id: 31,
        });
        player
    }

    #[test]
    fn source_preconditions_freeze_both_counters() {
        for (combat, enabled) in [(false, true), (true, false)] {
            // Arrange
            let mut runtime = Runtime::default();
            runtime.phase = Phase::Searching;
            runtime.config = Some(combat_config(combat));
            let mut player = player();
            player.efficiency.enabled = enabled;

            // Act
            let selected = runtime.efficiency_tick(&player);

            // Assert
            assert!(selected.is_none());
            assert_eq!(runtime.efficiency_position_ticks, 0);
            assert_eq!(runtime.efficiency_action_ticks, 0);
        }
    }

    #[test]
    fn movement_and_valid_action_are_independent_source_windows() {
        // Arrange
        let mut runtime = Runtime::default();
        runtime.phase = Phase::Searching;
        runtime.config = Some(combat_config(true));
        let mut player = player();

        // Act / Assert: first two callbacks begin the source window.
        assert!(runtime.efficiency_tick(&player).is_none());
        runtime.record_efficiency_action();
        player.x += 1;
        assert!(runtime.efficiency_tick(&player).is_none());
        // Third callback expires both windows, but movement and the recorded
        // action independently suppress both charm conditions.
        assert!(runtime.efficiency_tick(&player).is_none());

        // A stationary window uses the charm on its third callback. The early
        // return leaves the action counter due for the following callback.
        assert!(runtime.efficiency_tick(&player).is_none());
        assert!(runtime.efficiency_tick(&player).is_none());
        let stationary = runtime.efficiency_tick(&player).unwrap();
        assert_eq!(stationary.item_name, "随机传送符");
        assert_eq!(runtime.efficiency_action_ticks, 2);
        let no_action = runtime.efficiency_tick(&player).unwrap();
        assert_eq!(no_action.source_instance_id, 31);
    }

    #[test]
    fn stationary_window_without_a_charm_still_skips_the_action_counter() {
        // Arrange: both windows are due and the player carries no charm.
        let mut runtime = Runtime::default();
        runtime.phase = Phase::Searching;
        runtime.config = Some(combat_config(true));
        let mut player = player();
        player.random_charm = None;
        runtime.efficiency_position_ticks = 2;
        runtime.efficiency_action_ticks = 1;
        runtime.efficiency_old_position = (player.x, player.y);

        // Act
        let selected = runtime.efficiency_tick(&player);

        // Assert: Assistant.cpp:1945-1951 returns the failed AutoUseItem.
        assert!(selected.is_none());
        assert_eq!(runtime.efficiency_position_ticks, 0);
        assert_eq!(runtime.efficiency_action_ticks, 1);
    }

    #[test]
    fn nonpositive_interval_preserves_source_every_callback_comparison() {
        for interval_seconds in [0, -1] {
            // Arrange
            let mut runtime = Runtime::default();
            runtime.phase = Phase::Searching;
            runtime.config = Some(combat_config(true));
            let mut player = player();
            player.efficiency.interval_seconds = interval_seconds;

            // Act
            let selected = runtime.efficiency_tick(&player);

            // Assert
            assert_eq!(selected.unwrap().item_name, "随机传送符");
        }
    }

    #[test]
    fn random_charm_resolves_to_a_usable_source_catalogue_item() {
        // Arrange
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let catalogue = crate::items::ItemCatalogue::load(&data).unwrap();

        // Act
        let definition = catalogue.definition("随机传送符").unwrap();

        // Assert
        assert!(!definition.kind.equipment, "charm must use UseItem");
        assert!(
            definition.behavior.script_file.is_some(),
            "charm must retain its source use script"
        );
    }
}
