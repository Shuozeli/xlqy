//! Consume only committed source item receipts. Call before control transitions
//! and after transaction rollback is no longer possible, never during staging.
use crate::world::World;
use xlqy3_shared::models::{PlayerState, SourceItemReceipt};

/// Returns the receipts not shown before, in first-receipt order, so the
/// owner session can show each one's `RecvSpcGetItem` system line once.
pub(super) fn drain(player: &mut PlayerState, world: &mut World) -> Vec<SourceItemReceipt> {
    let mut receipts = std::mem::take(&mut player.inventory.source_item_receipts);
    if let Some(online) = world.online.get_mut(&player.name) {
        receipts.append(&mut online.inventory.source_item_receipts);
    }
    // Owner/world clones can arrive in different queue order. Process-unique
    // monotonic IDs preserve source first-receipt ordering across both copies.
    receipts.sort_by_key(|receipt| receipt.id);
    // Both copies can hold the same receipt: one grant, one receipt.
    receipts.dedup_by_key(|receipt| receipt.id);
    let watermark = world
        .item_receipt_line_watermarks
        .entry(player.name.clone())
        .or_default();
    let fresh: Vec<_> = receipts
        .iter()
        .filter(|receipt| receipt.id > *watermark)
        .cloned()
        .collect();
    if let Some(last) = fresh.last() {
        *watermark = last.id;
    }
    // 日志 sees every committed receipt, with or without a running assistant.
    crate::player_log::log_receipts(player, &receipts);
    let Some(runtime) = world.assistant_runtimes.get_mut(&player.name) else {
        return fresh;
    };
    for receipt in &receipts {
        runtime.record_item_receipt(receipt);
    }
    player.assistant_profile.statistics.counters = runtime.export_statistics();
    if let Some(online) = world.online.get_mut(&player.name) {
        online.assistant_profile.statistics = player.assistant_profile.statistics.clone();
    }
    fresh
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assistant::{Config, Runtime, StopReason};

    fn fixture() -> (PlayerState, World) {
        let player = PlayerState {
            name: "统计收取".into(),
            ..Default::default()
        };
        let mut world = World::new(
            Default::default(),
            Default::default(),
            crate::passability::PassabilityMap::new(),
            Default::default(),
        );
        let mut runtime = Runtime::default();
        runtime
            .start_at(
                1,
                0,
                Config {
                    activities: vec![],
                    attack_skills: vec![],
                    support_skills: vec![],
                },
                0,
            )
            .unwrap();
        world
            .assistant_runtimes
            .insert(player.name.clone(), runtime);
        (player, world)
    }

    #[test]
    fn cloned_committed_receipts_count_quantity_once_and_are_removed_from_both_owners() {
        // Arrange
        let (mut player, mut world) = fixture();
        crate::inventory::record_source_item_receipt(&mut player.inventory, "莲花", 7);
        let delayed = player.clone();
        world.online.insert(player.name.clone(), player.clone());

        // Act
        drain(&mut player, &mut world);
        world.online.insert(player.name.clone(), delayed);
        drain(&mut player, &mut world);

        // Assert
        let stats = world.assistant_runtimes[&player.name].export_statistics();
        assert_eq!(stats.named_items.len(), 1);
        assert_eq!(stats.named_items[0].name, "莲花");
        assert_eq!(stats.named_items[0].amount, 7);
        assert!(player.inventory.source_item_receipts.is_empty());
        assert!(world.online[&player.name]
            .inventory
            .source_item_receipts
            .is_empty());
        assert_eq!(player.assistant_profile.statistics.counters, stats);
    }

    #[test]
    fn online_and_owner_receipt_queues_preserve_original_first_receipt_name_order() {
        // Arrange
        let (mut player, mut world) = fixture();
        let mut online = player.clone();
        crate::inventory::record_source_item_receipt(&mut online.inventory, "紫水晶", 2);
        crate::inventory::record_source_item_receipt(&mut player.inventory, "白水晶", 1);
        world.online.insert(player.name.clone(), online);

        // Act
        drain(&mut player, &mut world);

        // Assert
        let stats = world.assistant_runtimes[&player.name].export_statistics();
        assert_eq!(
            stats
                .named_items
                .iter()
                .map(|entry| entry.name.as_str())
                .collect::<Vec<_>>(),
            ["紫水晶", "白水晶"]
        );
    }

    #[test]
    fn restoring_a_failed_transaction_discards_its_uncommitted_receipts() {
        // Arrange
        let (mut player, mut world) = fixture();
        let before = player.clone();
        crate::inventory::record_source_item_receipt(&mut player.inventory, "拒绝奖励", 7);
        player = before;

        // Act
        drain(&mut player, &mut world);

        // Assert
        assert!(world.assistant_runtimes[&player.name]
            .export_statistics()
            .named_items
            .is_empty());
    }

    #[test]
    fn clear_does_not_allow_old_cloned_receipts_to_reappear_as_new_rewards() {
        // Arrange
        let (mut player, mut world) = fixture();
        crate::inventory::record_source_item_receipt(&mut player.inventory, "莲花", 7);
        let delayed = player.clone();
        drain(&mut player, &mut world);
        world
            .assistant_runtimes
            .get_mut(&player.name)
            .unwrap()
            .clear_statistics_with_baseline(0, 0);

        // Act
        world.online.insert(player.name.clone(), delayed);
        drain(&mut player, &mut world);

        // Assert
        let stats = world.assistant_runtimes[&player.name].export_statistics();
        assert!(stats.named_items.is_empty());
        assert_eq!(stats.sequence, 1);
    }

    #[test]
    fn stopped_receipts_stay_excluded_after_restart_even_if_a_clone_is_late() {
        // Arrange
        let (mut player, mut world) = fixture();
        world
            .assistant_runtimes
            .get_mut(&player.name)
            .unwrap()
            .stop(StopReason::UserRequested);
        crate::inventory::record_source_item_receipt(&mut player.inventory, "停机奖励", 7);
        let delayed = player.clone();
        drain(&mut player, &mut world);
        let runtime = world.assistant_runtimes.get_mut(&player.name).unwrap();
        runtime
            .start_at(
                2,
                runtime.revision,
                Config {
                    activities: vec![],
                    attack_skills: vec![],
                    support_skills: vec![],
                },
                100,
            )
            .unwrap();

        // Act
        world.online.insert(player.name.clone(), delayed);
        drain(&mut player, &mut world);

        // Assert
        assert!(world.assistant_runtimes[&player.name]
            .export_statistics()
            .named_items
            .is_empty());
    }

    #[test]
    fn receipts_are_not_persisted_or_replayed_on_deserialization() {
        // Arrange
        let (mut player, _) = fixture();
        crate::inventory::record_source_item_receipt(&mut player.inventory, "莲花", 7);

        // Act
        let json = serde_json::to_string(&player.inventory).unwrap();
        let restored: xlqy3_shared::models::Inventory = serde_json::from_str(&json).unwrap();

        // Assert
        assert!(!json.contains("source_item_receipts"));
        assert!(restored.source_item_receipts.is_empty());
    }
}
