#![cfg(test)]

use super::*;

#[test]
fn marriage_lifecycle_preserves_source_gates_mutations_audits_and_wedding_message() {
    use xlqy3_shared::models::Gender;

    let mut teammate = online_player("青岚", Gender::Female, "玄川", "杭州城", 900, 700);
    teammate.dead = true;
    let mut online = source_connections(2, vec![teammate.clone()]);
    online.parties.push(crate::party::SourcePartySnapshot {
        id: "party/make-marriage".into(),
        leader: "青岚".into(),
        members: vec!["青岚".into(), "玄川".into()],
    });
    let mut actor = PlayerState {
        name: "玄川".into(),
        gender: Gender::Male,
        map: "杭州城".into(),
        partner: "青岚".into(),
        favor: 30_000,
        ..PlayerState::default()
    };
    let mut make = PlayerTaskHost::new(&mut actor);
    make.online_players = Some(&online);
    invoke_player_host(&mut make, &mut HashMap::new(), "MakeMarry", vec![]);

    assert!(make.player.married);
    assert_eq!(make.player.partner, "青岚");
    assert_eq!(make.player.favor, 30_000);
    assert!(make.mutated);
    assert!(make.effects.state_changed);
    assert_eq!(
        make.world_actions,
        [
            TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
                target_name: "青岚".into(),
                actor_map: "杭州城".into(),
                party_id: "party/make-marriage".into(),
                mutation: TaskTeammateMutation::MakeMarry,
            }),
            TaskWorldAction::celebration("恭喜『玄川』和『青岚』结婚了，祝福他们携手仙侣，共谱奇缘。"),
            TaskWorldAction::RemoteTeammateAudits {
                target_name: "青岚".into(),
                audits: vec![
                    TaskAuditIntent {
                        category: "社会关系".into(),
                        actor: "玄川".into(),
                        text: "『玄川』和『青岚』结婚".into(),
                    },
                    TaskAuditIntent {
                        category: "社会关系".into(),
                        actor: "青岚".into(),
                        text: "『玄川』和『青岚』结婚".into(),
                    },
                ],
            },
        ]
    );

    let mut no_team_actor = PlayerState {
        name: "玄川".into(),
        gender: Gender::Male,
        map: "杭州城".into(),
        partner: "青岚".into(),
        ..PlayerState::default()
    };
    let no_team_online = source_connections(2, vec![teammate.clone()]);
    let no_team_before = serde_json::to_value(&no_team_actor).unwrap();
    let mut no_team = PlayerTaskHost::new(&mut no_team_actor);
    no_team.online_players = Some(&no_team_online);
    invoke_player_host(&mut no_team, &mut HashMap::new(), "MakeMarry", vec![]);
    assert_eq!(no_team.effects.system_messages, ["你还没有组队"]);
    assert_eq!(
        serde_json::to_value(&*no_team.player).unwrap(),
        no_team_before
    );

    let mut same_gender_online = online.clone();
    same_gender_online.player_list.players[0].gender = Gender::Male;
    let mut same_gender_actor = PlayerState {
        name: "玄川".into(),
        gender: Gender::Male,
        map: "杭州城".into(),
        married: true,
        partner: "青岚".into(),
        ..PlayerState::default()
    };
    let mut same_gender = PlayerTaskHost::new(&mut same_gender_actor);
    same_gender.online_players = Some(&same_gender_online);
    invoke_player_host(&mut same_gender, &mut HashMap::new(), "MakeMarry", vec![]);
    assert_eq!(same_gender.effects.system_messages, ["性别相同不能结婚"]);

    let mut already_married_actor = PlayerState {
        name: "玄川".into(),
        gender: Gender::Male,
        map: "杭州城".into(),
        married: true,
        partner: "青岚".into(),
        ..PlayerState::default()
    };
    let mut already_married = PlayerTaskHost::new(&mut already_married_actor);
    already_married.online_players = Some(&online);
    invoke_player_host(
        &mut already_married,
        &mut HashMap::new(),
        "MakeMarry",
        vec![],
    );
    assert_eq!(already_married.effects.system_messages, ["你已经结过婚了"]);

    let mut actor_mismatch = PlayerState {
        name: "玄川".into(),
        gender: Gender::Male,
        map: "杭州城".into(),
        partner: "别人".into(),
        ..PlayerState::default()
    };
    let mut actor_mismatch_host = PlayerTaskHost::new(&mut actor_mismatch);
    actor_mismatch_host.online_players = Some(&online);
    invoke_player_host(
        &mut actor_mismatch_host,
        &mut HashMap::new(),
        "MakeMarry",
        vec![],
    );
    assert_eq!(
        actor_mismatch_host.effects.system_messages,
        ["不是情侣不能结婚"]
    );

    let mut target_mismatch_online = online.clone();
    target_mismatch_online.player_list.players[0].partner = "别人".into();
    let mut target_mismatch = PlayerState {
        name: "玄川".into(),
        gender: Gender::Male,
        map: "杭州城".into(),
        partner: "青岚".into(),
        ..PlayerState::default()
    };
    let mut target_mismatch_host = PlayerTaskHost::new(&mut target_mismatch);
    target_mismatch_host.online_players = Some(&target_mismatch_online);
    invoke_player_host(
        &mut target_mismatch_host,
        &mut HashMap::new(),
        "MakeMarry",
        vec![],
    );
    assert_eq!(
        target_mismatch_host.effects.system_messages,
        ["不是情侣不能结婚"]
    );

    let mut cross_map_target =
        online_player("青岚", Gender::Female, "玄川", "江陵城", 900, 700);
    cross_map_target.dead = true;
    let free_online = source_connections(2, vec![cross_map_target]);
    let mut freeing_actor = PlayerState {
        name: "玄川".into(),
        gender: Gender::Male,
        map: "杭州城".into(),
        married: true,
        partner: "青岚".into(),
        favor: 77,
        ..PlayerState::default()
    };
    let mut free = PlayerTaskHost::new(&mut freeing_actor);
    free.online_players = Some(&free_online);
    invoke_player_host(&mut free, &mut HashMap::new(), "FreeMarry", vec![]);
    assert!(!free.player.married);
    assert!(free.player.partner.is_empty());
    assert_eq!(free.player.favor, 0);
    assert_eq!(
        free.world_actions,
        [
            TaskWorldAction::celebration("『玄川』和『青岚』离婚了"),
            TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
                target_name: "青岚".into(),
                actor_map: "杭州城".into(),
                party_id: String::new(),
                mutation: TaskTeammateMutation::FreeMarry,
            }),
            TaskWorldAction::RemoteTeammateAudits {
                target_name: "青岚".into(),
                audits: vec![
                    TaskAuditIntent {
                        category: "社会关系".into(),
                        actor: "玄川".into(),
                        text: "『玄川』和『青岚』离婚".into(),
                    },
                    TaskAuditIntent {
                        category: "社会关系".into(),
                        actor: "青岚".into(),
                        text: "『玄川』和『青岚』离婚".into(),
                    },
                ],
            },
        ]
    );

    let mut offline_actor = PlayerState {
        name: "玄川".into(),
        married: true,
        partner: "青岚".into(),
        favor: 19,
        ..PlayerState::default()
    };
    let offline_connections = source_connections(1, vec![]);
    let mut offline = PlayerTaskHost::new(&mut offline_actor);
    offline.online_players = Some(&offline_connections);
    invoke_player_host(&mut offline, &mut HashMap::new(), "FreeMarry", vec![]);
    assert_eq!(
        offline.world_actions,
        [
            TaskWorldAction::celebration("『玄川』和『青岚』离婚了"),
            TaskWorldAction::AuditLog {
                category: "社会关系".into(),
                actor: "玄川".into(),
                text: "『玄川』和『青岚』单方离婚".into(),
            },
        ]
    );

    let stale_connections = source_connections(
        2,
        vec![online_player(
            "青岚",
            Gender::Female,
            "别人",
            "江陵城",
            900,
            700,
        )],
    );
    let mut stale_actor = PlayerState {
        name: "玄川".into(),
        married: true,
        partner: "青岚".into(),
        favor: 25,
        ..PlayerState::default()
    };
    let mut stale = PlayerTaskHost::new(&mut stale_actor);
    stale.online_players = Some(&stale_connections);
    invoke_player_host(&mut stale, &mut HashMap::new(), "FreeMarry", vec![]);
    assert_eq!(
        stale.world_actions,
        [TaskWorldAction::celebration("『玄川』和『青岚』离婚了")]
    );

    let mut unmarried_actor = PlayerState::default();
    let mut unmarried = PlayerTaskHost::new(&mut unmarried_actor);
    invoke_player_host(&mut unmarried, &mut HashMap::new(), "FreeMarry", vec![]);
    assert_eq!(unmarried.effects.system_messages, ["你还没有结婚"]);

    let mut no_spouse_actor = PlayerState {
        married: true,
        ..PlayerState::default()
    };
    let mut no_spouse = PlayerTaskHost::new(&mut no_spouse_actor);
    invoke_player_host(&mut no_spouse, &mut HashMap::new(), "FreeMarry", vec![]);
    assert_eq!(no_spouse.effects.system_messages, ["你还没有配偶"]);

    let mut wedding_actor = PlayerState {
        name: "玄川".into(),
        map: "杭州城".into(),
        ..PlayerState::default()
    };
    let mut wedding = PlayerTaskHost::new(&mut wedding_actor);
    wedding.online_players = Some(&online);
    invoke_player_host(
        &mut wedding,
        &mut HashMap::new(),
        "WeddingMsg",
        vec![argument(
            "string",
            "\"桃花岛\"",
            serde_json::json!("桃花岛"),
        )],
    );
    assert_eq!(
        wedding.world_actions,
        [TaskWorldAction::celebration("玄川和青岚准备在桃花岛举行婚礼，特发请柬，欢迎大家前来参加。")]
    );

    let mut missing_wedding_actor = wedding.player.clone();
    let mut missing_wedding = PlayerTaskHost::new(&mut missing_wedding_actor);
    missing_wedding.online_players = Some(&no_team_online);
    invoke_player_host(
        &mut missing_wedding,
        &mut HashMap::new(),
        "WeddingMsg",
        vec![argument(
            "string",
            "\"情缘岛\"",
            serde_json::json!("情缘岛"),
        )],
    );
    assert!(missing_wedding.world_actions.is_empty());

    for host_name in ["MakeMarry", "FreeMarry", "WeddingMsg"] {
        let mut client_actor = PlayerState::default();
        let mut client = PlayerTaskHost::new(&mut client_actor);
        client.persist_current_time = false;
        let mut instruction = row("host_call", 1);
        instruction.host_name = host_name.into();
        if host_name == "WeddingMsg" {
            instruction.arguments = vec![argument(
                "string",
                "\"桃花岛\"",
                serde_json::json!("桃花岛"),
            )];
        }
        assert!(client
            .invoke_maps(&instruction, &mut HashMap::new(), &mut HashMap::new())
            .expect_err("server-only marriage host")
            .to_string()
            .contains("registered only by the selected server VM"));
    }
}
#[test]
fn master_lifecycle_preserves_source_gate_order_levels_and_one_sided_breaks() {
    use xlqy3_shared::models::Gender;

    let mut apprentice = online_player("青岚", Gender::Female, "", "杭州城", 900, 700);
    apprentice.level = 18;
    apprentice.dead = true;
    let mut online = source_connections(2, vec![apprentice.clone()]);
    online.parties.push(crate::party::SourcePartySnapshot {
        id: "party/master-create".into(),
        leader: "青岚".into(),
        members: vec!["青岚".into(), "玄川".into()],
    });
    let mut actor = PlayerState {
        name: "玄川".into(),
        level: 30,
        map: "杭州城".into(),
        dead: true,
        ..PlayerState::default()
    };
    let mut become_host = PlayerTaskHost::new(&mut actor);
    become_host.online_players = Some(&online);
    invoke_player_host(
        &mut become_host,
        &mut HashMap::new(),
        "BecomeMaster",
        vec![],
    );
    assert_eq!(become_host.player.prentice, "青岚");
    assert!(become_host.player.master.is_empty());
    assert!(become_host.mutated);
    assert!(become_host.effects.state_changed);
    assert_eq!(
        become_host.world_actions,
        [
            TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
                target_name: "青岚".into(),
                actor_map: "杭州城".into(),
                party_id: "party/master-create".into(),
                mutation: TaskTeammateMutation::BecomeMaster,
            }),
            TaskWorldAction::celebration("恭喜『青岚』拜『玄川』为师"),
        ],
        "death and party leadership are not source gates"
    );

    let mut no_team_actor = PlayerState {
        name: "玄川".into(),
        level: 30,
        map: "杭州城".into(),
        ..PlayerState::default()
    };
    let no_team_before = serde_json::to_value(&no_team_actor).unwrap();
    let no_team_online = source_connections(2, vec![apprentice.clone()]);
    let mut no_team = PlayerTaskHost::new(&mut no_team_actor);
    no_team.online_players = Some(&no_team_online);
    invoke_player_host(&mut no_team, &mut HashMap::new(), "BecomeMaster", vec![]);
    assert_eq!(no_team.effects.system_messages, ["没有组队不能结为师徒"]);
    assert_eq!(
        serde_json::to_value(&*no_team.player).unwrap(),
        no_team_before
    );

    struct RejectedBecome {
        actor_level: u8,
        actor_master: &'static str,
        actor_prentice: &'static str,
        target_level: u8,
        target_master: &'static str,
        target_prentice: &'static str,
        message: &'static str,
    }
    for case in [
        RejectedBecome {
            actor_level: 29,
            actor_master: "旧师傅",
            actor_prentice: "旧徒弟",
            target_level: 30,
            target_master: "别人",
            target_prentice: "别人",
            message: "师傅的等级必须在30级以上",
        },
        RejectedBecome {
            actor_level: 30,
            actor_master: "旧师傅",
            actor_prentice: "旧徒弟",
            target_level: 30,
            target_master: "别人",
            target_prentice: "别人",
            message: "徒弟的等级必须在30级以下",
        },
        RejectedBecome {
            actor_level: 30,
            actor_master: "旧师傅",
            actor_prentice: "旧徒弟",
            target_level: 18,
            target_master: "别人",
            target_prentice: "别人",
            message: "你已经有师傅了",
        },
        RejectedBecome {
            actor_level: 30,
            actor_master: "",
            actor_prentice: "旧徒弟",
            target_level: 18,
            target_master: "别人",
            target_prentice: "别人",
            message: "你已经有徒弟了",
        },
        RejectedBecome {
            actor_level: 30,
            actor_master: "",
            actor_prentice: "",
            target_level: 18,
            target_master: "别人",
            target_prentice: "别人",
            message: "你要收的徒弟有师傅了",
        },
        RejectedBecome {
            actor_level: 30,
            actor_master: "",
            actor_prentice: "",
            target_level: 18,
            target_master: "",
            target_prentice: "别人",
            message: "你要收的徒弟有徒弟了",
        },
    ] {
        let mut target = apprentice.clone();
        target.level = case.target_level;
        target.master = case.target_master.into();
        target.prentice = case.target_prentice.into();
        let mut rejected_online = source_connections(2, vec![target]);
        rejected_online
            .parties
            .extend(online.parties.iter().cloned());
        let mut rejected_actor = PlayerState {
            name: "玄川".into(),
            level: case.actor_level,
            map: "杭州城".into(),
            master: case.actor_master.into(),
            prentice: case.actor_prentice.into(),
            ..PlayerState::default()
        };
        let before = serde_json::to_value(&rejected_actor).unwrap();
        let mut rejected = PlayerTaskHost::new(&mut rejected_actor);
        rejected.online_players = Some(&rejected_online);
        invoke_player_host(&mut rejected, &mut HashMap::new(), "BecomeMaster", vec![]);
        assert_eq!(rejected.effects.system_messages, [case.message]);
        assert_eq!(serde_json::to_value(&*rejected.player).unwrap(), before);
        assert!(rejected.world_actions.is_empty());
        assert!(!rejected.mutated);
    }

    let mut graduate = apprentice.clone();
    graduate.level = 30;
    graduate.master = "玄川".into();
    let mut graduate_online = source_connections(2, vec![graduate]);
    graduate_online
        .parties
        .push(crate::party::SourcePartySnapshot {
            id: "party/master-release".into(),
            leader: "玄川".into(),
            members: vec!["玄川".into(), "青岚".into()],
        });
    let mut teacher = PlayerState {
        name: "玄川".into(),
        level: 1,
        map: "杭州城".into(),
        prentice: "青岚".into(),
        ..PlayerState::default()
    };
    let mut release_variables = HashMap::new();
    let mut release = PlayerTaskHost::new(&mut teacher);
    release.online_players = Some(&graduate_online);
    invoke_player_host(
        &mut release,
        &mut release_variables,
        "ReleaseMaster",
        vec![argument("variable", "是否出师", serde_json::Value::Null)],
    );
    assert_eq!(release_variables["是否出师"], 1);
    assert!(release.player.prentice.is_empty());
    assert_eq!(
        release.world_actions,
        [
            TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
                target_name: "青岚".into(),
                actor_map: "杭州城".into(),
                party_id: "party/master-release".into(),
                mutation: TaskTeammateMutation::ReleaseMaster,
            }),
            TaskWorldAction::celebration("恭喜『玄川』的徒弟『青岚』正式出师"),
        ]
    );

    for (label, team, actor_prentice, target_level, target_master, message) in [
        (
            "no-team",
            false,
            "青岚",
            30,
            "玄川",
            "师徒必须组队后才能出师",
        ),
        (
            "low-level",
            true,
            "青岚",
            29,
            "玄川",
            "徒弟必须达到30级才能出师",
        ),
        ("actor-mismatch", true, "别人", 30, "玄川", "他不是你的徒弟"),
        (
            "target-mismatch",
            true,
            "青岚",
            30,
            "别人",
            "你不是他的师傅",
        ),
    ] {
        let mut target = apprentice.clone();
        target.level = target_level;
        target.master = target_master.into();
        let mut rejected_online = source_connections(2, vec![target]);
        if team {
            rejected_online
                .parties
                .extend(graduate_online.parties.iter().cloned());
        }
        let mut rejected_actor = PlayerState {
            name: "玄川".into(),
            map: "杭州城".into(),
            prentice: actor_prentice.into(),
            ..PlayerState::default()
        };
        let before = serde_json::to_value(&rejected_actor).unwrap();
        let mut variables = HashMap::from([("是否出师".into(), 77)]);
        let mut rejected = PlayerTaskHost::new(&mut rejected_actor);
        rejected.online_players = Some(&rejected_online);
        invoke_player_host(
            &mut rejected,
            &mut variables,
            "ReleaseMaster",
            vec![argument("variable", "是否出师", serde_json::Value::Null)],
        );
        assert_eq!(variables["是否出师"], 0, "{label}");
        assert_eq!(rejected.effects.system_messages, [message], "{label}");
        assert_eq!(
            serde_json::to_value(&*rejected.player).unwrap(),
            before,
            "{label}"
        );
        assert!(rejected.world_actions.is_empty(), "{label}");
    }

    let mut leaving_actor = PlayerState {
        name: "青岚".into(),
        master: "玄川".into(),
        ..PlayerState::default()
    };
    let mut leaving = PlayerTaskHost::new(&mut leaving_actor);
    invoke_player_host(&mut leaving, &mut HashMap::new(), "KickMaster", vec![]);
    assert!(leaving.player.master.is_empty());
    assert_eq!(
        leaving.world_actions,
        [TaskWorldAction::celebration("『青岚』离开了『玄川』的师门")],
        "KickMaster deliberately does not repair the other owner"
    );

    let mut kicking_actor = PlayerState {
        name: "玄川".into(),
        prentice: "青岚".into(),
        ..PlayerState::default()
    };
    let mut kicking = PlayerTaskHost::new(&mut kicking_actor);
    invoke_player_host(&mut kicking, &mut HashMap::new(), "KickPrentice", vec![]);
    assert!(kicking.player.prentice.is_empty());
    assert_eq!(
        kicking.world_actions,
        [TaskWorldAction::celebration("『玄川』把徒弟『青岚』赶出了师门")],
        "KickPrentice deliberately does not repair the other owner"
    );

    for (host_name, message) in [
        ("KickMaster", "你没有拜过师傅"),
        ("KickPrentice", "你没有收过徒弟"),
    ] {
        let mut unrelated = PlayerState::default();
        let before = serde_json::to_value(&unrelated).unwrap();
        let mut host = PlayerTaskHost::new(&mut unrelated);
        invoke_player_host(&mut host, &mut HashMap::new(), host_name, vec![]);
        assert_eq!(host.effects.system_messages, [message]);
        assert_eq!(serde_json::to_value(&*host.player).unwrap(), before);
        assert!(!host.mutated);
    }

    for host_name in [
        "BecomeMaster",
        "ReleaseMaster",
        "KickMaster",
        "KickPrentice",
    ] {
        let mut client_actor = PlayerState::default();
        let mut client = PlayerTaskHost::new(&mut client_actor);
        client.persist_current_time = false;
        let mut instruction = row("host_call", 1);
        instruction.host_name = host_name.into();
        if host_name == "ReleaseMaster" {
            instruction.arguments =
                vec![argument("variable", "是否出师", serde_json::Value::Null)];
        }
        assert!(client
            .invoke_maps(&instruction, &mut HashMap::new(), &mut HashMap::new())
            .expect_err("server-only master lifecycle")
            .to_string()
            .contains("registered only by the selected server VM"));
    }
}
#[test]
fn teammate_reward_hosts_stage_only_the_exact_live_member_owner() {
    use xlqy3_shared::models::Gender;

    let mut target = online_player("青岚", Gender::Female, "", "杭州城", 900, 700);
    target.dead = true;
    let mut online = source_connections(2, vec![target]);
    online.parties.push(crate::party::SourcePartySnapshot {
        id: "party/team-reward".into(),
        leader: "青岚".into(),
        members: vec!["青岚".into(), "玄川".into()],
    });
    let actor = PlayerState {
        name: "玄川".into(),
        map: "杭州城".into(),
        dead: true,
        ..PlayerState::default()
    };
    let before = serde_json::to_value(&actor).unwrap();
    let mut rewarded_actor = actor.clone();
    let mut host = PlayerTaskHost::new(&mut rewarded_actor);
    host.online_players = Some(&online);
    for (host_name, value) in [
        ("AddTeamExp", 100_000),
        ("GiveTeamGold", 1_000),
        ("AddTeamFame", 1),
    ] {
        invoke_player_host(
            &mut host,
            &mut HashMap::new(),
            host_name,
            vec![argument(
                "integer",
                &value.to_string(),
                serde_json::json!(value),
            )],
        );
    }
    assert_eq!(serde_json::to_value(&*host.player).unwrap(), before);
    assert!(!host.mutated);
    assert_eq!(
        host.world_actions,
        [
            TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
                target_name: "青岚".into(),
                actor_map: "杭州城".into(),
                party_id: "party/team-reward".into(),
                mutation: TaskTeammateMutation::AddExperience { value: 100_000 },
            }),
            TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
                target_name: "青岚".into(),
                actor_map: "杭州城".into(),
                party_id: "party/team-reward".into(),
                mutation: TaskTeammateMutation::GiveGold { value: 1_000 },
            }),
            TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
                target_name: "青岚".into(),
                actor_map: "杭州城".into(),
                party_id: "party/team-reward".into(),
                mutation: TaskTeammateMutation::AddFame { value: 1 },
            }),
        ],
        "death and party leadership are not source reward gates"
    );

    let mut no_team_actor = actor.clone();
    let no_team_online = source_connections(2, vec![online.players[0].clone()]);
    let mut no_team = PlayerTaskHost::new(&mut no_team_actor);
    no_team.online_players = Some(&no_team_online);
    invoke_player_host(
        &mut no_team,
        &mut HashMap::new(),
        "AddTeamExp",
        vec![argument("integer", "10000", serde_json::json!(10_000))],
    );
    assert!(no_team.world_actions.is_empty());
    assert!(!no_team.mutated);

    for host_name in ["AddTeamExp", "GiveTeamGold", "AddTeamFame"] {
        let mut client_actor = actor.clone();
        let mut client = PlayerTaskHost::new(&mut client_actor);
        client.persist_current_time = false;
        let mut instruction = row("host_call", 1);
        instruction.host_name = host_name.into();
        instruction.arguments = vec![argument("integer", "1", serde_json::json!(1))];
        assert!(client
            .invoke_maps(&instruction, &mut HashMap::new(), &mut HashMap::new())
            .expect_err("server-only teammate reward host")
            .to_string()
            .contains("registered only by the selected server VM"));
    }
}
#[test]
fn add_exp_to_team_rewards_only_living_same_map_roster_members_in_join_order() {
    use xlqy3_shared::models::Gender;

    let mut first = online_player("先入队", Gender::Female, "", "杭州城", 900, 700);
    first.level = 30;
    let mut dead = online_player("已死亡", Gender::Male, "", "杭州城", 910, 710);
    dead.dead = true;
    let cross_map = online_player("跨地图", Gender::Female, "", "江陵", 920, 720);
    let second = online_player("后入队", Gender::Male, "", "杭州城", 930, 730);
    let mut online = source_connections(6, vec![first, dead, cross_map, second]);
    online.parties.push(crate::party::SourcePartySnapshot {
        id: "party/arbitrary-size-exp".into(),
        leader: "后入队".into(),
        members: vec![
            "先入队".into(),
            "发起者".into(),
            "已死亡".into(),
            "跨地图".into(),
            "离线成员".into(),
            "后入队".into(),
        ],
    });
    let mut actor = PlayerState {
        name: "发起者".into(),
        level: 10,
        exp: 10_i64.pow(4) - 1,
        map: "杭州城".into(),
        ..PlayerState::default()
    };
    let mut host = PlayerTaskHost::new(&mut actor);
    host.online_players = Some(&online);
    invoke_player_host(
        &mut host,
        &mut HashMap::new(),
        "AddExpToTeam",
        vec![argument("integer", "1", serde_json::json!(1))],
    );
    assert_eq!(host.player.exp, 10_i64.pow(4));
    assert_eq!(host.player.level, 11);
    assert!(host.mutated);
    assert!(host.effects.state_changed);
    assert!(host.effects.attributes_changed);
    assert!(host.effects.leveled_up);
    assert_eq!(
        host.world_actions,
        [
            TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
                target_name: "先入队".into(),
                actor_map: "杭州城".into(),
                party_id: "party/arbitrary-size-exp".into(),
                mutation: TaskTeammateMutation::AddPartyExperience { value: 1 },
            }),
            TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
                target_name: "后入队".into(),
                actor_map: "杭州城".into(),
                party_id: "party/arbitrary-size-exp".into(),
                mutation: TaskTeammateMutation::AddPartyExperience { value: 1 },
            }),
        ],
        "roster order, not online snapshot order, owns source reward order"
    );

    let mut dead_actor = PlayerState {
        name: "发起者".into(),
        dead: true,
        level: 10,
        exp: 77,
        map: "杭州城".into(),
        ..PlayerState::default()
    };
    let mut dead_host = PlayerTaskHost::new(&mut dead_actor);
    dead_host.online_players = Some(&online);
    invoke_player_host(
        &mut dead_host,
        &mut HashMap::new(),
        "AddExpToTeam",
        vec![argument("integer", "1", serde_json::json!(1))],
    );
    assert_eq!(dead_host.player.exp, 77);
    assert!(!dead_host.mutated);
    assert_eq!(dead_host.world_actions.len(), 2);

    let no_party_online = source_connections(1, Vec::new());
    let mut no_party_actor = PlayerState {
        name: "发起者".into(),
        map: "杭州城".into(),
        ..PlayerState::default()
    };
    let mut no_party = PlayerTaskHost::new(&mut no_party_actor);
    no_party.online_players = Some(&no_party_online);
    invoke_player_host(
        &mut no_party,
        &mut HashMap::new(),
        "AddExpToTeam",
        vec![argument("integer", "1", serde_json::json!(1))],
    );
    assert!(!no_party.mutated);
    assert!(no_party.world_actions.is_empty());

    let mut client_actor = PlayerState::default();
    let mut client = PlayerTaskHost::new(&mut client_actor);
    client.persist_current_time = false;
    let mut instruction = row("host_call", 1);
    instruction.host_name = "AddExpToTeam".into();
    instruction.arguments = vec![argument("integer", "1", serde_json::json!(1))];
    assert!(client
        .invoke_maps(&instruction, &mut HashMap::new(), &mut HashMap::new())
        .expect_err("server-only party experience host")
        .to_string()
        .contains("registered only by the selected server VM"));
}
#[test]
fn selected_add_exp_to_team_surface_is_exactly_one_hundred_forty_one_calls() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut calls = Vec::new();
    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if !instruction.source_vm_reachable || instruction.host_name != "AddExpToTeam" {
                continue;
            }
            assert_eq!(instruction.arguments.len(), 1);
            calls.push((
                script.virtual_path.as_str(),
                instruction.source_line,
                instruction.arguments[0]
                    .integer()
                    .expect("selected party EXP integer"),
            ));
        }
    }
    assert_eq!(calls.len(), 141);
    assert_eq!(
        calls
            .iter()
            .map(|call| call.0)
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        74
    );
    assert_eq!(
        calls.first(),
        Some(&(r"\Task\宝洞\七星洞绿怪死亡脚本.txt", 38, 100_000,))
    );
    assert_eq!(calls.last(), Some(&(r"\Task\活动\黄风怪.txt", 40, 10_000)));
    let value_counts = calls.iter().fold(
        std::collections::BTreeMap::<i64, usize>::new(),
        |mut counts, call| {
            *counts.entry(call.2).or_default() += 1;
            counts
        },
    );
    assert_eq!(
        value_counts.into_iter().collect::<Vec<_>>(),
        [
            (400, 1),
            (600, 1),
            (800, 1),
            (1_200, 1),
            (2_000, 2),
            (3_000, 2),
            (4_000, 1),
            (6_000, 1),
            (7_000, 2),
            (8_000, 1),
            (10_000, 10),
            (12_000, 1),
            (20_000, 6),
            (25_000, 1),
            (30_000, 3),
            (40_000, 9),
            (50_000, 9),
            (60_000, 9),
            (80_000, 10),
            (100_000, 25),
            (120_000, 4),
            (150_000, 6),
            (160_000, 4),
            (200_000, 26),
            (250_000, 1),
            (300_000, 1),
            (500_000, 1),
            (1_000_000, 2),
        ]
    );
}
#[test]
fn selected_five_poison_boss_script_rewards_actor_and_living_party_member() {
    use xlqy3_shared::models::Gender;

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("objectives");
    let items = crate::items::ItemCatalogue::load(&data).expect("source items");
    let crafting =
        crate::crafting::CraftingCatalogue::load(&data, &items).expect("source crafting");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    let passability = crate::passability::PassabilityMap::new();
    let mut drops = crate::loot::SourceDropCatalogue::default();
    let mut rewards = crate::death_scripts::SourceDeathScriptCatalogue::default();

    let living = online_player("活队友", Gender::Female, "", "杭州城", 900, 700);
    let mut dead = online_player("死队友", Gender::Male, "", "杭州城", 910, 710);
    dead.dead = true;
    let mut online = source_connections(3, vec![living, dead]);
    online.parties.push(crate::party::SourcePartySnapshot {
        id: "party/five-poison-script".into(),
        leader: "死队友".into(),
        members: vec!["活队友".into(), "击杀者".into(), "死队友".into()],
    });
    let mut actor = PlayerState {
        name: "击杀者".into(),
        level: 30,
        map: "杭州城".into(),
        x: 800,
        y: 600,
        ..PlayerState::default()
    };
    // TMainForm::NpcDie sets the shared server m_VarList entry named for
    // the dying NPC before loading its die script (GameMain.cpp:19541).
    rewards
        .source_variables_mut()
        .insert("五毒虫王".into(), "1".into());
    let script = ir
        .script("task/活动/五毒虫王.txt")
        .expect("selected five-poison boss script");
    let mut dialogue =
        TaskDialogueSession::new(script, "source/five-poison-boss".into(), &actor)
            .expect("five-poison VM");
    let advance = dialogue
        .start_with_authoritative_world_runtime(
            &mut actor,
            &objectives,
            &items,
            &crafting,
            &skills,
            &ir,
            &online,
            &HashMap::new(),
            &portals,
            &passability,
            &mut drops,
            &crate::flowers::SourceFlowerCatalogue::default(),
            &mut rewards,
        )
        .expect("execute selected five-poison boss script");
    assert!(advance.complete);
    assert!(advance.mutated);
    assert_eq!(actor.exp, 300_000);
    assert_eq!(actor.numen, 300);
    assert_eq!(
        advance
            .world_actions
            .iter()
            .filter_map(|action| match action {
                TaskWorldAction::RemoteTeammateMutation(intent) => {
                    Some((intent.target_name.as_str(), intent.mutation.clone()))
                }
                _ => None,
            })
            .collect::<Vec<_>>(),
        [(
            "活队友",
            TaskTeammateMutation::AddPartyExperience { value: 50_000 },
        )],
        "the dead roster member is skipped while the living target is rewarded"
    );
    assert_eq!(
        advance
            .world_actions
            .iter()
            .filter(|action| matches!(action, TaskWorldAction::Spawn(_)))
            .count(),
        5
    );
    assert!(advance.world_actions.iter().any(|action| {
        matches!(
            action,
            TaskWorldAction::WorldMessage { text, .. }
                if text == "恭喜『击杀者』打败五毒虫王，获得30万经验，队友每人获得5万经验"
        )
    }));
}
#[test]
fn selected_teammate_rewards_are_the_ones_of_the_release_and_one_festival_call() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let calls = |hosts: &[&str]| {
        ir.server_scripts
            .iter()
            .flat_map(|script| script.instructions.iter().map(move |line| (script, line)))
            .filter(|(_, line)| {
                line.source_vm_reachable && hosts.contains(&line.host_name.as_str())
            })
            .map(|(script, line)| {
                let values = line.arguments.iter().filter_map(IrArgument::integer);
                (script.virtual_path.as_str(), values.collect::<Vec<_>>())
            })
            .collect::<Vec<_>>()
    };

    // Act
    let to_the_other = calls(&["AddTeamExp", "GiveTeamGold", "AddTeamFame"]);
    let release = calls(&[masters::PAY]);

    // Assert
    assert_eq!(
        to_the_other,
        [(
            r"\Task\活动\删除\元旦攻城\幽冥界之鬼.txt",
            vec![10_000]
        )]
    );
    assert!(release.iter().all(|call| call.0 == r"\Task\师徒\出师.txt"));
    let experience = [
        100_000, 200_000, 150_000, 300_000, 200_000, 400_000, 250_000, 500_000, 300_000,
        600_000, 300_000, 600_000, 300_000, 600_000, 400_000, 800_000, 500_000, 1_000_000,
        550_000, 1_100_000, 600_000, 1_200_000, 600_000, 1_200_000,
    ];
    assert_eq!(
        release.into_iter().map(|call| call.1).collect::<Vec<_>>(),
        experience.map(|exp| vec![exp, 1_000, 1])
    );
}
#[test]
fn selected_partner_lifecycle_surface_is_exactly_seven_zero_argument_calls() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut calls = Vec::new();
    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if !instruction.source_vm_reachable
                || !matches!(
                    instruction.host_name.as_str(),
                    "MakePartner" | "FreePartner"
                )
            {
                continue;
            }
            assert!(instruction.arguments.is_empty());
            calls.push((
                instruction.host_name.as_str(),
                script.virtual_path.as_str(),
                instruction.source_line,
            ));
        }
    }
    assert_eq!(
        calls,
        [
            ("MakePartner", r"\Task\情侣任务\结为情侣.txt", 10),
            ("MakePartner", r"\Task\情侣任务\结为情侣.txt", 47),
            ("MakePartner", r"\Task\情侣任务\结情侣.txt", 2),
            ("FreePartner", r"\Task\杭州城\收忘情水.txt", 18),
            ("MakePartner", r"\Task\杭州城\结为情侣.txt", 42),
            ("MakePartner", r"\Task\结婚\结为情侣.txt", 45),
            ("FreePartner", r"\Task\结婚\解除情侣.txt", 8),
        ]
    );
}
#[test]
fn selected_marriage_surface_is_exactly_six_source_calls() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut calls = Vec::new();
    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if !instruction.source_vm_reachable
                || !matches!(
                    instruction.host_name.as_str(),
                    "MakeMarry" | "FreeMarry" | "WeddingMsg"
                )
            {
                continue;
            }
            calls.push((
                instruction.host_name.as_str(),
                script.virtual_path.as_str(),
                instruction.source_line,
                instruction
                    .arguments
                    .first()
                    .and_then(IrArgument::string)
                    .unwrap_or(""),
            ));
        }
    }
    assert_eq!(
        calls,
        [
            ("FreeMarry", r"\Task\物品\休书.txt", 8, ""),
            ("WeddingMsg", r"\Task\结婚\发放兰请柬.txt", 24, "桃花岛"),
            ("WeddingMsg", r"\Task\结婚\发放菊请柬.txt", 24, "情缘岛"),
            ("FreeMarry", r"\Task\结婚\离婚.txt", 13, ""),
            ("MakeMarry", r"\Task\结婚\结婚.txt", 89, ""),
            ("FreeMarry", r"\Task\结婚\解除婚姻关系.txt", 13, ""),
        ]
    );
}
#[test]
fn selected_master_lifecycle_surface_is_exactly_five_source_calls() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let selected = [
        "BecomeMaster",
        "ReleaseMaster",
        "KickMaster",
        "KickPrentice",
    ];
    let mut calls = Vec::new();
    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if !instruction.source_vm_reachable
                || !selected.contains(&instruction.host_name.as_str())
            {
                continue;
            }
            calls.push((
                instruction.host_name.as_str(),
                script.virtual_path.as_str(),
                instruction.source_line,
                instruction
                    .arguments
                    .first()
                    .and_then(IrArgument::variable)
                    .unwrap_or(""),
            ));
        }
    }
    assert_eq!(
        calls,
        [
            ("ReleaseMaster", r"\Task\师徒\出师.txt", 24, "是否出师"),
            ("BecomeMaster", r"\Task\师徒\拜师.txt", 26, ""),
            ("KickPrentice", r"\Task\师徒\解除师徒.txt", 14, ""),
            ("KickMaster", r"\Task\师徒\解除师徒.txt", 27, ""),
            ("KickMaster", r"\Task\师徒\解除师徒1.txt", 10, ""),
        ]
    );
}
#[test]
fn selected_master_scripts_execute_creation_and_every_one_sided_break_call() {
    use xlqy3_shared::models::Gender;

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("objectives");
    let items = crate::items::ItemCatalogue::load(&data).expect("source items");
    let crafting =
        crate::crafting::CraftingCatalogue::load(&data, &items).expect("source crafting");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    let passability = crate::passability::PassabilityMap::new();
    let mut drops = crate::loot::SourceDropCatalogue::default();
    let mut rewards = crate::death_scripts::SourceDeathScriptCatalogue::default();

    let mut target = online_player("青岚", Gender::Female, "", "杭州城", 900, 700);
    target.level = 18;
    target.dead = true;
    let mut online = source_connections(2, vec![target]);
    online.parties.push(crate::party::SourcePartySnapshot {
        id: "party/source-master-create".into(),
        leader: "青岚".into(),
        members: vec!["青岚".into(), "玄川".into()],
    });
    let mut actor = PlayerState {
        name: "玄川".into(),
        level: 30,
        map: "杭州城".into(),
        dead: true,
        ..PlayerState::default()
    };
    both_have_agreed(
        &mut online.player_list.players[0],
        &mut actor,
        xlqy3_shared::models::CouplePurpose::Apprentice,
    );
    let script = ir
        .script("task/师徒/拜师.txt")
        .expect("selected master-create script");
    let mut dialogue = TaskDialogueSession::new(script, "source/master-create".into(), &actor)
        .expect("master-create VM");
    let advance = dialogue
        .start_with_authoritative_world_runtime(
            &mut actor,
            &objectives,
            &items,
            &crafting,
            &skills,
            &ir,
            &online,
            &HashMap::new(),
            &portals,
            &passability,
            &mut drops,
            &crate::flowers::SourceFlowerCatalogue::default(),
            &mut rewards,
        )
        .expect("execute selected master-create script");
    assert!(advance.complete);
    assert!(advance.mutated);
    assert_eq!(actor.prentice, "青岚");
    assert_eq!(
        &advance.world_actions[..2],
        [
            TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
                target_name: "青岚".into(),
                actor_map: "杭州城".into(),
                party_id: "party/source-master-create".into(),
                mutation: TaskTeammateMutation::BecomeMaster,
            }),
            TaskWorldAction::celebration("恭喜『青岚』拜『玄川』为师"),
        ]
    );
    assert_eq!(advance.world_actions.len(), 3);
    assert_firework_effect(&advance.world_actions[2], 14);

    for (script_id, actor_name, master, prentice, expected_message) in [
        (
            "task/师徒/解除师徒.txt",
            "玄川",
            "",
            "青岚",
            "『玄川』把徒弟『青岚』赶出了师门",
        ),
        (
            "task/师徒/解除师徒.txt",
            "青岚",
            "玄川",
            "",
            "『青岚』离开了『玄川』的师门",
        ),
        (
            "task/师徒/解除师徒1.txt",
            "青岚",
            "玄川",
            "",
            "『青岚』离开了『玄川』的师门",
        ),
    ] {
        let script = ir.script(script_id).expect("selected master-break script");
        let mut actor = PlayerState {
            name: actor_name.into(),
            gold: 1_000,
            master: master.into(),
            prentice: prentice.into(),
            ..PlayerState::default()
        };
        let mut dialogue = TaskDialogueSession::new(
            script,
            format!("source/master-break/{script_id}/{actor_name}"),
            &actor,
        )
        .expect("master-break VM");
        let advance = dialogue
            .start_with_authoritative_world_runtime(
                &mut actor,
                &objectives,
                &items,
                &crafting,
                &skills,
                &ir,
                &source_connections(1, vec![]),
                &HashMap::new(),
                &portals,
                &passability,
                &mut drops,
                &crate::flowers::SourceFlowerCatalogue::default(),
                &mut rewards,
            )
            .expect("execute selected master-break script");
        assert!(advance.complete);
        assert!(advance.mutated);
        assert!(advance.effects.gold_changed);
        assert_eq!(actor.gold, 0);
        assert!(actor.master.is_empty());
        assert!(actor.prentice.is_empty());
        let message = TaskWorldAction::celebration(expected_message);
        if script_id == "task/师徒/解除师徒.txt" {
            assert_eq!(advance.world_actions.len(), 2, "{script_id}/{actor_name}");
            assert_actor_effect(&advance.world_actions[0], "效果/任务/002");
            assert_eq!(
                advance.world_actions[1], message,
                "{script_id}/{actor_name}"
            );
        } else {
            assert_eq!(advance.world_actions, [message], "{script_id}/{actor_name}");
        }
    }
}
#[test]
fn selected_graduation_script_completes_actor_and_teammate_rewards_in_source_order() {
    use xlqy3_shared::models::Gender;

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("objectives");
    let items = crate::items::ItemCatalogue::load(&data).expect("source items");
    let crafting =
        crate::crafting::CraftingCatalogue::load(&data, &items).expect("source crafting");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    let passability = crate::passability::PassabilityMap::new();
    let mut drops = crate::loot::SourceDropCatalogue::default();
    let mut rewards = crate::death_scripts::SourceDeathScriptCatalogue::default();

    let mut target = online_player("青岚", Gender::Female, "", "杭州城", 900, 700);
    target.level = 30;
    target.master = "玄川".into();
    target.fame = 0;
    target.dead = true;
    let mut online = source_connections(2, vec![target]);
    online.parties.push(crate::party::SourcePartySnapshot {
        id: "party/source-graduation".into(),
        leader: "青岚".into(),
        members: vec!["青岚".into(), "玄川".into()],
    });
    let mut actor = PlayerState {
        name: "玄川".into(),
        level: 30,
        map: "杭州城".into(),
        prentice: "青岚".into(),
        gold: 0,
        fame: 0,
        exp: 0,
        dead: true,
        ..PlayerState::default()
    };
    both_have_agreed(
        &mut online.player_list.players[0],
        &mut actor,
        xlqy3_shared::models::CouplePurpose::Release,
    );
    let script = ir
        .script("task/师徒/出师.txt")
        .expect("selected graduation script");
    let mut dialogue =
        TaskDialogueSession::new(script, "source/master-graduation".into(), &actor)
            .expect("graduation VM");
    let advance = dialogue
        .start_with_authoritative_world_runtime(
            &mut actor,
            &objectives,
            &items,
            &crafting,
            &skills,
            &ir,
            &online,
            &HashMap::new(),
            &portals,
            &passability,
            &mut drops,
            &crate::flowers::SourceFlowerCatalogue::default(),
            &mut rewards,
        )
        .expect("execute selected graduation script");
    assert!(advance.complete);
    assert!(advance.mutated);
    assert!(advance.effects.gold_changed);
    assert!(advance.effects.fame_changed);
    assert!(advance.effects.state_changed);
    assert!(actor.prentice.is_empty());
    assert_eq!(actor.exp, 100_000);
    assert_eq!(actor.gold, 1_000);
    assert_eq!(actor.fame, 1);
    assert_eq!(crate::task_state::source_value(&actor, "Day", "出师"), 1);

    let teammate_mutations = advance
        .world_actions
        .iter()
        .filter_map(|action| match action {
            TaskWorldAction::RemoteTeammateMutation(intent) => Some(intent.mutation.clone()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        teammate_mutations,
        [
            TaskTeammateMutation::ReleaseMaster,
            TaskTeammateMutation::PayApprentice {
                reward: ReleaseReward {
                    exp: 100_000,
                    gold: 1_000,
                    fame: 1,
                },
            },
        ]
    );
    let world_messages = advance
        .world_actions
        .iter()
        .filter_map(|action| match action {
            TaskWorldAction::WorldMessage { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        world_messages,
        ["恭喜『玄川』的徒弟『青岚』正式出师"]
    );
    let logged = advance
        .world_actions
        .iter()
        .filter_map(|action| match action {
            TaskWorldAction::AuditLog { actor, text, .. } => {
                Some((actor.as_str(), text.as_str()))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        logged,
        [("玄川", "获得10万出师奖励"), ("青岚", "获得10万出师奖励")]
    );
}
