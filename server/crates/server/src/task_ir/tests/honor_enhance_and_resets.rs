#![cfg(test)]

use super::*;

#[test]
fn source_add_live_exp_matches_every_display_name_and_scans_quoted_decimal_text() {
    let mut player = PlayerState {
        skills: vec![
            xlqy3_shared::models::SkillEntry {
                skill_id: "生活/制药".into(),
                name: "制药".into(),
                level: 4,
                exp: 75,
                cooldown_ticks: 9,
            },
            xlqy3_shared::models::SkillEntry {
                skill_id: "生活/制药".into(),
                name: "制药".into(),
                level: 2,
                exp: i32::MAX - 500,
                cooldown_ticks: 3,
            },
            xlqy3_shared::models::SkillEntry {
                skill_id: "生活/挖矿".into(),
                name: "采矿".into(),
                level: 8,
                exp: 900,
                cooldown_ticks: 5,
            },
        ]
        .into(),
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    let mut quoted_value = argument("string", "1000", serde_json::json!("1000"));
    quoted_value.raw = "\"1000\"".into();
    invoke_player_host(
        &mut host,
        &mut variables,
        "AddLiveExp",
        vec![
            argument("string", "制药", serde_json::json!("制药")),
            quoted_value,
        ],
    );

    assert_eq!(host.player.skills[0].exp, 1_075);
    assert_eq!(
        host.player.skills[1].exp,
        (i32::MAX - 500).wrapping_add(1_000)
    );
    assert_eq!(host.player.skills[2].exp, 900);
    assert_eq!(host.player.skills[0].cooldown_ticks, 9);
    assert!(host.mutated);
    assert!(host.effects.skills_changed);
    assert!(!host.effects.attributes_changed);
    assert!(!host.effects.state_changed);
}
#[test]
fn source_add_skill_installs_level_zero_without_spending_or_wrong_profession_failure() {
    use xlqy3_shared::models::Profession;

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills =
        crate::skills::SkillCatalogue::load_required(&data).expect("selected player skills");
    let mut player = PlayerState {
        profession: Profession::Scholar,
        fight_pts: 9,
        live_pts: 7,
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let add_skill = vec![argument(
        "string",
        "\\Skill\\儒家\\火系\\014.txt",
        serde_json::json!("\\Skill\\儒家\\火系\\014.txt"),
    )];
    let mut host = PlayerTaskHost::new(&mut player);
    host.skills = Some(&skills);
    invoke_player_host(&mut host, &mut variables, "AddSkill", add_skill.clone());

    assert_eq!(
        host.player.skills,
        [xlqy3_shared::models::SkillEntry {
            skill_id: "儒家/火系/014".into(),
            name: "三昧真火".into(),
            level: 0,
            exp: 0,
            cooldown_ticks: 0,
        }]
    );
    assert_eq!((host.player.fight_pts, host.player.live_pts), (9, 7));
    assert!(host.mutated);
    assert!(host.effects.skills_changed);
    assert!(host.effects.attributes_changed);
    assert_eq!(host.effects.system_messages, ["你学会了『三昧真火』技能"]);

    host.mutated = false;
    host.effects = TaskMutationEffects::default();
    invoke_player_host(&mut host, &mut variables, "AddSkill", add_skill.clone());
    assert!(!host.mutated, "duplicate AddSpcSkill is a source no-op");
    assert!(!host.effects.skills_changed);
    drop(host);

    let mut wrong_profession = PlayerState {
        profession: Profession::Buddhist,
        fight_pts: 9,
        ..PlayerState::default()
    };
    let mut host = PlayerTaskHost::new(&mut wrong_profession);
    host.skills = Some(&skills);
    invoke_player_host(&mut host, &mut variables, "AddSkill", add_skill);
    assert!(host.player.skills.is_empty());
    assert_eq!(host.player.fight_pts, 9);
    assert!(!host.mutated);
    assert!(!host.effects.skills_changed);
}
#[test]
fn source_live_point_reset_keeps_free_rank_and_preserves_skill_cooldown() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let mut player = PlayerState {
        live_pts: 3,
        skills: vec![
            xlqy3_shared::models::SkillEntry {
                skill_id: "生活/挖矿".into(),
                name: "采矿".into(),
                level: 7,
                exp: 345,
                cooldown_ticks: 11,
            },
            xlqy3_shared::models::SkillEntry {
                skill_id: "儒家/火系/001".into(),
                name: "灵台幻火".into(),
                level: 5,
                exp: 0,
                cooldown_ticks: 13,
            },
        ]
        .into(),
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    host.skills = Some(&skills);
    invoke_player_host(
        &mut host,
        &mut variables,
        "ResetLivePoint",
        vec![argument("string", "采矿", serde_json::json!("采矿"))],
    );

    // CHAR-03: the free rank 5 stays and is not refunded (7 - 5 = 2).
    assert_eq!(host.player.live_pts, 5);
    assert_eq!(
        (
            host.player.skills[0].level,
            host.player.skills[0].exp,
            host.player.skills[0].cooldown_ticks,
        ),
        (5, 0, 11)
    );
    assert_eq!(host.player.skills[1].level, 5);
    assert!(host.mutated);
    assert!(host.effects.skills_changed);
    assert!(host.effects.state_changed);
    assert!(host.effects.attributes_changed);

    host.mutated = false;
    host.effects = TaskMutationEffects::default();
    invoke_player_host(&mut host, &mut variables, "ResetLivePoint", Vec::new());
    assert!(host.mutated);
    assert!(!host.effects.skills_changed);
    assert!(host.effects.state_changed);
    assert!(host.effects.attributes_changed);
}
#[test]
fn source_primary_point_reset_uses_deployed_profession_bases_and_refunds_one_stat() {
    use xlqy3_shared::models::{AscClass, Profession};

    for (profession, expected) in [
        (Profession::Buddhist, (30, 20, 30, 10)),
        (Profession::Scholar, (10, 10, 10, 30)),
        (Profession::Taoist, (10, 15, 20, 20)),
    ] {
        let mut player = PlayerState {
            profession,
            level: 30,
            asc_class: AscClass::Second,
            base_pts: -99,
            strength: 91,
            celerity: 92,
            body: 93,
            soul: 94,
            ..PlayerState::default()
        };
        let mut variables = HashMap::new();
        let mut host = PlayerTaskHost::new(&mut player);

        // Missing GetParamInt input retains its source default zero and
        // therefore performs the complete reset.
        invoke_player_host(&mut host, &mut variables, "ResetPoint", Vec::new());

        assert_eq!(
            (
                host.player.strength,
                host.player.celerity,
                host.player.body,
                host.player.soul,
            ),
            expected,
        );
        assert_eq!(host.player.base_pts, 30 * (5 + 2));
        assert!(host.mutated);
        assert!(host.effects.attributes_changed);
        assert!(host.effects.state_changed);
    }

    let base = source_profession_base_stats(Profession::Buddhist);
    for (kind, start, expected_points) in [
        (1, (37, base.1, base.2, base.3), 17),
        (2, (base.0, 17, base.2, base.3), 7),
        (3, (base.0, base.1, 35, base.3), 15),
        (4, (base.0, base.1, base.2, 14), 14),
    ] {
        let mut player = PlayerState {
            profession: Profession::Buddhist,
            base_pts: 10,
            strength: start.0,
            celerity: start.1,
            body: start.2,
            soul: start.3,
            ..PlayerState::default()
        };
        let mut variables = HashMap::new();
        let mut host = PlayerTaskHost::new(&mut player);
        invoke_player_host(
            &mut host,
            &mut variables,
            "ResetPoint",
            vec![argument(
                "integer",
                &kind.to_string(),
                serde_json::json!(kind),
            )],
        );
        assert_eq!(host.player.base_pts, expected_points);
        assert_eq!(
            (
                host.player.strength,
                host.player.celerity,
                host.player.body,
                host.player.soul,
            ),
            base,
        );
    }

    let mut wrapping = PlayerState {
        profession: Profession::Buddhist,
        base_pts: i32::MAX,
        strength: 31,
        celerity: 20,
        body: 30,
        soul: 10,
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut wrapping);
    invoke_player_host(
        &mut host,
        &mut variables,
        "ResetPoint",
        vec![argument("integer", "1", serde_json::json!(1))],
    );
    assert_eq!(host.player.base_pts, i32::MIN);
    assert_eq!(host.player.strength, 30);
}
#[test]
fn selected_server_primary_point_reset_surface_and_source_values_are_exact() {
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let inc_path = repository.join("Usr/GameServer/GameServer.inc");
    if !inc_path.is_file() {
        return;
    }
    let selected = std::fs::read_to_string(&inc_path)
        .expect("selected GameServer.inc")
        .replace('\r', "");
    for section in [
        "[释家]\n力量=30\n敏捷=20\n体质=30\n精神=10",
        "[儒家]\n力量=10\n敏捷=10\n体质=10\n精神=30",
        "[道家]\n力量=10\n敏捷=15\n体质=20\n精神=20",
    ] {
        assert!(
            selected.contains(section),
            "missing source section {section}"
        );
    }

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut kinds = HashMap::<i64, usize>::new();
    let mut scripts = HashMap::<String, usize>::new();
    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if !instruction.source_vm_reachable || instruction.host_name != "ResetPoint" {
                continue;
            }
            assert!(instruction.arguments.len() <= 1);
            *kinds
                .entry(source_scanned_integer_or(instruction, 0, 0))
                .or_default() += 1;
            *scripts.entry(script.id.clone()).or_default() += 1;
        }
    }

    assert_eq!(
        kinds,
        HashMap::from([(0, 25), (1, 1), (2, 1), (3, 1), (4, 1)])
    );
    assert_eq!(
        scripts,
        HashMap::from([
            ("task\\杭州城\\洗潜能点.txt".into(), 5),
            ("task\\洗点\\潜能\\10级洗点.txt".into(), 1),
            ("task\\洗点\\潜能\\20级洗点.txt".into(), 1),
            ("task\\洗点\\潜能\\体质.txt".into(), 1),
            ("task\\洗点\\潜能\\全部.txt".into(), 1),
            ("task\\洗点\\潜能\\力量.txt".into(), 1),
            ("task\\洗点\\潜能\\敏捷.txt".into(), 1),
            ("task\\洗点\\潜能\\精神.txt".into(), 1),
            ("task\\活动\\转职儒家.txt".into(), 1),
            ("task\\活动\\转职道家.txt".into(), 1),
            ("task\\活动\\转职释家.txt".into(), 1),
            ("task\\物品\\三次飞升丹.txt".into(), 2),
            ("task\\物品\\二次飞升丹.txt".into(), 2),
            ("task\\物品\\四世开源卷轴.txt".into(), 1),
            ("task\\物品\\属性洗点卷轴.txt".into(), 1),
            ("task\\特殊道具\\一次飞升丹.txt".into(), 2),
            ("task\\飞升\\三飞之天人五衰.txt".into(), 1),
            ("task\\飞升\\渡仙之法奖励.txt".into(), 1),
            ("task\\飞升\\渡魔之法奖励.txt".into(), 1),
            ("task\\飞升\\百炼真魔.txt".into(), 1),
            ("task\\飞升\\羽化飞升.txt".into(), 1),
            ("task\\飞升\\魔运五转.txt".into(), 1),
        ])
    );
}
#[test]
fn source_profession_change_rejects_same_and_preserves_only_life_skills() {
    use xlqy3_shared::models::{AscClass, Profession, SkillEntry};

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let learned = vec![
        SkillEntry {
            skill_id: "儒家/火系/014".into(),
            name: "三昧真火".into(),
            level: 6,
            exp: 80,
            cooldown_ticks: 2,
        },
        SkillEntry {
            skill_id: "生活/挖矿".into(),
            name: "采矿".into(),
            level: 7,
            exp: 345,
            cooldown_ticks: 4,
        },
        SkillEntry {
            skill_id: "生活/捕捉".into(),
            name: "捕捉宠物".into(),
            level: 2,
            exp: 20,
            cooldown_ticks: 6,
        },
    ];

    let mut same = PlayerState {
        profession: Profession::Buddhist,
        skills: learned.clone().into(),
        ..PlayerState::default()
    };
    let same_before = same.clone();
    let mut variables = HashMap::new();
    let mut same_host = PlayerTaskHost::new(&mut same);
    same_host.skills = Some(&skills);
    invoke_player_host(
        &mut same_host,
        &mut variables,
        "SetProfession",
        vec![argument("integer", "0", serde_json::json!(0))],
    );
    assert_eq!(
        serde_json::to_value(&*same_host.player).unwrap(),
        serde_json::to_value(&same_before).unwrap(),
    );
    assert_eq!(
        same_host.effects.system_messages,
        ["要改变的职业不能和当前职业相同"]
    );
    assert!(!same_host.mutated);
    assert!(!same_host.effects.skills_changed);
    assert!(!same_host.effects.attributes_changed);
    assert!(!same_host.effects.state_changed);

    let mut changed = PlayerState {
        profession: Profession::Buddhist,
        level: 30,
        asc_class: AscClass::Second,
        fight_pts: 999,
        base_pts: 999,
        strength: 91,
        celerity: 92,
        body: 93,
        soul: 94,
        skills: learned.into(),
        ..PlayerState::default()
    };
    changed.effects.values[3] = 17;
    changed.effects.timers[4] = 23;
    changed
        .effects
        .active_skills
        .insert("retained-active-skill".into(), 41);
    changed.effects.item_use_cooldown = 7;
    changed.effects.food_total = [10, 20, 30];
    changed.effects.food_per_second = [1, 2, 3];
    let retained_runtime = changed.effects.clone();

    let mut changed_host = PlayerTaskHost::new(&mut changed);
    changed_host.skills = Some(&skills);
    invoke_player_host(
        &mut changed_host,
        &mut variables,
        "SetProfession",
        vec![argument("integer", "1", serde_json::json!(1))],
    );

    assert_eq!(changed_host.player.profession, Profession::Scholar);
    assert_eq!(
        (
            changed_host.player.strength,
            changed_host.player.celerity,
            changed_host.player.body,
            changed_host.player.soul,
            changed_host.player.base_pts,
            changed_host.player.fight_pts,
        ),
        (10, 10, 10, 30, 210, 40),
    );
    assert_eq!(
        changed_host
            .player
            .skills
            .iter()
            .take(2)
            .map(|skill| (
                skill.name.as_str(),
                skill.level,
                skill.exp,
                skill.cooldown_ticks,
            ))
            .collect::<Vec<_>>(),
        [("采矿", 7, 345, 4), ("捕捉宠物", 2, 20, 6)],
    );
    // Owner decision 2026-12-17: every 儒家 skill at rank 1, no 释家 one.
    for template in skills.by_id.values().filter(|t| t.max_level > 0) {
        let held = changed_host
            .player
            .skills
            .iter()
            .find(|skill| skill.skill_id == template.id)
            .map(|skill| skill.level);
        match template.profession.as_str() {
            "儒家" => assert_eq!(held, Some(1), "{}", template.id),
            "释家" | "道家" => assert_eq!(held, None, "{}", template.id),
            _ => {}
        }
    }
    assert!(changed_host
        .player
        .effects
        .values
        .iter()
        .all(|value| *value == 0));
    assert!(changed_host
        .player
        .effects
        .timers
        .iter()
        .all(|value| *value == 0));
    assert_eq!(
        changed_host.player.effects.active_skills,
        retained_runtime.active_skills
    );
    assert_eq!(changed_host.player.effects.item_use_cooldown, 7);
    assert_eq!(changed_host.player.effects.food_total, [10, 20, 30]);
    assert_eq!(changed_host.player.effects.food_per_second, [1, 2, 3]);
    assert!(changed_host.mutated);
    assert!(changed_host.effects.skills_changed);
    assert!(changed_host.effects.attributes_changed);
    assert!(changed_host.effects.state_changed);

    let mut unknown = PlayerState {
        profession: Profession::Buddhist,
        skills: vec![SkillEntry {
            skill_id: String::new(),
            name: "迁移后未知技能".into(),
            level: 3,
            exp: 4,
            cooldown_ticks: 5,
        }]
        .into(),
        ..PlayerState::default()
    };
    let unknown_before = unknown.clone();
    let mut unknown_host = PlayerTaskHost::new(&mut unknown);
    unknown_host.skills = Some(&skills);
    let mut instruction = row("host_call", 9);
    instruction.host_name = "SetProfession".into();
    instruction.arguments = vec![argument("integer", "2", serde_json::json!(2))];
    let error = unknown_host
        .invoke_maps(&instruction, &mut variables, &mut HashMap::new())
        .expect_err("unknown legacy skill must fail closed");
    assert!(error
        .to_string()
        .contains("cannot resolve source path for skill '迁移后未知技能'"));
    assert_eq!(
        serde_json::to_value(&*unknown_host.player).unwrap(),
        serde_json::to_value(&unknown_before).unwrap(),
    );
    assert!(!unknown_host.mutated);
    assert_eq!(unknown_host.effects, TaskMutationEffects::default());
}
#[test]
fn source_update_state_rebuilds_and_publishes_without_arguments() {
    let mut player = PlayerState::default();
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    invoke_player_host(&mut host, &mut variables, "UpdateState", Vec::new());
    assert!(host.mutated);
    assert!(host.effects.attributes_changed);
    assert!(host.effects.state_changed);
    assert!(!host.effects.skills_changed);
    assert!(!host.effects.inventory_changed);
}
#[test]
fn selected_server_profession_and_state_refresh_surface_is_exact() {
    if !selected_windows_sources_available() {
        return;
    }

    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let source = std::fs::read_to_string(
        repository.join("originalxlqy2/GameServerMySQL/Src/GameMain.cpp"),
    )
    .expect("selected Windows profession implementation");
    let function_start = source
        .find("void __fastcall TMainForm::SetSpcProfession")
        .expect("source profession function");
    let function_end = source[function_start..]
        .find("void __fastcall TMainForm::DeleteSpcSkill")
        .map(|offset| function_start + offset)
        .expect("source profession function boundary");
    let profession_body = &source[function_start..function_end];
    let ordered = [
        "if (Spc->m_Profession == Profession)",
        "Spc->m_Profession = Profession;",
        "DeleteSpcSkill(Spc);",
        "SendSpcSkill(Spc);",
        "ResetSpcFightPoint(Spc, 0);",
        "ResetSpcPoint(Spc, 0);",
    ]
    .map(|needle| {
        profession_body
            .find(needle)
            .expect("source profession mutation")
    });
    assert!(
        ordered.windows(2).all(|pair| pair[0] < pair[1]),
        "profession mutation order diverged from TMainForm::SetSpcProfession"
    );
    assert!(source.contains("!AnsiStrPos(Skill->m_Name, \"生活\")"));

    let ir =
        TaskIrCatalogue::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data"))
            .expect("task IR");
    let mut profession_calls = HashMap::<(String, i64), usize>::new();
    let mut state_calls = HashMap::<String, usize>::new();
    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if !instruction.source_vm_reachable {
                continue;
            }
            match instruction.host_name.as_str() {
                "SetProfession" => {
                    assert_eq!(instruction.arguments.len(), 1);
                    let value = source_scanned_integer_or(instruction, 0, 0);
                    assert!(matches!(value, 0..=2));
                    *profession_calls
                        .entry((script.id.clone(), value))
                        .or_default() += 1;
                }
                "UpdateState" => {
                    assert!(instruction.arguments.is_empty());
                    *state_calls.entry(script.id.clone()).or_default() += 1;
                }
                _ => {}
            }
        }
    }

    assert_eq!(
        profession_calls,
        HashMap::from([
            ((r"task\活动\转职儒家.txt".into(), 1), 1),
            ((r"task\活动\转职道家.txt".into(), 2), 1),
            ((r"task\活动\转职释家.txt".into(), 0), 1),
            ((r"task\特殊道具\转职丹.txt".into(), 0), 1),
            ((r"task\特殊道具\转职丹.txt".into(), 1), 1),
            ((r"task\特殊道具\转职丹.txt".into(), 2), 1),
        ]),
    );
    assert_eq!(
        state_calls,
        HashMap::from([
            (r"task\活动\转职儒家.txt".into(), 1),
            (r"task\活动\转职道家.txt".into(), 1),
            (r"task\活动\转职释家.txt".into(), 1),
            (r"task\物品\嗜血丹.txt".into(), 1),
            (r"task\物品\宠物复活卷轴.txt".into(), 1),
            (r"task\物品\强命丹.txt".into(), 1),
            (r"task\物品\聚力丹.txt".into(), 1),
            (r"task\物品\钢体丹.txt".into(), 1),
            (r"task\特殊道具\转职丹.txt".into(), 3),
        ]),
    );
    assert_eq!(profession_calls.values().sum::<usize>(), 6);
    assert_eq!(state_calls.values().sum::<usize>(), 11);
}
#[test]
fn source_ascension_hosts_preserve_path_rejection_order_and_special_blocks() {
    use xlqy3_shared::models::{AscClass, AscPath};

    let mut path_player = PlayerState {
        asc_path: AscPath::None,
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let mut path_host = PlayerTaskHost::new(&mut path_player);
    invoke_player_host(
        &mut path_host,
        &mut variables,
        "ClassType",
        vec![argument("integer", "2", serde_json::json!(2))],
    );
    assert_eq!(path_host.player.asc_path, AscPath::Demon);
    assert!(path_host.mutated);
    assert!(path_host.effects.state_changed);
    assert!(!path_host.effects.attributes_changed);

    let mut first = PlayerState {
        level: 60,
        exp: 9_999,
        asc_class: AscClass::Mortal,
        asc_path: AscPath::Immortal,
        base_pts: 17,
        fight_pts: 8,
        strength: 41,
        task_vars: std::collections::HashMap::from([("保留变量".into(), 3)]).into(),
        task_log: vec!["保留记录".into()].into(),
        ..PlayerState::default()
    };
    let mut first_host = PlayerTaskHost::new(&mut first);
    invoke_player_host(
        &mut first_host,
        &mut variables,
        "ClassUpgrade",
        vec![argument("integer", "1", serde_json::json!(1))],
    );
    assert_eq!(
        (
            first_host.player.asc_class,
            first_host.player.asc_path,
            first_host.player.level,
            first_host.player.exp,
        ),
        (AscClass::First, AscPath::Immortal, 1, 0),
    );
    assert_eq!(
        (
            first_host.player.base_pts,
            first_host.player.fight_pts,
            first_host.player.strength,
        ),
        (17, 8, 41),
    );
    assert_eq!(first_host.player.task_vars["保留变量"], 3);
    assert_eq!(first_host.player.task_log, ["保留记录"]);
    assert!(first_host.mutated);
    assert!(first_host.effects.state_changed);
    assert!(!first_host.effects.attributes_changed);

    let mut fourth = PlayerState {
        level: 90,
        exp: 1_234,
        asc_class: AscClass::Third,
        base_pts: 50,
        fight_pts: 20,
        task_vars: std::collections::HashMap::from([("清除变量".into(), 1)]).into(),
        task_strings: std::collections::HashMap::from([("清除文字".into(), "值".into())])
            .into(),
        task_log: vec!["保留历史".into()].into(),
        ..PlayerState::default()
    };
    fourth
        .task_state
        .source_values
        .insert("Day".into(), [("保留活动".into(), 2)].into());
    let mut fourth_host = PlayerTaskHost::new(&mut fourth);
    invoke_player_host(
        &mut fourth_host,
        &mut variables,
        "ClassUpgrade",
        vec![argument("integer", "999", serde_json::json!(999))],
    );
    assert_eq!(
        (
            fourth_host.player.asc_class,
            fourth_host.player.level,
            fourth_host.player.exp,
            fourth_host.player.base_pts,
            fourth_host.player.fight_pts,
        ),
        (AscClass::Fourth, 90, 0, 140, 25),
    );
    assert!(fourth_host.player.task_vars.is_empty());
    assert!(fourth_host.player.task_strings.is_empty());
    assert_eq!(fourth_host.player.task_log, ["保留历史"]);
    assert_eq!(
        fourth_host.player.task_state.source_values["Day"]["保留活动"],
        2,
    );
    assert!(fourth_host.mutated);
    assert!(fourth_host.effects.state_changed);
    assert!(fourth_host.effects.attributes_changed);

    let mut under_level = PlayerState {
        level: 109,
        asc_class: AscClass::Fifth,
        ..PlayerState::default()
    };
    let before = under_level.clone();
    let mut under_level_host = PlayerTaskHost::new(&mut under_level);
    invoke_player_host(
        &mut under_level_host,
        &mut variables,
        "ClassUpgrade",
        Vec::new(),
    );
    assert_eq!(
        serde_json::to_value(&*under_level_host.player).unwrap(),
        serde_json::to_value(&before).unwrap(),
    );
    assert_eq!(
        under_level_host.effects.system_messages,
        [crate::ascension::UNDER_LEVEL_MESSAGE],
    );
    assert!(!under_level_host.mutated);
    assert!(!under_level_host.effects.state_changed);

    let mut max_class = PlayerState {
        level: 110,
        asc_class: AscClass::Fifth,
        ..PlayerState::default()
    };
    let mut max_host = PlayerTaskHost::new(&mut max_class);
    invoke_player_host(&mut max_host, &mut variables, "ClassUpgrade", Vec::new());
    assert_eq!(
        max_host.effects.system_messages,
        [crate::ascension::MAX_CLASS_MESSAGE],
    );
    assert!(!max_host.mutated);
    assert!(!max_host.effects.state_changed);
}
#[test]
fn selected_server_ascension_surface_is_fully_typed() {
    if !selected_windows_sources_available() {
        return;
    }

    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let source = std::fs::read_to_string(
        repository.join("originalxlqy2/GameServerMySQL/Src/GameMain.cpp"),
    )
    .expect("selected Windows ascension implementation");
    let under_level = source
        .find("Spc->m_Level < 60 + Spc->m_Class * 10")
        .expect("source level gate");
    let max_class = source
        .find("Spc->m_Class >= 5")
        .expect("source max-class gate");
    assert!(
        under_level < max_class,
        "Windows checks level before class five"
    );
    for mutation in [
        "Spc->m_Level = 1;",
        "Spc->m_Exp = 0;",
        "Spc->m_Class++;",
        "Spc->m_TaskVar.EraseSection(\"任务变量\");",
        "Spc->m_TaskVar.EraseSection(\"杀怪记录\");",
    ] {
        assert!(
            source.contains(mutation),
            "missing source mutation {mutation}"
        );
    }

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut path_calls = HashMap::<(String, i64), usize>::new();
    let mut upgrade_scripts = HashMap::<String, usize>::new();
    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if !instruction.source_vm_reachable {
                continue;
            }
            match instruction.host_name.as_str() {
                "ClassType" => {
                    assert_eq!(instruction.arguments.len(), 1);
                    let value = source_scanned_integer_or(instruction, 0, 0);
                    assert!(matches!(value, 1 | 2));
                    *path_calls.entry((script.id.clone(), value)).or_default() += 1;
                }
                "ClassUpgrade" => {
                    assert_eq!(instruction.arguments.len(), 1);
                    assert_eq!(source_scanned_integer_or(instruction, 0, 0), 1);
                    *upgrade_scripts.entry(script.id.clone()).or_default() += 1;
                }
                _ => {}
            }
        }
    }

    assert_eq!(
        path_calls,
        HashMap::from([
            ((r"task\特殊道具\一次飞升丹.txt".into(), 1), 1),
            ((r"task\特殊道具\一次飞升丹.txt".into(), 2), 1),
            ((r"task\飞升\渡仙之法奖励.txt".into(), 1), 1),
            ((r"task\飞升\渡魔之法奖励.txt".into(), 2), 1),
        ]),
    );
    assert_eq!(
        upgrade_scripts,
        HashMap::from([
            (r"task\物品\三次飞升丹.txt".into(), 2),
            (r"task\物品\二次飞升丹.txt".into(), 2),
            (r"task\物品\四次飞升丹.txt".into(), 1),
            (r"task\特殊道具\一次飞升丹.txt".into(), 2),
            (r"task\飞升\三飞之天人五衰.txt".into(), 1),
            (r"task\飞升\仙道降龙.txt".into(), 1),
            (r"task\飞升\四飞飞仙.txt".into(), 1),
            (r"task\飞升\四飞飞魔.txt".into(), 1),
            (r"task\飞升\渡仙之法奖励.txt".into(), 1),
            (r"task\飞升\渡魔之法奖励.txt".into(), 1),
            (r"task\飞升\百炼真魔.txt".into(), 1),
            (r"task\飞升\羽化飞升.txt".into(), 1),
            (r"task\飞升\鬼海魔劫.txt".into(), 1),
            (r"task\飞升\魔运五转.txt".into(), 1),
        ]),
    );
    assert_eq!(path_calls.values().sum::<usize>(), 4);
    assert_eq!(upgrade_scripts.values().sum::<usize>(), 17);
}
#[test]
fn source_fight_point_reset_filters_kind_and_clears_only_effect_arrays() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let learned = vec![
        xlqy3_shared::models::SkillEntry {
            skill_id: "儒家/火系/001".into(),
            name: "灵台幻火".into(),
            level: 3,
            exp: 0,
            cooldown_ticks: 2,
        },
        xlqy3_shared::models::SkillEntry {
            skill_id: "儒家/电系/001".into(),
            name: "内观一念".into(),
            level: 4,
            exp: 0,
            cooldown_ticks: 4,
        },
        xlqy3_shared::models::SkillEntry {
            skill_id: "道家/剑术/007".into(),
            name: "仙风诀".into(),
            level: 5,
            exp: 0,
            cooldown_ticks: 6,
        },
        xlqy3_shared::models::SkillEntry {
            skill_id: "生活/挖矿".into(),
            name: "采矿".into(),
            level: 6,
            exp: 700,
            cooldown_ticks: 8,
        },
    ];
    let mut player = PlayerState {
        level: 30,
        asc_class: xlqy3_shared::models::AscClass::Second,
        fight_pts: 5,
        skills: learned.clone().into(),
        ..PlayerState::default()
    };
    player.effects.values[3] = 17;
    player.effects.timers[4] = 23;
    player
        .effects
        .active_skills
        .insert("儒家/电系/001".into(), 41);
    player.effects.item_use_cooldown = 7;
    player.effects.food_total = [10, 20, 30];
    player.effects.food_per_second = [1, 2, 3];
    let retained_runtime = player.effects.clone();

    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    host.skills = Some(&skills);
    invoke_player_host(
        &mut host,
        &mut variables,
        "ResetFightPoint",
        vec![argument("integer", "2", serde_json::json!(2))],
    );

    // Remake divergence (2026-11-20): only the ranks above the free
    // rank 1 are refunded (source: all 4, leaving rank 0).
    assert_eq!(host.player.fight_pts, 8);
    assert_eq!(
        host.player
            .skills
            .iter()
            .map(|skill| skill.level)
            .collect::<Vec<_>>(),
        [3, 1, 5, 6]
    );
    assert!(host.player.effects.values.iter().all(|value| *value == 0));
    assert!(host.player.effects.timers.iter().all(|value| *value == 0));
    assert_eq!(
        host.player.effects.active_skills,
        retained_runtime.active_skills
    );
    assert_eq!(host.player.effects.item_use_cooldown, 7);
    assert_eq!(host.player.effects.food_total, [10, 20, 30]);
    assert_eq!(host.player.effects.food_per_second, [1, 2, 3]);
    assert_eq!(
        host.player
            .skills
            .iter()
            .map(|skill| skill.cooldown_ticks)
            .collect::<Vec<_>>(),
        [2, 4, 6, 8]
    );
    assert!(host.mutated);
    assert!(host.effects.skills_changed);
    assert!(host.effects.attributes_changed);
    assert!(host.effects.state_changed);

    let mut all = PlayerState {
        level: 30,
        asc_class: xlqy3_shared::models::AscClass::Second,
        fight_pts: 999,
        skills: learned.into(),
        ..PlayerState::default()
    };
    let mut all_host = PlayerTaskHost::new(&mut all);
    all_host.skills = Some(&skills);
    invoke_player_host(&mut all_host, &mut variables, "ResetFightPoint", Vec::new());
    assert_eq!(all_host.player.fight_pts, 40);
    assert_eq!(
        all_host
            .player
            .skills
            .iter()
            .map(|skill| skill.level)
            .collect::<Vec<_>>(),
        [1, 1, 1, 6],
        "kind zero resets every non-life/catch skill to the free rank 1"
    );
    assert_eq!(all_host.player.skills[3].exp, 700);
}
#[test]
fn per_school_reset_of_rank_one_skills_refunds_nothing_and_keeps_rank_one() {
    // Arrange
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let (mut player, kind) = fire_school_character(&skills, 1);

    // Act
    source_reset_fight_points(&mut player, Some(&skills), kind).unwrap();

    // Assert: the free rank 1 is never refundable.
    assert_eq!(player.fight_pts, 2);
    assert!(player.skills.iter().all(|skill| skill.level == 1));
}
#[test]
fn per_school_reset_refunds_only_the_ranks_above_one() {
    // Arrange: one 火系 skill trained to rank 5, the rest at rank 1.
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let (mut player, kind) = fire_school_character(&skills, 1);
    player.skills[0].level = 5;

    // Act
    source_reset_fight_points(&mut player, Some(&skills), kind).unwrap();

    // Assert
    assert_eq!(player.fight_pts, 2 + 4);
    assert!(player.skills.iter().all(|skill| skill.level == 1));
}
#[test]
fn selected_server_live_exp_and_point_reset_surface_is_fully_typed() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut add_values = HashMap::<(String, i64), usize>::new();
    let mut fight_kinds = HashMap::<i64, usize>::new();
    let mut live_names = Vec::new();

    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if !instruction.source_vm_reachable {
                continue;
            }
            match instruction.host_name.as_str() {
                "AddLiveExp" => {
                    assert_eq!(instruction.arguments.len(), 2);
                    let name = instruction.arguments[0]
                        .string()
                        .expect("AddLiveExp source skill name")
                        .to_string();
                    let value = source_scanned_integer_or(instruction, 1, 0);
                    *add_values.entry((name, value)).or_default() += 1;
                }
                "ResetFightPoint" => {
                    assert!(instruction.arguments.len() <= 1);
                    *fight_kinds
                        .entry(source_scanned_integer_or(instruction, 0, 0))
                        .or_default() += 1;
                }
                "ResetLivePoint" => {
                    assert!(instruction.arguments.len() <= 1);
                    live_names
                        .push(source_scanned_string_argument(instruction, 0, true).unwrap());
                }
                _ => {}
            }
        }
    }

    assert_eq!(add_values.values().sum::<usize>(), 39);
    assert_eq!(
        add_values
            .iter()
            .filter(|((_, value), count)| *value == 100 && **count == 1)
            .count(),
        13
    );
    assert_eq!(
        add_values
            .iter()
            .filter(|((_, value), count)| *value == 1_000 && **count == 2)
            .count(),
        13
    );
    assert_eq!(
        fight_kinds,
        HashMap::from([(0, 23), (1, 3), (2, 3), (3, 3)])
    );
    live_names.sort();
    assert_eq!(live_names.len(), 19);
    assert_eq!(live_names.iter().filter(|name| name.is_empty()).count(), 5);
    assert_eq!(
        live_names
            .iter()
            .filter(|name| name.as_str() == "全部")
            .count(),
        1
    );
    live_names.retain(|name| !name.is_empty() && name != "全部");
    assert_eq!(
        live_names,
        [
            "制药",
            "制造鞋",
            "剥取",
            "捕捉宠物",
            "摘取",
            "炼丹",
            "烹饪",
            "造帽子",
            "造护腕",
            "造武器",
            "造衣物",
            "酿酒",
            "采矿",
        ]
        .map(str::to_string)
    );
}
#[test]
fn source_live_point_query_includes_spent_kind_four_levels_only() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let mut player = PlayerState {
        live_pts: 3,
        skills: vec![
            xlqy3_shared::models::SkillEntry {
                skill_id: "生活/挖矿".into(),
                name: "采矿".into(),
                level: 7,
                exp: 345,
                cooldown_ticks: 4,
            },
            xlqy3_shared::models::SkillEntry {
                skill_id: "生活/捕捉".into(),
                name: "捕捉宠物".into(),
                level: 2,
                exp: 20,
                cooldown_ticks: 6,
            },
            xlqy3_shared::models::SkillEntry {
                skill_id: "儒家/电系/001".into(),
                name: "内观一念".into(),
                level: 5,
                exp: 0,
                cooldown_ticks: 8,
            },
        ]
        .into(),
        ..PlayerState::default()
    };
    let before = player.clone();
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    host.skills = Some(&skills);
    invoke_player_host(
        &mut host,
        &mut variables,
        "GetLivePoint",
        vec![argument("variable", "P", serde_json::Value::Null)],
    );

    // CHAR-02: 3 unspent + (7 - 5) + (2 - 1) paid; the free ranks (5 for
    // 采矿, 1 for 捕捉) are not spent points.
    assert_eq!(variables["P"], 6);
    assert_eq!(
        serde_json::to_value(&*host.player).expect("queried player"),
        serde_json::to_value(&before).expect("query checkpoint")
    );
    assert!(!host.mutated);
    assert_eq!(host.effects, TaskMutationEffects::default());
}
#[test]
fn selected_server_live_point_query_surface_is_fully_typed() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut scripts = Vec::new();

    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if !instruction.source_vm_reachable || instruction.host_name != "GetLivePoint" {
                continue;
            }
            assert_eq!(instruction.arguments.len(), 1);
            assert_eq!(instruction.arguments[0].variable(), Some("P"));
            scripts.push(script.id.clone());
        }
    }

    scripts.sort();
    assert_eq!(scripts.len(), 13);
    assert!(scripts
        .iter()
        .all(|script| script.starts_with("task\\补偿\\")));
    assert_eq!(
        scripts,
        [
            "task\\补偿\\制药.txt",
            "task\\补偿\\制造鞋.txt",
            "task\\补偿\\剥取.txt",
            "task\\补偿\\捕捉宠物.txt",
            "task\\补偿\\摘取.txt",
            "task\\补偿\\炼丹.txt",
            "task\\补偿\\烹饪.txt",
            "task\\补偿\\造帽子.txt",
            "task\\补偿\\造护腕.txt",
            "task\\补偿\\造武器.txt",
            "task\\补偿\\造衣服.txt",
            "task\\补偿\\酿酒.txt",
            "task\\补偿\\采矿.txt",
        ]
        .map(str::to_string)
    );
}
#[test]
fn source_treasure_points_are_durable_unclamped_wrapping_and_emit_exact_feedback() {
    let mut player = PlayerState {
        treasure_points: 995,
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);

    invoke_player_host(
        &mut host,
        &mut variables,
        "GetPoint",
        vec![argument("variable", "Point", serde_json::Value::Null)],
    );
    assert_eq!(variables["Point"], 995);
    assert!(!host.mutated);

    for (delta, expected, text) in [
        (10, 1_005, "获得积分：10，目前积分：1005"),
        (-1_500, -495, "消耗积分：1500，目前积分：-495"),
        (0, -495, "目前积分：-495"),
    ] {
        invoke_player_host(
            &mut host,
            &mut variables,
            "AddPoint",
            vec![argument(
                "integer",
                &delta.to_string(),
                serde_json::json!(delta),
            )],
        );
        assert_eq!(host.player.treasure_points, expected);
        assert_eq!(
            host.effects.system_messages.last().map(String::as_str),
            Some(text)
        );
    }

    host.player.treasure_points = i32::MAX;
    invoke_player_host(
        &mut host,
        &mut variables,
        "AddPoint",
        vec![argument("integer", "1", serde_json::json!(1))],
    );
    assert_eq!(host.player.treasure_points, i32::MIN);
    assert_eq!(
        host.effects.system_messages.last().map(String::as_str),
        Some("获得积分：1，目前积分：-2147483648")
    );
    assert!(host.mutated);
    assert_eq!(host.effects.system_messages.len(), 4);
    assert!(!host.effects.state_changed);
    assert!(host.world_actions.is_empty());

    let saved = serde_json::to_vec(&*host.player).expect("serialize treasure points");
    let restored: PlayerState =
        serde_json::from_slice(&saved).expect("restore treasure points from character save");
    assert_eq!(restored.treasure_points, i32::MIN);
}
#[test]
fn selected_server_treasure_point_surface_is_fully_typed() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut get_targets = HashMap::<String, usize>::new();
    let mut deltas = HashMap::<i64, usize>::new();
    let mut scripts = Vec::new();

    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if !instruction.source_vm_reachable {
                continue;
            }
            match instruction.host_name.as_str() {
                "GetPoint" => {
                    assert_eq!(instruction.arguments.len(), 1);
                    let target = instruction.arguments[0]
                        .variable()
                        .expect("GetPoint result variable");
                    *get_targets.entry(target.to_string()).or_default() += 1;
                    scripts.push(script.id.clone());
                }
                "AddPoint" => {
                    assert_eq!(instruction.arguments.len(), 1);
                    *deltas
                        .entry(source_scanned_integer_or(instruction, 0, i64::MIN))
                        .or_default() += 1;
                }
                _ => {}
            }
        }
    }

    scripts.sort();
    assert_eq!(get_targets, HashMap::from([("tmp".into(), 8)]));
    assert_eq!(
        deltas,
        HashMap::from([(-5_000, 2), (-1_000, 4), (-100, 1), (-10, 1), (0, 1)])
    );
    assert_eq!(get_targets.values().sum::<usize>(), 8);
    assert_eq!(deltas.values().sum::<usize>(), 9);
    assert_eq!(
        scripts,
        [
            "task\\活动\\1000积分随机奖励.txt",
            "task\\活动\\100积分随机奖励.txt",
            "task\\活动\\10积分随机奖励.txt",
            "task\\活动\\5000积分奖励.txt",
            "task\\活动\\5000积分奖励1.txt",
            "task\\活动\\积分元神奖励.txt",
            "task\\活动\\积分声望奖励.txt",
            "task\\活动\\积分经验奖励.txt",
        ]
        .map(str::to_string)
    );
}
#[test]
fn source_online_reward_grants_complete_intervals_and_reports_exact_time() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let items = crate::items::ItemCatalogue::load(&data).expect("source items");
    let mut player = PlayerState {
        online_time_secs: 9_125,
        award_time_secs: 1_000,
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    host.items = Some(&items);

    invoke_player_host(
        &mut host,
        &mut variables,
        "GiveAwardItem",
        vec![
            argument("integer", "3600", serde_json::json!(3_600)),
            argument("string", "仙侣结", serde_json::json!("仙侣结")),
            argument("integer", "1", serde_json::json!(1)),
            // The shipped source has this extra argument. The Windows
            // function reads only the first three.
            argument("integer", "999", serde_json::json!(999)),
        ],
    );
    assert_eq!(host.player.award_time_secs, 8_200);
    let reward = host
        .player
        .inventory
        .bag
        .iter()
        .flatten()
        .find(|item| item.name == "仙侣结")
        .expect("online reward");
    assert_eq!(reward.quantity, 2);
    assert!(reward.bound);
    assert_eq!(
        host.effects.system_messages.last().map(String::as_str),
        Some("自从上次领奖后，你共在线2小时15分钟")
    );
    assert!(host.effects.inventory_changed);
    assert!(host.mutated);

    invoke_player_host(
        &mut host,
        &mut variables,
        "GiveAwardItem",
        vec![
            argument("integer", "3600", serde_json::json!(3_600)),
            argument("string", "仙侣结", serde_json::json!("仙侣结")),
            argument("integer", "1", serde_json::json!(1)),
        ],
    );
    assert_eq!(host.player.award_time_secs, 8_200);
    assert_eq!(
        host.player
            .inventory
            .bag
            .iter()
            .flatten()
            .filter(|item| item.name == "仙侣结")
            .map(|item| item.quantity)
            .sum::<u16>(),
        2
    );
    assert_eq!(
        host.effects.system_messages.last().map(String::as_str),
        Some("自从上次领奖后，你共在线0小时15分钟")
    );

    invoke_player_host(&mut host, &mut variables, "OnlineTime", vec![]);
    assert_eq!(
        host.effects.system_messages.last().map(String::as_str),
        Some("你的总在线时间为：2小时32分钟")
    );
    assert!(host.world_actions.is_empty());
}
