use super::*;

#[test]
fn task_snapshot_coalescer_preserves_fbs_only_frames() {
    let player = PlayerState::default();
    let heartbeat = crate::snapshot::encode_heartbeat(7, 11);
    let mut response = Out::new();
    response.push(Outgoing::Encoded(heartbeat.clone()));

    coalesce_buffered_task_snapshot(
        &mut response,
        &player,
        &crate::world::test_game_data(),
        false,
    )
    .expect("heartbeat is outside the legacy S2cMsg family");

    let mut batch = Out::new();
    outgoing::push_batch(&mut batch, &mut response);
    let frame = engine_session::Encode::encode(batch.take().remove(0));
    assert_eq!(frame, heartbeat);
}

#[test]
fn task_snapshot_coalescer_appends_the_final_changed_state_once() {
    let mut player = PlayerState::default();
    crate::task_state::activate_from_source(
        &mut player,
        "【启缘篇】消灭害虫",
        "【启缘篇】消灭害虫",
        0,
        false,
    )
    .expect("activate source task");
    let chat = S2cMsg::Chat {
        channel: xlqy3_shared::chat_channel::SYSTEM,
        from: String::new(),
        to: String::new(),
        text: "kill committed".into(),
    };
    let mut response = Out::new();
    response.push(Outgoing::Message(crate::task_state::snapshot(
        &player,
        &crate::world::test_game_data(),
    )));
    response.push(Outgoing::Encoded(xlqy3_shared::encode::encode_s2c(&chat)));

    coalesce_buffered_task_snapshot(
        &mut response,
        &player,
        &crate::world::test_game_data(),
        true,
    )
    .expect("append changed task snapshot");

    let decoded = outgoing::game_messages(&response);
    assert_eq!(decoded.len(), 2);
    assert!(matches!(decoded[0], S2cMsg::Chat { .. }));
    assert!(matches!(decoded[1], S2cMsg::TaskSnapshot { .. }));
}


#[test]
fn accepted_active_skill_interrupts_the_basic_attack_cycle() {
    // Arrange
    let mut player = PlayerState {
        basic_attack_target: "entity/enemy/1".into(),
        basic_attack_phase: BASIC_ATTACK_WINDING_UP,
        basic_attack_action: 13,
        basic_attack_cycle_started: Some(Instant::now()),
        basic_attack_action_until: Some(Instant::now()),
        basic_attack_deadline: Some(Instant::now()),
        ..PlayerState::default()
    };

    // Act
    interrupt_basic_attack_for_skill(&mut player);

    // Assert
    assert!(player.basic_attack_target.is_empty());
    assert_eq!(player.basic_attack_phase, BASIC_ATTACK_IDLE);
    assert_eq!(player.basic_attack_action, 0);
    assert!(player.basic_attack_cycle_started.is_none());
    assert!(player.basic_attack_action_until.is_none());
    assert!(player.basic_attack_deadline.is_none());
}


#[test]
fn movement_interrupts_and_retires_a_pending_peeling_action() {
    // Arrange
    let mut player = PlayerState {
        name: "采集者".into(),
        map: "花雨洞".into(),
        pending_resource_action: Some(PendingResourceAction {
            interaction: EntityInteraction::Item,
            npc_id: "entity/corpse/1".into(),
            skill_id: "生活/剥取".into(),
            ..PendingResourceAction::default()
        }),
        ..PlayerState::default()
    };

    // Act
    let message = interrupt_pending_resource_action(&mut player, "interrupted-by-movement")
        .expect("pending peeling cancellation");

    // Assert
    assert!(player.pending_resource_action.is_none());
    assert!(matches!(
        message,
        S2cMsg::ActionResult {
            kind: ActionKind::Interact,
            result: ActionResultKind::Rejected,
            target_id,
            skill_id,
            reason,
            ..
        } if target_id == "entity/corpse/1"
            && skill_id == "生活/剥取"
            && reason == "interrupted-by-movement"
    ));
}


#[test]
fn durable_source_variable_sync_preserves_client_locals_and_refreshes_kill_counts() {
    let mut world = crate::world::World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    let mut player = PlayerState {
        name: "少侠".into(),
        ..PlayerState::default()
    };
    player.task_vars.insert("消灭害虫".into(), 1);
    player
        .task_state
        .source_kill_counts
        .insert("花蝴蝶".into(), 20);
    world.client_script_variables.insert(
        player.name.clone(),
        HashMap::from([("客户端临时选择".into(), 7), ("花蝴蝶".into(), 19)]),
    );

    synchronize_source_client_variables(&mut world, &player);

    let variables = &world.client_script_variables[&player.name];
    assert_eq!(variables["客户端临时选择"], 7);
    assert_eq!(variables["消灭害虫"], 1);
    assert_eq!(variables["花蝴蝶"], 20);
}


#[tokio::test]
async fn same_owner_character_selection_waits_for_disconnect_release() {
    // Arrange
    let world = crate::world::share(crate::world::World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    ));
    let player = PlayerState {
        name: "刷新少侠".into(),
        ..PlayerState::default()
    };
    let token = register_online_player(&world, "owner", &player)
        .await
        .expect("first session");
    let release_world = world.clone();
    let release_player = player.clone();
    let release = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(30)).await;
        unregister_online_player(&release_world, "owner", &release_player, &token).await
    });

    // Act
    let result = wait_for_connected_selection_release(
        &world,
        "owner",
        "刷新少侠",
        Duration::from_millis(250),
    )
    .await;

    // Assert
    assert!(result.is_ok(), "{result:?}");
    assert!(release.await.expect("release task"));
    assert!(world.lease().await.owners.linked.is_empty());
}

#[tokio::test]
async fn character_selection_does_not_wait_for_a_different_owner() {
    // Arrange
    let world = crate::world::share(crate::world::World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    ));
    let player = PlayerState {
        name: "占用角色".into(),
        ..PlayerState::default()
    };
    register_online_player(&world, "first-owner", &player)
        .await
        .expect("first session");

    // Act
    let result = wait_for_connected_selection_release(
        &world,
        "second-owner",
        "占用角色",
        Duration::from_secs(1),
    )
    .await;

    // Assert
    assert_eq!(
        result
            .expect_err("different owner must be rejected")
            .to_string(),
        "角色帐号不对应"
    );
}


#[test]
fn skill_action_results_preserve_stable_skill_and_client_action_ids() {
    let player = PlayerState {
        name: "少侠".into(),
        map: "杭州城".into(),
        ..PlayerState::default()
    };
    let event = rejected_skill_action(
        &player,
        "npc-7",
        "三昧真火",
        "儒家/火系/014",
        42,
        "cooldown",
    );
    assert!(matches!(
        event,
        S2cMsg::ActionResult {
            kind: ActionKind::Skill,
            result: ActionResultKind::Rejected,
            ref skill_id,
            client_action_id: 42,
            ref reason,
            ..
        } if skill_id == "儒家/火系/014" && reason == "cooldown"
    ));
}

#[test]
fn expression_guards_match_the_selected_client() {
    // Arrange / Act / Assert: unknown ids fail closed.
    let mut player = PlayerState::default();
    assert_eq!(
        appearance_action_rejection(&player, 19),
        Some("appearance-action-unknown")
    );

    // Arrange / Act / Assert: mounted state has source precedence.
    player.inventory.equip[8] = Some(xlqy3_shared::models::ItemSlot {
        name: "雪刃虎".into(),
        quantity: 1,
        ..xlqy3_shared::models::ItemSlot::default()
    });
    player.mount_id = 1;
    player.mount_active = true;
    assert_eq!(
        appearance_action_rejection(&player, 20),
        Some("appearance-action-mounted")
    );

    // Arrange / Act / Assert: transformation and death retain exact reasons.
    player.mount_active = false;
    player.cloth_appearance = 7 << 8;
    assert_eq!(
        appearance_action_rejection(&player, 20),
        Some("appearance-action-transformed")
    );
    player.cloth_appearance = 0;
    player.dead = true;
    assert_eq!(
        appearance_action_rejection(&player, 28),
        Some("appearance-action-dead")
    );
    player.dead = false;
    assert_eq!(appearance_action_rejection(&player, 28), None);
}

#[test]
fn joining_observer_receives_only_visible_persistent_expression_poses() {
    // Arrange
    let visible_player = PlayerState {
        name: "弹琴者".into(),
        x: 100,
        y: 200,
        move_direction: 6,
        appearance_action: 25,
        ..PlayerState::default()
    };
    let hidden_player = PlayerState {
        name: "隐藏者".into(),
        appearance_action: 20,
        ..PlayerState::default()
    };
    let idle_player = PlayerState {
        name: "站立者".into(),
        appearance_action: 0,
        ..PlayerState::default()
    };
    let online = [visible_player.clone(), hidden_player, idle_player.clone()]
        .into_iter()
        .map(|player| (player.name.clone(), player))
        .collect();
    let visible = [visible_player, idle_player]
        .into_iter()
        .map(|player| {
            crate::world::player_view_with(&player, &crate::skills::SkillCatalogue::default(), None)
        })
        .collect::<Vec<_>>();

    // Act
    let poses = visible_appearance_poses(&online, &visible);

    // Assert
    assert!(matches!(
        poses.as_slice(),
        [S2cMsg::PlayerStand {
            id,
            x: 100,
            y: 200,
            direction: 6,
            appearance_action: 25,
            ..
        }] if id == "entity/player/弹琴者"
    ));
}


#[test]
fn ordinary_friend_membership_and_favor_source_change_atomically() {
    let mut player = PlayerState::default();
    set_ordinary_friend(&mut player, "灵儿", true);
    assert_eq!(*player.friends, vec!["灵儿"]);
    assert_eq!(player.task_state.source_values["好友列表"]["灵儿"], 0);

    player
        .task_state
        .source_values
        .get_mut("好友列表")
        .unwrap()
        .insert("灵儿".into(), 137);
    set_ordinary_friend(&mut player, "灵儿", true);
    assert_eq!(*player.friends, vec!["灵儿"], "re-add is idempotent");
    assert_eq!(player.task_state.source_values["好友列表"]["灵儿"], 137);

    set_ordinary_friend(&mut player, "灵儿", false);
    assert!(player.friends.is_empty());
    assert!(!player.task_state.source_values.contains_key("好友列表"));
}


#[test]
fn observer_projection_detects_vending_but_not_private_economy_changes() {
    // Arrange
    let before = PlayerState {
        name: "摊主甲".into(),
        ..PlayerState::default()
    };
    let mut vending = before.clone();
    vending.on_sale = true;
    vending.sale_ad = "好货".into();
    let mut private_inventory = before.clone();
    private_inventory.gold = 9_999;
    let world = crate::world::World::new(
        Default::default(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        Default::default(),
    );

    // Act
    let vending_changed = player_observer_projection_changed(&before, &vending, &world.data);
    let private_inventory_changed =
        player_observer_projection_changed(&before, &private_inventory, &world.data);

    // Assert
    assert!(vending_changed);
    assert!(!private_inventory_changed);
}


#[test]
fn assistant_action_correlation_reads_typed_flatbuffer_frames() {
    let accepted = S2cMsg::ActionResult {
        kind: ActionKind::Skill,
        result: ActionResultKind::Accepted,
        actor_id: "player/助手测试".into(),
        target_id: "npc/强盗".into(),
        ability: "雷啸千里".into(),
        actor_x: 100,
        actor_y: 200,
        target_x: 300,
        target_y: 400,
        direction: 3,
        damage: 0,
        target_life: 100,
        target_life_max: 100,
        critical: false,
        item_name: String::new(),
        quantity: 0,
        map_id: "武夷山".into(),
        reason: String::new(),
        skill_id: "skill/雷啸千里".into(),
        client_action_id: 77,
    };
    assert!(assistant_action_was_accepted(
        &one(Outgoing::Encoded(xlqy3_shared::encode::encode_s2c(
            &accepted
        ))),
        77
    ));
    let mut rejected = accepted.clone();
    let S2cMsg::ActionResult { result, reason, .. } = &mut rejected else {
        unreachable!("constructed action result")
    };
    *result = ActionResultKind::Rejected;
    *reason = "cooldown".into();
    assert!(!assistant_action_was_accepted(
        &one(Outgoing::Encoded(xlqy3_shared::encode::encode_s2c(
            &rejected
        ))),
        77,
    ));

    fn one(outgoing: Outgoing) -> Out {
        let mut out = Out::new();
        out.push(outgoing);
        out
    }
}


#[test]
fn assistant_learning_uses_only_the_four_source_allowlisted_scripts() {
    // Arrange / Act / Assert
    assert_eq!(
        assistant_learning_script("", 0),
        Ok("talk\\杭州城\\释家传功长老.txt")
    );
    assert_eq!(
        assistant_learning_script("", 1),
        Ok("talk\\杭州城\\儒家传功长老.txt")
    );
    assert_eq!(
        assistant_learning_script("", 2),
        Ok("talk\\杭州城\\道家传功长老.txt")
    );
    assert_eq!(
        assistant_learning_script("", 3),
        Ok("talk\\杭州城\\生活技能指导员.txt")
    );
    assert_eq!(
        assistant_learning_script("talk\\anything.txt", 0),
        Err("invalid-assistant-learning-payload")
    );
    assert_eq!(
        assistant_learning_script("", 4),
        Err("invalid-assistant-learning-discipline")
    );
}

