//! Source `AutoRepairItem` policy. Execution stays in the session so the
//! ordinary authoritative item-service path owns costs, inventory mutation,
//! persistence, and client publications.

use xlqy3_shared::models::StoredAssistantConfig;

const INTERVAL_CALLBACKS: u64 = 600;

pub(crate) fn repair_due(config: &StoredAssistantConfig, callback_counter: u64, dead: bool) -> bool {
    config.auto_repair && !dead && callback_counter % INTERVAL_CALLBACKS == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repair_runs_only_on_each_600th_live_callback() {
        // Arrange
        let on = StoredAssistantConfig { auto_repair: true, ..Default::default() };
        let off = StoredAssistantConfig::default();

        // Act
        let due = [(&on, 599, false), (&on, 600, false), (&on, 600, true), (&off, 600, false)]
            .map(|(config, counter, dead)| repair_due(config, counter, dead));

        // Assert
        assert_eq!(due, [false, true, false, false]);
    }
}
