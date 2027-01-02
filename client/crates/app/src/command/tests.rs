use xlqy_core::{EquipSlot, ServerAction, SlotRef, Stat, TradeAct};

use super::*;

#[test]
fn assistant_item_actions_use_ordinary_typed_use_and_detached_sale() {
    use xlqy_core::assistant::items::ItemOperation;
    for (operation, expected) in [
        (
            ItemOperation::Use,
            ClientCommand::UseBagItem { bag_slot: 43 },
        ),
        (
            ItemOperation::Sell,
            ClientCommand::SellItem {
                shop_id: String::new(),
                npc_id: String::new(),
                bag_slot: 43,
                quantity: 3,
            },
        ),
    ] {
        // Arrange
        let action = ServerAction::InventoryItem {
            operation,
            bag_slot: 43,
            quantity: 3,
        };
        // Act
        let command = ClientCommand::try_from(action);
        // Assert
        assert_eq!(command, Ok(expected));
    }
}

#[test]
fn assistant_item_action_rejects_zero_quantity() {
    // Arrange
    let action = ServerAction::InventoryItem {
        operation: xlqy_core::assistant::items::ItemOperation::Sell,
        bag_slot: 43,
        quantity: 0,
    };
    // Act
    let command = ClientCommand::try_from(action);
    // Assert
    assert!(command.is_err());
}

fn action(verb: &str, argument: &str, index: u64) -> ServerAction {
    ServerAction::Act {
        verb: verb.into(),
        arg: argument.into(),
        idx: index,
    }
}

#[test]
fn structured_trade_actions_remain_typed_through_the_app_boundary() {
    for intent in [
        xlqy_core::TradeIntent::Unlock,
        xlqy_core::TradeIntent::AddItem {
            bag_slot: 9,
            offer_slot: 7,
        },
        xlqy_core::TradeIntent::RemoveItem { offer_slot: 7 },
        xlqy_core::TradeIntent::SetGold { gold: 250 },
    ] {
        assert_eq!(
            ClientCommand::try_from(ServerAction::Trade(intent)),
            Ok(ClientCommand::Trade { intent })
        );
    }
}

#[test]
fn storage_actions_remain_typed_through_the_app_boundary() {
    assert_eq!(
        ClientCommand::try_from(ServerAction::MoveItem {
            from: SlotRef::Storage(63),
            to: SlotRef::Bag(39),
        }),
        Ok(ClientCommand::MoveItem {
            from_container: 7,
            from: 63,
            to_container: 1,
            to: 39,
        })
    );
    assert_eq!(
        ClientCommand::try_from(ServerAction::TransferStoreGold { amount: -250 }),
        Ok(ClientCommand::TransferStoreGold { amount: -250 })
    );
    assert!(ClientCommand::try_from(ServerAction::TransferStoreGold { amount: 0 }).is_err());
}

#[test]
fn shop_actions_remain_typed_through_the_app_boundary() {
    assert_eq!(
        ClientCommand::try_from(ServerAction::OpenCashShopMenu),
        Ok(ClientCommand::OpenCashShopMenu)
    );
    assert_eq!(
        ClientCommand::try_from(ServerAction::BuyItem {
            shop_id: "cash/藏珍阁/符纸".into(),
            npc_id: String::new(),
            item_name: "回城符".into(),
            quantity: 12,
        }),
        Ok(ClientCommand::BuyItem {
            shop_id: "cash/藏珍阁/符纸".into(),
            npc_id: String::new(),
            item_name: "回城符".into(),
            quantity: 12,
        })
    );
}

#[test]
fn migrated_ui_actions_become_typed_commands() {
    let cases = [
        (
            action("alloc", "strength", 3),
            ClientCommand::AllocateStat {
                stat: Stat::Str,
                points: 3,
            },
        ),
        (action("equip", "", 7), ClientCommand::Equip { bag_slot: 7 }),
        (
            action("unequip", "", 7),
            ClientCommand::Unequip {
                equip_slot: EquipSlot::Weapon,
            },
        ),
        (
            action("movebag", "2", 9),
            ClientCommand::MoveBagItem { from: 2, to: 9 },
        ),
        (action("sortbag", "", 0), ClientCommand::SortBag),
        (action("revive", "", 0), ClientCommand::Revive { method: 0 }),
        (
            action("use", "", 5),
            ClientCommand::UseBagItem { bag_slot: 5 },
        ),
        (
            action("itemusemany", " 25 ", 5),
            ClientCommand::UseBagItems {
                bag_slot: 5,
                quantity: 25,
            },
        ),
        (
            action("itemusemany", "999999", 5),
            ClientCommand::UseBagItems {
                bag_slot: 5,
                quantity: u16::MAX,
            },
        ),
        (
            action("portrait", "", 17),
            ClientCommand::SetPortrait { index: 17 },
        ),
        (
            action("upskill", "dao/jian", 0),
            ClientCommand::UpgradeSkill {
                skill_id: "dao/jian".into(),
            },
        ),
        (
            action("assignskill", "dao/jian", 4),
            ClientCommand::AssignQuickSkill {
                skill_id: "dao/jian".into(),
                slot: 4,
            },
        ),
        (
            action("attack", "npc-7", 0),
            ClientCommand::Attack {
                target_id: "npc-7".into(),
            },
        ),
        (
            action("tradelock", "", 0),
            ClientCommand::Trade {
                intent: TradeAct::Lock.into(),
            },
        ),
        (
            action("tradeok", "", 0),
            ClientCommand::Trade {
                intent: TradeAct::Confirm.into(),
            },
        ),
        (
            action("tradecancel", "", 0),
            ClientCommand::Trade {
                intent: TradeAct::Cancel.into(),
            },
        ),
        (
            action("teaminvite", "队员乙", 0),
            ClientCommand::Team(TeamCommand::Invite {
                target: "队员乙".into(),
            }),
        ),
        (
            action("teamapply", "队长甲", 0),
            ClientCommand::Team(TeamCommand::Apply {
                leader: "队长甲".into(),
            }),
        ),
        (
            action("teamapplicationaccept", "申请人甲", 0),
            ClientCommand::Team(TeamCommand::AcceptApplication {
                applicant: "申请人甲".into(),
            }),
        ),
        (
            action("teamapplicationreject", "申请人乙", 0),
            ClientCommand::Team(TeamCommand::RejectApplication {
                applicant: "申请人乙".into(),
            }),
        ),
        (
            action("transferleader", "队员乙", 0),
            ClientCommand::Team(TeamCommand::TransferLeader {
                target: "队员乙".into(),
            }),
        ),
        (
            action("friendadd", "好友乙", 0),
            ClientCommand::FriendAdd {
                name: "好友乙".into(),
            },
        ),
        (
            action("frienddel", "好友乙", 0),
            ClientCommand::FriendRemove {
                name: "好友乙".into(),
            },
        ),
        (
            action("enemyadd", "仇敌丁", 0),
            ClientCommand::FriendRelationSet {
                name: "仇敌丁".into(),
                kind: FriendRelationKind::Enemy,
                present: true,
            },
        ),
        (
            action("blockdel", "屏蔽戊", 0),
            ClientCommand::FriendRelationSet {
                name: "屏蔽戊".into(),
                kind: FriendRelationKind::Blocked,
                present: false,
            },
        ),
        (
            action("tradereq", "entity/player/乙", 0),
            ClientCommand::TradeRequest {
                target_id: "entity/player/乙".into(),
            },
        ),
    ];
    for (source, expected) in cases {
        assert_eq!(ClientCommand::try_from(source), Ok(expected));
    }
}

#[test]
fn malformed_typed_actions_are_rejected() {
    for source in [
        action("alloc", "unknown", 1),
        action("equip", "", 1000),
        action("movebag", "1000", 1),
        action("movebag", "1", 1000),
        action("unequip", "", 10),
        action("movebag", "invalid", 1),
        action("cast", "", 0),
        action("cast", "dao/jian", 0),
        action("attack", "", 0),
        action("upskill", "", 0),
        action("teaminvite", "", 0),
        action("teamapply", "", 0),
        action("teamapplicationaccept", "", 0),
        action("teamapplicationreject", "", 0),
        action("friendadd", "", 0),
        action("tradereq", "", 0),
    ] {
        assert!(ClientCommand::try_from(source).is_err());
    }
}

#[test]
fn chat_is_a_first_class_typed_command() {
    assert_eq!(
        ClientCommand::try_from(ServerAction::Chat {
            channel: 5,
            text: "hello".into(),
            to: "好友乙".into(),
            show: String::new(),
        }),
        Ok(ClientCommand::Chat {
            channel: 5,
            text: "hello".into(),
            to: "好友乙".into(),
            show: String::new(),
        })
    );
    assert!(ClientCommand::try_from(ServerAction::Chat {
        channel: 5,
        text: "hello".into(),
        to: String::new(),
        show: String::new(),
    })
    .is_err());
}

#[test]
fn validation_errors_are_readable() {
    assert_eq!(
        CommandError::InvalidIndex {
            verb: "equip".into(),
            value: 999,
        }
        .to_string(),
        "invalid index 999 for equip"
    );
    assert_eq!(
        CommandError::InvalidArgument {
            verb: "cast".into(),
            value: "".into(),
        }
        .to_string(),
        "invalid argument \"\" for cast"
    );
    assert_eq!(
        CommandError::UnsupportedAction {
            verb: "chat".into(),
        }
        .to_string(),
        "unsupported typed action chat"
    );
}

#[test]
fn activity_shortcut_requests_stay_typed_through_the_app_boundary() {
    // Arrange
    let request = xlqy_core::welfare::WelfareAction::OpenAmbassador("welfare".into());

    // Act
    let command = ClientCommand::try_from(ServerAction::Welfare(request.clone()));

    // Assert
    assert_eq!(command, Ok(ClientCommand::Welfare(request)));
}

#[test]
fn mailbox_requests_stay_typed_through_the_app_boundary() {
    // Arrange
    let request = xlqy_core::mailbox::MailboxAction::Claim(7);

    // Act
    let command = ClientCommand::try_from(ServerAction::Mailbox(request));

    // Assert
    assert_eq!(command, Ok(ClientCommand::Mailbox(request)));
}

#[test]
fn afk_requests_stay_typed_through_the_app_boundary() {
    // Arrange
    let request = xlqy_core::afk::AfkRequest::offline(true);

    // Act
    let command = ClientCommand::try_from(ServerAction::Afk(request));

    // Assert
    assert_eq!(command, Ok(ClientCommand::Afk(request)));
}

#[test]
fn discard_needs_a_nonzero_stamp_and_an_in_range_slot() {
    use xlqy_core::DiscardTarget;
    for (target, guard) in [
        (
            DiscardTarget::Drop {
                slot: 999,
                quantity: 1,
            },
            0,
        ),
        (
            DiscardTarget::Drop {
                slot: 999,
                quantity: 0,
            },
            1,
        ),
        (DiscardTarget::Menu(1000), 1),
        (DiscardTarget::Craft(32), 1),
    ] {
        assert!(ClientCommand::try_from(ServerAction::Discard { target, guard }).is_err());
    }
    assert!(ClientCommand::try_from(ServerAction::Craft {
        action: 20,
        recipe: String::new(),
        quantity: 1,
    })
    .is_err());
}

#[test]
fn destroy_crosses_the_app_boundary_with_the_original_empty_name() {
    // Arrange: KmCombined::GetName is "" for 销毁 (Combined.cpp:296-302).
    let action = ServerAction::Discard {
        target: xlqy_core::DiscardTarget::Craft(4),
        guard: 35,
    };

    // Act
    let command = ClientCommand::try_from(action);

    // Assert
    assert_eq!(
        command,
        Ok(ClientCommand::Craft {
            discard_guard: 35,
            action: 20,
            recipe: String::new(),
            quantity: 1,
        })
    );
}

#[test]
fn a_recipe_operation_still_needs_its_recipe_name() {
    // Arrange
    let action = ServerAction::Craft {
        action: 4,
        recipe: String::new(),
        quantity: 1,
    };

    // Act
    let command = ClientCommand::try_from(action);

    // Assert
    assert!(command.is_err());
}

#[test]
fn store_batch_validates_direction_capacity_duplicates_and_guards() {
    let cmd = |deposit, picks| ClientCommand::try_from(ServerAction::StoreBatch { deposit, picks });
    assert!(cmd(true, vec![(999, 1)]).is_ok());
    assert!(cmd(false, vec![(1999, 2)]).is_ok());
    assert!(cmd(true, vec![(1000, 1)]).is_err());
    assert!(cmd(false, vec![(2000, 1)]).is_err());
    assert!(cmd(false, vec![(1, 0)]).is_err());
    assert!(cmd(false, vec![(1, 3), (1, 2)]).is_err());
    assert!(cmd(false, vec![]).is_err());
    assert!(cmd(false, (0..41).map(|i| (i, 44)).collect()).is_err());
}
