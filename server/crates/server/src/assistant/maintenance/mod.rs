//! Source `AutoRepairItem` policy. Execution stays in the session so the
//! ordinary authoritative item-service path owns costs, inventory mutation,
//! persistence, and client publications.

use xlqy3_shared::models::{ItemService, StoredAssistantConfig};

const INTERVAL_CALLBACKS: u64 = 600;

pub(crate) fn services(
    config: &StoredAssistantConfig,
    callback_counter: u64,
    dead: bool,
) -> Vec<ItemService> {
    if dead || callback_counter % INTERVAL_CALLBACKS != 0 {
        return Vec::new();
    }
    let mut services = Vec::with_capacity(2);
    if config.auto_repair {
        services.push(ItemService::Repair);
    }
    if config.auto_identify {
        services.push(ItemService::Identify);
    }
    services
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_order_runs_both_services_only_on_each_600th_live_callback() {
        // Arrange
        let config = StoredAssistantConfig {
            auto_repair: true,
            auto_identify: true,
            ..Default::default()
        };

        // Act
        let before = services(&config, 599, false);
        let due = services(&config, 600, false);
        let dead = services(&config, 600, true);

        // Assert
        assert!(before.is_empty());
        assert_eq!(due, [ItemService::Repair, ItemService::Identify]);
        assert!(dead.is_empty());
    }

    #[test]
    fn each_source_checkbox_is_independent() {
        for (auto_repair, auto_identify, expected) in [
            (false, false, Vec::new()),
            (true, false, vec![ItemService::Repair]),
            (false, true, vec![ItemService::Identify]),
        ] {
            // Arrange
            let config = StoredAssistantConfig {
                auto_repair,
                auto_identify,
                ..Default::default()
            };

            // Act
            let actual = services(&config, 600, false);

            // Assert
            assert_eq!(actual, expected);
        }
    }
}
