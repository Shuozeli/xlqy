#![cfg(test)]

use super::*;

#[test]
fn selected_random_spc_pos_items_retain_source_consumption_and_pk_rejection() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("portals");
    let passability = crate::passability::PassabilityMap::load(&data);

    for (item_name, pk_mode, consumed, travelled) in [
        ("随机传送卷轴", 1, false, true),
        ("随机传送符", 1, true, true),
        ("随机传送卷轴", 2, false, false),
        ("随机传送符", 2, true, false),
    ] {
        let script = ir
            .script(&format!("task/物品/{item_name}.txt"))
            .unwrap_or_else(|| panic!("source item script {item_name}"));
        let selected_item = items
            .new_slot(item_name, 1)
            .unwrap_or_else(|_| panic!("source item {item_name}"));
        let mut player = PlayerState {
            map: "杭州城".into(),
            x: 6_500,
            y: 8_400,
            ..PlayerState::default()
        };
        player.inventory.bag[0] = Some(selected_item.clone());
        let intent = crate::inventory::ItemScriptUse {
            container: ItemContainer::Bag,
            slot: 0,
            selected_item,
            script_file: script.virtual_path.clone(),
            delay_ticks: 0,
        };
        let mut map = crate::world::MapInstance::new("杭州城".into());
        map.pk_mode = pk_mode;
        let maps = HashMap::from([("杭州城".into(), map)]);
        let mut session = TaskDialogueSession::new_item_script(script, &player, &intent)
            .expect("source item session");
        let advance = session
            .start_inner(
                &mut player,
                TaskRuntime {
                    items: Some(&items),
                    ir: Some(&ir),
                    maps: Some(&maps),
                    portals: Some(&portals),
                    passability: Some(&passability),
                    skills: Some(&skills),
                    ..TaskRuntime::default()
                },
            )
            .expect("source random teleport item");

        assert!(advance.complete, "{item_name} must complete immediately");
        assert_eq!(advance.effects.travel_changed, travelled, "{item_name}");
        assert_eq!(session.item_was_consumed(), Some(consumed), "{item_name}");
        assert_eq!(player.inventory.bag[0].is_none(), consumed, "{item_name}");
        if travelled {
            assert_eq!(player.x % crate::passability::CELL_WIDTH, 32);
            assert_eq!(player.y % crate::passability::CELL_HEIGHT, 16);
            assert!(passability.is_passable("杭州城", player.x, player.y, false));
            assert!(!passability.source_city_contains("杭州城", player.x, player.y));
            assert!(advance.effects.system_messages.is_empty());
        } else {
            assert_eq!((player.x, player.y), (6_500, 8_400));
            assert_eq!(
                advance.effects.system_messages,
                ["你所在的地图不能随机传送"],
            );
        }
    }
}
#[test]
fn selected_random_spc_pos_surface_is_exactly_the_two_item_scripts() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut calls = Vec::new();
    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if instruction.source_vm_reachable && instruction.host_name == "RandomSpcPos" {
                assert_eq!(instruction.op, "host_call");
                assert!(instruction.arguments.is_empty());
                calls.push((
                    script.virtual_path.as_str(),
                    instruction.source_line,
                    instruction.raw.trim(),
                ));
            }
        }
    }
    assert_eq!(
        calls,
        [
            (r"\Task\物品\随机传送卷轴.txt", 3, "RandomSpcPos()"),
            (r"\Task\物品\随机传送符.txt", 3, "RandomSpcPos()"),
        ]
    );
}
#[test]
fn goto_team_head_uses_source_leader_lookup_pk_region_and_actor_only_move() {
    use xlqy3_shared::models::Gender;

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    let maps = HashMap::from([
        ("杭州城".into(), {
            let mut map = crate::world::MapInstance::new("杭州城".into());
            map.pk_mode = 2;
            map
        }),
        ("太湖".into(), crate::world::MapInstance::new("太湖".into())),
        ("仙霞岭".into(), {
            let mut map = crate::world::MapInstance::new("仙霞岭".into());
            map.pk_mode = 2;
            map
        }),
        (
            "江陵府".into(),
            crate::world::MapInstance::new("江陵府".into()),
        ),
    ]);
    let leader_party = crate::party::SourcePartySnapshot {
        id: "party/team-head".into(),
        leader: "队长".into(),
        members: vec!["队长".into(), "队员".into()],
    };

    let execute =
        |party: Option<crate::party::SourcePartySnapshot>,
         players: Vec<crate::world::SourceOnlinePlayerSnapshot>| {
            let mut online = source_connections(players.len(), players);
            online.parties = party.into_iter().collect();
            let mut actor = PlayerState {
                name: "队员".into(),
                map: "杭州城".into(),
                x: 1_024,
                y: 1_056,
                move_direction: 7,
                move_running: true,
                basic_attack_target: "npc/team-head/old-target".into(),
                on_sale: true,
                dead: true,
                ..PlayerState::default()
            };
            actor.source_flags[crate::source_flags::PUNISH] = 3_600;
            let before = actor.clone();
            let mut host = PlayerTaskHost::new(&mut actor);
            host.maps = Some(&maps);
            host.portals = Some(&portals);
            host.online_players = Some(&online);
            invoke_player_host(&mut host, &mut HashMap::new(), "GotoTeamHead", Vec::new());
            let mutated = host.mutated;
            let effects = std::mem::take(&mut host.effects);
            drop(host);
            (actor, before, mutated, effects)
        };

    let (actor, before, mutated, effects) = execute(None, Vec::new());
    assert_eq!(
        serde_json::to_value(actor).unwrap(),
        serde_json::to_value(before).unwrap()
    );
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["你没有组队"]);

    let actor_party = crate::party::SourcePartySnapshot {
        id: "party/self-leader".into(),
        leader: "队员".into(),
        members: vec!["队员".into()],
    };
    let (_, _, mutated, effects) = execute(Some(actor_party), Vec::new());
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["你就是队长"]);

    let (_, _, mutated, effects) = execute(Some(leader_party.clone()), Vec::new());
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["队长不在线"]);

    let (_, _, mutated, effects) = execute(
        Some(leader_party.clone()),
        vec![online_player(
            "队长",
            Gender::Female,
            "",
            "不存在",
            2_000,
            2_016,
        )],
    );
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["队长所在的地图不能传送"]);

    let (_, _, mutated, effects) = execute(
        Some(leader_party.clone()),
        vec![online_player(
            "队长",
            Gender::Female,
            "",
            "仙霞岭",
            2_048,
            2_080,
        )],
    );
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["队长所在的地图不能传送"]);

    let (_, _, mutated, effects) = execute(
        Some(leader_party.clone()),
        vec![online_player(
            "队长",
            Gender::Female,
            "",
            "江陵府",
            3_072,
            3_104,
        )],
    );
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["跨区域不能组队传送"]);

    let mut leader = online_player("队长", Gender::Female, "", "太湖", 4_096, 4_128);
    leader.on_sale = true;
    leader.punished = true;
    let leader_before = leader.clone();
    let (actor, before, mutated, effects) = execute(Some(leader_party), vec![leader.clone()]);
    assert_eq!(
        (
            actor.map.as_str(),
            actor.x,
            actor.y,
            actor.move_direction,
            actor.move_running,
            actor.basic_attack_target.as_str(),
            actor.on_sale,
            actor.source_flags[crate::source_flags::PUNISH],
            actor.dead,
        ),
        ("太湖", 4_096, 4_128, 7, false, "", true, 3_600, true),
        "caller-map PK, vending, punishment, and death are not host filters",
    );
    assert_eq!(
        leader, leader_before,
        "the online leader snapshot remains read-only"
    );
    assert_ne!(
        serde_json::to_value(actor).unwrap(),
        serde_json::to_value(before).unwrap()
    );
    assert!(mutated);
    assert!(effects.state_changed);
    assert!(effects.travel_changed);
    assert!(effects.system_messages.is_empty());
}
#[test]
fn selected_goto_team_head_items_preserve_scroll_retention_and_talisman_consumption() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    let mut calls = ir
        .server_scripts
        .iter()
        .flat_map(|script| {
            script.instructions.iter().filter_map(|instruction| {
                (instruction.source_vm_reachable && instruction.host_name == "GotoTeamHead")
                    .then_some((
                        script.virtual_path.as_str(),
                        instruction.source_line,
                        instruction.raw.trim(),
                    ))
            })
        })
        .collect::<Vec<_>>();
    calls.sort_unstable();
    assert_eq!(
        calls,
        [
            (r"\Task\物品\组队传送卷轴.txt", 3, "GotoTeamHead()"),
            (r"\Task\物品\组队传送符.txt", 3, "GotoTeamHead()"),
        ],
    );

    for (item_name, script_path, client_use_mode, consumed) in [
        ("组队传送卷轴", r"\task\物品\组队传送卷轴.txt", 0, false),
        ("组队传送符", r"\task\物品\组队传送符.txt", 1, true),
    ] {
        let definition = items.definition(item_name).expect("team-head item");
        assert_eq!(
            (
                definition.kind.source_id,
                definition.behavior.script_file.as_deref(),
                definition.behavior.client_use_mode,
                definition.behavior.duration_seconds,
            ),
            (15, Some(script_path), Some(client_use_mode), 1,),
            "{item_name}",
        );
        let script = ir.script(script_path).expect("team-head item script");
        assert!(script.instructions.iter().any(|instruction| {
            instruction.source_line == 2
                && instruction.host_name == "AddEffect"
                && instruction.arguments[0].string() == Some(r"\Skill\效果\升级\001.txt")
        }));
        assert!(script.instructions.iter().any(|instruction| {
            instruction.source_line == 3
                && instruction.host_name == "GotoTeamHead"
                && instruction.arguments.is_empty()
        }));
        assert_eq!(
            script.instructions.iter().any(|instruction| {
                instruction.source_line == 4
                    && instruction.host_name == "UseItem"
                    && instruction.arguments[0].integer() == Some(0)
            }),
            !consumed,
            "{item_name}",
        );

        let maps = HashMap::from([
            (
                "杭州城".into(),
                crate::world::MapInstance::new("杭州城".into()),
            ),
            ("太湖".into(), crate::world::MapInstance::new("太湖".into())),
        ]);
        let mut online = source_connections(
            1,
            vec![online_player(
                "队长",
                xlqy3_shared::models::Gender::Female,
                "",
                "太湖",
                2_048,
                2_080,
            )],
        );
        online.parties.push(crate::party::SourcePartySnapshot {
            id: "party/production-team-head".into(),
            leader: "队长".into(),
            members: vec!["队长".into(), "队员".into()],
        });

        let selected_item = items
            .new_slot(item_name, 2)
            .expect("production team-head item");
        let mut actor = PlayerState {
            name: "队员".into(),
            map: "杭州城".into(),
            x: 1_024,
            y: 1_056,
            move_direction: 6,
            move_running: true,
            ..PlayerState::default()
        };
        actor.inventory.bag[0] = Some(selected_item.clone());
        let intent = crate::inventory::ItemScriptUse {
            container: ItemContainer::Bag,
            slot: 0,
            selected_item,
            script_file: script.virtual_path.clone(),
            delay_ticks: 0,
        };
        let mut session =
            TaskDialogueSession::new_item_script(script, &actor, &intent).expect("item VM");
        let advance = session
            .start_inner(
                &mut actor,
                TaskRuntime {
                    items: Some(&items),
                    ir: Some(&ir),
                    online_players: Some(&online),
                    maps: Some(&maps),
                    portals: Some(&portals),
                    skills: Some(&skills),
                    ..TaskRuntime::default()
                },
            )
            .expect("source team-head item");
        assert!(advance.complete, "{item_name}");
        assert!(advance.mutated, "{item_name}");
        assert!(advance.effects.inventory_changed == consumed, "{item_name}");
        assert!(advance.effects.travel_changed, "{item_name}");
        assert_eq!(session.item_was_consumed(), Some(consumed), "{item_name}");
        assert_eq!(
            (
                actor.map.as_str(),
                actor.x,
                actor.y,
                actor.move_direction,
                actor.move_running,
                actor.inventory.bag[0].as_ref().map(|item| item.quantity),
            ),
            (
                "太湖",
                2_048,
                2_080,
                6,
                false,
                Some(if consumed { 1 } else { 2 }),
            ),
            "{item_name}",
        );
    }
}
#[test]
fn both_fly_uses_exact_partner_rejections_and_relocates_only_the_actor() {
    use xlqy3_shared::models::Gender;

    let mut home = crate::world::MapInstance::new("起点".into());
    home.pk_mode = 0;
    let mut remote = crate::world::MapInstance::new("远方".into());
    remote.pk_mode = 1;
    let mut blocked = crate::world::MapInstance::new("禁地".into());
    blocked.pk_mode = 2;
    let maps = HashMap::from([
        ("起点".into(), home),
        ("远方".into(), remote),
        ("禁地".into(), blocked),
    ]);
    let target = online_player("青岚", Gender::Female, "云峥", "远方", 7_104, 8_208);
    let mut variables = HashMap::new();

    for (partner, online, expected) in [
        ("", Vec::new(), "你还没有情侣"),
        ("未上线", vec![target.clone()], "你的情侣没有在线"),
        (
            "青岚",
            vec![online_player(
                "青岚",
                Gender::Female,
                "云峥",
                "不存在",
                1,
                2,
            )],
            "情侣所在的地图不能传送",
        ),
        (
            "青岚",
            vec![online_player("青岚", Gender::Female, "云峥", "禁地", 3, 4)],
            "情侣所在的地图不能传送",
        ),
    ] {
        let mut actor = PlayerState {
            name: "云峥".into(),
            gender: Gender::Male,
            partner: partner.into(),
            map: "起点".into(),
            x: 1_000,
            y: 2_000,
            move_direction: 6,
            move_running: true,
            ..PlayerState::default()
        };
        let online = source_connections(online.len(), online);
        let mut host = PlayerTaskHost::new(&mut actor);
        host.maps = Some(&maps);
        host.online_players = Some(&online);
        invoke_player_host(&mut host, &mut variables, "BothFly", Vec::new());
        assert_eq!(host.effects.system_messages, [expected], "{partner}");
        assert_eq!(
            (
                host.player.map.as_str(),
                host.player.x,
                host.player.y,
                host.player.move_direction,
                host.player.move_running,
            ),
            ("起点", 1_000, 2_000, 6, true),
        );
        assert!(!host.mutated);
    }

    let online = source_connections(
        2,
        vec![
            online_player("云峥", Gender::Male, "青岚", "起点", 1_000, 2_000),
            target.clone(),
        ],
    );
    let mut actor = PlayerState {
        name: "云峥".into(),
        gender: Gender::Male,
        partner: "青岚".into(),
        map: "起点".into(),
        x: 1_000,
        y: 2_000,
        move_direction: 6,
        move_running: true,
        ..PlayerState::default()
    };
    let mut host = PlayerTaskHost::new(&mut actor);
    host.maps = Some(&maps);
    host.online_players = Some(&online);
    invoke_player_host(&mut host, &mut variables, "BothFly", Vec::new());
    assert_eq!(
        (
            host.player.map.as_str(),
            host.player.x,
            host.player.y,
            host.player.move_direction,
            host.player.move_running,
        ),
        ("远方", 7_104, 8_208, 6, false),
    );
    assert_eq!(
        target,
        online_player("青岚", Gender::Female, "云峥", "远方", 7_104, 8_208),
        "the target snapshot must remain read-only",
    );
    assert!(host.mutated);
    assert!(host.effects.state_changed);
    assert!(host.effects.travel_changed);
    assert!(host.effects.system_messages.is_empty());
}
#[test]
fn random_transmit_preserves_source_counter_window_and_eligibility_order() {
    use xlqy3_shared::models::Gender;

    let mut safe = crate::world::MapInstance::new("缘分地图".into());
    safe.pk_mode = 1;
    let mut blocked = crate::world::MapInstance::new("禁地".into());
    blocked.pk_mode = 2;
    let maps = HashMap::from([("缘分地图".into(), safe), ("禁地".into(), blocked)]);
    let ordered = source_connections(
        12,
        vec![
            online_player("云峥", Gender::Male, "", "缘分地图", 10, 10),
            online_player("第一位", Gender::Female, "", "缘分地图", 20, 20),
            online_player("第二位", Gender::Female, "", "缘分地图", 30, 30),
            online_player("第三位", Gender::Female, "", "缘分地图", 40, 40),
            online_player("第四位", Gender::Female, "", "缘分地图", 50, 50),
            online_player("第五位", Gender::Female, "", "缘分地图", 60, 60),
            online_player("第六位", Gender::Female, "", "缘分地图", 70, 70),
            online_player("第七位", Gender::Female, "", "缘分地图", 80, 80),
            online_player("第八位", Gender::Female, "", "缘分地图", 90, 90),
            online_player("第九位", Gender::Female, "", "缘分地图", 100, 100),
            online_player("第十位", Gender::Female, "", "缘分地图", 110, 110),
            online_player("第十一位", Gender::Female, "", "缘分地图", 120, 120),
        ],
    );
    let mut actor = PlayerState {
        name: "云峥".into(),
        gender: Gender::Male,
        map: "缘分地图".into(),
        ..PlayerState::default()
    };
    let mut host = PlayerTaskHost::new(&mut actor);
    host.maps = Some(&maps);
    host.online_players = Some(&ordered);
    assert_eq!(
        host.source_random_transmit_destination(1).unwrap(),
        Some(("缘分地图".into(), 20, 20)),
    );
    assert_eq!(
        host.source_random_transmit_destination(10).unwrap(),
        Some(("缘分地图".into(), 20, 20)),
        "draw ten skips only the actor before inspecting the first candidate",
    );
    assert_eq!(
        host.source_random_transmit_destination(11).unwrap(),
        Some(("缘分地图".into(), 30, 30)),
    );
    assert_eq!(
        host.source_random_transmit_destination(12).unwrap(),
        Some(("缘分地图".into(), 40, 40)),
    );

    let filtered = source_connections(
        6,
        vec![
            online_player("云峥", Gender::Male, "", "缘分地图", 10, 10),
            online_player("同性", Gender::Male, "", "缘分地图", 20, 20),
            online_player("有情侣", Gender::Female, "某人", "缘分地图", 30, 30),
            online_player("无地图", Gender::Female, "", "不存在", 40, 40),
            online_player("禁地玩家", Gender::Female, "", "禁地", 50, 50),
            online_player("有缘人", Gender::Female, "", "缘分地图", 60, 70),
        ],
    );
    host.online_players = Some(&filtered);
    assert_eq!(
        host.source_random_transmit_destination(1).unwrap(),
        Some(("缘分地图".into(), 60, 70)),
    );
    let sparse_connections = source_connections(20, filtered.players.clone());
    host.online_players = Some(&sparse_connections);
    assert_eq!(
        host.source_random_transmit_destination(20).unwrap(),
        None,
        "pre-login connections raise the draw bound but never decrement Num",
    );
    host.online_players = Some(&filtered);

    let mut variables = HashMap::new();
    invoke_player_host(&mut host, &mut variables, "RandomTransmit", Vec::new());
    assert_eq!(
        (host.player.map.as_str(), host.player.x, host.player.y,),
        ("缘分地图", 60, 70),
    );
    assert!(host.effects.travel_changed);

    let none = source_connections(
        1,
        vec![online_player("云峥", Gender::Male, "", "缘分地图", 10, 10)],
    );
    let mut actor = PlayerState {
        name: "云峥".into(),
        gender: Gender::Male,
        map: "缘分地图".into(),
        x: 1,
        y: 2,
        ..PlayerState::default()
    };
    let mut host = PlayerTaskHost::new(&mut actor);
    host.maps = Some(&maps);
    host.online_players = Some(&none);
    invoke_player_host(&mut host, &mut variables, "RandomTransmit", Vec::new());
    assert_eq!(host.effects.system_messages, ["没有找到和你有缘分的人"]);
    assert_eq!((host.player.x, host.player.y), (1, 2));
    assert!(!host.mutated);
}
#[test]
fn random_recall_preserves_source_window_and_stages_only_the_target_owner() {
    use xlqy3_shared::models::Gender;

    let mut actor_map = crate::world::MapInstance::new("召唤地".into());
    actor_map.pk_mode = 2;
    let mut safe = crate::world::MapInstance::new("缘分地图".into());
    safe.pk_mode = 1;
    let mut blocked = crate::world::MapInstance::new("禁地".into());
    blocked.pk_mode = 2;
    let maps = HashMap::from([
        ("召唤地".into(), actor_map),
        ("缘分地图".into(), safe),
        ("禁地".into(), blocked),
    ]);
    let ordered = source_connections(
        12,
        vec![
            online_player("云峥", Gender::Male, "", "召唤地", 800, 900),
            online_player("第一位", Gender::Female, "", "缘分地图", 20, 20),
            online_player("第二位", Gender::Female, "", "缘分地图", 30, 30),
            online_player("第三位", Gender::Female, "", "缘分地图", 40, 40),
            online_player("第四位", Gender::Female, "", "缘分地图", 50, 50),
            online_player("第五位", Gender::Female, "", "缘分地图", 60, 60),
            online_player("第六位", Gender::Female, "", "缘分地图", 70, 70),
            online_player("第七位", Gender::Female, "", "缘分地图", 80, 80),
            online_player("第八位", Gender::Female, "", "缘分地图", 90, 90),
            online_player("第九位", Gender::Female, "", "缘分地图", 100, 100),
            online_player("第十位", Gender::Female, "", "缘分地图", 110, 110),
            online_player("第十一位", Gender::Female, "", "缘分地图", 120, 120),
        ],
    );
    let mut actor = PlayerState {
        name: "云峥".into(),
        gender: Gender::Male,
        map: "召唤地".into(),
        x: 800,
        y: 900,
        move_direction: 6,
        move_running: true,
        ..PlayerState::default()
    };
    let actor_before = actor.clone();
    let mut host = PlayerTaskHost::new(&mut actor);
    host.maps = Some(&maps);
    host.online_players = Some(&ordered);
    assert_eq!(
        host.source_random_recall_target(1).unwrap().as_deref(),
        Some("第一位"),
    );
    assert_eq!(
        host.source_random_recall_target(10).unwrap().as_deref(),
        Some("第一位"),
        "draw ten skips only the actor before inspecting the first candidate",
    );
    assert_eq!(
        host.source_random_recall_target(11).unwrap().as_deref(),
        Some("第二位"),
    );
    assert_eq!(
        host.source_random_recall_target(12).unwrap().as_deref(),
        Some("第三位"),
    );

    let filtered = source_connections(
        6,
        vec![
            online_player("云峥", Gender::Male, "", "召唤地", 800, 900),
            online_player("同性", Gender::Male, "", "缘分地图", 20, 20),
            online_player("有情侣", Gender::Female, "某人", "缘分地图", 30, 30),
            online_player("无地图", Gender::Female, "", "不存在", 40, 40),
            online_player("禁地玩家", Gender::Female, "", "禁地", 50, 50),
            online_player("有缘人", Gender::Female, "", "缘分地图", 60, 70),
        ],
    );
    host.online_players = Some(&filtered);
    assert_eq!(
        host.source_random_recall_target(1).unwrap().as_deref(),
        Some("有缘人"),
    );
    let sparse_connections = source_connections(20, filtered.players.clone());
    host.online_players = Some(&sparse_connections);
    assert_eq!(
        host.source_random_recall_target(20).unwrap(),
        None,
        "pre-login connections raise the draw bound but never decrement Num",
    );
    host.online_players = Some(&filtered);

    let mut variables = HashMap::new();
    invoke_player_host(&mut host, &mut variables, "RandomRecall", Vec::new());
    assert_eq!(
        serde_json::to_value(&*host.player).unwrap(),
        serde_json::to_value(&actor_before).unwrap(),
        "RandomRecall must not mutate the initiating player",
    );
    assert!(!host.mutated);
    assert_eq!(host.effects, TaskMutationEffects::default());
    assert_eq!(
        host.world_actions,
        [TaskWorldAction::RemoteRecall(TaskRemoteRecallIntent {
            target_name: "有缘人".into(),
            destination_map: "召唤地".into(),
            destination_x: 800,
            destination_y: 900,
            interaction_id: "RandomRecall".into(),
            unavailable_message: "没有找到和你有缘分的人".into(),
            policy: TaskRemoteRecallPolicy::RandomFate {
                actor_gender: Gender::Male,
            },
        })],
    );

    let none = source_connections(
        1,
        vec![online_player("云峥", Gender::Male, "", "召唤地", 800, 900)],
    );
    host.online_players = Some(&none);
    host.world_actions.clear();
    invoke_player_host(&mut host, &mut variables, "RandomRecall", Vec::new());
    assert_eq!(host.effects.system_messages, ["没有找到和你有缘分的人"]);
    assert!(host.world_actions.is_empty());
}
#[test]
fn selected_random_recall_surface_is_exactly_the_source_event_script() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut calls = Vec::new();
    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if instruction.source_vm_reachable && instruction.host_name == "RandomRecall" {
                assert_eq!(instruction.op, "host_call");
                assert!(instruction.arguments.is_empty());
                calls.push((
                    script.virtual_path.as_str(),
                    instruction.source_line,
                    instruction.raw.trim(),
                ));
            }
        }
    }
    assert_eq!(calls, [(r"\Task\活动\庞龙活动2.txt", 11, "RandomRecall()")]);
}
#[test]
fn recall_player_uses_the_source_task_string_and_rejection_order() {
    fn execute(
        actor_pk: u8,
        target_pk: u8,
        target: Option<crate::world::SourceOnlinePlayerSnapshot>,
        target_name: &str,
    ) -> (
        PlayerState,
        PlayerState,
        bool,
        TaskMutationEffects,
        Vec<TaskWorldAction>,
    ) {
        let mut actor_map = crate::world::MapInstance::new("召唤地".into());
        actor_map.pk_mode = actor_pk;
        let mut target_map = crate::world::MapInstance::new("远程地图".into());
        target_map.pk_mode = target_pk;
        let maps = HashMap::from([
            ("召唤地".into(), actor_map),
            ("远程地图".into(), target_map),
        ]);
        let players = target.into_iter().collect::<Vec<_>>();
        let online = source_connections(players.len(), players);
        let mut actor = PlayerState {
            name: "召唤者".into(),
            map: "召唤地".into(),
            x: 1_024,
            y: 1_056,
            move_direction: 6,
            move_running: true,
            ..PlayerState::default()
        };
        actor.task_strings.insert("Name".into(), target_name.into());
        let before = actor.clone();
        let mut host = PlayerTaskHost::new(&mut actor);
        host.maps = Some(&maps);
        host.online_players = Some(&online);
        host.source_script_name = Some(r"\Task\特殊道具\通灵召唤符.txt".into());
        invoke_player_host(
            &mut host,
            &mut HashMap::new(),
            "RecallPlayer",
            vec![argument("variable", "Name", serde_json::Value::Null)],
        );
        let mutated = host.mutated;
        let effects = std::mem::take(&mut host.effects);
        let world_actions = std::mem::take(&mut host.world_actions);
        drop(host);
        (actor, before, mutated, effects, world_actions)
    }

    let target = online_player(
        "被召唤者",
        xlqy3_shared::models::Gender::Female,
        "",
        "远程地图",
        2_048,
        2_080,
    );
    let (_, _, mutated, effects, actions) = execute(2, 0, Some(target.clone()), "被召唤者");
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["你所在的地图不能召唤"]);
    assert!(actions.is_empty());

    let (_, _, mutated, effects, actions) = execute(0, 0, None, "被召唤者");
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["你要召唤的角色不在线"]);
    assert!(actions.is_empty());

    let mut blocked_and_vending = target.clone();
    blocked_and_vending.on_sale = true;
    blocked_and_vending.punished = true;
    let (_, _, _, effects, actions) =
        execute(0, 2, Some(blocked_and_vending.clone()), "被召唤者");
    assert_eq!(effects.system_messages, ["对方所在的地图不能召唤"]);
    assert!(actions.is_empty());

    let (_, _, _, effects, actions) = execute(0, 0, Some(blocked_and_vending), "被召唤者");
    assert_eq!(effects.system_messages, ["不能召唤正在摆摊的角色"]);
    assert!(actions.is_empty());

    let mut punished = target.clone();
    punished.punished = true;
    let (_, _, _, effects, actions) = execute(0, 0, Some(punished), "被召唤者");
    assert_eq!(effects.system_messages, ["不能召唤正在流放的角色"]);
    assert!(actions.is_empty());

    let (actor, before, mutated, effects, actions) = execute(0, 0, Some(target), "被召唤者");
    assert_eq!(
        serde_json::to_value(&actor).unwrap(),
        serde_json::to_value(&before).unwrap(),
        "a named remote recall mutates only its target owner"
    );
    assert!(!mutated);
    assert_eq!(effects, TaskMutationEffects::default());
    assert_eq!(
        actions,
        [TaskWorldAction::RemoteRecall(TaskRemoteRecallIntent {
            target_name: "被召唤者".into(),
            destination_map: "召唤地".into(),
            destination_x: 1_024,
            destination_y: 1_056,
            interaction_id: r"\Task\特殊道具\通灵召唤符.txt".into(),
            unavailable_message: "你要召唤的角色不在线".into(),
            policy: TaskRemoteRecallPolicy::NamedPlayer,
        })]
    );

    let self_target = online_player(
        "召唤者",
        xlqy3_shared::models::Gender::Male,
        "",
        "召唤地",
        1_024,
        1_056,
    );
    let (actor, before, mutated, effects, actions) = execute(0, 0, Some(self_target), "召唤者");
    assert!(mutated);
    assert!(effects.state_changed);
    assert!(effects.travel_changed);
    assert!(effects.system_messages.is_empty());
    assert!(actions.is_empty());
    assert_eq!(
        (
            actor.map.as_str(),
            actor.x,
            actor.y,
            actor.move_direction,
            actor.move_running,
        ),
        (
            before.map.as_str(),
            before.x,
            before.y,
            before.move_direction,
            false,
        ),
    );
}
#[test]
fn production_named_recall_item_prompts_then_consumes_and_stages_the_target_owner() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let item_script = ir
        .script("task/物品/通灵召唤符.txt")
        .expect("named-recall item script");
    let client_script = ir
        .script("talk/主角/通灵召唤符.txt")
        .expect("named-recall client input");
    let server_script = ir
        .script("task/特殊道具/通灵召唤符.txt")
        .expect("named-recall server task");
    assert_eq!(
        (
            item_script.virtual_path.as_str(),
            client_script.virtual_path.as_str(),
            server_script.virtual_path.as_str(),
        ),
        (
            r"\Task\物品\通灵召唤符.txt",
            r"\Talk\主角\通灵召唤符.txt",
            r"\Task\特殊道具\通灵召唤符.txt",
        ),
    );
    assert!(item_script.instructions.iter().any(|instruction| {
        instruction.source_line == 2
            && instruction.host_name == "UseItem"
            && instruction.arguments[0].integer() == Some(0)
    }));
    assert!(item_script.instructions.iter().any(|instruction| {
        instruction.source_line == 3
            && instruction.host_name == "RunScript"
            && instruction.normalized_target == "talk\\主角\\通灵召唤符.txt"
    }));
    assert!(client_script.instructions.iter().any(|instruction| {
        instruction.source_line == 2
            && instruction.host_name == "InputValue"
            && instruction.arguments[0].string() == Some("输入玩家名称")
            && instruction.arguments[1].integer() == Some(16)
    }));
    assert!(client_script.instructions.iter().any(|instruction| {
        instruction.source_line == 8 && instruction.host_name == "SetTaskStr"
    }));
    assert!(client_script.instructions.iter().any(|instruction| {
        instruction.source_line == 9
            && instruction.host_name == "RunTask"
            && instruction.normalized_target == "task\\特殊道具\\通灵召唤符.txt"
    }));
    assert!(server_script.instructions.iter().any(|instruction| {
        instruction.source_line == 7
            && instruction.host_name == "TakeItem"
            && instruction.arguments[0].string() == Some("通灵召唤符")
            && instruction.arguments[1].integer() == Some(1)
    }));
    assert!(server_script.instructions.iter().any(|instruction| {
        instruction.source_line == 9
            && instruction.host_name == "RecallPlayer"
            && instruction.arguments[0].variable() == Some("Name")
    }));

    let definition = items.definition("通灵召唤符").expect("named-recall item");
    assert_eq!(
        (
            definition.behavior.script_file.as_deref(),
            definition.behavior.client_use_mode,
            definition.behavior.duration_seconds,
        ),
        (Some(r"\task\物品\通灵召唤符.txt"), Some(0), 1),
    );

    let mut actor_map = crate::world::MapInstance::new("召唤地".into());
    actor_map.pk_mode = 0;
    let mut target_map = crate::world::MapInstance::new("远程地图".into());
    target_map.pk_mode = 1;
    let maps = HashMap::from([
        ("召唤地".into(), actor_map),
        ("远程地图".into(), target_map),
    ]);
    let online = source_connections(
        2,
        vec![
            online_player(
                "召唤者",
                xlqy3_shared::models::Gender::Male,
                "",
                "召唤地",
                1_024,
                1_056,
            ),
            online_player(
                "被召唤者",
                xlqy3_shared::models::Gender::Female,
                "",
                "远程地图",
                2_048,
                2_080,
            ),
        ],
    );
    let selected_item = items
        .new_slot("通灵召唤符", 1)
        .expect("production named-recall item");
    let mut actor = PlayerState {
        name: "召唤者".into(),
        map: "召唤地".into(),
        x: 1_024,
        y: 1_056,
        ..PlayerState::default()
    };
    actor.inventory.bag[0] = Some(selected_item.clone());
    let intent = crate::inventory::ItemScriptUse {
        container: ItemContainer::Bag,
        slot: 0,
        selected_item,
        script_file: item_script.virtual_path.clone(),
        delay_ticks: 0,
    };
    let mut session =
        TaskDialogueSession::new_item_script(item_script, &actor, &intent).expect("item VM");
    let prompt = session
        .start_inner(
            &mut actor,
            TaskRuntime {
                items: Some(&items),
                skills: Some(&skills),
                ir: Some(&ir),
                online_players: Some(&online),
                maps: Some(&maps),
                ..TaskRuntime::default()
            },
        )
        .expect("named-recall input prompt");
    let (interaction_id, node_id) = match prompt.message {
        Some(S2cMsg::DialogueNode {
            interaction_id,
            node_id,
            kind: DialogueNodeKind::Input,
            text,
            input_max_bytes: 16,
            ..
        }) if text == "输入玩家名称" => (interaction_id, node_id),
        other => panic!("unexpected named-recall prompt: {other:#?}"),
    };
    assert!(!prompt.complete);
    assert!(!prompt.mutated);
    assert_eq!(
        actor.inventory.bag[0].as_ref().map(|item| item.quantity),
        Some(1),
    );

    let advance = session
        .respond_inner(
            &interaction_id,
            &node_id,
            DialogueResponseKind::SubmitInput,
            "",
            "被召唤者",
            &mut actor,
            TaskRuntime {
                items: Some(&items),
                skills: Some(&skills),
                ir: Some(&ir),
                online_players: Some(&online),
                maps: Some(&maps),
                ..TaskRuntime::default()
            },
        )
        .expect("named-recall server handoff");
    assert!(advance.complete);
    assert!(advance.mutated);
    assert!(advance.effects.inventory_changed);
    assert!(actor.inventory.bag[0].is_none());
    assert_eq!(
        actor.task_strings.get("Name").map(String::as_str),
        Some("被召唤者"),
    );
    assert_eq!(advance.world_actions.len(), 2);
    assert_actor_effect(&advance.world_actions[0], "效果/升级/001");
    assert_eq!(
        advance.world_actions[1],
        TaskWorldAction::RemoteRecall(TaskRemoteRecallIntent {
            target_name: "被召唤者".into(),
            destination_map: "召唤地".into(),
            destination_x: 1_024,
            destination_y: 1_056,
            interaction_id: "通灵召唤符".into(),
            unavailable_message: "你要召唤的角色不在线".into(),
            policy: TaskRemoteRecallPolicy::NamedPlayer,
        }),
    );
}
#[test]
fn recall_red_player_uses_source_honor_punishment_and_map_order() {
    fn execute(
        actor_pk: u8,
        target_pk: u8,
        target: Option<crate::world::SourceOnlinePlayerSnapshot>,
        target_name: &str,
    ) -> (
        PlayerState,
        PlayerState,
        bool,
        TaskMutationEffects,
        Vec<TaskWorldAction>,
    ) {
        let mut actor_map = crate::world::MapInstance::new("召唤地".into());
        actor_map.pk_mode = actor_pk;
        let mut target_map = crate::world::MapInstance::new("远程地图".into());
        target_map.pk_mode = target_pk;
        let maps = HashMap::from([
            ("召唤地".into(), actor_map),
            ("远程地图".into(), target_map),
        ]);
        let mut actor = PlayerState {
            name: "召唤者".into(),
            map: "召唤地".into(),
            x: 1_024,
            y: 1_056,
            move_direction: 6,
            move_running: true,
            ..PlayerState::default()
        };
        if let Some(target) = target.as_ref().filter(|target| target.name == actor.name) {
            actor.honor = target.honor;
            actor.on_sale = target.on_sale;
            actor.source_flags[crate::source_flags::PUNISH] =
                if target.punished { 3_600 } else { 0 };
        }
        actor.task_strings.insert("Name".into(), target_name.into());
        let before = actor.clone();
        let online = source_connections(target.iter().count(), target.into_iter().collect());
        let mut host = PlayerTaskHost::new(&mut actor);
        host.maps = Some(&maps);
        host.online_players = Some(&online);
        host.source_script_name = Some(r"\Task\特殊道具\红名召唤符.txt".into());
        invoke_player_host(
            &mut host,
            &mut HashMap::new(),
            "RecallRedPlayer",
            vec![argument("variable", "Name", serde_json::Value::Null)],
        );
        let mutated = host.mutated;
        let effects = std::mem::take(&mut host.effects);
        let world_actions = std::mem::take(&mut host.world_actions);
        drop(host);
        (actor, before, mutated, effects, world_actions)
    }

    let mut target = online_player(
        "红名目标",
        xlqy3_shared::models::Gender::Female,
        "",
        "远程地图",
        2_048,
        2_080,
    );
    target.honor = crate::social::RED_NAME_VALUE;
    target.on_sale = true;

    let (_, _, mutated, effects, actions) = execute(2, 0, Some(target.clone()), "红名目标");
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["你所在的地图不能召唤"]);
    assert!(actions.is_empty());

    let (_, _, mutated, effects, actions) = execute(0, 0, None, "红名目标");
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["你要召唤的角色不在线"]);
    assert!(actions.is_empty());

    let mut white_punished_and_blocked = target.clone();
    white_punished_and_blocked.honor = crate::social::RED_NAME_VALUE - 1;
    white_punished_and_blocked.punished = true;
    let (_, _, _, effects, actions) =
        execute(0, 2, Some(white_punished_and_blocked), "红名目标");
    assert_eq!(effects.system_messages, ["不能召唤白名的角色"]);
    assert!(actions.is_empty());

    let mut punished_and_blocked = target.clone();
    punished_and_blocked.punished = true;
    let (_, _, _, effects, actions) = execute(0, 2, Some(punished_and_blocked), "红名目标");
    assert_eq!(effects.system_messages, ["不能召唤正在流放的角色"]);
    assert!(actions.is_empty());

    let (_, _, _, effects, actions) = execute(0, 2, Some(target.clone()), "红名目标");
    assert_eq!(effects.system_messages, ["对方所在的地图不能召唤"]);
    assert!(actions.is_empty());

    let (actor, before, mutated, effects, actions) = execute(0, 0, Some(target), "红名目标");
    assert_eq!(
        serde_json::to_value(&actor).unwrap(),
        serde_json::to_value(&before).unwrap(),
        "a remote red-name recall mutates only its target owner",
    );
    assert!(!mutated);
    assert_eq!(effects, TaskMutationEffects::default());
    assert_eq!(
        actions,
        [TaskWorldAction::RemoteRecall(TaskRemoteRecallIntent {
            target_name: "红名目标".into(),
            destination_map: "召唤地".into(),
            destination_x: 1_024,
            destination_y: 1_056,
            interaction_id: r"\Task\特殊道具\红名召唤符.txt".into(),
            unavailable_message: "你要召唤的角色不在线".into(),
            policy: TaskRemoteRecallPolicy::NamedRedPlayer,
        })],
    );

    let mut white_self = online_player(
        "召唤者",
        xlqy3_shared::models::Gender::Male,
        "",
        "召唤地",
        1_024,
        1_056,
    );
    white_self.honor = crate::social::RED_NAME_VALUE - 1;
    let (_, _, mutated, effects, actions) = execute(0, 0, Some(white_self), "召唤者");
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["不能召唤白名的角色"]);
    assert!(actions.is_empty());

    let mut red_self = online_player(
        "召唤者",
        xlqy3_shared::models::Gender::Male,
        "",
        "召唤地",
        1_024,
        1_056,
    );
    red_self.honor = crate::social::RED_NAME_VALUE;
    red_self.on_sale = true;
    let (actor, before, mutated, effects, actions) = execute(0, 0, Some(red_self), "召唤者");
    assert!(mutated);
    assert!(effects.state_changed);
    assert!(effects.travel_changed);
    assert!(effects.system_messages.is_empty());
    assert!(actions.is_empty());
    assert_eq!(
        (
            actor.map.as_str(),
            actor.x,
            actor.y,
            actor.move_direction,
            actor.move_running,
        ),
        (
            before.map.as_str(),
            before.x,
            before.y,
            before.move_direction,
            false,
        ),
    );
}
#[test]
fn selected_red_recall_surface_preserves_the_patch_client_handoff() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let item_script = ir
        .script("task/物品/红名召唤符.txt")
        .expect("red-recall item script");
    let server_script = ir
        .script("task/特殊道具/红名召唤符.txt")
        .expect("red-recall server task");
    let client_script = ir
        .script("talk/主角/红名召唤符.txt")
        .expect("selected red-recall patch client");
    assert_eq!(
        client_script.source.sha256,
        "9cd20f13acb3fc9cfbe15b34240b2c54b6851a3c39d34dc8da497f78064b1f1c"
    );
    assert!(client_script.source.path.contains("talk2.big::"));

    let handoff = item_script
        .instructions
        .iter()
        .find(|instruction| instruction.source_line == 3)
        .expect("red-recall client handoff");
    assert_eq!(handoff.op, "script_handoff");
    assert_eq!(handoff.host_name, "RunScript");
    assert_eq!(handoff.normalized_target, r"talk\主角\红名召唤符.txt");
    assert_eq!(handoff.resolution, "resolved");
    assert_eq!(
        ir.script(&handoff.normalized_target)
            .expect("resolved red-recall target")
            .source
            .path,
        "仙侣奇缘2_gbk_backup/talk2.big::\\Talk\\主角\\红名召唤符.txt"
    );
    assert!(client_script.instructions.iter().any(|instruction| {
        instruction.source_line == 2
            && instruction.host_name == "InputValue"
            && instruction.arguments[0].string() == Some("输入玩家名称")
            && instruction.arguments[1].integer() == Some(16)
    }));
    assert!(client_script.instructions.iter().any(|instruction| {
        instruction.source_line == 9
            && instruction.host_name == "RunTask"
            && instruction.normalized_target == r"task\特殊道具\红名召唤符.txt"
            && instruction.resolution == "resolved"
    }));
    assert!(server_script.instructions.iter().any(|instruction| {
        instruction.source_line == 7
            && instruction.host_name == "TakeItem"
            && instruction.arguments[0].string() == Some("红名召唤符")
            && instruction.arguments[1].integer() == Some(1)
    }));
    assert!(server_script.instructions.iter().any(|instruction| {
        instruction.source_line == 9
            && instruction.host_name == "RecallRedPlayer"
            && instruction.arguments[0].variable() == Some("Name")
    }));

    let calls = ir
        .server_scripts
        .iter()
        .flat_map(|script| {
            script.instructions.iter().filter_map(|instruction| {
                (instruction.source_vm_reachable && instruction.host_name == "RecallRedPlayer")
                    .then_some((
                        script.virtual_path.as_str(),
                        instruction.source_line,
                        instruction.raw.trim(),
                    ))
            })
        })
        .collect::<Vec<_>>();
    assert_eq!(
        calls,
        [(
            r"\Task\特殊道具\红名召唤符.txt",
            9,
            "RecallRedPlayer($Name)",
        )],
    );

    let definition = items.definition("红名召唤符").expect("red-recall item");
    assert_eq!(
        (
            definition.behavior.script_file.as_deref(),
            definition.behavior.client_use_mode,
            definition.behavior.duration_seconds,
        ),
        (Some(r"\task\物品\红名召唤符.txt"), Some(0), 1),
    );

    let mut actor = PlayerState::default();
    actor.inventory.bag[0] = Some(
        items
            .new_slot("红名召唤符", 1)
            .expect("production red-recall item"),
    );
    let selected_item = actor.inventory.bag[0].clone().unwrap();
    let intent = crate::inventory::ItemScriptUse {
        container: ItemContainer::Bag,
        slot: 0,
        selected_item,
        script_file: item_script.virtual_path.clone(),
        delay_ticks: 0,
    };
    let mut session =
        TaskDialogueSession::new_item_script(item_script, &actor, &intent).expect("item VM");
    let prompt = session
        .start_inner(
            &mut actor,
            TaskRuntime {
                items: Some(&items),
                ir: Some(&ir),
                ..TaskRuntime::default()
            },
        )
        .expect("selected red-recall client input");
    let (interaction_id, node_id) = match prompt.message {
        Some(S2cMsg::DialogueNode {
            interaction_id,
            node_id,
            kind: DialogueNodeKind::Input,
            text,
            input_max_bytes: 16,
            ..
        }) if text == "输入玩家名称" => (interaction_id, node_id),
        other => panic!("unexpected red-recall input prompt: {other:#?}"),
    };
    assert!(!prompt.complete);
    assert!(!prompt.mutated);
    assert_eq!(session.item_was_consumed(), Some(false));
    assert_eq!(actor.inventory.bag[0].as_ref().unwrap().quantity, 1);

    let advance = session
        .respond_inner(
            &interaction_id,
            &node_id,
            DialogueResponseKind::SubmitInput,
            "",
            "",
            &mut actor,
            TaskRuntime {
                items: Some(&items),
                ir: Some(&ir),
                ..TaskRuntime::default()
            },
        )
        .expect("empty red-recall input follows the selected Return path");
    assert!(advance.complete);
    assert!(!advance.mutated);
    assert!(advance.world_actions.is_empty());
    assert_eq!(session.item_was_consumed(), Some(false));
    assert_eq!(
        actor.inventory.bag[0]
            .as_ref()
            .map(|item| (item.name.as_str(), item.quantity)),
        Some(("红名召唤符", 1)),
    );
}
