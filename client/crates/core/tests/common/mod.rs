//! Shared test helpers. The fixture is a TYPED Rust builder (no JSON) — tests
//! assert on `sim.view()` (typed `==`), the fake backend mutates the same typed
//! `WorldSnapshot` the real client will hold.
#![allow(dead_code)]

use xlqy_core::*;

/// A fresh sim over the standard character fixture (base_pts=5; bag has
/// 强化宝石×99 @0, 暗龙冠(头) @1, 玄铁剑(武) @2, 回城符×5 @5; equip empty).
pub fn sim() -> Sim {
    Sim::new(world())
}

fn item(i: i64, name: &str, icon: &str, qty: i64) -> ItemInstance {
    ItemInstance {
        i,
        definition_id: format!("item/test/{name}"),
        name: name.into(),
        icon: icon.into(),
        qty,
        ..Default::default()
    }
}
fn equipdef(name: &str, kind: ItemKind, slot: i64, req: ItemReq, stats: ItemStats) -> ItemDef {
    ItemDef {
        definition_id: format!("item/test/{name}"),
        visual_asset_id: format!("item-visual/test/{name}"),
        name: name.into(),
        kind,
        equip_slot: slot,
        req,
        stats,
        ..Default::default()
    }
}
fn req(level: i64, strength: i64) -> ItemReq {
    ItemReq {
        level,
        strength,
        ..Default::default()
    }
}
fn lvl(fight_point_cost: i64, req_level: i64, req_numen: i64, mana: i64, thew: i64) -> SkillLevel {
    SkillLevel {
        fight_point_cost,
        req_level,
        req_numen,
        mana,
        thew,
        ..Default::default()
    }
}
fn sdef(
    skill_id: &str,
    name: &str,
    page: i64,
    func: &str,
    levels: Vec<SkillLevel>,
    unlock: (i64, i64),
) -> SkillDef {
    SkillDef {
        skill_id: skill_id.into(),
        name: name.into(),
        page,
        func: func.into(),
        max_level: 5,
        unlock_req_level: unlock.0,
        unlock_req_numen: unlock.1,
        levels,
        automation: SkillAutomation::default(),
        ..Default::default()
    }
}
fn entry(skill_id: &str, name: &str, level: i64) -> SkillEntry {
    SkillEntry {
        skill_id: skill_id.into(),
        name: name.into(),
        level,
        cooldown: 0,
        exp: 0,
    }
}
fn friend(name: &str, level: i64, online: bool, favor: i64) -> FriendRow {
    FriendRow {
        name: name.into(),
        level,
        online,
        favor,
        ..Default::default()
    }
}

/// The standard test world (mirrors the old char_fresh.json fixture, typed).
pub fn world() -> WorldSnapshot {
    let helm = ItemInstance {
        definition_id: "item/test/暗龙冠".into(),
        i: 1,
        name: "暗龙冠".into(),
        icon: "helm.png".into(),
        qty: 1,
        equippable: true,
        equip_slot: 0,
        enchant: 5,
        wear: 90,
        wear_max: 100,
        bound: true,
        quality: 3,
        usable: false,
        ..Default::default()
    };
    let sword = ItemInstance {
        i: 2,
        definition_id: "item/test/玄铁剑".into(),
        name: "玄铁剑".into(),
        icon: "sword.png".into(),
        qty: 1,
        equippable: true,
        equip_slot: 6,
        wear: 50,
        wear_max: 60,
        ..Default::default()
    };
    WorldSnapshot {
        char: CharSnap {
            name: "测试侠客".into(),
            prof: "道家".into(),
            level: 8,
            portrait: 3,
            gender: Gender::Male,
            numen: 1000,
            str_: 30,
            cel: 20,
            body: 30,
            soul: 10,
            base_pts: 5,
            accuracy: 28,
            dodge: 28,
            life: [540, 540],
            thew: [160, 160],
            mana: [460, 460],
            phys: [13, 13],
            magic: [9, 9],
            gold: 1_000_000,
            fight_pts: 9,
            live_pts: 9,
            ..Default::default()
        },
        bag: vec![
            item(0, "强化宝石", "gem.png", 99),
            helm,
            sword,
            item(5, "回城符", "scroll.png", 5),
        ],
        equip: vec![],
        item_defs: vec![
            equipdef(
                "暗龙冠",
                ItemKind::Hat,
                0,
                req(8, 20),
                ItemStats {
                    defend: [15, 8, 0, 0, 0, 0],
                    accuracy: 5,
                    dodge: 3,
                    life: 50,
                    ..Default::default()
                },
            ),
            equipdef(
                "玄铁剑",
                ItemKind::Weapon,
                6,
                req(10, 30),
                ItemStats {
                    attack: [40, 0, 0, 0, 0, 0],
                    accuracy: 12,
                    ..Default::default()
                },
            ),
            ItemDef {
                definition_id: "item/test/回城符".into(),
                visual_asset_id: "item-visual/test/回城符".into(),
                name: "回城符".into(),
                kind: ItemKind::Charm,
                equip_slot: -1,
                req: req(1, 0),
                ..Default::default()
            },
            ItemDef {
                definition_id: "item/test/强化宝石".into(),
                visual_asset_id: "item-visual/test/强化宝石".into(),
                name: "强化宝石".into(),
                kind: ItemKind::Gem,
                equip_slot: -1,
                req: req(1, 0),
                ..Default::default()
            },
        ].into(),
        skills: vec![
            entry("dao/fu/qiankun", "乾坤符", 3),
            entry("dao/fu/lianqi", "炼气符", 0),
            entry("dao/fu/duopo", "夺魄咒", 0),
            entry("dao/jian/suoming", "索命一剑", 1),
            entry("life/mining", "采矿", 3),
        ],
        skill_defs: vec![
            sdef(
                "dao/zhou/kunxian",
                "困仙咒",
                0,
                "attack",
                vec![
                    lvl(8, 20, 500, 30, 0),
                    lvl(12, 26, 700, 40, 0),
                    lvl(16, 32, 900, 50, 0),
                    lvl(20, 38, 1100, 60, 0),
                    lvl(24, 44, 1300, 70, 0),
                ],
                (20, 500),
            ),
            sdef(
                "dao/fu/qiankun",
                "乾坤符",
                1,
                "enhance",
                vec![
                    lvl(5, 12, 100, 10, 0),
                    lvl(8, 16, 150, 15, 0),
                    lvl(12, 20, 200, 20, 0),
                    lvl(16, 24, 250, 25, 0),
                    lvl(20, 28, 300, 30, 0),
                ],
                (12, 100),
            ),
            sdef(
                "dao/fu/lianqi",
                "炼气符",
                1,
                "basic",
                vec![lvl(3, 1, 0, 0, 0), lvl(4, 6, 50, 0, 0)],
                (1, 0),
            ),
            sdef(
                "dao/fu/duopo",
                "夺魄咒",
                1,
                "attack",
                vec![lvl(5, 10, 80, 12, 0), lvl(8, 15, 120, 16, 0)],
                (10, 80),
            ),
            sdef(
                "dao/jian/suoming",
                "索命一剑",
                2,
                "attack",
                vec![
                    lvl(4, 5, 50, 8, 2),
                    lvl(6, 5, 100, 12, 3),
                    lvl(9, 13, 150, 16, 4),
                    lvl(12, 17, 200, 20, 5),
                    lvl(15, 21, 250, 24, 6),
                ],
                (5, 50),
            ),
            sdef(
                "life/mining",
                "采矿",
                3,
                "live",
                vec![
                    lvl(2, 1, 0, 0, 0),
                    lvl(3, 4, 0, 0, 0),
                    lvl(4, 8, 0, 0, 0),
                    lvl(6, 12, 0, 0, 0),
                ],
                (1, 0),
            ),
        ].into(),
        quests: vec![
            Quest {
                title: "水草之患".into(),
                status: "可接".into(),
                text: "帮刘香找到泉水。".into(),
                ..Default::default()
            },
            Quest {
                title: "胡猎人的请求".into(),
                status: "进行中".into(),
                text: "在武夷山寻找猎物。".into(),
                objectives: vec![QuestObj {
                    kind: "kill".into(),
                    target: "野狼".into(),
                    progress: 1,
                    required: 3,
                    complete: false,
                }],
                ..Default::default()
            },
        ],
        task_query: vec![
            QueryRow {
                npc: "刘香".into(),
                task: "水草之患".into(),
                level: 5,
                taken: false,
                ..Default::default()
            },
            QueryRow {
                npc: "胡猎人".into(),
                task: "胡猎人的请求".into(),
                level: 8,
                taken: true,
                ..Default::default()
            },
            QueryRow {
                npc: "青桐".into(),
                task: "玉剑青桐".into(),
                level: 12,
                taken: false,
                ..Default::default()
            },
        ],
        nearby: vec![
            NearbyPlayer {
                id: "entity/player/风清扬".into(),
                name: "风清扬".into(),
                level: 25,
                prof: "道家".into(),
            },
            NearbyPlayer {
                id: "entity/player/任盈盈".into(),
                name: "任盈盈".into(),
                level: 18,
                prof: "儒家".into(),
            },
            NearbyPlayer {
                id: "entity/player/令狐冲".into(),
                name: "令狐冲".into(),
                level: 30,
                prof: "释家".into(),
            },
        ],
        team: TeamSnap {
            leader: "测试侠客".into(),
            is_leader: true,
            exp_mode: TeamExpMode::Exclusive,
            item_mode: TeamItemMode::RoundRobin,
            members: vec![
                TeamMember {
                    name: "测试侠客".into(),
                    level: 8,
                    prof: "道家".into(),
                    hp: [540, 540],
                    is_leader: true,
                    online_client: Default::default(),
                    gender: Default::default(),
                },
                TeamMember {
                    name: "风清扬".into(),
                    level: 25,
                    prof: "道家".into(),
                    hp: [800, 900],
                    is_leader: false,
                    online_client: Default::default(),
                    gender: Default::default(),
                },
            ],
        },
        friends: vec![
            friend("任盈盈", 18, true, 80),
            friend("岳灵珊", 12, false, 45),
        ],
        enemies: vec![friend("左冷禅", 40, true, 0)],
        blocked: vec![friend("广告号", 1, true, 0)],
        trade: TradeSnap {
            partner: "风清扬".into(),
            former_partner: String::new(),
            mine: TradeSideSnap {
                gold: 100,
                locked: false,
                confirmed: false,
                items: vec![item(0, "玄铁剑", "sword.png", 1)],
            },
            theirs: TradeSideSnap {
                gold: 500,
                locked: true,
                confirmed: false,
                items: vec![ItemInstance {
                    i: 0,
                    name: "回城符".into(),
                    icon: "scroll.png".into(),
                    qty: 3,
                    ..Default::default()
                }],
            },
            reason: String::new(),
        },
        userdata: UserData {
            name: "任盈盈".into(),
            favor: 80,
            level: 18,
            fame: 1200,
            partner: "令狐冲".into(),
            prof: "儒家".into(),
            guild: "日月神教".into(),
            relation: "好友".into(),
            location: "洛阳城".into(),
            x: 320,
            y: 240,
            portrait: 12,
            gender: Gender::Female,
            ..Default::default()
        },
        // world-render + overlay fields (B1) not exercised by these UI-panel tests
        ..Default::default()
    }
}
