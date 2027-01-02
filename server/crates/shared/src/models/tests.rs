#![cfg(test)]

use super::*;

mod profession_contract_tests {
    use super::Profession;

    #[test]
    fn player_facing_names_match_the_selected_original_client() {
        assert_eq!(Profession::Buddhist.display_name(), "释家");
        assert_eq!(Profession::Taoist.display_name(), "道家");
        assert_eq!(Profession::Scholar.display_name(), "儒家");
        assert_eq!(Profession::None.display_name(), "");
    }
}


mod inventory_order_tests {
    use super::{Inventory, ItemSlot};

    fn item(name: &str, source_instance_id: u64) -> ItemSlot {
        ItemSlot {
            source_instance_id,
            name: name.to_string(),
            quantity: 1,
            ..ItemSlot::default()
        }
    }

    fn ordered_bag_names(inventory: &Inventory) -> Vec<&str> {
        inventory
            .source_ordered_bag_indices()
            .into_iter()
            .map(|index| {
                inventory.bag[index]
                    .as_ref()
                    .expect("ordered occupied slot")
                    .name
                    .as_str()
            })
            .collect()
    }

    #[test]
    fn sparse_traversal_preserves_visual_fallback_and_duplicate_id_order() {
        let mut inventory = Inventory::default();
        inventory.bag_traversal_order = vec![0, 40, 999, 40].into();
        assert!(inventory.source_ordered_bag_indices().is_empty());
        let last = inventory.bag.len() - 1;
        inventory.bag[last] = Some(item("last", 70));
        assert_eq!(inventory.source_ordered_bag_indices(), [last]);
        inventory.bag[0] = Some(item("legacy", 0));
        inventory.bag[5] = Some(item("first", 40));
        inventory.bag[60] = Some(item("second", 40));
        assert_eq!(inventory.source_ordered_bag_indices(), [5, 60, 0, last]);
        inventory.bag_traversal_order.clear();
        assert_eq!(inventory.source_ordered_bag_indices(), [0, 5, 60, last]);
    }

    #[test]
    fn legacy_order_migration_retains_valid_nodes_then_appends_visual_fallback() {
        let mut inventory = Inventory::default();
        inventory.bag[7] = Some(item("head", 40));
        inventory.bag[1] = Some(item("missing-low-slot", 20));
        inventory.bag[3] = Some(item("missing-identity", 0));
        inventory.bag_traversal_order = vec![40, 999, 40].into();
        inventory.quick[4] = Some(item("duplicate-cross-container", 20));

        assert!(inventory.normalize_source_item_order());
        assert_eq!(
            ordered_bag_names(&inventory),
            ["head", "missing-low-slot", "missing-identity"],
        );
        assert_eq!(inventory.bag_traversal_order[0], 40);
        assert_eq!(inventory.bag_traversal_order[1], 20);
        assert_ne!(inventory.bag[3].as_ref().unwrap().source_instance_id, 0,);
        assert_ne!(
            inventory.quick[4].as_ref().unwrap().source_instance_id,
            20,
            "one durable identity cannot address two source nodes",
        );
        assert!(inventory.has_source_item_order());
        assert!(!inventory.normalize_source_item_order());
    }

    #[test]
    fn legacy_save_without_craft_order_uses_visual_slot_order() {
        // Arrange: a pre-CR3 save has no `craft_traversal_order` field.
        let mut inventory = Inventory::default();
        inventory.craft[5] = Some(item("later-slot", 50));
        inventory.craft[2] = Some(item("lower-slot", 20));
        let mut value = serde_json::to_value(&inventory).unwrap();
        value
            .as_object_mut()
            .unwrap()
            .remove("craft_traversal_order");

        // Act
        let mut loaded: Inventory = serde_json::from_value(value).unwrap();
        loaded.normalize_source_item_order();

        // Assert
        assert_eq!(loaded.craft_traversal_order, [20, 50]);
        assert_eq!(loaded.first_craft_index(), Some(2));
    }

    #[test]
    fn craft_order_survives_a_save_round_trip() {
        // Arrange: the higher slot was inserted first.
        let mut inventory = Inventory::default();
        inventory.craft[0] = Some(item("newer", 10));
        inventory.craft[3] = Some(item("older", 30));
        inventory.craft_traversal_order = vec![30, 10].into();

        // Act
        let json = serde_json::to_string(&inventory).unwrap();
        let mut loaded: Inventory = serde_json::from_str(&json).unwrap();
        loaded.normalize_source_item_order();

        // Assert
        assert_eq!(loaded.craft_traversal_order, [30, 10]);
        assert_eq!(loaded.first_craft_index(), Some(3));
    }

    #[test]
    fn rejected_compatibility_grant_does_not_migrate_or_reorder_the_caller() {
        let mut inventory = Inventory::default();
        for (index, slot) in inventory.bag.iter_mut().enumerate() {
            *slot = Some(item(&format!("full-{index}"), 0));
        }
        let before = inventory.clone();

        assert!(!inventory.add_to_bag(ItemSlot {
            name: "new".into(),
            quantity: 1,
            kind: 11,
            ..ItemSlot::default()
        }));
        assert_eq!(inventory.bag, before.bag);
        assert_eq!(inventory.bag_traversal_order, before.bag_traversal_order);
        assert_eq!(
            inventory.next_source_instance_id,
            before.next_source_instance_id
        );
    }

    #[test]
    fn cursor_recovery_appends_or_merges_without_item_loss() {
        let mut inventory = Inventory::default();
        inventory.bag[20] = Some(ItemSlot {
            source_instance_id: 20,
            name: "药草".into(),
            quantity: 90,
            kind: 11,
            ..ItemSlot::default()
        });
        inventory.bag[0] = Some(ItemSlot {
            source_instance_id: 10,
            name: "别物".into(),
            quantity: 1,
            ..ItemSlot::default()
        });
        inventory.bag_traversal_order = vec![20, 10].into();
        inventory.cursor = Some(ItemSlot {
            source_instance_id: 30,
            name: "药草".into(),
            quantity: 10,
            kind: 11,
            ..ItemSlot::default()
        });
        inventory.next_source_instance_id = 31;

        assert!(inventory.recover_source_cursor_into_bag());
        assert!(inventory.cursor.is_none());
        assert_eq!(inventory.bag[20].as_ref().unwrap().quantity, 100);
        assert_eq!(inventory.bag_traversal_order, [20, 10]);

        inventory.cursor = Some(ItemSlot {
            source_instance_id: 31,
            name: "新物".into(),
            quantity: 1,
            ..ItemSlot::default()
        });
        assert!(inventory.recover_source_cursor_into_bag());
        assert!(inventory.cursor.is_none());
        assert_eq!(
            inventory.bag_traversal_order,
            [20, 10, 31],
            "an unmerged held node returns at the source carry tail",
        );
    }

    #[test]
    fn full_bag_cursor_recovery_fails_closed_without_migration_or_loss() {
        let mut inventory = Inventory::default();
        for (index, slot) in inventory.bag.iter_mut().enumerate() {
            *slot = Some(item(&format!("full-{index}"), 0));
        }
        inventory.cursor = Some(item("held", 0));
        let before = serde_json::to_value(&inventory).unwrap();

        assert!(!inventory.recover_source_cursor_into_bag());
        assert_eq!(serde_json::to_value(&inventory).unwrap(), before);
    }
}


mod entity_metadata_tests {
    use super::{
        BossKind, EntityInteraction, EntityKind, EntityState, ItemContainer, ItemSlot,
        MonsterGrade, PendingItemUse, PendingSkillCast, PendingSkillImpact,
        PendingSkillImpactBudget, PlayerState,
    };
    use std::time::Instant;

    #[test]
    fn every_shared_entity_kind_has_a_distinct_wire_value() {
        let kinds = [
            EntityKind::Player,
            EntityKind::FriendlyNpc,
            EntityKind::TaskObject,
            EntityKind::Enemy,
            EntityKind::Pet,
            EntityKind::Summon,
        ];
        let values: Vec<u8> = kinds.iter().map(|kind| *kind as u8).collect();

        assert_eq!(values, vec![1, 2, 3, 4, 5, 6]);
        for (kind, value) in kinds.into_iter().zip(values) {
            assert_eq!(EntityKind::from_u8(value), kind);
        }
    }

    #[test]
    fn source_actions_keep_zero_based_values_beside_semantic_wire_values() {
        let interactions = [
            EntityInteraction::Talk,
            EntityInteraction::PassiveAttack,
            EntityInteraction::ActiveAttack,
            EntityInteraction::Item,
            EntityInteraction::Dig,
            EntityInteraction::Gather,
        ];
        for (source_action, interaction) in interactions.into_iter().enumerate() {
            assert_eq!(
                EntityInteraction::from_source_action(source_action as u8),
                interaction,
            );
            assert_eq!(EntityInteraction::from_u8(interaction as u8), interaction,);
        }
        assert_eq!(EntityState::from_u8(1), EntityState::Stand);
        assert_eq!(EntityState::from_u8(13), EntityState::Magic);
    }

    #[test]
    fn monster_grade_and_boss_identity_are_independent() {
        assert_eq!(MonsterGrade::from_source_class(0), MonsterGrade::White);
        assert_eq!(MonsterGrade::from_source_class(1), MonsterGrade::Green);
        assert_eq!(MonsterGrade::from_source_class(2), MonsterGrade::Blue);
        assert_eq!(MonsterGrade::from_source_class(3), MonsterGrade::Purple);
        assert_eq!(MonsterGrade::from_source_class(4), MonsterGrade::Gold);
        assert_eq!(MonsterGrade::from_source_class(5), MonsterGrade::Gold);
        assert_eq!(
            MonsterGrade::from_source_class(99),
            MonsterGrade::Unspecified
        );

        assert_eq!(
            BossKind::from_chr_file("/Char/地图/华中/BOSS/九尾狐妖.chr"),
            BossKind::Boss,
        );
        assert_eq!(
            BossKind::from_chr_file("/char/地图/华东/杭州城/七彩锦鸡.chr"),
            BossKind::NotBoss,
        );
        assert_eq!(
            BossKind::from_chr_file("/char/活动/黄金boss外观.chr"),
            BossKind::NotBoss,
            "a name fragment is not an explicit BOSS path segment",
        );
    }

    #[test]
    fn active_mount_requires_a_living_player_and_equipped_mount() {
        let mut player = PlayerState::default();
        player.mount_active = true;
        assert!(!player.is_mounted());
        player.normalize_mount_state();
        assert!(!player.mount_active);

        player.inventory.equip[8] = Some(ItemSlot {
            name: "测试坐骑".into(),
            quantity: 1,
            enchant: 0,
            bound: false,
            ..ItemSlot::default()
        });
        player.mount_id = 1;
        player.mount_active = true;
        assert!(player.is_mounted());

        player.life = 0;
        assert!(
            player.is_mounted(),
            "zero life can remain a living Stand state after weak revival",
        );
        player.dead = true;
        assert!(!player.is_mounted());
        player.normalize_mount_state();
        assert!(!player.mount_active);
        assert_eq!(player.speed, 4);

        player.dead = false;
        player.life = player.life_max;
        player.mount_active = true;
        player.on_sale = true;
        assert!(!player.is_mounted());
        player.normalize_mount_state();
        assert!(!player.mount_active);

        player.on_sale = false;
        player.mount_active = true;
        player.cloth_appearance = (7 << 8) | 2;
        assert!(player.is_body_transformed());
        assert!(!player.is_mounted());
        player.normalize_mount_state();
        assert!(!player.mount_active);
    }

    #[test]
    fn reconnect_cancels_all_connection_local_preparation_without_losing_inventory() {
        let mut player = PlayerState::default();
        let talisman = ItemSlot {
            name: "土地符".into(),
            quantity: 2,
            bound: true,
            expires_at_day: 88_888,
            ..ItemSlot::default()
        };
        player.inventory.bag[3] = Some(talisman.clone());
        player.pending_item_use = Some(PendingItemUse {
            container: ItemContainer::Bag,
            slot: 3,
            expected_item: talisman,
            script_file: "\\task\\物品\\土地符.txt".into(),
            ticks_remaining: 2,
        });
        player.pending_skill_cast = Some(PendingSkillCast {
            skill_id: "儒家/火系/014".into(),
            client_action_id: 42,
            learned_level: 1,
            target_type: 1,
            target_id: "entity/npc/test".into(),
            target_x: 1_096,
            target_y: 1_032,
            map_id: "杭州城".into(),
            actor_x: 1_000,
            actor_y: 1_000,
            direction: 7,
            geometry_seed: 0x5eed,
            ready_at: Instant::now(),
        });
        player.pending_skill_impacts.push(PendingSkillImpact {
            cast_token: 0x5eed,
            skill_id: "儒家/火系/014".into(),
            client_action_id: 42,
            learned_level: 1,
            target_type: 1,
            target_id: "entity/npc/test".into(),
            target_x: 1_096,
            target_y: 1_032,
            map_id: "杭州城".into(),
            actor_x: 1_000,
            actor_y: 1_000,
            direction: 7,
            geometry_seed: 0x5eed,
            geometry_phase: 0,
            geometry_step: 1,
            projectile_begin: 2,
            projectile_end: 4,
            timer_carry: 0,
            completes_object: true,
            impact_at: Instant::now(),
        });
        player
            .pending_skill_impact_budgets
            .push(PendingSkillImpactBudget {
                cast_token: 0x5eed,
                remaining_impacts: 1,
                retired_objects: std::collections::HashSet::new(),
            });
        player.skill_cast_attempts_this_second = 2;

        let encoded = serde_json::to_vec(&player).expect("serialize durable player");
        let restored: PlayerState =
            serde_json::from_slice(&encoded).expect("deserialize durable player");

        assert!(restored.pending_item_use.is_none());
        assert!(restored.pending_skill_cast.is_none());
        assert!(restored.pending_skill_impacts.is_empty());
        assert!(restored.pending_skill_impact_budgets.is_empty());
        assert_eq!(restored.skill_cast_attempts_this_second, 0);
        assert_eq!(
            restored.inventory.bag[3].as_ref().map(|item| (
                item.name.as_str(),
                item.quantity,
                item.bound,
                item.expires_at_day,
            )),
            Some(("土地符", 2, true, 88_888)),
        );
    }
}
