#[path = "support/assistant_recovery.rs"]
mod assistant_recovery;
#[cfg(feature = "test-world-harness")]
#[path = "production_e2e/cash_shop_bound.rs"]
mod cash_shop_bound;

#[path = "production_e2e/catalogue_asset.rs"]
mod catalogue_asset;
#[cfg(feature = "test-world-harness")]
#[path = "production_e2e/chat_team.rs"]
mod chat_team;
#[cfg(feature = "test-world-harness")]
#[path = "production_e2e/connection_resilience.rs"]
mod connection_resilience;
#[cfg(feature = "test-world-harness")]
#[path = "production_e2e/daily_sure_success.rs"]
mod daily_sure_success;
#[cfg(feature = "test-world-harness")]
#[path = "production_e2e/daily_tasks.rs"]
mod daily_tasks;
#[cfg(feature = "test-world-harness")]
#[path = "production_e2e/debug_routes.rs"]
mod debug_routes;
#[path = "production_e2e/divine_pet_regen.rs"]
mod divine_pet_regen;
#[cfg(feature = "test-world-harness")]
#[path = "production_e2e/pet_close_follow.rs"]
mod pet_close_follow;
#[path = "production_e2e/fuzhi_daoren.rs"]
mod fuzhi_daoren;
#[path = "production_e2e/inlay_and_recycle.rs"]
mod inlay_and_recycle;
#[cfg(feature = "test-world-harness")]
#[path = "production_e2e/login_payload.rs"]
mod login_payload;
#[cfg(feature = "test-world-harness")]
#[path = "production_e2e/pvp_duel.rs"]
mod pvp_duel;
#[cfg(feature = "test-world-harness")]
#[path = "production_e2e/qingque_huoyu.rs"]
mod qingque_huoyu;
#[cfg(feature = "test-world-harness")]
#[path = "production_e2e/sit_recovery.rs"]
mod sit_recovery;
#[path = "production_e2e/starter_pack.rs"]
mod starter_pack;
mod support;
#[cfg(feature = "test-world-harness")]
#[path = "production_e2e/team_grace.rs"]
mod team_grace;
#[cfg(feature = "test-world-harness")]
#[path = "production_e2e/web_client.rs"]
mod web_client;
#[cfg(feature = "test-world-harness")]
#[path = "production_e2e/web_inventory.rs"]
mod web_inventory;
#[cfg(feature = "test-world-harness")]
#[path = "production_e2e/web_player_log.rs"]
mod web_player_log;
#[cfg(feature = "test-world-harness")]
#[path = "production_e2e/web_register.rs"]
mod web_register;

#[cfg(feature = "test-world-harness")]
use anyhow::Context;
use anyhow::{anyhow, Result};
use std::path::PathBuf;
#[cfg(feature = "test-world-harness")]
use support::storage_namespace_is_empty;
#[cfg(feature = "test-world-harness")]
use support::TestWorldCredentials;
use support::{ProductionClient, ProductionServer};
use tokio::process::Command;
#[cfg(feature = "test-world-harness")]
use xlqy3_shared::encode::{decode_c2s, encode_c2s};
use xlqy3_shared::models::{C2sMsg, S2cMsg};

#[cfg(feature = "test-world-harness")]
const MAIN_STORY_WORKFLOW_GOLD: u64 = 100_000;

#[cfg(feature = "test-world-harness")]
fn upsert_checkpoint_learned_skill(
    character: &mut serde_json::Value,
    skill_id: &str,
    level: u8,
) -> Result<()> {
    if character
        .get("skills")
        .is_none_or(serde_json::Value::is_null)
    {
        character["skills"] = serde_json::json!([]);
    }
    let skills = character
        .get_mut("skills")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| anyhow!("main-story character skills declaration is not an array"))?;
    if let Some(skill) = skills
        .iter_mut()
        .find(|skill| skill.get("skill").and_then(serde_json::Value::as_str) == Some(skill_id))
    {
        skill["level"] = serde_json::json!(level);
    } else {
        skills.push(serde_json::json!({"skill": skill_id, "level": level}));
    }
    Ok(())
}

#[cfg(feature = "test-world-harness")]
fn upsert_checkpoint_skill(
    character: &mut serde_json::Value,
    skill_id: &str,
    level: u8,
    quick_slot: u8,
) -> Result<()> {
    upsert_checkpoint_learned_skill(character, skill_id, level)?;
    if character
        .get("quick_skills")
        .is_none_or(serde_json::Value::is_null)
    {
        character["quick_skills"] = serde_json::json!([]);
    }
    let quick_skills = character
        .get_mut("quick_skills")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| anyhow!("main-story character quick skills declaration is not an array"))?;
    quick_skills.retain(|quick| {
        quick.get("slot").and_then(serde_json::Value::as_u64) != Some(u64::from(quick_slot))
            && quick.get("skill").and_then(serde_json::Value::as_str) != Some(skill_id)
    });
    quick_skills.push(serde_json::json!({"slot": quick_slot, "skill": skill_id}));
    Ok(())
}

/// Host-local hour at which the full prologue's controlled clock starts.
const MAIN_STORY_PROLOGUE_LOCAL_START_HOUR: u32 = 1;

/// Move the full prologue's controlled clock to 01:00 host-local time on the
/// fixture's day. Source `CheckTime` activities read host-local time, so the
/// fixture's fixed Unix clock landed chapter 12 (about two hours in) inside
/// the 19:00-19:55 五毒虫王 window on a US-Pacific host: 每分钟脚本 DWFG
/// `AddMapNpc("仙霞岭","五毒虫王",5)` puts level-75 bosses beside the 守月
/// guardians. No per-minute activity runs between 00:00 and 08:00, so the
/// whole run stays in a quiet window on every host.
#[cfg(feature = "test-world-harness")]
fn main_story_prologue_quiet_clock_world(source: &str) -> Result<String> {
    use chrono::{Local, TimeZone};
    let mut world: serde_json::Value = serde_json::from_str(source)?;
    let clock = world
        .get_mut("clock")
        .and_then(serde_json::Value::as_object_mut)
        .ok_or_else(|| anyhow!("main-story world has no clock declaration"))?;
    let unix_ms = clock
        .get("unix_ms")
        .and_then(serde_json::Value::as_i64)
        .ok_or_else(|| anyhow!("main-story world clock has no unix_ms"))?;
    let day = Local
        .timestamp_millis_opt(unix_ms)
        .single()
        .ok_or_else(|| anyhow!("main-story world clock is not a host-local instant"))?
        .date_naive();
    let quiet = day
        .and_hms_opt(MAIN_STORY_PROLOGUE_LOCAL_START_HOUR, 0, 0)
        .and_then(|start| Local.from_local_datetime(&start).earliest())
        .ok_or_else(|| anyhow!("main-story quiet start hour does not exist locally"))?;
    clock.insert(
        "unix_ms".into(),
        serde_json::Value::from(quiet.timestamp_millis()),
    );
    Ok(serde_json::to_string(&world)?)
}

#[cfg(feature = "test-world-harness")]
fn main_story_profession_mount_world_with_power(
    source: &str,
    seed_power_build: bool,
) -> Result<String> {
    let mut world: serde_json::Value = serde_json::from_str(source)?;
    let accounts = world
        .get_mut("accounts")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| anyhow!("main-story checkpoint has no accounts"))?;
    for account in accounts {
        let characters = account
            .get_mut("characters")
            .and_then(serde_json::Value::as_array_mut)
            .ok_or_else(|| anyhow!("main-story checkpoint account has no characters"))?;
        for character in characters {
            let name = character
                .get("name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_string();
            if name != "主线仙甲" && name != "主线魔甲" {
                continue;
            }
            let currencies = character
                .get_mut("currencies")
                .and_then(serde_json::Value::as_object_mut)
                .ok_or_else(|| anyhow!("main-story character has no currencies declaration"))?;
            // Workflow E2E retains every original NPC toll and authoritative
            // deduction. Seed both real characters above the complete route
            // catalogue's cost so a round trip cannot fail merely because an
            // earlier checkpoint started the supporting character with 90.
            currencies.insert("gold".into(), serde_json::json!(MAIN_STORY_WORKFLOW_GOLD));
            let bag = character
                .get_mut("bag")
                .and_then(serde_json::Value::as_array_mut)
                .ok_or_else(|| anyhow!("main-story character has no bag declaration"))?;
            if !bag
                .iter()
                .any(|item| item.get("item").and_then(serde_json::Value::as_str) == Some("益元丹"))
            {
                let slot = (0_u64..40)
                    .find(|slot| {
                        !bag.iter().any(|item| {
                            item.get("slot").and_then(serde_json::Value::as_u64) == Some(*slot)
                        })
                    })
                    .ok_or_else(|| anyhow!("main-story character bag has no free medicine slot"))?;
                // This remains an ordinary source item in an ordinary bag
                // slot. The browser must dismount, submit typed UseItem, wait
                // through its source cadence, and persist the consumed stack.
                bag.push(serde_json::json!({
                    "slot": slot,
                    "item": "益元丹",
                    "quantity": 100
                }));
            }
            // The opening route has a real half-health capture gate. Preserve
            // the fixture's natural level-ten combat build there; forcing the
            // later-chapter level-90 build makes even an unarmed basic attack
            // one-shot every capturable pheasant. Workflow funds and medicine
            // above remain available in both modes.
            if !seed_power_build {
                continue;
            }
            if name == "主线仙甲" {
                anyhow::ensure!(
                    character
                        .get("profession")
                        .and_then(serde_json::Value::as_str)
                        == Some("taoist")
                        && character.get("gender").and_then(serde_json::Value::as_str)
                            == Some("female"),
                    "main-story owner changed without updating its source equipment seed"
                );
                // This persistent account verifies story flow, not minimum
                // character balance. Give it a legal level-90 source build:
                // each level-80 item is +5 (therefore requires level 90),
                // class/quality are the source maximum used by existing HUD
                // fixtures, every attachment flag is present, and all nine
                // class-four gem sockets are occupied.
                character["ascension"] = serde_json::json!(3);
                character["level"] = serde_json::json!(90);
                character["attributes"]["strength"] = serde_json::json!(95);
                character["attributes"]["celerity"] = serde_json::json!(95);
                character["attributes"]["body"] = serde_json::json!(95);
                character["attributes"]["soul"] = serde_json::json!(95);
                character["attributes"]["base_points"] = serde_json::json!(0);
                character["attributes"]["fight_points"] = serde_json::json!(200);
                character["attributes"]["life_skill_points"] = serde_json::json!(200);
                character["equipment"] = serde_json::json!([
                    {"slot":"head","item":"玉蓝珊冠","enchant":5,"bound":true,"quality":4,"item_class":4,"appearance_flags":8388607,"wu_xing":1,"gem_count":9},
                    {"slot":"accessory","item":"凤凰项链","enchant":5,"bound":true,"quality":4,"item_class":4,"appearance_flags":8388607,"wu_xing":1,"gem_count":9},
                    {"slot":"ring-left","item":"缘启钻戒","enchant":5,"bound":true,"quality":4,"item_class":4,"appearance_flags":8388607,"wu_xing":1,"gem_count":9},
                    {"slot":"ring-right","item":"缘启钻戒","enchant":5,"bound":true,"quality":4,"item_class":4,"appearance_flags":8388607,"wu_xing":1,"gem_count":9},
                    {"slot":"wrist","item":"思雨手镯","enchant":5,"bound":true,"quality":4,"item_class":4,"appearance_flags":8388607,"wu_xing":1,"gem_count":9},
                    {"slot":"body","item":"玄仙道衣","enchant":5,"bound":true,"quality":4,"item_class":4,"appearance_flags":8388607,"wu_xing":1,"gem_count":9},
                    {"slot":"feet","item":"冰缕靴","enchant":5,"bound":true,"quality":4,"item_class":4,"appearance_flags":8388607,"wu_xing":1,"gem_count":9},
                    {"slot":"weapon","item":"炎蛇食妖剑","enchant":5,"bound":true,"quality":4,"item_class":4,"appearance_flags":8388607,"wu_xing":1,"gem_count":9},
                    {"slot":"mount","item":"逐仙","enchant":5,"bound":true,"quality":4,"item_class":4,"appearance_flags":8388607,"wu_xing":1,"gem_count":9},
                    {"slot":"pet","item":"雪刃虎","enchant":5,"bound":true,"quality":4,"item_class":4,"appearance_flags":8388607,"wu_xing":1,"gem_count":9,"pet_name":"主线雪刃虎","pet_level":160,"pet_experience":0,"pet_faith":230,"pet_full_life":true}
                ]);
                // Pet item level (KsItem.cpp:268-272) is pet level minus
                // max(0, faith - 150): 160 - 80 = 80 (stars add nothing, XLQY2
                // rule 2026-12-07), so faith 230 keeps the level-160 pet
                // equippable at level 90.
                // Level nine is the highest ordinary unlock at level 90; the
                // tenth source row uses the sentinel requirement zero.
                upsert_checkpoint_skill(character, "道家/剑术/001", 9, 0)?;
                upsert_checkpoint_learned_skill(character, "生活/采集", 9)?;
            }
            if name != "主线魔甲" {
                continue;
            }
            anyhow::ensure!(
                character
                    .get("profession")
                    .and_then(serde_json::Value::as_str)
                    == Some("scholar"),
                "main-story partner profession changed without updating its mount seed"
            );
            character["ascension"] = serde_json::json!(3);
            character["level"] = serde_json::json!(90);
            character["attributes"]["strength"] = serde_json::json!(95);
            character["attributes"]["celerity"] = serde_json::json!(95);
            character["attributes"]["body"] = serde_json::json!(95);
            character["attributes"]["soul"] = serde_json::json!(95);
            character["attributes"]["base_points"] = serde_json::json!(0);
            character["attributes"]["fight_points"] = serde_json::json!(200);
            character["attributes"]["life_skill_points"] = serde_json::json!(200);
            character["equipment"] = serde_json::json!([
                {"slot":"head","item":"圣灵冠","enchant":5,"bound":true,"quality":4,"item_class":4,"appearance_flags":8388607,"wu_xing":1,"gem_count":9},
                {"slot":"accessory","item":"翠联三环","enchant":5,"bound":true,"quality":4,"item_class":4,"appearance_flags":8388607,"wu_xing":1,"gem_count":9},
                {"slot":"ring-left","item":"启缘钻戒","enchant":5,"bound":true,"quality":4,"item_class":4,"appearance_flags":8388607,"wu_xing":1,"gem_count":9},
                {"slot":"ring-right","item":"启缘钻戒","enchant":5,"bound":true,"quality":4,"item_class":4,"appearance_flags":8388607,"wu_xing":1,"gem_count":9},
                {"slot":"wrist","item":"烈焰护手","enchant":5,"bound":true,"quality":4,"item_class":4,"appearance_flags":8388607,"wu_xing":1,"gem_count":9},
                {"slot":"body","item":"公明华衣","enchant":5,"bound":true,"quality":4,"item_class":4,"appearance_flags":8388607,"wu_xing":1,"gem_count":9},
                {"slot":"feet","item":"王者之靴","enchant":5,"bound":true,"quality":4,"item_class":4,"appearance_flags":8388607,"wu_xing":1,"gem_count":9},
                {"slot":"weapon","item":"噬魂血魔杖","enchant":5,"bound":true,"quality":4,"item_class":4,"appearance_flags":8388607,"wu_xing":1,"gem_count":9},
                    {"slot":"mount","item":"风火","enchant":5,"bound":true,"quality":4,"item_class":4,"appearance_flags":8388607,"wu_xing":1,"gem_count":9},
                    {"slot":"pet","item":"雪刃虎","enchant":5,"bound":true,"quality":4,"item_class":4,"appearance_flags":8388607,"wu_xing":1,"gem_count":9,"pet_name":"主线魔雪刃虎","pet_level":160,"pet_experience":0,"pet_faith":230,"pet_full_life":true}
            ]);
            upsert_checkpoint_skill(character, "儒家/火系/014", 9, 0)?;
            upsert_checkpoint_learned_skill(character, "生活/采集", 9)?;
            for container_name in ["bag", "equipment"] {
                let Some(container) = character
                    .get_mut(container_name)
                    .and_then(serde_json::Value::as_array_mut)
                else {
                    continue;
                };
                for item in container {
                    if item.get("item").and_then(serde_json::Value::as_str) == Some("苍松") {
                        // 苍松 is the Taoist starter mount. The durable
                        // partner is a Scholar and must carry the source
                        // Scholar starter mount so production Equip accepts it.
                        item["item"] = serde_json::json!("风火");
                    }
                }
            }
        }
    }
    Ok(serde_json::to_string(&world)?)
}

#[cfg(feature = "test-world-harness")]
fn main_story_profession_mount_world(source: &str) -> Result<String> {
    main_story_profession_mount_world_with_power(source, true)
}

#[cfg(feature = "test-world-harness")]
fn baxian_first_slice_world(source: &str) -> Result<String> {
    let prepared = main_story_profession_mount_world_with_power(source, true)?;
    let mut world: serde_json::Value = serde_json::from_str(&prepared)?;
    let character = world["accounts"]
        .as_array_mut()
        .and_then(|accounts| {
            accounts.iter_mut().find_map(|account| {
                account["characters"].as_array_mut().and_then(|characters| {
                    characters
                        .iter_mut()
                        .find(|character| character["name"].as_str() == Some("主线仙甲"))
                })
            })
        })
        .ok_or_else(|| anyhow!("Baxian world is missing 主线仙甲"))?;
    character["location"] = serde_json::json!({
        "map": "杭州城",
        "x": 11280,
        "y": 5496
    });
    Ok(serde_json::to_string(&world)?)
}

#[cfg(feature = "test-world-harness")]
fn baxian_complete_world(source: &str) -> Result<String> {
    let prepared = baxian_first_slice_world(source)?;
    let mut world: serde_json::Value = serde_json::from_str(&prepared)?;
    let character = world["accounts"]
        .as_array_mut()
        .and_then(|accounts| {
            accounts.iter_mut().find_map(|account| {
                account["characters"].as_array_mut().and_then(|characters| {
                    characters
                        .iter_mut()
                        .find(|character| character["name"].as_str() == Some("主线仙甲"))
                })
            })
        })
        .ok_or_else(|| anyhow!("complete Baxian world is missing 主线仙甲"))?;
    let bag = character["bag"]
        .as_array_mut()
        .ok_or_else(|| anyhow!("complete Baxian character bag is not an array"))?;
    // Collection grinding is deterministic fixture setup. No Baxian spirit,
    // boss drop, intermediary quest item, or final ring is seeded here: those
    // must all be produced by the original dialogue, combat, item-use, and
    // reward scripts exercised by the browser.
    let materials = [
        ("黑曜石", 1_u64),
        ("玉莲钗", 1),
        ("天蚕丝", 10),
        ("铁仙护腕", 1),
        ("云锦", 10),
        ("杜木", 10),
        ("秦墨", 10),
        ("红烛", 10),
        ("火剑", 1),
        ("龙蜒草", 5),
        ("鹿肉精华", 5),
        ("灵芝", 5),
        ("鸡蛋", 15),
        ("女儿红", 5),
        ("天青石", 20),
        ("上等紫檀木", 20),
        ("灵符", 10),
        ("雄黄", 10),
        ("千年人参", 1),
        ("千年雪莲", 1),
    ];
    for (name, quantity) in materials {
        if let Some(item) = bag
            .iter_mut()
            .find(|item| item.get("item").and_then(serde_json::Value::as_str) == Some(name))
        {
            item["quantity"] = serde_json::json!(quantity);
            continue;
        }
        let slot = (0_u64..40)
            .find(|slot| {
                !bag.iter()
                    .any(|item| item.get("slot").and_then(serde_json::Value::as_u64) == Some(*slot))
            })
            .ok_or_else(|| anyhow!("complete Baxian character bag has no free material slot"))?;
        bag.push(serde_json::json!({
            "slot": slot,
            "item": name,
            "quantity": quantity
        }));
    }
    Ok(serde_json::to_string(&world)?)
}

#[cfg(feature = "test-world-harness")]
fn baxian_after_first_slice_world(source: &str) -> Result<String> {
    let prepared = baxian_complete_world(source)?;
    let mut world: serde_json::Value = serde_json::from_str(&prepared)?;
    let character = world["accounts"]
        .as_array_mut()
        .and_then(|accounts| {
            accounts.iter_mut().find_map(|account| {
                account["characters"].as_array_mut().and_then(|characters| {
                    characters
                        .iter_mut()
                        .find(|character| character["name"].as_str() == Some("主线仙甲"))
                })
            })
        })
        .ok_or_else(|| anyhow!("Baxian first-slice checkpoint is missing 主线仙甲"))?;
    character["location"] = serde_json::json!({
        "map": "武夷山",
        "x": 5920,
        "y": 897
    });
    character["tasks"] = serde_json::json!({
        "variables": {
            "八仙元神": 1,
            "手足情深": 8,
            "【八仙】手足情深": 6
        },
        "completed": ["【八仙】手足情深"],
        "active": [
            {"id": "【八仙】八仙元神", "step": 0},
            {"id": "【八仙】寻找蓝迦", "step": 1}
        ]
    });
    let bag = character["bag"]
        .as_array_mut()
        .ok_or_else(|| anyhow!("Baxian first-slice checkpoint bag is absent"))?;
    let token_slot = (0_u64..40)
        .find(|slot| {
            !bag.iter()
                .any(|item| item.get("slot").and_then(serde_json::Value::as_u64) == Some(*slot))
        })
        .ok_or_else(|| anyhow!("Baxian first-slice checkpoint has no token slot"))?;
    bag.push(serde_json::json!({
        "slot": token_slot,
        "item": "莫再提的信物",
        "quantity": 1
    }));
    Ok(serde_json::to_string(&world)?)
}

#[cfg(feature = "test-world-harness")]
#[test]
fn complete_baxian_seed_contains_only_repeatable_collection_materials() -> Result<()> {
    // Arrange
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/main-story-complete.world.json");
    const FORBIDDEN_REWARDS: [&str; 12] = [
        "铁拐李元神",
        "汉钟离元神",
        "张果老元神",
        "吕洞宾元神",
        "何仙姑元神",
        "蓝采和元神",
        "韩湘子元神",
        "曹国舅元神",
        "木魈头颅",
        "被禁锢的元神",
        "炙热的金钥匙",
        "缘启之戒",
    ];

    // Act
    let seeded: serde_json::Value = serde_json::from_str(&baxian_complete_world(WORLD)?)?;
    let character = seeded["accounts"]
        .as_array()
        .and_then(|accounts| {
            accounts.iter().find_map(|account| {
                account["characters"].as_array().and_then(|characters| {
                    characters
                        .iter()
                        .find(|character| character["name"].as_str() == Some("主线仙甲"))
                })
            })
        })
        .ok_or_else(|| anyhow!("seeded complete Baxian character is absent"))?;
    let bag = character["bag"]
        .as_array()
        .ok_or_else(|| anyhow!("seeded complete Baxian bag is absent"))?;

    // Assert
    anyhow::ensure!(character["gender"].as_str() == Some("female"));
    anyhow::ensure!(bag.iter().any(|item| {
        item["item"].as_str() == Some("黑曜石") && item["quantity"].as_u64() == Some(1)
    }));
    anyhow::ensure!(bag.iter().any(|item| {
        item["item"].as_str() == Some("上等紫檀木") && item["quantity"].as_u64() == Some(20)
    }));
    anyhow::ensure!(FORBIDDEN_REWARDS.iter().all(|forbidden| {
        !bag.iter()
            .any(|item| item["item"].as_str() == Some(*forbidden))
    }));
    Ok(())
}

#[cfg(feature = "test-world-harness")]
#[test]
fn baxian_continuation_checkpoint_matches_the_persisted_first_slice() -> Result<()> {
    // Arrange
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/main-story-complete.world.json");

    // Act
    let checkpoint: serde_json::Value =
        serde_json::from_str(&baxian_after_first_slice_world(WORLD)?)?;
    let character = checkpoint["accounts"]
        .as_array()
        .and_then(|accounts| {
            accounts.iter().find_map(|account| {
                account["characters"].as_array().and_then(|characters| {
                    characters
                        .iter()
                        .find(|character| character["name"].as_str() == Some("主线仙甲"))
                })
            })
        })
        .ok_or_else(|| anyhow!("Baxian continuation character is absent"))?;

    // Assert
    anyhow::ensure!(character["location"]["map"].as_str() == Some("武夷山"));
    anyhow::ensure!(character["tasks"]["variables"]["八仙元神"].as_i64() == Some(1));
    anyhow::ensure!(character["tasks"]["variables"]["手足情深"].as_i64() == Some(8));
    anyhow::ensure!(character["tasks"]["active"]
        .as_array()
        .is_some_and(|active| {
            active
                .iter()
                .any(|task| task["id"].as_str() == Some("【八仙】寻找蓝迦"))
        }));
    anyhow::ensure!(character["bag"].as_array().is_some_and(|bag| {
        bag.iter()
            .any(|item| item["item"].as_str() == Some("莫再提的信物"))
    }));
    Ok(())
}

#[cfg(feature = "test-world-harness")]
#[test]
fn main_story_power_seed_funds_both_real_characters_for_complete_routes() -> Result<()> {
    let source = serde_json::json!({
        "accounts": [{
            "characters": [
                {
                    "name": "主线仙甲",
                    "profession": "taoist",
                    "gender": "female",
                    "currencies": {"gold": 90},
                    "bag": [],
                    "attributes": {},
                    "equipment": []
                },
                {
                    "name": "主线魔甲",
                    "profession": "scholar",
                    "gender": "male",
                    "currencies": {"gold": 90},
                    "bag": [],
                    "attributes": {},
                    "equipment": []
                }
            ]
        }]
    });
    const REAL_WORLD: &str =
        include_str!("../../test-world/tests/fixtures/main-story-xianzhen-concern.world.json");
    let parsed = xlqy3_test_world::parse(&main_story_profession_mount_world(REAL_WORLD)?)?;
    anyhow::ensure!(parsed
        .accounts
        .iter()
        .flat_map(|account| &account.characters)
        .all(|character| character.ascension == 3 && character.level == 90));
    let seeded_source = main_story_profession_mount_world(&serde_json::to_string(&source)?)?;
    let seeded: serde_json::Value = serde_json::from_str(&seeded_source)?;
    let characters = seeded["accounts"][0]["characters"]
        .as_array()
        .ok_or_else(|| anyhow!("seeded main-story characters are absent"))?;
    anyhow::ensure!(characters.iter().all(|character| {
        character["currencies"]["gold"].as_u64() == Some(MAIN_STORY_WORKFLOW_GOLD)
    }));
    for character in characters {
        anyhow::ensure!(character["ascension"].as_u64() == Some(3));
        anyhow::ensure!(character["level"].as_u64() == Some(90));
        let equipment = character["equipment"]
            .as_array()
            .ok_or_else(|| anyhow!("seeded main-story character has no equipment"))?;
        anyhow::ensure!(equipment.len() >= 9);
        anyhow::ensure!(equipment.iter().all(|item| {
            item["enchant"].as_u64() == Some(5)
                && item["quality"].as_u64() == Some(4)
                && item["item_class"].as_u64() == Some(4)
                && item["appearance_flags"].as_u64() == Some(8_388_607)
                && item["gem_count"].as_u64() == Some(9)
        }));
        anyhow::ensure!(character["skills"].as_array().is_some_and(|skills| {
            skills.iter().any(|skill| {
                skill["skill"].as_str() == Some("生活/采集") && skill["level"].as_u64() == Some(9)
            })
        }));
    }
    for character in characters {
        let pet = character["equipment"]
            .as_array()
            .and_then(|equipment| {
                equipment
                    .iter()
                    .find(|item| item["slot"].as_str() == Some("pet"))
            })
            .ok_or_else(|| {
                anyhow!(
                    "seeded main-story combat character {} has no best pet",
                    character["name"].as_str().unwrap_or("<unknown>")
                )
            })?;
        anyhow::ensure!(
            pet["item"].as_str() == Some("雪刃虎")
                && pet["pet_level"].as_u64() == Some(160)
                && pet["pet_faith"].as_i64() == Some(230)
                && pet["pet_full_life"].as_bool() == Some(true)
        );
    }
    Ok(())
}

#[cfg(feature = "test-world-harness")]
fn main_story_wind_bandit_checkpoint_world(source: &str, route_origin: bool) -> Result<String> {
    let mut world: serde_json::Value = serde_json::from_str(source)?;
    let accounts = world
        .get_mut("accounts")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| anyhow!("main-story checkpoint has no accounts"))?;
    for account in accounts {
        let characters = account
            .get_mut("characters")
            .and_then(serde_json::Value::as_array_mut)
            .ok_or_else(|| anyhow!("main-story checkpoint account has no characters"))?;
        for character in characters {
            let name = character
                .get("name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_string();
            if name != "主线仙甲" && name != "主线魔甲" {
                continue;
            }
            character["location"] = if route_origin {
                // Exact authoritative stop reached by the source foot route
                // from the Tianmu entrance. The focused route checkpoint
                // starts here so it verifies the mount fallback without
                // replaying four minutes of already-proven walking.
                serde_json::json!({"map": "天目山", "x": 15520, "y": 11408})
            } else if name == "主线仙甲" {
                serde_json::json!({"map": "天目山", "x": 4064, "y": 5744})
            } else {
                serde_json::json!({"map": "天目山", "x": 4000, "y": 5744})
            };
            let bag = character
                .get_mut("bag")
                .and_then(serde_json::Value::as_array_mut)
                .ok_or_else(|| anyhow!("main-story combat character has no bag declaration"))?;
            let medicine = bag
                .iter_mut()
                .find(|item| item.get("item").and_then(serde_json::Value::as_str) == Some("红升散"))
                .ok_or_else(|| anyhow!("main-story combat character has no 红升散 supply"))?;
            // Keep the source 1/3 and 1/5 task-drop rolls intact while
            // provisioning enough real medicine for both authenticated
            // characters to exhaust every audited population candidate.
            medicine["quantity"] = serde_json::json!(500);
            if name != "主线仙甲" {
                continue;
            }

            let tasks = character
                .get_mut("tasks")
                .and_then(serde_json::Value::as_object_mut)
                .ok_or_else(|| anyhow!("main-story primary has no task declaration"))?;
            let variables = tasks
                .get_mut("variables")
                .and_then(serde_json::Value::as_object_mut)
                .ok_or_else(|| anyhow!("main-story primary has no task variables"))?;
            variables.insert("灵隐妖僧".into(), serde_json::json!(4));
            variables.insert("风波无定".into(), serde_json::json!(1));
            let completed = tasks
                .get_mut("completed")
                .and_then(serde_json::Value::as_array_mut)
                .ok_or_else(|| anyhow!("main-story primary has no completed tasks"))?;
            if !completed
                .iter()
                .any(|task| task.as_str() == Some("灵隐妖僧"))
            {
                completed.push(serde_json::json!("灵隐妖僧"));
            }
            tasks.insert(
                "active".into(),
                serde_json::json!([{"id": "风波无定", "title": "风波无定", "step": 0}]),
            );
        }
    }
    Ok(serde_json::to_string(&world)?)
}

#[cfg(feature = "test-world-harness")]
fn main_story_post_wind_checkpoint_world(source: &str) -> Result<String> {
    let prepared = main_story_wind_bandit_checkpoint_world(source, false)?;
    let mut world: serde_json::Value = serde_json::from_str(&prepared)?;
    let accounts = world
        .get_mut("accounts")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| anyhow!("main-story checkpoint has no accounts"))?;
    for account in accounts {
        let characters = account
            .get_mut("characters")
            .and_then(serde_json::Value::as_array_mut)
            .ok_or_else(|| anyhow!("main-story checkpoint account has no characters"))?;
        for character in characters {
            let name = character
                .get("name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_string();
            if name != "主线仙甲" && name != "主线魔甲" {
                continue;
            }
            // Development checkpoint after the already-proven three-item
            // combat transaction.  Both real characters begin beside
            // 释武尊 so navigation/recovery work can iterate without replaying
            // several minutes of unchanged source drop RNG.
            character["location"] = if name == "主线仙甲" {
                serde_json::json!({"map": "杭州城", "x": 15855, "y": 5810})
            } else {
                serde_json::json!({"map": "杭州城", "x": 15791, "y": 5810})
            };
            if name != "主线仙甲" {
                continue;
            }
            let tasks = character
                .get_mut("tasks")
                .and_then(serde_json::Value::as_object_mut)
                .ok_or_else(|| anyhow!("main-story primary has no task declaration"))?;
            tasks
                .get_mut("variables")
                .and_then(serde_json::Value::as_object_mut)
                .ok_or_else(|| anyhow!("main-story primary has no task variables"))?
                .insert("风波无定".into(), serde_json::json!(2));
            let completed = tasks
                .get_mut("completed")
                .and_then(serde_json::Value::as_array_mut)
                .ok_or_else(|| anyhow!("main-story primary has no completed tasks"))?;
            if !completed
                .iter()
                .any(|task| task.as_str() == Some("风波无定"))
            {
                completed.push(serde_json::json!("风波无定"));
            }
            tasks.insert("active".into(), serde_json::json!([]));
        }
    }
    Ok(serde_json::to_string(&world)?)
}

#[cfg(feature = "test-world-harness")]
fn main_story_secret_navigation_checkpoint_world(source: &str) -> Result<String> {
    let prepared = main_story_post_wind_checkpoint_world(source)?;
    let mut world: serde_json::Value = serde_json::from_str(&prepared)?;
    let accounts = world
        .get_mut("accounts")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| anyhow!("main-story checkpoint has no accounts"))?;
    for account in accounts {
        let characters = account
            .get_mut("characters")
            .and_then(serde_json::Value::as_array_mut)
            .ok_or_else(|| anyhow!("main-story checkpoint account has no characters"))?;
        for character in characters {
            let name = character
                .get("name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_string();
            if name != "主线仙甲" && name != "主线魔甲" {
                continue;
            }
            character["location"] = if name == "主线仙甲" {
                serde_json::json!({"map": "仙霞岭秘道", "x": 467, "y": 393})
            } else {
                serde_json::json!({"map": "仙霞岭秘道", "x": 403, "y": 393})
            };
            if name != "主线仙甲" {
                continue;
            }
            let tasks = character
                .get_mut("tasks")
                .and_then(serde_json::Value::as_object_mut)
                .ok_or_else(|| anyhow!("main-story primary has no task declaration"))?;
            tasks
                .get_mut("variables")
                .and_then(serde_json::Value::as_object_mut)
                .ok_or_else(|| anyhow!("main-story primary has no task variables"))?
                .insert("南湘之戒".into(), serde_json::json!(1));
            tasks.insert(
                "active".into(),
                serde_json::json!([{"id": "南湘之戒", "title": "南湘之戒", "step": 0}]),
            );
        }
    }
    Ok(serde_json::to_string(&world)?)
}

#[cfg(feature = "test-world-harness")]
fn main_story_secret_drop_checkpoint_world(source: &str) -> Result<String> {
    let prepared = main_story_secret_navigation_checkpoint_world(source)?;
    let mut world: serde_json::Value = serde_json::from_str(&prepared)?;
    let accounts = world
        .get_mut("accounts")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| anyhow!("main-story checkpoint has no accounts"))?;
    for account in accounts {
        let characters = account
            .get_mut("characters")
            .and_then(serde_json::Value::as_array_mut)
            .ok_or_else(|| anyhow!("main-story checkpoint account has no characters"))?;
        for character in characters {
            if character.get("name").and_then(serde_json::Value::as_str) != Some("主线仙甲") {
                continue;
            }
            character
                .get_mut("tasks")
                .and_then(serde_json::Value::as_object_mut)
                .and_then(|tasks| tasks.get_mut("variables"))
                .and_then(serde_json::Value::as_object_mut)
                .ok_or_else(|| anyhow!("main-story primary has no task variables"))?
                .insert("南湘之戒".into(), serde_json::json!(4));
            character
                .get_mut("tasks")
                .and_then(serde_json::Value::as_object_mut)
                .and_then(|tasks| tasks.get_mut("active"))
                .and_then(serde_json::Value::as_array_mut)
                .and_then(|active| {
                    active.iter_mut().find(|task| {
                        task.get("id").and_then(serde_json::Value::as_str) == Some("南湘之戒")
                    })
                })
                .ok_or_else(|| anyhow!("main-story primary has no active 南湘之戒 task"))?
                ["step"] = serde_json::json!(3);
        }
    }
    Ok(serde_json::to_string(&world)?)
}

#[cfg(feature = "test-world-harness")]
fn main_story_post_southern_ring_checkpoint_world(source: &str) -> Result<String> {
    let prepared = main_story_post_wind_checkpoint_world(source)?;
    let mut world: serde_json::Value = serde_json::from_str(&prepared)?;
    let accounts = world
        .get_mut("accounts")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| anyhow!("main-story checkpoint has no accounts"))?;
    for account in accounts {
        let characters = account
            .get_mut("characters")
            .and_then(serde_json::Value::as_array_mut)
            .ok_or_else(|| anyhow!("main-story checkpoint account has no characters"))?;
        for character in characters {
            let name = character
                .get("name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_string();
            if name != "主线仙甲" && name != "主线魔甲" {
                continue;
            }
            // Exact state observed after z22 completed the original 马致远
            // turn-in: the primary remains beside 马致远 and the teammate at
            // the 杭州 Return City point used by the preceding secret fight.
            character["location"] = if name == "主线仙甲" {
                serde_json::json!({"map": "杭州城", "x": 27103, "y": 3184})
            } else {
                serde_json::json!({"map": "杭州城", "x": 15791, "y": 5810})
            };
            if name != "主线仙甲" {
                continue;
            }
            let tasks = character
                .get_mut("tasks")
                .and_then(serde_json::Value::as_object_mut)
                .ok_or_else(|| anyhow!("main-story primary has no task declaration"))?;
            tasks
                .get_mut("variables")
                .and_then(serde_json::Value::as_object_mut)
                .ok_or_else(|| anyhow!("main-story primary has no task variables"))?
                .insert("南湘之戒".into(), serde_json::json!(5));
            let completed = tasks
                .get_mut("completed")
                .and_then(serde_json::Value::as_array_mut)
                .ok_or_else(|| anyhow!("main-story primary has no completed tasks"))?;
            if !completed
                .iter()
                .any(|task| task.as_str() == Some("南湘之戒"))
            {
                completed.push(serde_json::json!("南湘之戒"));
            }
            tasks.insert("active".into(), serde_json::json!([]));
        }
    }
    Ok(serde_json::to_string(&world)?)
}

#[cfg(feature = "test-world-harness")]
fn main_story_jade_route_checkpoint_world(source: &str) -> Result<String> {
    let prepared = main_story_post_southern_ring_checkpoint_world(source)?;
    let mut world: serde_json::Value = serde_json::from_str(&prepared)?;
    let accounts = world
        .get_mut("accounts")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| anyhow!("main-story checkpoint has no accounts"))?;
    for account in accounts {
        let characters = account
            .get_mut("characters")
            .and_then(serde_json::Value::as_array_mut)
            .ok_or_else(|| anyhow!("main-story checkpoint account has no characters"))?;
        for character in characters {
            let name = character
                .get("name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_string();
            if name != "主线仙甲" && name != "主线魔甲" {
                continue;
            }
            character["location"] = if name == "主线仙甲" {
                serde_json::json!({"map": "七星洞", "x": 1572, "y": 860})
            } else {
                serde_json::json!({"map": "七星洞", "x": 1508, "y": 860})
            };
            if name != "主线仙甲" {
                continue;
            }
            let tasks = character
                .get_mut("tasks")
                .and_then(serde_json::Value::as_object_mut)
                .ok_or_else(|| anyhow!("main-story primary has no task declaration"))?;
            let variables = tasks
                .get_mut("variables")
                .and_then(serde_json::Value::as_object_mut)
                .ok_or_else(|| anyhow!("main-story primary has no task variables"))?;
            // The jade route begins after the three source branches of
            // 十步一杀. Preserve their final source variables as well as their
            // durable lifecycle records; a checkpoint that only skips the
            // dialogue must not erase already-completed main-story history.
            variables.insert("仁心之祸".into(), serde_json::json!(0));
            variables.insert("元元师太".into(), serde_json::json!(3));
            variables.insert("红叶剑客".into(), serde_json::json!(1));
            variables.insert("奇人丑丑".into(), serde_json::json!(1));
            variables.insert("十步一杀".into(), serde_json::json!(4));
            variables.insert("玉剑青桐".into(), serde_json::json!(1));
            let completed = tasks
                .get_mut("completed")
                .and_then(serde_json::Value::as_array_mut)
                .ok_or_else(|| anyhow!("main-story primary has no completed tasks"))?;
            for task_id in ["元元师太", "红叶剑客", "奇人丑丑", "仁心之祸"] {
                if !completed.iter().any(|task| task.as_str() == Some(task_id)) {
                    completed.push(serde_json::json!(task_id));
                }
            }
            tasks.insert(
                "active".into(),
                serde_json::json!([{"id": "玉剑青桐", "title": "玉剑青桐", "step": 0}]),
            );
        }
    }
    Ok(serde_json::to_string(&world)?)
}

#[cfg(feature = "test-world-harness")]
fn main_story_jade_bat_checkpoint_world(source: &str) -> Result<String> {
    let prepared = main_story_jade_route_checkpoint_world(source)?;
    let mut world: serde_json::Value = serde_json::from_str(&prepared)?;
    let accounts = world
        .get_mut("accounts")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| anyhow!("main-story checkpoint has no accounts"))?;
    for account in accounts {
        let characters = account
            .get_mut("characters")
            .and_then(serde_json::Value::as_array_mut)
            .ok_or_else(|| anyhow!("main-story checkpoint account has no characters"))?;
        for character in characters {
            let name = character
                .get("name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_string();
            if name != "主线仙甲" && name != "主线魔甲" {
                continue;
            }
            // Exact durable positions observed after z34 killed /004 and
            // picked up its ordinary 镇妖石 floor drop. This focused
            // checkpoint iterates the next 1/10 飞天蝙蝠 acquisition without
            // replacing the final chapter run from 18-jade-route.
            character["location"] = if name == "主线仙甲" {
                serde_json::json!({"map": "七星洞", "x": 4640, "y": 3632})
            } else {
                serde_json::json!({"map": "七星洞", "x": 4640, "y": 3646})
            };
            if name != "主线仙甲" {
                continue;
            }
            let bag = character
                .get_mut("bag")
                .and_then(serde_json::Value::as_array_mut)
                .ok_or_else(|| anyhow!("main-story primary has no bag declaration"))?;
            if !bag
                .iter()
                .any(|item| item.get("item").and_then(serde_json::Value::as_str) == Some("镇妖石"))
            {
                let slot = (0_u64..40)
                    .find(|slot| {
                        !bag.iter().any(|item| {
                            item.get("slot").and_then(serde_json::Value::as_u64) == Some(*slot)
                        })
                    })
                    .ok_or_else(|| anyhow!("main-story primary bag has no 镇妖石 slot"))?;
                bag.push(serde_json::json!({
                    "slot": slot,
                    "item": "镇妖石",
                    "quantity": 1
                }));
            }
        }
    }
    Ok(serde_json::to_string(&world)?)
}

#[cfg(feature = "test-world-harness")]
fn main_story_jade_bat_dense_checkpoint_world(source: &str) -> Result<String> {
    let prepared = main_story_jade_bat_checkpoint_world(source)?;
    let mut world: serde_json::Value = serde_json::from_str(&prepared)?;
    let accounts = world
        .get_mut("accounts")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| anyhow!("main-story checkpoint has no accounts"))?;
    for account in accounts {
        let characters = account
            .get_mut("characters")
            .and_then(serde_json::Value::as_array_mut)
            .ok_or_else(|| anyhow!("main-story checkpoint account has no characters"))?;
        for character in characters {
            let name = character
                .get("name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default();
            if name == "主线仙甲" || name == "主线魔甲" {
                // Exact z39 production transit rendezvous beside /0222. This
                // checkpoint isolates dense same-name death-return retargeting
                // without weakening the full entrance-to-drop chapter proof.
                character["location"] = serde_json::json!({"map": "七星洞", "x": 2592, "y": 5424});
            }
        }
    }
    Ok(serde_json::to_string(&world)?)
}

#[cfg(feature = "test-world-harness")]
fn main_story_jade_fan_checkpoint_world(source: &str) -> Result<String> {
    let prepared = main_story_jade_bat_checkpoint_world(source)?;
    let mut world: serde_json::Value = serde_json::from_str(&prepared)?;
    let accounts = world
        .get_mut("accounts")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| anyhow!("main-story checkpoint has no accounts"))?;
    for account in accounts {
        let characters = account
            .get_mut("characters")
            .and_then(serde_json::Value::as_array_mut)
            .ok_or_else(|| anyhow!("main-story checkpoint account has no characters"))?;
        for character in characters {
            let name = character
                .get("name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_string();
            if name != "主线仙甲" && name != "主线魔甲" {
                continue;
            }
            // z43 proved the preceding 1/10 飞天蝙蝠 drop and production
            // pickup of 古玉剑. Carry that durable acquisition into a focused
            // 1/3 树精 proof beside the first tree that z43 reached without a
            // navigation or combat failure. The complete 18-jade-route run
            // remains the final uninterrupted chapter proof.
            character["location"] = serde_json::json!({"map": "七星洞", "x": 3104, "y": 5552});
            if name != "主线仙甲" {
                continue;
            }
            let bag = character
                .get_mut("bag")
                .and_then(serde_json::Value::as_array_mut)
                .ok_or_else(|| anyhow!("main-story primary has no bag declaration"))?;
            if !bag
                .iter()
                .any(|item| item.get("item").and_then(serde_json::Value::as_str) == Some("古玉剑"))
            {
                let slot = (0_u64..40)
                    .find(|slot| {
                        !bag.iter().any(|item| {
                            item.get("slot").and_then(serde_json::Value::as_u64) == Some(*slot)
                        })
                    })
                    .ok_or_else(|| anyhow!("main-story primary bag has no 古玉剑 slot"))?;
                bag.push(serde_json::json!({
                    "slot": slot,
                    "item": "古玉剑",
                    "quantity": 1
                }));
            }
        }
    }
    Ok(serde_json::to_string(&world)?)
}

#[cfg(feature = "test-world-harness")]
fn main_story_jade_fan_turn_in_checkpoint_world(source: &str) -> Result<String> {
    let prepared = main_story_jade_fan_checkpoint_world(source)?;
    let mut world: serde_json::Value = serde_json::from_str(&prepared)?;
    let accounts = world
        .get_mut("accounts")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| anyhow!("main-story checkpoint has no accounts"))?;
    for account in accounts {
        let characters = account
            .get_mut("characters")
            .and_then(serde_json::Value::as_array_mut)
            .ok_or_else(|| anyhow!("main-story checkpoint account has no characters"))?;
        for character in characters {
            let name = character
                .get("name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_string();
            if name != "主线仙甲" && name != "主线魔甲" {
                continue;
            }
            // z48 acquired 降魔扇 from the second production tree and entered
            // the exact 马致远 turn-in dialogue. This checkpoint isolates the
            // subsequent source reward, browser reconnect, process restart,
            // and storage reload without rerolling that already-proven drop.
            character["location"] = serde_json::json!({"map": "杭州城", "x": 27232, "y": 3249});
            if name != "主线仙甲" {
                continue;
            }
            let bag = character
                .get_mut("bag")
                .and_then(serde_json::Value::as_array_mut)
                .ok_or_else(|| anyhow!("main-story primary has no bag declaration"))?;
            if !bag
                .iter()
                .any(|item| item.get("item").and_then(serde_json::Value::as_str) == Some("降魔扇"))
            {
                let slot = (0_u64..40)
                    .find(|slot| {
                        !bag.iter().any(|item| {
                            item.get("slot").and_then(serde_json::Value::as_u64) == Some(*slot)
                        })
                    })
                    .ok_or_else(|| anyhow!("main-story primary bag has no 降魔扇 slot"))?;
                bag.push(serde_json::json!({
                    "slot": slot,
                    "item": "降魔扇",
                    "quantity": 1
                }));
            }
        }
    }
    Ok(serde_json::to_string(&world)?)
}

#[cfg(feature = "test-world-harness")]
fn main_story_demon_seed_start_checkpoint_world(source: &str) -> Result<String> {
    let prepared = main_story_jade_fan_turn_in_checkpoint_world(source)?;
    let mut world: serde_json::Value = serde_json::from_str(&prepared)?;
    let accounts = world
        .get_mut("accounts")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| anyhow!("main-story checkpoint has no accounts"))?;
    for account in accounts {
        let characters = account
            .get_mut("characters")
            .and_then(serde_json::Value::as_array_mut)
            .ok_or_else(|| anyhow!("main-story checkpoint account has no characters"))?;
        for character in characters {
            let name = character
                .get("name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_owned();
            if name != "主线仙甲" && name != "主线魔甲" {
                continue;
            }
            character["location"] = serde_json::json!({"map": "杭州城", "x": 27232, "y": 3249});
            if name != "主线仙甲" {
                continue;
            }
            // Exact post-reward state from 玉剑青桐奖励.txt: all three task
            // items are consumed, the source variable advances to two, and
            // the durable lifecycle record completes before 马致远's same
            // dialogue exposes the next 魔种初踪 branch.
            let bag = character
                .get_mut("bag")
                .and_then(serde_json::Value::as_array_mut)
                .ok_or_else(|| anyhow!("main-story primary has no bag declaration"))?;
            bag.retain(|item| {
                !matches!(
                    item.get("item").and_then(serde_json::Value::as_str),
                    Some("古玉剑" | "镇妖石" | "降魔扇")
                )
            });
            let tasks = character
                .get_mut("tasks")
                .and_then(serde_json::Value::as_object_mut)
                .ok_or_else(|| anyhow!("main-story primary has no task declaration"))?;
            tasks
                .get_mut("variables")
                .and_then(serde_json::Value::as_object_mut)
                .ok_or_else(|| anyhow!("main-story primary has no task variables"))?
                .insert("玉剑青桐".into(), serde_json::json!(2));
            let completed = tasks
                .get_mut("completed")
                .and_then(serde_json::Value::as_array_mut)
                .ok_or_else(|| anyhow!("main-story primary has no completed tasks"))?;
            if !completed
                .iter()
                .any(|task| task.as_str() == Some("玉剑青桐"))
            {
                completed.push(serde_json::json!("玉剑青桐"));
            }
            tasks.insert("active".into(), serde_json::json!([]));
        }
    }
    Ok(serde_json::to_string(&world)?)
}

#[cfg(feature = "test-world-harness")]
fn main_story_demon_seed_item_use_checkpoint_world(source: &str) -> Result<String> {
    let prepared = main_story_demon_seed_start_checkpoint_world(source)?;
    let mut world: serde_json::Value = serde_json::from_str(&prepared)?;
    let accounts = world
        .get_mut("accounts")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| anyhow!("main-story checkpoint has no accounts"))?;
    for account in accounts {
        let characters = account
            .get_mut("characters")
            .and_then(serde_json::Value::as_array_mut)
            .ok_or_else(|| anyhow!("main-story checkpoint account has no characters"))?;
        for character in characters {
            if character.get("name").and_then(serde_json::Value::as_str) != Some("主线仙甲") {
                continue;
            }
            // Exact state observed after z7 completed 马致远's original
            // 给原界珠.txt transaction.  This development checkpoint isolates
            // typed item teleport and partner-only portal rendezvous without
            // replaying thirteen unchanged dialogue evidence frames.
            let bag = character
                .get_mut("bag")
                .and_then(serde_json::Value::as_array_mut)
                .ok_or_else(|| anyhow!("main-story primary has no bag declaration"))?;
            if !bag
                .iter()
                .any(|item| item.get("item").and_then(serde_json::Value::as_str) == Some("原界珠"))
            {
                bag.push(serde_json::json!({
                    "slot": 12,
                    "item": "原界珠",
                    "quantity": 1
                }));
            }
            let tasks = character
                .get_mut("tasks")
                .and_then(serde_json::Value::as_object_mut)
                .ok_or_else(|| anyhow!("main-story primary has no task declaration"))?;
            tasks
                .get_mut("variables")
                .and_then(serde_json::Value::as_object_mut)
                .ok_or_else(|| anyhow!("main-story primary has no task variables"))?
                .insert("魔种初踪".into(), serde_json::json!(2));
            tasks.insert(
                "active".into(),
                serde_json::json!([{"id": "魔种初踪", "title": "魔种初踪", "step": 1}]),
            );
        }
    }
    Ok(serde_json::to_string(&world)?)
}

#[cfg(feature = "test-world-harness")]
fn main_story_demon_seed_gate_checkpoint_world(source: &str) -> Result<String> {
    let prepared = main_story_demon_seed_item_use_checkpoint_world(source)?;
    let mut world: serde_json::Value = serde_json::from_str(&prepared)?;
    let accounts = world
        .get_mut("accounts")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| anyhow!("main-story checkpoint has no accounts"))?;
    for account in accounts {
        let characters = account
            .get_mut("characters")
            .and_then(serde_json::Value::as_array_mut)
            .ok_or_else(|| anyhow!("main-story checkpoint account has no characters"))?;
        for character in characters {
            match character.get("name").and_then(serde_json::Value::as_str) {
                Some("主线仙甲") => {
                    // Exact post-UseItem position from 原界珠.txt.  The pearl
                    // has already been consumed; task variable two and active
                    // step one remain authoritative while 原界之门 advances it.
                    character["location"] =
                        serde_json::json!({"map": "七星洞", "x": 1243, "y": 7393});
                    character["return_location"] =
                        serde_json::json!({"map": "杭州城", "x": 27232, "y": 3249});
                    let bag = character
                        .get_mut("bag")
                        .and_then(serde_json::Value::as_array_mut)
                        .ok_or_else(|| anyhow!("main-story primary has no bag declaration"))?;
                    bag.retain(|item| {
                        item.get("item").and_then(serde_json::Value::as_str) != Some("原界珠")
                    });
                }
                Some("主线魔甲") => {
                    // Fast gate-only iteration begins after the already-proven
                    // two-portal route and reunites the existing party beside
                    // the selected actor. The route checkpoint retains the
                    // exact 1572,860 destination evidence separately.
                    character["location"] =
                        serde_json::json!({"map": "七星洞", "x": 1300, "y": 7393});
                    character["return_location"] =
                        serde_json::json!({"map": "杭州城", "x": 27232, "y": 3249});
                }
                _ => {}
            }
        }
    }
    Ok(serde_json::to_string(&world)?)
}

#[cfg(feature = "test-world-harness")]
fn main_story_demon_seed_crafting_checkpoint_world(source: &str) -> Result<String> {
    let prepared = main_story_demon_seed_gate_checkpoint_world(source)?;
    let mut world: serde_json::Value = serde_json::from_str(&prepared)?;
    let ingredient_combat_checkpoint =
        std::env::var("XLQY_MAIN_STORY_INGREDIENT_COMBAT_CHECKPOINT").as_deref() == Ok("1");
    let craft_component_checkpoint =
        std::env::var("XLQY_MAIN_STORY_CRAFT_COMPONENT_CHECKPOINT").as_deref() == Ok("1");
    let accounts = world
        .get_mut("accounts")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| anyhow!("main-story checkpoint has no accounts"))?;
    for account in accounts {
        let characters = account
            .get_mut("characters")
            .and_then(serde_json::Value::as_array_mut)
            .ok_or_else(|| anyhow!("main-story checkpoint account has no characters"))?;
        for character in characters {
            if ingredient_combat_checkpoint {
                match character.get("name").and_then(serde_json::Value::as_str) {
                    Some("主线仙甲") => {
                        character["location"] =
                            serde_json::json!({"map": "仙霞岭", "x": 24000, "y": 10416});
                    }
                    Some("主线魔甲") => {
                        character["location"] =
                            serde_json::json!({"map": "仙霞岭", "x": 23936, "y": 10416});
                    }
                    _ => {}
                }
            }
            if character.get("name").and_then(serde_json::Value::as_str) != Some("主线仙甲") {
                continue;
            }
            // Exact durable state proven by the combat checkpoint: both gate
            // dogs are defeated, the post-combat dialogue advances the source
            // variable to five, and step four requires one crafted 香皂. The
            // ingredient bag deliberately starts empty so this shard must use
            // the audited 食人花/蜜蜂 acquisition graph and production crafting.
            let bag = character
                .get_mut("bag")
                .and_then(serde_json::Value::as_array_mut)
                .ok_or_else(|| anyhow!("main-story primary has no bag declaration"))?;
            bag.retain(|item| {
                !matches!(
                    item.get("item").and_then(serde_json::Value::as_str),
                    Some("香樟树叶" | "香料" | "香皂")
                )
            });
            if craft_component_checkpoint {
                // Component-only iteration starts with the two legal source
                // materials after z43 already proved their complete combat,
                // drop and pickup paths. It still must issue the real craft
                // command, consume both stacks, create 香皂, and complete the
                // production hand-in. Final chapter evidence runs without
                // this flag and reacquires every ingredient from zero.
                bag.push(serde_json::json!({
                    "slot": 11,
                    "item": "香樟树叶",
                    "quantity": 10
                }));
                bag.push(serde_json::json!({
                    "slot": 12,
                    "item": "香料",
                    "quantity": 8
                }));
            }
            let tasks = character
                .get_mut("tasks")
                .and_then(serde_json::Value::as_object_mut)
                .ok_or_else(|| anyhow!("main-story primary has no task declaration"))?;
            tasks
                .get_mut("variables")
                .and_then(serde_json::Value::as_object_mut)
                .ok_or_else(|| anyhow!("main-story primary has no task variables"))?
                .insert("魔种初踪".into(), serde_json::json!(5));
            tasks.insert(
                "active".into(),
                serde_json::json!([{"id": "魔种初踪", "title": "魔种初踪", "step": 4}]),
            );
        }
    }
    Ok(serde_json::to_string(&world)?)
}

#[cfg(feature = "test-world-harness")]
fn main_story_golden_start_checkpoint_world(source: &str) -> Result<String> {
    let prepared = main_story_demon_seed_crafting_checkpoint_world(source)?;
    let mut world: serde_json::Value = serde_json::from_str(&prepared)?;
    let accounts = world
        .get_mut("accounts")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| anyhow!("main-story checkpoint has no accounts"))?;
    for account in accounts {
        let characters = account
            .get_mut("characters")
            .and_then(serde_json::Value::as_array_mut)
            .ok_or_else(|| anyhow!("main-story checkpoint account has no characters"))?;
        for character in characters {
            let name = character
                .get("name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_owned();
            match name.as_str() {
                // The durable task/bag state comes from chapter-19 z50. The
                // position is the nearest ordinary-passable cell to the exact
                // pre-dialogue coordinate reached by z02 after both clients
                // used the full 七星洞 -> 天台山 -> 杭州城 -> 天目山 source
                // portal route. This focused shard must still create 黄金玲珑
                // through 风月婆婆's real dialogue.
                "主线仙甲" => {
                    character["location"] =
                        serde_json::json!({"map": "天目山", "x": 8224, "y": 17904});
                    let bag = character
                        .get_mut("bag")
                        .and_then(serde_json::Value::as_array_mut)
                        .ok_or_else(|| anyhow!("main-story primary has no bag declaration"))?;
                    bag.retain(|item| {
                        !matches!(
                            item.get("item").and_then(serde_json::Value::as_str),
                            Some("香樟树叶" | "香料" | "香皂")
                        )
                    });
                    if !bag.iter().any(|item| {
                        item.get("item").and_then(serde_json::Value::as_str) == Some("鸳鸯剑")
                    }) {
                        let slot = (0_u64..40)
                            .find(|slot| {
                                !bag.iter().any(|item| {
                                    item.get("slot").and_then(serde_json::Value::as_u64)
                                        == Some(*slot)
                                })
                            })
                            .ok_or_else(|| anyhow!("main-story primary has no reward slot"))?;
                        bag.push(serde_json::json!({
                            "slot": slot,
                            "item": "鸳鸯剑",
                            "quantity": 1,
                            "item_class": 4,
                            "appearance_flags": 7360516
                        }));
                    }
                    let tasks = character
                        .get_mut("tasks")
                        .and_then(serde_json::Value::as_object_mut)
                        .ok_or_else(|| anyhow!("main-story primary has no task declaration"))?;
                    tasks
                        .get_mut("variables")
                        .and_then(serde_json::Value::as_object_mut)
                        .ok_or_else(|| anyhow!("main-story primary has no task variables"))?
                        .insert("魔种初踪".into(), serde_json::json!(6));
                    let completed = tasks
                        .get_mut("completed")
                        .and_then(serde_json::Value::as_array_mut)
                        .ok_or_else(|| anyhow!("main-story primary has no completed tasks"))?;
                    if !completed
                        .iter()
                        .any(|task| task.as_str() == Some("魔种初踪"))
                    {
                        completed.push(serde_json::json!("魔种初踪"));
                    }
                    tasks.insert("active".into(), serde_json::json!([]));
                }
                "主线魔甲" => {
                    character["location"] =
                        serde_json::json!({"map": "天目山", "x": 8160, "y": 17872});
                }
                _ => {}
            }
        }
    }
    Ok(serde_json::to_string(&world)?)
}

#[cfg(feature = "test-world-harness")]
fn main_story_golden_box_checkpoint_world(source: &str) -> Result<String> {
    let prepared = main_story_golden_start_checkpoint_world(source)?;
    let mut world: serde_json::Value = serde_json::from_str(&prepared)?;
    let accounts = world
        .get_mut("accounts")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| anyhow!("main-story checkpoint has no accounts"))?;
    for account in accounts {
        let characters = account
            .get_mut("characters")
            .and_then(serde_json::Value::as_array_mut)
            .ok_or_else(|| anyhow!("main-story checkpoint account has no characters"))?;
        for character in characters {
            if character.get("name").and_then(serde_json::Value::as_str) != Some("主线仙甲") {
                continue;
            }
            // chapter20-golden-start-20260828z04 proved this exact task state
            // through 风月婆婆's production dialogue and durable storage restart.
            // This shard begins there so it can focus on the recovered source
            // box, both original scripted encounters, both real drops, and the
            // 慧明 turn-in. No required item is seeded into the bag.
            let bag = character
                .get_mut("bag")
                .and_then(serde_json::Value::as_array_mut)
                .ok_or_else(|| anyhow!("main-story primary has no bag declaration"))?;
            bag.retain(|item| {
                !matches!(
                    item.get("item").and_then(serde_json::Value::as_str),
                    Some("黄金钥匙" | "玲珑盾" | "天月血图残片")
                )
            });
            let tasks = character
                .get_mut("tasks")
                .and_then(serde_json::Value::as_object_mut)
                .ok_or_else(|| anyhow!("main-story primary has no task declaration"))?;
            tasks
                .get_mut("variables")
                .and_then(serde_json::Value::as_object_mut)
                .ok_or_else(|| anyhow!("main-story primary has no task variables"))?
                .insert("黄金玲珑".into(), serde_json::json!(1));
            tasks.insert(
                "active".into(),
                serde_json::json!([{"id": "黄金玲珑", "title": "黄金玲珑", "step": 1}]),
            );
        }
    }
    Ok(serde_json::to_string(&world)?)
}

#[cfg(feature = "test-world-harness")]
fn main_story_taihu_monsters_checkpoint_world(source: &str) -> Result<String> {
    let prepared = main_story_golden_start_checkpoint_world(source)?;
    let mut world: serde_json::Value = serde_json::from_str(&prepared)?;
    let accounts = world
        .get_mut("accounts")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| anyhow!("main-story checkpoint has no accounts"))?;
    for account in accounts {
        let characters = account
            .get_mut("characters")
            .and_then(serde_json::Value::as_array_mut)
            .ok_or_else(|| anyhow!("main-story checkpoint account has no characters"))?;
        for character in characters {
            let name = character
                .get("name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_owned();
            if name != "主线仙甲" && name != "主线魔甲" {
                continue;
            }
            character["location"] = if name == "主线仙甲" {
                serde_json::json!({"map": "杭州城", "x": 13280, "y": 5104})
            } else {
                serde_json::json!({"map": "杭州城", "x": 13216, "y": 5104})
            };
            if name != "主线仙甲" {
                continue;
            }

            // chapter20-golden-box-20260828z06 reached this exact source
            // lifecycle state after acquiring both real drops and handing the
            // shield to 慧明方丈. Its only failure was a later static-asset 404
            // during browser reconnect. This shard starts from that durable
            // boundary and must still accept 太湖妖怪, kill all four source
            // populations through real combat, and perform the real source
            // turn-in. No kill counter or task postcondition is seeded.
            let bag = character
                .get_mut("bag")
                .and_then(serde_json::Value::as_array_mut)
                .ok_or_else(|| anyhow!("main-story primary has no bag declaration"))?;
            bag.retain(|item| {
                !matches!(
                    item.get("item").and_then(serde_json::Value::as_str),
                    Some("黄金钥匙" | "玲珑盾" | "天月血图残片")
                )
            });
            let tasks = character
                .get_mut("tasks")
                .and_then(serde_json::Value::as_object_mut)
                .ok_or_else(|| anyhow!("main-story primary has no task declaration"))?;
            let variables = tasks
                .get_mut("variables")
                .and_then(serde_json::Value::as_object_mut)
                .ok_or_else(|| anyhow!("main-story primary has no task variables"))?;
            variables.insert("黄金玲珑".into(), serde_json::json!(4));
            variables.remove("太湖妖怪");
            let completed = tasks
                .get_mut("completed")
                .and_then(serde_json::Value::as_array_mut)
                .ok_or_else(|| anyhow!("main-story primary has no completed tasks"))?;
            if !completed
                .iter()
                .any(|task| task.as_str() == Some("黄金玲珑"))
            {
                completed.push(serde_json::json!("黄金玲珑"));
            }
            tasks.insert("active".into(), serde_json::json!([]));
        }
    }
    Ok(serde_json::to_string(&world)?)
}

#[cfg(feature = "test-world-harness")]
fn main_story_autumn_letters_checkpoint_world(source: &str) -> Result<String> {
    let prepared = main_story_taihu_monsters_checkpoint_world(source)?;
    let mut world: serde_json::Value = serde_json::from_str(&prepared)?;
    let accounts = world
        .get_mut("accounts")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| anyhow!("main-story checkpoint has no accounts"))?;
    for account in accounts {
        let characters = account
            .get_mut("characters")
            .and_then(serde_json::Value::as_array_mut)
            .ok_or_else(|| anyhow!("main-story checkpoint account has no characters"))?;
        for character in characters {
            let name = character
                .get("name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_owned();
            if name != "主线仙甲" && name != "主线魔甲" {
                continue;
            }
            character["location"] = if name == "主线仙甲" {
                serde_json::json!({"map": "杭州城", "x": 13280, "y": 5104})
            } else {
                serde_json::json!({"map": "杭州城", "x": 13216, "y": 5104})
            };
            if name != "主线仙甲" {
                continue;
            }

            // This checkpoint is enabled only after the preceding 太湖妖怪
            // chapter has a complete browser/restart proof. It preserves that
            // exact terminal source state and removes all twelve letters so
            // 秋风鸿雁 must accept, grant, deliver, consume and persist them
            // through the ordinary source dialogue chain.
            let bag = character
                .get_mut("bag")
                .and_then(serde_json::Value::as_array_mut)
                .ok_or_else(|| anyhow!("main-story primary has no bag declaration"))?;
            bag.retain(|item| {
                item.get("item").and_then(serde_json::Value::as_str) != Some("慧明方丈的信")
            });
            let tasks = character
                .get_mut("tasks")
                .and_then(serde_json::Value::as_object_mut)
                .ok_or_else(|| anyhow!("main-story primary has no task declaration"))?;
            let variables = tasks
                .get_mut("variables")
                .and_then(serde_json::Value::as_object_mut)
                .ok_or_else(|| anyhow!("main-story primary has no task variables"))?;
            variables.insert("太湖妖怪".into(), serde_json::json!(2));
            variables.remove("秋风鸿雁");
            let completed = tasks
                .get_mut("completed")
                .and_then(serde_json::Value::as_array_mut)
                .ok_or_else(|| anyhow!("main-story primary has no completed tasks"))?;
            if !completed
                .iter()
                .any(|task| task.as_str() == Some("太湖妖怪"))
            {
                completed.push(serde_json::json!("太湖妖怪"));
            }
            tasks.insert("active".into(), serde_json::json!([]));
        }
    }
    Ok(serde_json::to_string(&world)?)
}

#[cfg(feature = "test-world-harness")]
fn main_story_autumn_letters_after_fang_zhu_checkpoint_world(source: &str) -> Result<String> {
    let prepared = main_story_autumn_letters_checkpoint_world(source)?;
    let mut world: serde_json::Value = serde_json::from_str(&prepared)?;
    let accounts = world
        .get_mut("accounts")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| anyhow!("main-story checkpoint has no accounts"))?;
    for account in accounts {
        let characters = account
            .get_mut("characters")
            .and_then(serde_json::Value::as_array_mut)
            .ok_or_else(|| anyhow!("main-story checkpoint account has no characters"))?;
        for character in characters {
            let name = character
                .get("name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_owned();
            if name != "主线仙甲" && name != "主线魔甲" {
                continue;
            }
            character["location"] = serde_json::json!({
                "map": "太湖湖底",
                "x": 24955,
                "y": 417
            });
            if name != "主线仙甲" {
                continue;
            }

            // autumn-letters-20ms-20260829-mac2-e proved the ordinary source
            // dialogue chain through 方竹, both independent boat interactions,
            // and both players' arrival in 太湖湖底 at (24955, 417): task
            // variable/step six and seven remaining letters. This separately
            // named exploration shard keeps that audited terminal boundary so
            // later providers can be checked without replaying the first five.
            // Final acceptance still uses the full 22-autumn-letters checkpoint
            // from task start.
            let bag = character
                .get_mut("bag")
                .and_then(serde_json::Value::as_array_mut)
                .ok_or_else(|| anyhow!("main-story primary has no bag declaration"))?;
            bag.retain(|item| {
                item.get("item").and_then(serde_json::Value::as_str) != Some("慧明方丈的信")
                    && item.get("slot").and_then(serde_json::Value::as_u64) != Some(13)
            });
            bag.push(serde_json::json!({
                "slot": 13,
                "item": "慧明方丈的信",
                "quantity": 7
            }));
            let tasks = character
                .get_mut("tasks")
                .and_then(serde_json::Value::as_object_mut)
                .ok_or_else(|| anyhow!("main-story primary has no task declaration"))?;
            let variables = tasks
                .get_mut("variables")
                .and_then(serde_json::Value::as_object_mut)
                .ok_or_else(|| anyhow!("main-story primary has no task variables"))?;
            variables.insert("秋风鸿雁".into(), serde_json::json!(6));
            let completed = tasks
                .get_mut("completed")
                .and_then(serde_json::Value::as_array_mut)
                .ok_or_else(|| anyhow!("main-story primary has no completed tasks"))?;
            completed.retain(|task| task.as_str() != Some("秋风鸿雁"));
            tasks.insert(
                "active".into(),
                serde_json::json!([{"id": "秋风鸿雁", "title": "秋风鸿雁", "step": 6}]),
            );
        }
    }
    Ok(serde_json::to_string(&world)?)
}

#[cfg(feature = "test-world-harness")]
fn main_story_autumn_letters_after_wang_checkpoint_world(source: &str) -> Result<String> {
    let prepared = main_story_autumn_letters_after_fang_zhu_checkpoint_world(source)?;
    let mut world: serde_json::Value = serde_json::from_str(&prepared)?;
    let accounts = world["accounts"]
        .as_array_mut()
        .ok_or_else(|| anyhow!("main-story checkpoint has no accounts"))?;
    for account in accounts {
        for character in account["characters"]
            .as_array_mut()
            .ok_or_else(|| anyhow!("main-story checkpoint account has no characters"))?
        {
            let name = character["name"].as_str().unwrap_or_default().to_owned();
            if name != "主线仙甲" && name != "主线魔甲" {
                continue;
            }
            // mac2-q proved 王维's ordinary dialogue, variable six-to-seven,
            // both regional portals, and both players' drawable arrival at the
            // original 武夷山 entrance (25105, 374).
            character["location"] = serde_json::json!({"map": "武夷山", "x": 25105, "y": 374});
            if name == "主线仙甲" {
                let bag = character["bag"]
                    .as_array_mut()
                    .ok_or_else(|| anyhow!("main-story primary has no bag declaration"))?;
                bag.retain(|item| item["item"].as_str() != Some("慧明方丈的信"));
                bag.push(serde_json::json!({
                    "slot": 13, "item": "慧明方丈的信", "quantity": 6
                }));
                character["tasks"]["variables"]["秋风鸿雁"] = serde_json::json!(7);
                character["tasks"]["active"] = serde_json::json!([
                    {"id": "秋风鸿雁", "title": "秋风鸿雁", "step": 7}
                ]);
            }
        }
    }
    Ok(serde_json::to_string(&world)?)
}

#[cfg(feature = "test-world-harness")]
fn main_story_autumn_letters_after_red_leaf_checkpoint_world(source: &str) -> Result<String> {
    let prepared = main_story_autumn_letters_after_wang_checkpoint_world(source)?;
    let mut world: serde_json::Value = serde_json::from_str(&prepared)?;
    let accounts = world["accounts"]
        .as_array_mut()
        .ok_or_else(|| anyhow!("main-story checkpoint has no accounts"))?;
    for account in accounts {
        for character in account["characters"]
            .as_array_mut()
            .ok_or_else(|| anyhow!("main-story checkpoint account has no characters"))?
        {
            let name = character["name"].as_str().unwrap_or_default().to_owned();
            if name != "主线仙甲" && name != "主线魔甲" {
                continue;
            }
            // mac2-r proved the ordinary 红叶居士 dialogue, 秋风鸿雁's
            // seven-to-eight transition, both regional routes, and both
            // clients issuing the original 雁荡山→奇石洞 portal command.
            // The source portal's authoritative destination is (1068,17886).
            character["location"] = serde_json::json!({"map": "奇石洞", "x": 1068, "y": 17886});
            if name == "主线仙甲" {
                let bag = character["bag"]
                    .as_array_mut()
                    .ok_or_else(|| anyhow!("main-story primary has no bag declaration"))?;
                bag.retain(|item| item["item"].as_str() != Some("慧明方丈的信"));
                bag.push(serde_json::json!({
                    "slot": 13, "item": "慧明方丈的信", "quantity": 5
                }));
                character["tasks"]["variables"]["秋风鸿雁"] = serde_json::json!(8);
                character["tasks"]["active"] = serde_json::json!([
                    {"id": "秋风鸿雁", "title": "秋风鸿雁", "step": 8}
                ]);
            }
        }
    }
    Ok(serde_json::to_string(&world)?)
}

#[cfg(feature = "test-world-harness")]
fn main_story_autumn_letters_after_zhao_checkpoint_world(source: &str) -> Result<String> {
    let prepared = main_story_autumn_letters_after_red_leaf_checkpoint_world(source)?;
    let mut world: serde_json::Value = serde_json::from_str(&prepared)?;
    let accounts = world["accounts"]
        .as_array_mut()
        .ok_or_else(|| anyhow!("main-story checkpoint has no accounts"))?;
    for account in accounts {
        for character in account["characters"]
            .as_array_mut()
            .ok_or_else(|| anyhow!("main-story checkpoint account has no characters"))?
        {
            let name = character["name"].as_str().unwrap_or_default().to_owned();
            if name != "主线仙甲" && name != "主线魔甲" {
                continue;
            }
            // mac2-t proved all four original 赵大侠 dialogue nodes, the
            // eight-to-nine task transition, the source letter consumption,
            // and both players' original boat travel into 太湖. The exact
            // authoritative arrival point was (5380, 16758).
            character["location"] = serde_json::json!({"map": "太湖", "x": 5380, "y": 16758});
            if name == "主线仙甲" {
                let bag = character["bag"]
                    .as_array_mut()
                    .ok_or_else(|| anyhow!("main-story primary has no bag declaration"))?;
                bag.retain(|item| item["item"].as_str() != Some("慧明方丈的信"));
                bag.push(serde_json::json!({
                    "slot": 13, "item": "慧明方丈的信", "quantity": 4
                }));
                character["tasks"]["variables"]["秋风鸿雁"] = serde_json::json!(9);
                character["tasks"]["active"] = serde_json::json!([
                    {"id": "秋风鸿雁", "title": "秋风鸿雁", "step": 9}
                ]);
            }
        }
    }
    Ok(serde_json::to_string(&world)?)
}

#[cfg(feature = "test-world-harness")]
fn main_story_autumn_letters_after_yuanyuan_checkpoint_world(source: &str) -> Result<String> {
    let prepared = main_story_autumn_letters_after_zhao_checkpoint_world(source)?;
    let mut world: serde_json::Value = serde_json::from_str(&prepared)?;
    let accounts = world["accounts"]
        .as_array_mut()
        .ok_or_else(|| anyhow!("main-story checkpoint has no accounts"))?;
    for account in accounts {
        for character in account["characters"]
            .as_array_mut()
            .ok_or_else(|| anyhow!("main-story checkpoint account has no characters"))?
        {
            let name = character["name"].as_str().unwrap_or_default().to_owned();
            if name != "主线仙甲" && name != "主线魔甲" {
                continue;
            }
            // mac2-u proved all four 元元师太 source dialogue nodes, the
            // next source-selected provider 文丑丑, both boat interactions,
            // and both actors issuing portal/region/3518b... at its exact
            // trigger. The portal catalogue declares (957, 627) as the
            // authoritative 武夷山秘道 destination; the run then failed only
            // because its declared PNGs had not yet been deployed.
            character["location"] = serde_json::json!({"map": "武夷山秘道", "x": 957, "y": 627});
            if name == "主线仙甲" {
                let bag = character["bag"]
                    .as_array_mut()
                    .ok_or_else(|| anyhow!("main-story primary has no bag declaration"))?;
                bag.retain(|item| item["item"].as_str() != Some("慧明方丈的信"));
                bag.push(serde_json::json!({
                    "slot": 13, "item": "慧明方丈的信", "quantity": 3
                }));
                character["tasks"]["variables"]["秋风鸿雁"] = serde_json::json!(10);
                character["tasks"]["active"] = serde_json::json!([
                    {"id": "秋风鸿雁", "title": "秋风鸿雁", "step": 10}
                ]);
            }
        }
    }
    Ok(serde_json::to_string(&world)?)
}

#[cfg(feature = "test-world-harness")]
fn main_story_autumn_letters_after_lang_checkpoint_world(source: &str) -> Result<String> {
    let prepared = main_story_autumn_letters_after_yuanyuan_checkpoint_world(source)?;
    let mut world: serde_json::Value = serde_json::from_str(&prepared)?;
    let accounts = world["accounts"]
        .as_array_mut()
        .ok_or_else(|| anyhow!("main-story checkpoint has no accounts"))?;
    for account in accounts {
        for character in account["characters"]
            .as_array_mut()
            .ok_or_else(|| anyhow!("main-story checkpoint account has no characters"))?
        {
            let name = character["name"].as_str().unwrap_or_default().to_owned();
            if name != "主线仙甲" && name != "主线魔甲" {
                continue;
            }
            // mac2-w proved the complete 文丑丑 and 浪翻云 source dialogue
            // sequences, the ten-to-twelve task transitions, every original
            // regional route through 武夷山、仙霞岭、杭州城、天台山、七星洞
            // and 天目山, and both actors issuing this exact authoritative
            // 天目山→花雨洞 portal command. The source catalogue declares
            // (1318, 577) as the destination; the run then failed only because
            // 花雨洞's already-declared runtime PNGs had not been deployed.
            character["location"] = serde_json::json!({"map": "花雨洞", "x": 1318, "y": 577});
            if name == "主线仙甲" {
                let bag = character["bag"]
                    .as_array_mut()
                    .ok_or_else(|| anyhow!("main-story primary has no bag declaration"))?;
                bag.retain(|item| item["item"].as_str() != Some("慧明方丈的信"));
                bag.push(serde_json::json!({
                    "slot": 13, "item": "慧明方丈的信", "quantity": 1
                }));
                character["tasks"]["variables"]["秋风鸿雁"] = serde_json::json!(12);
                character["tasks"]["active"] = serde_json::json!([
                    {"id": "秋风鸿雁", "title": "秋风鸿雁", "step": 12}
                ]);
            }
        }
    }
    Ok(serde_json::to_string(&world)?)
}

#[cfg(feature = "test-world-harness")]
fn main_story_autumn_letters_after_moyun_checkpoint_world(source: &str) -> Result<String> {
    let prepared = main_story_autumn_letters_after_lang_checkpoint_world(source)?;
    let mut world: serde_json::Value = serde_json::from_str(&prepared)?;
    let accounts = world["accounts"]
        .as_array_mut()
        .ok_or_else(|| anyhow!("main-story checkpoint has no accounts"))?;
    for account in accounts {
        for character in account["characters"]
            .as_array_mut()
            .ok_or_else(|| anyhow!("main-story checkpoint account has no characters"))?
        {
            let name = character["name"].as_str().unwrap_or_default().to_owned();
            if name != "主线仙甲" && name != "主线魔甲" {
                continue;
            }
            // mac2-x proved 花雨洞's recovered assets, the complete source
            // path to 魔云上师, all four dialogue nodes, final letter
            // consumption, and source selection of 慧明方丈. Preserve each
            // actor's actual confirmed coordinate so this checkpoint exercises
            // the return path that exposed geometric intermediate points.
            character["location"] = if name == "主线仙甲" {
                serde_json::json!({"map": "花雨洞", "x": 10144, "y": 14416})
            } else {
                serde_json::json!({"map": "花雨洞", "x": 1318, "y": 577})
            };
            if name == "主线仙甲" {
                let bag = character["bag"]
                    .as_array_mut()
                    .ok_or_else(|| anyhow!("main-story primary has no bag declaration"))?;
                bag.retain(|item| item["item"].as_str() != Some("慧明方丈的信"));
                character["tasks"]["variables"]["秋风鸿雁"] = serde_json::json!(13);
                character["tasks"]["active"] = serde_json::json!([
                    {"id": "秋风鸿雁", "title": "秋风鸿雁", "step": 13}
                ]);
            }
        }
    }
    Ok(serde_json::to_string(&world)?)
}

#[cfg(feature = "test-world-harness")]
#[test]
fn main_story_autumn_letters_after_moyun_checkpoint_matches_audited_boundary() -> Result<()> {
    const SOURCE: &str =
        include_str!("../../test-world/tests/fixtures/main-story-lingyin-monk.world.json");
    let world: serde_json::Value = serde_json::from_str(
        &main_story_autumn_letters_after_moyun_checkpoint_world(SOURCE)?,
    )?;
    let primary = world["accounts"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|account| account["characters"].as_array().into_iter().flatten())
        .find(|character| character["name"] == "主线仙甲")
        .ok_or_else(|| anyhow!("missing main-story primary"))?;
    anyhow::ensure!(primary["location"]["map"] == "花雨洞");
    anyhow::ensure!(primary["location"]["x"] == 10144);
    anyhow::ensure!(primary["location"]["y"] == 14416);
    anyhow::ensure!(primary["tasks"]["variables"]["秋风鸿雁"] == 13);
    anyhow::ensure!(!primary["bag"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|item| item["item"] == "慧明方丈的信"));
    Ok(())
}

#[cfg(feature = "test-world-harness")]
#[test]
fn main_story_autumn_letters_after_lang_checkpoint_matches_audited_boundary() -> Result<()> {
    const SOURCE: &str =
        include_str!("../../test-world/tests/fixtures/main-story-lingyin-monk.world.json");
    let world: serde_json::Value = serde_json::from_str(
        &main_story_autumn_letters_after_lang_checkpoint_world(SOURCE)?,
    )?;
    let primary = world["accounts"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|account| account["characters"].as_array().into_iter().flatten())
        .find(|character| character["name"] == "主线仙甲")
        .ok_or_else(|| anyhow!("missing main-story primary"))?;
    anyhow::ensure!(primary["location"]["map"] == "花雨洞");
    anyhow::ensure!(primary["location"]["x"] == 1318);
    anyhow::ensure!(primary["location"]["y"] == 577);
    anyhow::ensure!(primary["tasks"]["variables"]["秋风鸿雁"] == 12);
    anyhow::ensure!(primary["bag"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|item| item["item"] == "慧明方丈的信" && item["quantity"] == 1));
    Ok(())
}

#[cfg(feature = "test-world-harness")]
#[test]
fn main_story_autumn_letters_after_yuanyuan_checkpoint_matches_audited_boundary() -> Result<()> {
    const SOURCE: &str =
        include_str!("../../test-world/tests/fixtures/main-story-lingyin-monk.world.json");
    let world: serde_json::Value = serde_json::from_str(
        &main_story_autumn_letters_after_yuanyuan_checkpoint_world(SOURCE)?,
    )?;
    let primary = world["accounts"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|account| account["characters"].as_array().into_iter().flatten())
        .find(|character| character["name"] == "主线仙甲")
        .ok_or_else(|| anyhow!("missing main-story primary"))?;
    anyhow::ensure!(primary["location"]["map"] == "武夷山秘道");
    anyhow::ensure!(primary["location"]["x"] == 957);
    anyhow::ensure!(primary["location"]["y"] == 627);
    anyhow::ensure!(primary["tasks"]["variables"]["秋风鸿雁"] == 10);
    anyhow::ensure!(primary["bag"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|item| item["item"] == "慧明方丈的信" && item["quantity"] == 3));
    Ok(())
}

#[cfg(feature = "test-world-harness")]
#[test]
fn main_story_autumn_letters_after_zhao_checkpoint_matches_audited_boundary() -> Result<()> {
    const SOURCE: &str =
        include_str!("../../test-world/tests/fixtures/main-story-lingyin-monk.world.json");
    let world: serde_json::Value = serde_json::from_str(
        &main_story_autumn_letters_after_zhao_checkpoint_world(SOURCE)?,
    )?;
    let primary = world["accounts"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|account| account["characters"].as_array().into_iter().flatten())
        .find(|character| character["name"] == "主线仙甲")
        .ok_or_else(|| anyhow!("missing main-story primary"))?;

    anyhow::ensure!(primary["location"]["map"] == "太湖");
    anyhow::ensure!(primary["location"]["x"] == 5380);
    anyhow::ensure!(primary["location"]["y"] == 16758);
    anyhow::ensure!(primary["tasks"]["variables"]["秋风鸿雁"] == 9);
    anyhow::ensure!(
        primary["tasks"]["active"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|task| task["id"] == "秋风鸿雁" && task["step"] == 9),
        "checkpoint did not preserve active 秋风鸿雁 step nine"
    );
    anyhow::ensure!(
        primary["bag"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|item| item["item"] == "慧明方丈的信" && item["quantity"] == 4),
        "checkpoint did not preserve the four remaining source letters"
    );
    Ok(())
}

#[cfg(feature = "test-world-harness")]
#[test]
fn main_story_autumn_letters_after_red_leaf_checkpoint_matches_audited_boundary() -> Result<()> {
    const SOURCE: &str =
        include_str!("../../test-world/tests/fixtures/main-story-lingyin-monk.world.json");
    let world: serde_json::Value = serde_json::from_str(
        &main_story_autumn_letters_after_red_leaf_checkpoint_world(SOURCE)?,
    )?;
    let primary = world["accounts"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|account| account["characters"].as_array().into_iter().flatten())
        .find(|character| character["name"] == "主线仙甲")
        .ok_or_else(|| anyhow!("missing main-story primary"))?;

    anyhow::ensure!(primary["location"]["map"] == "奇石洞");
    anyhow::ensure!(primary["location"]["x"] == 1068);
    anyhow::ensure!(primary["location"]["y"] == 17886);
    anyhow::ensure!(primary["tasks"]["variables"]["秋风鸿雁"] == 8);
    anyhow::ensure!(
        primary["tasks"]["active"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|task| task["id"] == "秋风鸿雁" && task["step"] == 8),
        "checkpoint did not preserve active 秋风鸿雁 step eight"
    );
    anyhow::ensure!(
        primary["bag"].as_array().into_iter().flatten().any(|item| {
            item["slot"] == 13 && item["item"] == "慧明方丈的信" && item["quantity"] == 5
        }),
        "checkpoint did not preserve five remaining letters in slot thirteen"
    );
    Ok(())
}

#[cfg(feature = "test-world-harness")]
#[test]
fn main_story_autumn_letters_after_fang_zhu_checkpoint_matches_audited_boundary() -> Result<()> {
    const SOURCE: &str =
        include_str!("../../test-world/tests/fixtures/main-story-lingyin-monk.world.json");
    let world: serde_json::Value = serde_json::from_str(
        &main_story_autumn_letters_after_fang_zhu_checkpoint_world(SOURCE)?,
    )?;
    let primary = world["accounts"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|account| account["characters"].as_array().into_iter().flatten())
        .find(|character| character["name"] == "主线仙甲")
        .ok_or_else(|| anyhow!("missing main-story primary"))?;

    anyhow::ensure!(primary["location"]["map"] == "太湖湖底");
    anyhow::ensure!(primary["location"]["x"] == 24955);
    anyhow::ensure!(primary["location"]["y"] == 417);
    anyhow::ensure!(primary["tasks"]["variables"]["秋风鸿雁"] == 6);
    anyhow::ensure!(
        primary["tasks"]["active"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|task| task["id"] == "秋风鸿雁" && task["step"] == 6),
        "checkpoint did not preserve active 秋风鸿雁 step six"
    );
    anyhow::ensure!(
        primary["bag"].as_array().into_iter().flatten().any(|item| {
            item["slot"] == 13 && item["item"] == "慧明方丈的信" && item["quantity"] == 7
        }),
        "checkpoint did not preserve seven remaining letters in slot thirteen"
    );
    Ok(())
}

#[cfg(feature = "test-world-harness")]
fn main_story_taigong_fishing_checkpoint_world(source: &str) -> Result<String> {
    let prepared = main_story_autumn_letters_checkpoint_world(source)?;
    let mut world: serde_json::Value = serde_json::from_str(&prepared)?;
    let accounts = world
        .get_mut("accounts")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| anyhow!("main-story checkpoint has no accounts"))?;
    for account in accounts {
        let characters = account
            .get_mut("characters")
            .and_then(serde_json::Value::as_array_mut)
            .ok_or_else(|| anyhow!("main-story checkpoint account has no characters"))?;
        for character in characters {
            let name = character
                .get("name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_owned();
            if name != "主线仙甲" && name != "主线魔甲" {
                continue;
            }
            character["location"] = if name == "主线仙甲" {
                serde_json::json!({"map": "杭州城", "x": 13280, "y": 5104})
            } else {
                serde_json::json!({"map": "杭州城", "x": 13216, "y": 5104})
            };

            // The next chapter must obtain every 百花酒 from the four
            // original 仙霞岭秘道 robber populations. Remove both that item
            // and the preceding chapter's letters from both real characters;
            // no acquisition progress or downstream task state is seeded.
            let bag = character
                .get_mut("bag")
                .and_then(serde_json::Value::as_array_mut)
                .ok_or_else(|| anyhow!("main-story character has no bag declaration"))?;
            bag.retain(|item| {
                !matches!(
                    item.get("item").and_then(serde_json::Value::as_str),
                    Some("慧明方丈的信" | "百花酒")
                )
            });
            if name != "主线仙甲" {
                continue;
            }

            // 秋风鸿雁's real 慧明方丈 turn-in writes source value/log 14.
            // Preserve only that already-proven terminal boundary. 太公垂钓
            // must still be offered by 渔翁, form its ordinary two-person
            // source state, acquire and consume ten real drops, and traverse
            // the original gender-coupled continuation before completion.
            let tasks = character
                .get_mut("tasks")
                .and_then(serde_json::Value::as_object_mut)
                .ok_or_else(|| anyhow!("main-story primary has no task declaration"))?;
            let variables = tasks
                .get_mut("variables")
                .and_then(serde_json::Value::as_object_mut)
                .ok_or_else(|| anyhow!("main-story primary has no task variables"))?;
            variables.insert("秋风鸿雁".into(), serde_json::json!(14));
            for task_id in ["太公垂钓", "月色五香", "青炔火玉", "青炔火玉 ", "风花雪月"]
            {
                variables.remove(task_id);
            }
            let completed = tasks
                .get_mut("completed")
                .and_then(serde_json::Value::as_array_mut)
                .ok_or_else(|| anyhow!("main-story primary has no completed tasks"))?;
            if !completed
                .iter()
                .any(|task| task.as_str() == Some("秋风鸿雁"))
            {
                completed.push(serde_json::json!("秋风鸿雁"));
            }
            completed.retain(|task| {
                !matches!(
                    task.as_str(),
                    Some("太公垂钓" | "月色五香" | "青炔火玉" | "青炔火玉 " | "风花雪月")
                )
            });
            tasks.insert("active".into(), serde_json::json!([]));
        }
    }
    Ok(serde_json::to_string(&world)?)
}

#[cfg(feature = "test-world-harness")]
#[test]
fn main_story_taigong_checkpoint_preserves_only_the_proven_autumn_boundary() -> Result<()> {
    const SOURCE: &str =
        include_str!("../../test-world/tests/fixtures/main-story-lingyin-monk.world.json");
    let world: serde_json::Value =
        serde_json::from_str(&main_story_taigong_fishing_checkpoint_world(SOURCE)?)?;
    let characters = world["accounts"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|account| account["characters"].as_array().into_iter().flatten())
        .filter(|character| {
            matches!(
                character.get("name").and_then(serde_json::Value::as_str),
                Some("主线仙甲" | "主线魔甲")
            )
        })
        .collect::<Vec<_>>();
    anyhow::ensure!(
        characters.len() == 2,
        "checkpoint lost a real story character"
    );
    for character in &characters {
        let bag = character["bag"]
            .as_array()
            .ok_or_else(|| anyhow!("checkpoint character bag is not an array"))?;
        anyhow::ensure!(
            !bag.iter().any(|item| {
                matches!(
                    item.get("item").and_then(serde_json::Value::as_str),
                    Some("慧明方丈的信" | "百花酒")
                )
            }),
            "checkpoint seeded a chapter item: {bag:?}"
        );
    }

    let primary = characters
        .iter()
        .copied()
        .find(|character| character["name"] == "主线仙甲")
        .ok_or_else(|| anyhow!("checkpoint lost the primary story character"))?;
    anyhow::ensure!(primary["tasks"]["variables"]["秋风鸿雁"] == 14);
    for task_id in ["太公垂钓", "月色五香", "青炔火玉", "青炔火玉 ", "风花雪月"]
    {
        anyhow::ensure!(
            primary["tasks"]["variables"].get(task_id).is_none(),
            "checkpoint seeded downstream source variable {task_id}"
        );
        anyhow::ensure!(
            !primary["tasks"]["completed"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|completed| completed.as_str() == Some(task_id)),
            "checkpoint seeded completed downstream task {task_id}"
        );
    }
    anyhow::ensure!(
        primary["tasks"]["completed"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|completed| completed.as_str() == Some("秋风鸿雁")),
        "checkpoint did not preserve completed 秋风鸿雁"
    );
    anyhow::ensure!(
        primary["tasks"]["active"]
            .as_array()
            .is_some_and(Vec::is_empty),
        "checkpoint seeded an active downstream task"
    );
    Ok(())
}

#[cfg(feature = "test-world-harness")]
fn trade_command(
    command: xlqy3_shared::models::TradeCommand,
    partner_name: &str,
    bag_slot: u8,
    offer_slot: u8,
    gold: u64,
) -> C2sMsg {
    C2sMsg::TradeCommand {
        command,
        target_id: String::new(),
        partner_name: partner_name.to_string(),
        bag_slot,
        offer_slot,
        gold,
    }
}

#[cfg(feature = "test-world-harness")]
async fn establish_named_trade(
    left: &mut ProductionClient,
    right: &mut ProductionClient,
    left_name: &str,
    right_name: &str,
) -> Result<()> {
    left.send(trade_command(
        xlqy3_shared::models::TradeCommand::Request,
        right_name,
        0,
        0,
        0,
    ))
    .await?;
    right
        .receive_until(|message| matches!(message, S2cMsg::TradeInvitation { .. }))
        .await?;
    right
        .send(trade_command(
            xlqy3_shared::models::TradeCommand::Accept,
            left_name,
            0,
            0,
            0,
        ))
        .await?;
    for client in [left, right] {
        client
            .receive_until(|message| matches!(message, S2cMsg::TradeState { active: true, .. }))
            .await?;
    }
    Ok(())
}

#[cfg(feature = "test-world-harness")]
async fn expect_inventory(
    client: &mut ProductionClient,
) -> Result<(xlqy3_shared::models::Inventory, u64)> {
    match client
        .receive_until(|message| matches!(message, S2cMsg::Inventory { .. }))
        .await?
    {
        S2cMsg::Inventory { inv, gold, .. } => Ok((inv, gold)),
        _ => unreachable!(),
    }
}

#[cfg(feature = "test-world-harness")]
async fn expect_inventory_state(
    client: &mut ProductionClient,
) -> Result<(xlqy3_shared::models::Inventory, u64, u64, u64)> {
    match client
        .receive_until(|message| matches!(message, S2cMsg::Inventory { .. }))
        .await?
    {
        S2cMsg::Inventory {
            inv,
            gold,
            store_gold,
            item_gold,
            ..
        } => Ok((inv, gold, store_gold, item_gold)),
        _ => unreachable!(),
    }
}

#[cfg(feature = "test-world-harness")]
fn bag_item_at(
    inventory: &xlqy3_shared::models::Inventory,
    slot: usize,
) -> Option<&xlqy3_shared::models::ItemSlot> {
    inventory.bag.get(slot).and_then(Option::as_ref)
}

#[cfg(feature = "test-world-harness")]
async fn send_inventory_command(
    client: &mut ProductionClient,
    command: C2sMsg,
) -> Result<xlqy3_shared::models::Inventory> {
    client.send(command).await?;
    Ok(expect_inventory(client).await?.0)
}

/// The 柳家大院 candle is a source-scripted combat trigger, not an ordinary
/// consumable or a pre-populated monster.  Prove the production FlatBuffers
/// boundary publishes every part of that one committed command in source
/// order: accepted use, consumed inventory, client dialogue, and dynamic NPC.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_liu_candle_consumes_and_spawns_ghost_over_flatbuffers() -> Result<()> {
    use xlqy3_shared::models::{ActionKind, ActionResultKind, DialogueNodeKind, ItemContainer};

    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/main-story-liu-courtyard-candle.world.json");
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("liu-candle-password"))
            .await?;
    server.pause_clock().await?;
    let mut client = server.login("main-story-immortal-player").await?;

    let initial = expect_inventory(&mut client).await?.0;
    anyhow::ensure!(
        bag_item_at(&initial, 11).is_some_and(|item| item.name == "凤烛" && item.quantity == 1),
        "柳家大院 checkpoint did not publish the initial 凤烛: {initial:?}"
    );
    match client
        .receive_until(|message| matches!(message, S2cMsg::TaskSnapshot { .. }))
        .await?
    {
        S2cMsg::TaskSnapshot { objectives, .. } => anyhow::ensure!(
            objectives.iter().any(|objective| {
                objective.task_id == "柳家大院"
                    && objective.target == "鬼魂"
                    && objective.progress == 0
                    && objective.required == 1
            }),
            "柳家大院 checkpoint did not publish Kill鬼魂 0/1: {objectives:?}"
        ),
        _ => unreachable!(),
    }

    client
        .send(C2sMsg::UseItem {
            container: ItemContainer::Bag,
            slot: 11,
        })
        .await?;
    match client
        .receive_until_with_timeout(std::time::Duration::from_secs(45), |message| {
            matches!(message, S2cMsg::ActionResult { .. })
        })
        .await?
    {
        S2cMsg::ActionResult {
            kind,
            result,
            item_name,
            quantity,
            reason,
            ..
        } => anyhow::ensure!(
            kind == ActionKind::ItemUse
                && result == ActionResultKind::Accepted
                && item_name == "凤烛"
                && quantity == 1
                && reason.is_empty(),
            "凤烛 ItemUse result drifted: {kind:?}/{result:?}/{item_name}/{quantity}/{reason}"
        ),
        _ => unreachable!(),
    }

    let mut consumed_inventory = None;
    let mut original_dialogue = None;
    let mut spawned_ghost = None;
    client
        .receive_until_with_timeout(std::time::Duration::from_secs(15), |message| {
            match message {
                S2cMsg::Inventory { inv, .. } => consumed_inventory = Some(inv.clone()),
                S2cMsg::DialogueNode {
                    kind: DialogueNodeKind::Line,
                    requires_response: true,
                    interaction_id,
                    node_id,
                    text,
                    ..
                } => {
                    original_dialogue =
                        Some((interaction_id.clone(), node_id.clone(), text.clone()))
                }
                S2cMsg::NpcSpawned { npc } if npc.name == "鬼魂" => {
                    spawned_ghost = Some(npc.clone());
                }
                _ => {}
            }
            consumed_inventory.is_some() && original_dialogue.is_some() && spawned_ghost.is_some()
        })
        .await?;
    let inventory = consumed_inventory.expect("collection predicate requires inventory");
    anyhow::ensure!(
        inventory
            .bag
            .iter()
            .flatten()
            .all(|item| item.name != "凤烛"),
        "accepted 凤烛 use did not publish its consumed inventory: {inventory:?}"
    );
    let (interaction_id, first_node_id, dialogue) =
        original_dialogue.expect("collection predicate requires dialogue");
    anyhow::ensure!(
        dialogue == "点燃柳叔交给自己的蜡烛，只觉得突然一阵阴风吹起。不由得打了一个寒颤",
        "凤烛 yielded the wrong original client line: {dialogue}"
    );
    let ghost = spawned_ghost.expect("collection predicate requires ghost");
    anyhow::ensure!(
        ghost.x == 10_840 && ghost.y == 8_383,
        "凤烛 spawned the wrong authoritative NPC: {ghost:?}"
    );

    // The candle's source dialogue is still awaiting its typed response. A
    // second slot-based ItemUse must be rejected, but it must retain the
    // authoritative item identity so a client cannot correlate this response
    // with some unrelated delayed ItemUse result.
    client
        .send(C2sMsg::UseItem {
            container: ItemContainer::Bag,
            slot: 0,
        })
        .await?;
    match client
        .receive_until(|message| matches!(message, S2cMsg::ActionResult { .. }))
        .await?
    {
        S2cMsg::ActionResult {
            kind,
            result,
            item_name,
            reason,
            ..
        } => anyhow::ensure!(
            kind == ActionKind::ItemUse
                && result == ActionResultKind::Rejected
                && item_name == "红升散"
                && reason == "script-running",
            "script-running ItemUse lost correlation: {kind:?}/{result:?}/{item_name}/{reason}"
        ),
        _ => unreachable!(),
    }

    client
        .send(C2sMsg::DialogueResponse {
            interaction_id: interaction_id.clone(),
            node_id: first_node_id,
            kind: xlqy3_shared::models::DialogueResponseKind::Continue,
            choice_id: String::new(),
            input_value: String::new(),
        })
        .await?;
    let second_node_id = match client
        .receive_until(|message| {
            matches!(
                message,
                S2cMsg::DialogueNode {
                    kind: DialogueNodeKind::Line,
                    requires_response: true,
                    text,
                    ..
                } if text == "没走几步就感觉眼前隐隐出现了一只鬼魂！"
            )
        })
        .await?
    {
        S2cMsg::DialogueNode { node_id, .. } => node_id,
        _ => unreachable!(),
    };
    client
        .send(C2sMsg::DialogueResponse {
            interaction_id,
            node_id: second_node_id,
            kind: xlqy3_shared::models::DialogueResponseKind::Continue,
            choice_id: String::new(),
            input_value: String::new(),
        })
        .await?;
    let (fade_interaction_id, fade_id) = match client
        .receive_until(|message| matches!(message, S2cMsg::ScreenFade { .. }))
        .await?
    {
        S2cMsg::ScreenFade {
            interaction_id,
            fade_id,
            from_level,
            target_level,
            step_ms,
            first_step_immediate,
            requires_completion,
            ..
        } => {
            anyhow::ensure!(
                from_level == 32
                    && target_level == 0
                    && step_ms == 40
                    && first_step_immediate
                    && requires_completion,
                "凤烛 source fade timing drifted"
            );
            (interaction_id, fade_id)
        }
        _ => unreachable!(),
    };
    // A controlled browser can finish its local presentation cadence before
    // the server's wall-clock minimum. The capability must be remembered and
    // resumed by the session timer at the exact source boundary.
    client
        .send(C2sMsg::ScreenFadeComplete {
            interaction_id: fade_interaction_id,
            fade_id,
        })
        .await?;
    match client
        .receive_until(|message| {
            matches!(
                message,
                S2cMsg::DialogueNode {
                    kind: DialogueNodeKind::End,
                    requires_response: false,
                    ..
                }
            )
        })
        .await?
    {
        S2cMsg::DialogueNode { .. } => {}
        _ => unreachable!(),
    }

    server.shutdown().await
}

#[cfg(feature = "test-world-harness")]
async fn expect_friend_presence(
    client: &mut ProductionClient,
    name: &str,
    present: bool,
) -> Result<()> {
    let message = client
        .receive_until(|message| {
            matches!(message, S2cMsg::FriendList { friends }
                if friends.iter().any(|friend| friend.name == name) == present)
        })
        .await?;
    let S2cMsg::FriendList { friends } = message else {
        unreachable!()
    };
    anyhow::ensure!(
        friends.iter().any(|friend| friend.name == name) == present,
        "unexpected friend projection for {name}: {friends:?}"
    );
    Ok(())
}

async fn create_character(
    server: &ProductionServer,
    account: &str,
    password: &str,
    character: &str,
) -> Result<()> {
    let mut client = server.connect().await?;
    client
        .send(C2sMsg::Login {
            account: account.into(),
            password: password.into(),
            version: xlqy3_shared::LOGIN_VERSION,
            client_kind: xlqy3_shared::models::ClientKind::Unspecified,
            locale: Default::default(),
        })
        .await?;
    match client.receive().await? {
        S2cMsg::LoginOk { chars } if chars.is_empty() => {}
        other => return Err(anyhow!("unexpected initial login response: {other:?}")),
    }
    client
        .send(C2sMsg::CreateChar {
            name: character.into(),
            gender: 0,
            portrait: 0,
            profession: 0,
        })
        .await?;
    match client.receive().await? {
        S2cMsg::CreateCharResult {
            ok: true,
            character: Some(created),
            ..
        } if created.name == character => {}
        other => return Err(anyhow!("unexpected create response: {other:?}")),
    }
    let _ = client
        .receive_until(|message| matches!(message, S2cMsg::EnterMap { .. }))
        .await
        .map_err(|error| anyhow!("{character}: create did not enter map: {error:#}"))?;
    client.send(C2sMsg::Quit).await?;
    Ok(())
}

async fn login_and_select(
    server: &ProductionServer,
    account: &str,
    password: &str,
    character: &str,
) -> Result<ProductionClient> {
    let mut client = server.connect().await?;
    client
        .send(C2sMsg::Login {
            account: account.into(),
            password: password.into(),
            version: xlqy3_shared::LOGIN_VERSION,
            client_kind: xlqy3_shared::models::ClientKind::Unspecified,
            locale: Default::default(),
        })
        .await?;
    match client.receive().await? {
        S2cMsg::LoginOk { chars } if chars.iter().any(|entry| entry.name == character) => {}
        other => return Err(anyhow!("character missing during login: {other:?}")),
    }
    client
        .send(C2sMsg::SelectChar {
            name: character.into(),
        })
        .await?;
    let _ = client
        .receive_until(|message| matches!(message, S2cMsg::EnterMap { .. }))
        .await
        .map_err(|error| anyhow!("{character}: select did not enter map: {error:#}"))?;
    Ok(client)
}

#[cfg(feature = "test-world-harness")]
async fn login_and_select_with_enter_map(
    server: &ProductionServer,
    account: &str,
    password: &str,
    character: &str,
) -> Result<(ProductionClient, Vec<xlqy3_shared::models::NpcView>)> {
    let mut client = server.connect().await?;
    client
        .send(C2sMsg::Login {
            account: account.into(),
            password: password.into(),
            version: xlqy3_shared::LOGIN_VERSION,
            client_kind: xlqy3_shared::models::ClientKind::Unspecified,
            locale: Default::default(),
        })
        .await?;
    match client.receive().await? {
        S2cMsg::LoginOk { chars } if chars.iter().any(|entry| entry.name == character) => {}
        other => return Err(anyhow!("character missing during login: {other:?}")),
    }
    client
        .send(C2sMsg::SelectChar {
            name: character.into(),
        })
        .await?;
    let enter_map = client
        .receive_until(|message| matches!(message, S2cMsg::EnterMap { .. }))
        .await
        .map_err(|error| anyhow!("{character}: select did not enter map: {error:#}"))?;
    match enter_map {
        S2cMsg::EnterMap { npcs, .. } => Ok((client, npcs)),
        _ => unreachable!(),
    }
}

#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_late_joiner_is_introduced_to_existing_player() -> Result<()> {
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/social-two-nearby.world.json");
    let password = "nearby-introduction-password";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;

    let mut first =
        login_and_select(&server, "browser-social-account-a", password, "社交甲").await?;
    let (_second, second_initial_entities) =
        login_and_select_with_enter_map(&server, "browser-social-account-b", password, "社交乙")
            .await?;
    assert!(
        second_initial_entities.iter().any(|npc| {
            npc.name == "社交甲" && npc.entity_kind == xlqy3_shared::models::EntityKind::Player
        }),
        "late joiner's EnterMap must contain the existing player; got {second_initial_entities:?}",
    );
    match first
        .receive_until(
            |message| matches!(message, S2cMsg::NpcSpawned { npc } if npc.name == "社交乙"),
        )
        .await?
    {
        S2cMsg::NpcSpawned { npc } => {
            assert_eq!(npc.name, "社交乙");
            assert_eq!(npc.entity_kind, xlqy3_shared::models::EntityKind::Player);
        }
        _ => unreachable!(),
    }
    server.shutdown().await
}

/// The browser inventory review proves the original 8x5 page controls and
/// cursor behavior. This adjacent production test proves that the same typed
/// bag/equipment mutations are authoritative and survive a full storage-backed
/// server process restart, including slots outside the visible first page.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_inventory_operations_survive_restart() -> Result<()> {
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/inventory-recovery.world.json");
    let password = "inventory-recovery-password";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    let mut client = server.login("inventory-player").await?;

    let (initial, initial_gold, initial_store_gold, initial_item_gold) =
        expect_inventory_state(&mut client).await?;
    anyhow::ensure!(
        bag_item_at(&initial, 57).is_some_and(|item| item.name == "金鳞刀")
            && bag_item_at(&initial, 119)
                .is_some_and(|item| item.name == "馒头" && item.quantity == 3)
            && initial.store[12]
                .as_ref()
                .is_some_and(|item| item.name == "馒头" && item.quantity == 5)
            && initial.store[63]
                .as_ref()
                .is_some_and(|item| item.name == "金鳞刀")
            && (initial_gold, initial_store_gold, initial_item_gold) == (10_000, 2_500, 75),
        "declarative cross-page inventory was not materialized: {initial:?}"
    );

    let stored_item_moved = send_inventory_command(
        &mut client,
        C2sMsg::MoveItem {
            from_container: xlqy3_shared::models::ItemContainer::Store,
            from_slot: 12,
            to_container: xlqy3_shared::models::ItemContainer::Bag,
            to_slot: 50,
        },
    )
    .await?;
    anyhow::ensure!(
        stored_item_moved.store[12].is_none()
            && bag_item_at(&stored_item_moved, 50)
                .is_some_and(|item| item.name == "馒头" && item.quantity == 5),
        "warehouse item did not move through the typed Store container: {stored_item_moved:?}"
    );

    client
        .send(C2sMsg::TransferStoreGold { amount: 500 })
        .await?;
    let (_, gold, store_gold, _) = expect_inventory_state(&mut client).await?;
    anyhow::ensure!(
        (gold, store_gold) == (9_500, 3_000),
        "warehouse deposit was not authoritative: gold={gold} store_gold={store_gold}"
    );
    client
        .send(C2sMsg::TransferStoreGold { amount: -750 })
        .await?;
    let (_, gold, store_gold, _) = expect_inventory_state(&mut client).await?;
    anyhow::ensure!(
        (gold, store_gold) == (10_250, 2_250),
        "warehouse withdrawal was not authoritative: gold={gold} store_gold={store_gold}"
    );

    let moved = send_inventory_command(
        &mut client,
        C2sMsg::MoveItem {
            from_container: xlqy3_shared::models::ItemContainer::Bag,
            from_slot: 57,
            to_container: xlqy3_shared::models::ItemContainer::Bag,
            to_slot: 120,
        },
    )
    .await?;
    anyhow::ensure!(
        bag_item_at(&moved, 57).is_none()
            && bag_item_at(&moved, 120).is_some_and(|item| item.name == "金鳞刀"),
        "cross-page move was not applied by the production server: {moved:?}"
    );

    let sorted = send_inventory_command(&mut client, C2sMsg::SortBag).await?;
    let weapon_slot = sorted
        .bag
        .iter()
        .position(|item| item.as_ref().is_some_and(|item| item.name == "金鳞刀"))
        .ok_or_else(|| anyhow!("sort lost 金鳞刀: {sorted:?}"))?;
    anyhow::ensure!(
        weapon_slot < 3
            && sorted.bag[..3].iter().all(Option::is_some)
            && sorted.bag[3..].iter().all(Option::is_none),
        "sort did not compact the two bag stacks plus the warehouse transfer: {sorted:?}"
    );

    let equipped = send_inventory_command(
        &mut client,
        C2sMsg::Equip {
            bag_slot: u8::try_from(weapon_slot)?,
        },
    )
    .await?;
    anyhow::ensure!(
        equipped
            .equip
            .iter()
            .flatten()
            .any(|item| item.name == "金鳞刀"),
        "typed equip did not place 金鳞刀 in equipment: {equipped:?}"
    );

    // The storage layer is deliberately a nonblocking mirror rather than the
    // command commit point. Give its bounded latest-snapshot worker a short
    // opportunity to finish before simulating the later process failure.
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let server = server.restart().await?;
    let mut recovered_client = server.login("inventory-player").await?;
    let (recovered, recovered_gold, recovered_store_gold, recovered_item_gold) =
        expect_inventory_state(&mut recovered_client).await?;
    anyhow::ensure!(
        recovered
            .equip
            .iter()
            .flatten()
            .any(|item| item.name == "金鳞刀")
            && recovered
                .bag
                .iter()
                .flatten()
                .any(|item| item.name == "馒头" && item.quantity == 3)
            && recovered
                .bag
                .iter()
                .flatten()
                .any(|item| item.name == "馒头" && item.quantity == 5)
            && recovered.store[12].is_none()
            && recovered.store[63]
                .as_ref()
                .is_some_and(|item| item.name == "金鳞刀")
            && (recovered_gold, recovered_store_gold, recovered_item_gold) == (10_250, 2_250, 75),
        "inventory mutation did not survive process restart: {recovered:?}"
    );
    server.shutdown().await
}

/// The HUD cash-shop button runs the selected client's 藏珍阁 script rather
/// than opening a local placeholder.  The resulting category choice, shop
/// catalogue, purchase success, insufficient-funds rejection, cash-item sale
/// rejection, and cancel path all cross the production FlatBuffers boundary.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_cash_shop_menu_and_transactions_are_typed() -> Result<()> {
    use xlqy3_shared::models::{DialogueNodeKind, DialogueResponseKind, TaskPanelKind};

    const WORLD: &str = include_str!("../../test-world/tests/fixtures/shop-cash-menu.world.json");
    let server = ProductionServer::spawn_with_world(
        WORLD,
        TestWorldCredentials::new("shop-cash-menu-password"),
    )
    .await?;
    let mut client = server.login("shop-player").await?;

    client
        .send(C2sMsg::OpenShop {
            shop_id: String::new(),
            npc_id: String::new(),
            cash_menu: true,
        })
        .await?;
    let (interaction_id, node_id, paper_choice) = match client
        .receive_until(|message| {
            matches!(
                message,
                S2cMsg::DialogueNode {
                    kind: DialogueNodeKind::ChoiceTable,
                    requires_response: true,
                    ..
                }
            )
        })
        .await
        .map_err(|error| anyhow!("wait for 藏珍阁 choice table: {error:#}"))?
    {
        S2cMsg::DialogueNode {
            interaction_id,
            node_id,
            choices,
            allow_cancel,
            ..
        } => {
            anyhow::ensure!(allow_cancel, "藏珍阁 source menu must remain cancellable");
            // Nine source categories minus the delisted 钥匙 page.
            anyhow::ensure!(
                choices.len() == 8 && choices.iter().all(|choice| choice.label != "钥匙"),
                "expected the eight cash categories without 钥匙, got {choices:?}"
            );
            let choice = choices
                .iter()
                .find(|choice| choice.label == "符纸")
                .ok_or_else(|| anyhow!("藏珍阁 menu omitted 符纸: {choices:?}"))?;
            (interaction_id, node_id, choice.id.clone())
        }
        _ => unreachable!(),
    };
    client
        .send(C2sMsg::DialogueResponse {
            interaction_id,
            node_id,
            kind: DialogueResponseKind::Choose,
            choice_id: paper_choice,
            input_value: String::new(),
        })
        .await?;
    let shop_id = match client
        .receive_until(|message| {
            matches!(
                message,
                S2cMsg::TaskPanel {
                    kind: TaskPanelKind::Shop,
                    ..
                }
            )
        })
        .await
        .map_err(|error| anyhow!("wait for selected cash-shop panel: {error:#}"))?
    {
        S2cMsg::TaskPanel { value, npc_id, .. } => {
            anyhow::ensure!(
                npc_id.is_empty(),
                "global cash menu acquired an NPC binding"
            );
            anyhow::ensure!(value == "cash/藏珍阁/符纸", "wrong cash category: {value}");
            value
        }
        _ => unreachable!(),
    };

    client
        .send(C2sMsg::OpenShop {
            shop_id: shop_id.clone(),
            npc_id: String::new(),
            cash_menu: false,
        })
        .await?;
    match client
        .receive_until(|message| matches!(message, S2cMsg::ShopList { .. }))
        .await
        .map_err(|error| anyhow!("wait for typed cash catalogue: {error:#}"))?
    {
        S2cMsg::ShopList {
            shop_id: listed,
            items,
            ..
        } => {
            anyhow::ensure!(listed == shop_id, "shop identity changed: {listed}");
            anyhow::ensure!(
                items.iter().any(|item| {
                    item.item_name == "土地神符"
                        && item.unit_price == 10
                        && item.hud_x == 118
                        && item.hud_y == 40
                }),
                "typed cash catalogue lost item identity/price/source geometry: {items:?}"
            );
        }
        _ => unreachable!(),
    }

    client
        .send(C2sMsg::BuyItem {
            shop_id: shop_id.clone(),
            npc_id: String::new(),
            item_name: "土地神符".into(),
            quantity: 1,
        })
        .await?;
    match client
        .receive_until(|message| matches!(message, S2cMsg::ShopResult { .. }))
        .await
        .map_err(|error| anyhow!("wait for accepted cash purchase: {error:#}"))?
    {
        S2cMsg::ShopResult {
            ok,
            item_name,
            item_gold,
            total_price,
            ..
        } => anyhow::ensure!(
            ok && item_name == "土地神符" && item_gold == 90 && total_price == 10,
            "cash purchase result was not authoritative"
        ),
        _ => unreachable!(),
    }
    let (inventory, _) = expect_inventory(&mut client).await?;
    let bought_slot = inventory
        .bag
        .iter()
        .position(|slot| slot.as_ref().is_some_and(|item| item.name == "土地神符"))
        .ok_or_else(|| anyhow!("accepted cash purchase did not enter the bag"))?;

    client
        .send(C2sMsg::BuyItem {
            shop_id: shop_id.clone(),
            npc_id: String::new(),
            item_name: "五行升华符".into(),
            quantity: 1,
        })
        .await?;
    match client
        .receive_until(|message| matches!(message, S2cMsg::ShopResult { .. }))
        .await
        .map_err(|error| anyhow!("wait for insufficient-funds rejection: {error:#}"))?
    {
        S2cMsg::ShopResult {
            ok,
            reason,
            item_gold,
            ..
        } => anyhow::ensure!(
            !ok && reason == "insufficient-item-gold" && item_gold == 90,
            "insufficient cash purchase did not fail closed: {reason}"
        ),
        _ => unreachable!(),
    }

    client
        .send(C2sMsg::SellItem {
            shop_id: shop_id.clone(),
            npc_id: String::new(),
            bag_slot: u8::try_from(bought_slot)?,
            quantity: 1,
        })
        .await?;
    match client
        .receive_until(|message| matches!(message, S2cMsg::ShopResult { .. }))
        .await
        .map_err(|error| anyhow!("wait for cash-item sale rejection: {error:#}"))?
    {
        S2cMsg::ShopResult { ok, reason, .. } => anyhow::ensure!(
            !ok && reason == "normal-shop-required",
            "cash-shop item sale must fail closed: {reason}"
        ),
        _ => unreachable!(),
    }

    client
        .send(C2sMsg::OpenShop {
            shop_id: String::new(),
            npc_id: String::new(),
            cash_menu: true,
        })
        .await?;
    let (interaction_id, node_id) = match client
        .receive_until(|message| {
            matches!(
                message,
                S2cMsg::DialogueNode {
                    kind: DialogueNodeKind::ChoiceTable,
                    requires_response: true,
                    ..
                }
            )
        })
        .await
        .map_err(|error| anyhow!("wait for second 藏珍阁 choice table: {error:#}"))?
    {
        S2cMsg::DialogueNode {
            interaction_id,
            node_id,
            ..
        } => (interaction_id, node_id),
        _ => unreachable!(),
    };
    client
        .send(C2sMsg::DialogueResponse {
            interaction_id,
            node_id,
            kind: DialogueResponseKind::Cancel,
            choice_id: String::new(),
            input_value: String::new(),
        })
        .await?;
    match client
        .receive_until(|message| {
            matches!(
                message,
                S2cMsg::DialogueNode {
                    kind: DialogueNodeKind::End,
                    ..
                }
            )
        })
        .await
        .map_err(|error| anyhow!("wait for cancelled cash menu to close: {error:#}"))?
    {
        S2cMsg::DialogueNode {
            requires_response, ..
        } => anyhow::ensure!(!requires_response, "cancelled cash menu remained active"),
        _ => unreachable!(),
    }

    server.shutdown().await
}

/// The source Combined lifecycle is server-authoritative: the UI submits one
/// typed batch request, each item consumes a separate three-second logical
/// interval, duplicate requests cannot unlock the active operation, and the
/// final material mutation survives storage-backed process recovery.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_crafting_batch_lifecycle_survives_restart() -> Result<()> {
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/crafting-lifecycle.world.json");
    let password = "crafting-lifecycle-password";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    server.pause_clock().await?;
    let mut client = server.login("crafting-player").await?;

    let initial = expect_inventory(&mut client).await?.0;
    anyhow::ensure!(
        bag_item_at(&initial, 0).is_some_and(|item| item.name == "止血草" && item.quantity == 6),
        "declarative crafting material was not materialized: {initial:?}"
    );
    let staged = send_inventory_command(
        &mut client,
        C2sMsg::MoveItem {
            from_container: xlqy3_shared::models::ItemContainer::Bag,
            from_slot: 0,
            to_container: xlqy3_shared::models::ItemContainer::Craft,
            to_slot: 0,
        },
    )
    .await?;
    anyhow::ensure!(
        staged.craft[0]
            .as_ref()
            .is_some_and(|item| item.name == "止血草" && item.quantity == 6),
        "material did not enter the source Combined container: {staged:?}"
    );

    client
        .send(C2sMsg::Craft {
            action: 4,
            recipe: "玄铁剑".into(),
            quantity: 2,
        })
        .await?;
    let rejected = client
        .receive_until(|message| {
            matches!(message, S2cMsg::CraftResult { reason, .. } if reason == "invalid-craft-quantity")
        })
        .await?;
    anyhow::ensure!(
        matches!(
            rejected,
            S2cMsg::CraftResult {
                phase: xlqy3_shared::models::CraftPhase::Completed,
                remaining: 0,
                ..
            }
        ),
        "single-item operation accepted a forged batch quantity: {rejected:?}"
    );

    client
        .send(C2sMsg::Craft {
            action: 7,
            recipe: "止血散".into(),
            quantity: 3,
        })
        .await?;
    let started = client
        .receive_until(|message| {
            matches!(message, S2cMsg::CraftResult {
                phase: xlqy3_shared::models::CraftPhase::Pending,
                remaining: 3,
                reason,
                ..
            } if reason == "craft-pending")
        })
        .await?;
    anyhow::ensure!(
        matches!(started, S2cMsg::CraftResult { ok: true, .. }),
        "batch did not enter the pending phase: {started:?}"
    );

    // A duplicate request while waiting must retain the authoritative active
    // recipe and pending phase so a client cannot become spuriously unlocked.
    client
        .send(C2sMsg::Craft {
            action: 7,
            recipe: "金创药".into(),
            quantity: 1,
        })
        .await?;
    let busy = client
        .receive_until(|message| {
            matches!(message, S2cMsg::CraftResult { reason, .. } if reason == "craft-busy")
        })
        .await?;
    anyhow::ensure!(
        matches!(busy, S2cMsg::CraftResult {
            phase: xlqy3_shared::models::CraftPhase::Pending,
            action: 7,
            ref recipe,
            remaining: 3,
            ..
        } if recipe == "止血散"),
        "busy response replaced or unlocked the active batch: {busy:?}"
    );

    for expected_remaining in [2_u8, 1, 0] {
        server.advance_clock(3_000).await?;
        let result = client
            .receive_until(|message| {
                matches!(message, S2cMsg::CraftResult {
                    action: 7,
                    recipe,
                    remaining,
                    ..
                } if recipe == "止血散" && *remaining == expected_remaining)
            })
            .await?;
        let expected_phase = if expected_remaining == 0 {
            xlqy3_shared::models::CraftPhase::Completed
        } else {
            xlqy3_shared::models::CraftPhase::Pending
        };
        anyhow::ensure!(
            matches!(result, S2cMsg::CraftResult {
                phase,
                ok: true,
                ref output,
                quantity: 1,
                ..
            } if phase == expected_phase && output == "止血散"),
            "unexpected per-item batch result for remaining={expected_remaining}: {result:?}"
        );
    }

    let final_inventory = expect_inventory(&mut client).await?.0;
    anyhow::ensure!(
        final_inventory.craft.iter().all(Option::is_none),
        "three crafts did not consume all six staged herbs: {final_inventory:?}"
    );
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let server = server.restart().await?;
    server.pause_clock().await?;
    let mut recovered = server.login("crafting-player").await?;
    let recovered_inventory = expect_inventory(&mut recovered).await?.0;
    anyhow::ensure!(
        recovered_inventory.craft.iter().all(Option::is_none)
            && recovered_inventory
                .bag
                .iter()
                .flatten()
                .all(|item| item.name != "止血草"),
        "completed batch material state did not survive restart: {recovered_inventory:?}"
    );
    server.shutdown().await
}

/// One 欧冶子 upgrade over the production boundary.
#[cfg(feature = "test-world-harness")]
struct OuyeziUpgradeCase {
    world: &'static str,
    item: &'static str,
    item_class: i32,
    gem: &'static str,
    gems: u16,
    gem_count: u16,
    target: &'static str,
    quality: i32,
}

/// 欧冶子's one-step 升级装备 end to end over the typed WebSocket boundary
/// (user decision 2026-11-16): stage a 60级神器 in the source Combined
/// container, answer 升级装备 → 我要升级装备, receive the
/// `S2cEquipmentUpgradePreview`, confirm it with `C2sEquipmentUpgrade`, and
/// prove the upgraded item keeps stars and gems, pays exactly the previewed
/// gems/gold/numen and survives restart.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_perfect_upgrade_gem_upgrades_artifact_and_survives_restart() -> Result<()> {
    ouyezi_upgrade_survives_restart(OuyeziUpgradeCase {
        world: "crafting/perfect-upgrade-gem",
        item: "霜冥刃",
        item_class: 4,
        gem: "完美升级宝石",
        gems: 6,
        gem_count: 5,
        target: "古锭刀",
        // 74e0671c5 removed the 所有神器极品满buff policy: the upgrade keeps
        // the seeded quality (2) instead of raising a 神器 to 极品 (4).
        quality: 2,
    })
    .await
}

/// The same production path below the original 60/70/80 tiers: a 40级仙器
/// 雪影剑 → 幽冥剑 spends four 无瑕升级宝石.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_declared_upgrade_tier_upgrades_and_survives_restart() -> Result<()> {
    ouyezi_upgrade_survives_restart(OuyeziUpgradeCase {
        world: "crafting/declared-upgrade-tier",
        item: "雪影剑",
        item_class: 3,
        gem: "无瑕升级宝石",
        gems: 5,
        gem_count: 4,
        target: "幽冥剑",
        quality: 2,
    })
    .await
}

#[cfg(feature = "test-world-harness")]
async fn ouyezi_upgrade_survives_restart(case: OuyeziUpgradeCase) -> Result<()> {
    use xlqy3_shared::equipment_upgrade::{EquipmentUpgradeAction, EquipmentUpgradeReject};
    use xlqy3_shared::models::{DialogueNodeKind, DialogueResponseKind, ItemContainer};

    // Arrange
    const NPC_ID: &str = "entity/npc-spawn/华东/杭州城/436";
    const GOLD: u64 = 500_000_000;
    let world = serde_json::json!({
        "format": "xlqy-test-world",
        "id": case.world,
        "random_seed": 241116,
        "clock": { "kind": "controlled", "unix_ms": 1788048000000_u64 },
        "accounts": [{
            "id": "upgrade-account",
            "password": { "kind": "test-default" },
            "characters": [{
                "id": "upgrade-player",
                "name": "升级甲",
                "archetype": "fresh-character",
                "profession": "taoist",
                "gender": "male",
                "level": 90,
                "numen": 500_000_000,
                "ascension": 3,
                "currencies": { "gold": GOLD },
                "location": { "map": "杭州城", "x": 9579, "y": 10951 },
                "bag": [
                    {
                        "slot": 0, "item": case.item, "item_class": case.item_class,
                        "quality": 2, "enchant": 7, "gem_count": 1
                    },
                    { "slot": 1, "item": case.gem, "quantity": case.gems }
                ]
            }]
        }],
        "guilds": []
    });
    let server = ProductionServer::spawn_with_world(
        &serde_json::to_string(&world)?,
        TestWorldCredentials::new("perfect-upgrade-password"),
    )
    .await?;
    server.pause_clock().await?;
    let mut client = server.login("upgrade-player").await?;
    let initial = expect_inventory(&mut client).await?.0;
    anyhow::ensure!(
        bag_item_at(&initial, 0)
            .is_some_and(|item| item.name == case.item && item.item_class == case.item_class)
            && bag_item_at(&initial, 1)
                .is_some_and(|item| item.name == case.gem && item.quantity == case.gems),
        "declarative equipment and gems were not materialized: {initial:?}"
    );
    let staged = send_inventory_command(
        &mut client,
        C2sMsg::MoveItem {
            from_container: ItemContainer::Bag,
            from_slot: 0,
            to_container: ItemContainer::Craft,
            to_slot: 0,
        },
    )
    .await?;
    anyhow::ensure!(
        staged.craft[0]
            .as_ref()
            .is_some_and(|item| item.name == case.item),
        "equipment did not enter the source Combined container: {staged:?}"
    );
    client
        .send(C2sMsg::EquipmentUpgrade {
            action: EquipmentUpgradeAction::Preview,
            target_template_id: String::new(),
            mode: Default::default(),
        })
        .await?;
    let closed = match client
        .receive_until(|message| matches!(message, S2cMsg::EquipmentUpgradePreview(_)))
        .await?
    {
        S2cMsg::EquipmentUpgradePreview(preview) => preview,
        _ => unreachable!(),
    };
    anyhow::ensure!(
        closed.reject == EquipmentUpgradeReject::NotOpen,
        "the upgrade window must require the 欧冶子 dialogue: {closed:?}"
    );

    // Act
    client
        .send(C2sMsg::TalkToNpc {
            npc_id: NPC_ID.into(),
        })
        .await?;
    let answers = ["升级装备", "我要升级装备"];
    let preview = loop {
        match client.receive().await? {
            S2cMsg::DialogueNode {
                interaction_id,
                node_id,
                kind,
                choices,
                requires_response: true,
                ..
            } => {
                let (kind, choice_id) = match kind {
                    DialogueNodeKind::Choice | DialogueNodeKind::ChoiceTable => {
                        let choice = choices
                            .iter()
                            .find(|choice| answers.contains(&choice.label.as_str()))
                            .with_context(|| format!("no scripted 欧冶子 answer in {choices:?}"))?;
                        (DialogueResponseKind::Choose, choice.id.clone())
                    }
                    DialogueNodeKind::Line => (DialogueResponseKind::Continue, String::new()),
                    other => anyhow::bail!("unexpected 欧冶子 node {other:?}"),
                };
                client
                    .send(C2sMsg::DialogueResponse {
                        interaction_id,
                        node_id,
                        kind,
                        choice_id,
                        input_value: String::new(),
                    })
                    .await?;
            }
            S2cMsg::EquipmentUpgradePreview(preview) => break preview,
            _ => {}
        }
    };
    let target = preview
        .target
        .clone()
        .with_context(|| format!("preview has no target: {preview:?}"))?;
    client
        .send(C2sMsg::EquipmentUpgrade {
            action: EquipmentUpgradeAction::Confirm,
            target_template_id: target.template_id.clone(),
            mode: Default::default(),
        })
        .await?;
    let result = match client
        .receive_until(|message| matches!(message, S2cMsg::EquipmentUpgradeResult(_)))
        .await?
    {
        S2cMsg::EquipmentUpgradeResult(result) => result,
        _ => unreachable!(),
    };
    let (upgraded, gold_after) = expect_inventory(&mut client).await?;
    let next = match client
        .receive_until(|message| matches!(message, S2cMsg::EquipmentUpgradePreview(_)))
        .await?
    {
        S2cMsg::EquipmentUpgradePreview(preview) => preview,
        _ => unreachable!(),
    };
    client
        .send(C2sMsg::EquipmentUpgrade {
            action: EquipmentUpgradeAction::Close,
            target_template_id: String::new(),
            mode: Default::default(),
        })
        .await?;
    let returned = send_inventory_command(
        &mut client,
        C2sMsg::MoveItem {
            from_container: ItemContainer::Craft,
            from_slot: 0,
            to_container: ItemContainer::Bag,
            to_slot: 0,
        },
    )
    .await?;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let server = server.restart().await?;
    server.pause_clock().await?;
    let mut recovered = server.login("upgrade-player").await?;
    let (recovered, recovered_gold) = expect_inventory(&mut recovered).await?;

    // Assert
    anyhow::ensure!(
        preview.reject == EquipmentUpgradeReject::None
            && target.name == case.target
            && preview.gem == case.gem
            && preview.gem_count == case.gem_count
            && preview.gem_available == case.gems
            && preview.gold_available == GOLD,
        "unexpected preview: {preview:?}"
    );
    anyhow::ensure!(
        result.ok
            && result
                .item
                .as_ref()
                .is_some_and(|item| item.name == case.target)
            && result.gold_spent == preview.gold_cost
            && result.numen_spent == preview.numen_cost,
        "unexpected upgrade result: {result:?}"
    );
    anyhow::ensure!(
        gold_after == GOLD - preview.gold_cost,
        "gold must drop by exactly the previewed charge: {gold_after}"
    );
    anyhow::ensure!(
        next.current
            .as_ref()
            .is_some_and(|item| item.name == case.target),
        "the follow-up preview must show the upgraded item: {next:?}"
    );
    let item = upgraded.craft[0].as_ref().expect("upgraded craft item");
    anyhow::ensure!(
        item.name == case.target
            && item.item_class == case.item_class
            && item.quality == case.quality
            && item.enchant == 7
            && item.gem_count == 1
            && item.wear == item.wear_max,
        "the upgrade lost stars/gems/class or did not refill durability: {item:?}"
    );
    let left = case.gems - case.gem_count;
    anyhow::ensure!(
        bag_item_at(&upgraded, 1).is_some_and(|gem| gem.name == case.gem && gem.quantity == left),
        "the tier did not spend exactly its gem count: {upgraded:?}"
    );
    anyhow::ensure!(
        bag_item_at(&returned, 0).is_some_and(|item| item.name == case.target),
        "upgraded item did not return to the bag: {returned:?}"
    );
    anyhow::ensure!(
        recovered_gold == gold_after
            && bag_item_at(&recovered, 0).is_some_and(|item| {
                item.name == case.target
                    && item.item_class == case.item_class
                    && item.quality == case.quality
                    && item.enchant == 7
                    && item.gem_count == 1
            })
            && bag_item_at(&recovered, 1)
                .is_some_and(|gem| gem.name == case.gem && gem.quantity == left),
        "upgraded item did not survive restart: {recovered:?}"
    );
    server.shutdown().await
}

/// Real browser proof for the complete Combined screen lifecycle: source
/// pointer controls, cancel, quantity submit, pending input lock, three
/// authoritative timer phases, server cursor projection and cursor-to-bag.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the Mac Chrome CDP/Pwright browser harness"]
async fn production_life_skill_browser_flatbuffers_e2e() -> Result<()> {
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/crafting-lifecycle.world.json");
    let password = "crafting-browser-password";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    server.pause_clock().await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let public_host = support::browser_env::require("XLQY_E2E_PUBLIC_HOST")?;
    anyhow::ensure!(
        !public_host.trim().is_empty()
            && !public_host.contains("localhost")
            && public_host != "127.0.0.1",
        "XLQY_E2E_PUBLIC_HOST must be a reachable Tailscale MagicDNS host"
    );
    let output_dir = support::browser_env::output_dir(
        "production_life_skill_browser_flatbuffers_e2e",
        "artifacts/life-skill-crafting-pwright/latest",
    );
    let work_dir = support::browser_env::work_dir(
        "production_life_skill_browser_flatbuffers_e2e",
        "artifacts/pwright/life-skill-crafting/work",
    );
    let backend_url = format!("http://{public_host}:{}", server.ws_plain_addr.port());
    let ws_url = format!("ws://{public_host}:{}/ws", server.ws_plain_addr.port());
    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("python")
        .arg(browser_test_dir.join("life-skill-crafting-pwright.py"))
        .arg("--base-url")
        .arg(review_url)
        .arg("--asset-base")
        .arg(support::browser_env::static_asset_base(&backend_url))
        .arg("--backend-url")
        .arg(backend_url)
        .arg("--ws-url")
        .arg(ws_url)
        .arg("--work-dir")
        .arg(work_dir)
        .arg("--out")
        .arg(output_dir)
        .output()
        .await?;
    if !process.status.success() {
        server.shutdown().await?;
        return Err(anyhow!(
            "life-skill browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr),
        ));
    }

    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let server = server.restart().await?;
    server.pause_clock().await?;
    let mut recovered = server.login("crafting-player").await?;
    let inventory = expect_inventory(&mut recovered).await?.0;
    // The browser crafted 止血散 and then destroyed it with 生活技能 销毁
    // (CombDestroy deletes the Combined head item): both mutations persist.
    anyhow::ensure!(
        inventory
            .bag
            .iter()
            .flatten()
            .all(|item| item.name != "止血散" && item.name != "止血草")
            && inventory.craft.iter().all(Option::is_none)
            && inventory.cursor.is_none(),
        "browser crafting and destroy result did not survive process restart: {inventory:?}"
    );
    server.shutdown().await
}

#[cfg(feature = "test-world-harness")]
const RESOURCE_GATHERING_GATE_WORLD: &str =
    include_str!("../../test-world/tests/fixtures/resource-gathering-gates.world.json");

#[cfg(feature = "test-world-harness")]
async fn assert_resource_gathering_gate(
    character_handle: &str,
    target_id: &str,
    expected_result: xlqy3_shared::models::ActionResultKind,
    expected_reason: &str,
) -> Result<()> {
    // Arrange
    let server = ProductionServer::spawn_with_world(
        RESOURCE_GATHERING_GATE_WORLD,
        TestWorldCredentials::new("gather-protocol-password"),
    )
    .await?;
    server.pause_clock().await?;
    let mut client = server.login(character_handle).await?;

    // Act
    client
        .send(C2sMsg::ResourceAction {
            npc_id: target_id.to_string(),
            interaction: xlqy3_shared::models::EntityInteraction::Gather,
        })
        .await?;
    let decision = client
        .receive_until(|message| {
            matches!(message, S2cMsg::ActionResult {
                kind: xlqy3_shared::models::ActionKind::Interact,
                target_id: observed_target,
                ..
            } if observed_target == target_id)
        })
        .await?;

    // Assert
    anyhow::ensure!(
        matches!(decision, S2cMsg::ActionResult {
            result,
            ref reason,
            ref skill_id,
            ..
        } if result == expected_result
            && reason == expected_reason
            && skill_id == "生活/采集"),
        "unexpected gathering gate decision for {character_handle}: {decision:?}"
    );
    if expected_result == xlqy3_shared::models::ActionResultKind::Accepted {
        server.advance_clock(5_000).await?;
        let completion = client
            .receive_until(|message| {
                matches!(message, S2cMsg::ActionResult {
                    kind: xlqy3_shared::models::ActionKind::Interact,
                    result: xlqy3_shared::models::ActionResultKind::Hit
                        | xlqy3_shared::models::ActionResultKind::Miss,
                    target_id: observed_target,
                    ..
                } if observed_target == target_id)
            })
            .await?;
        anyhow::ensure!(
            matches!(
                completion,
                S2cMsg::ActionResult {
                    result: xlqy3_shared::models::ActionResultKind::Hit
                        | xlqy3_shared::models::ActionResultKind::Miss,
                    ..
                }
            ),
            "eligible gathering did not settle after five seconds: {completion:?}"
        );
    }
    server.shutdown().await
}

#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_gathering_accepts_exact_character_and_skill_level_boundary() -> Result<()> {
    assert_resource_gathering_gate(
        "gather-eligible-player",
        "entity/npc-spawn/population/仙霞岭秘道/二级药草/0001",
        xlqy3_shared::models::ActionResultKind::Accepted,
        "preparing",
    )
    .await
}

#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_gathering_accepts_source_lotus_resource() -> Result<()> {
    assert_resource_gathering_gate(
        "gather-lotus-player",
        "entity/npc-spawn/population/杭州城/莲花/0001",
        xlqy3_shared::models::ActionResultKind::Accepted,
        "preparing",
    )
    .await
}

#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_gathering_ignores_the_character_level() -> Result<()> {
    // Owner decision 2026-12-13: only the life-skill rank counts; the source
    // also wanted character level 20 for a rank-2 herb.
    assert_resource_gathering_gate(
        "gather-player-level-low-player",
        "entity/npc-spawn/population/仙霞岭秘道/二级药草/0002",
        xlqy3_shared::models::ActionResultKind::Accepted,
        "preparing",
    )
    .await
}

#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_gathering_rejects_life_skill_one_level_below_boundary() -> Result<()> {
    assert_resource_gathering_gate(
        "gather-skill-level-low-player",
        "entity/npc-spawn/population/仙霞岭秘道/二级药草/0003",
        xlqy3_shared::models::ActionResultKind::Rejected,
        "life-skill-level-too-low",
    )
    .await
}

#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_gathering_rejects_unlearned_life_skill() -> Result<()> {
    assert_resource_gathering_gate(
        "gather-unlearned-player",
        "entity/npc-spawn/population/仙霞岭秘道/二级药草/0004",
        xlqy3_shared::models::ActionResultKind::Rejected,
        "life-skill-not-learned",
    )
    .await
}

/// Declarative player states exercise source gathering gates and the original
/// lotus resource through one real browser pointer click each. The controlled
/// clock keeps every player beside a known spawn, so movement and random world
/// timing cannot accidentally satisfy or invalidate an assertion.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the dedicated Mac Chrome CDP profile"]
async fn production_resource_gathering_level_gates_browser_e2e() -> Result<()> {
    // Arrange
    let password = "gather-browser-password";
    let server = ProductionServer::spawn_with_world(
        RESOURCE_GATHERING_GATE_WORLD,
        TestWorldCredentials::new(password),
    )
    .await?;
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let public_host = support::browser_env::require("XLQY_E2E_PUBLIC_HOST")?;
    anyhow::ensure!(
        !public_host.trim().is_empty()
            && !public_host.contains("localhost")
            && public_host != "127.0.0.1",
        "XLQY_E2E_PUBLIC_HOST must be a reachable Tailscale MagicDNS host"
    );
    let backend_url = format!("http://{public_host}:{}", server.ws_plain_addr.port());
    let ws_url = format!("ws://{public_host}:{}/ws", server.ws_plain_addr.port());
    let output_dir = PathBuf::from(support::browser_env::output_dir(
        "production_resource_gathering_level_gates_browser_e2e",
        "artifacts/resources/gathering-level-gates/latest",
    ));
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;

    // Act
    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("python")
        .arg(browser_test_dir.join("resource-gathering-pwright.py"))
        .arg("--url")
        .arg(review_url)
        .arg("--password")
        .arg(password)
        .arg("--ws-url")
        .arg(ws_url)
        .arg("--server-base")
        .arg(backend_url)
        .arg("--work-dir")
        .arg(output_dir.join("pwright-state"))
        .arg("--out")
        .arg(output_dir.join("report.json"))
        .output()
        .await?;

    // Assert
    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "resource gathering browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr),
        ))
    };
    let shutdown_result = server.shutdown().await;
    browser_result?;
    shutdown_result
}

/// Real map input must interrupt every five-second source resource action.
/// Repeating the same dig/gather/peel action without movement reconciles the
/// authoritative result with the exact backpack quantity delta.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the Mac Chrome CDP/Pwright browser harness"]
async fn production_resource_movement_interrupt_and_reward_browser_e2e() -> Result<()> {
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/resource-showcase.world.json");
    let password = "resource-interruption-password";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    server.pause_clock().await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let public_host = support::browser_env::require("XLQY_E2E_PUBLIC_HOST")?;
    anyhow::ensure!(
        !public_host.trim().is_empty()
            && !public_host.contains("localhost")
            && public_host != "127.0.0.1",
        "XLQY_E2E_PUBLIC_HOST must be a reachable Tailscale MagicDNS host"
    );
    let output_dir = support::browser_env::output_dir(
        "production_resource_movement_interrupt_and_reward_browser_e2e",
        "artifacts/resource-interruption-pwright/latest",
    );
    let work_dir = support::browser_env::work_dir(
        "production_resource_movement_interrupt_and_reward_browser_e2e",
        "artifacts/pwright/resource-interruption/work",
    );
    let backend_url = format!("http://{public_host}:{}", server.ws_plain_addr.port());
    let ws_url = format!("ws://{public_host}:{}/ws", server.ws_plain_addr.port());

    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("python")
        .arg(browser_test_dir.join("resource-interruption-pwright.py"))
        .arg("--base-url")
        .arg(review_url)
        .arg("--backend-url")
        .arg(backend_url)
        .arg("--ws-url")
        .arg(ws_url)
        .arg("--work-dir")
        .arg(work_dir)
        .arg("--out")
        .arg(output_dir)
        .output()
        .await?;

    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "resource interruption browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr),
        ))
    };
    let shutdown_result = server.shutdown().await;
    browser_result?;
    shutdown_result
}

/// One real click on a corpse 256 units away walks into the source
/// `GetDistance <= 100` shell and starts 剥取 instead of reporting 距离太远.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the Mac Chrome CDP/Pwright browser harness"]
async fn production_peel_walks_to_a_distant_corpse_browser_e2e() -> Result<()> {
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/resource-showcase.world.json");
    let server = ProductionServer::spawn_with_world(
        WORLD,
        TestWorldCredentials::new("resource-interruption-password"),
    )
    .await?;
    server.pause_clock().await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let public_host = support::browser_env::require("XLQY_E2E_PUBLIC_HOST")?;
    anyhow::ensure!(
        !public_host.trim().is_empty()
            && !public_host.contains("localhost")
            && public_host != "127.0.0.1",
        "XLQY_E2E_PUBLIC_HOST must be a reachable Tailscale MagicDNS host"
    );
    let output_dir = support::browser_env::output_dir(
        "production_peel_walks_to_a_distant_corpse_browser_e2e",
        "artifacts/peel-walk-pwright/latest",
    );
    let work_dir = support::browser_env::work_dir(
        "production_peel_walks_to_a_distant_corpse_browser_e2e",
        "artifacts/pwright/peel-walk/work",
    );
    let backend_url = format!("http://{public_host}:{}", server.ws_plain_addr.port());
    let ws_url = format!("ws://{public_host}:{}/ws", server.ws_plain_addr.port());

    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("python")
        .arg(browser_test_dir.join("peel-walk-pwright.py"))
        .arg("--base-url")
        .arg(review_url)
        .arg("--backend-url")
        .arg(backend_url)
        .arg("--ws-url")
        .arg(ws_url)
        .arg("--work-dir")
        .arg(work_dir)
        .arg("--out")
        .arg(output_dir)
        .output()
        .await?;

    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "peel walk browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr),
        ))
    };
    let shutdown_result = server.shutdown().await;
    browser_result?;
    shutdown_result
}

/// A click anywhere on a corpse's drawn 死亡 frame picks it for 剥取 (the
/// source `KmObj::PtInObj` frame box), and a click beside it is a ground
/// click: a hare, a bee, a poison bee and a killer bee, then a real bee peel.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the Mac Chrome CDP/Pwright browser harness"]
async fn production_corpse_click_box_matches_the_drawn_corpse_browser_e2e() -> Result<()> {
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/resource-showcase.world.json");
    let server = ProductionServer::spawn_with_world(
        WORLD,
        TestWorldCredentials::new("resource-interruption-password"),
    )
    .await?;
    server.pause_clock().await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let public_host = support::browser_env::require("XLQY_E2E_PUBLIC_HOST")?;
    anyhow::ensure!(
        !public_host.trim().is_empty()
            && !public_host.contains("localhost")
            && public_host != "127.0.0.1",
        "XLQY_E2E_PUBLIC_HOST must be a reachable Tailscale MagicDNS host"
    );
    let output_dir = support::browser_env::output_dir(
        "production_corpse_click_box_matches_the_drawn_corpse_browser_e2e",
        "artifacts/corpse-pick-pwright/latest",
    );
    let work_dir = support::browser_env::work_dir(
        "production_corpse_click_box_matches_the_drawn_corpse_browser_e2e",
        "artifacts/pwright/corpse-pick/work",
    );
    let backend_url = format!("http://{public_host}:{}", server.ws_plain_addr.port());
    let ws_url = format!("ws://{public_host}:{}/ws", server.ws_plain_addr.port());

    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("python")
        .arg(browser_test_dir.join("corpse-pick-pwright.py"))
        .arg("--base-url")
        .arg(review_url)
        .arg("--backend-url")
        .arg(backend_url)
        .arg("--ws-url")
        .arg(ws_url)
        .arg("--work-dir")
        .arg(work_dir)
        .arg("--out")
        .arg(output_dir)
        .output()
        .await?;

    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "corpse click box browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr),
        ))
    };
    let shutdown_result = server.shutdown().await;
    browser_result?;
    shutdown_result
}

/// Every selected Windows resource row must render its original sprite, accept
/// one real source interaction, run the five-second action and reconcile any
/// successful reward with the following authoritative inventory projection.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the Mac Chrome CDP/Pwright browser harness"]
async fn production_complete_resource_catalogue_pwright_e2e() -> Result<()> {
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/resource-showcase.world.json");
    let password = "resource-catalogue-password";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    server.pause_clock().await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let public_host = support::browser_env::require("XLQY_E2E_PUBLIC_HOST")?;
    anyhow::ensure!(
        !public_host.trim().is_empty()
            && !public_host.contains("localhost")
            && public_host != "127.0.0.1",
        "XLQY_E2E_PUBLIC_HOST must be a reachable Tailscale MagicDNS host"
    );
    let output_dir = support::browser_env::output_dir(
        "production_complete_resource_catalogue_pwright_e2e",
        "artifacts/resource-catalogue-pwright/latest",
    );
    let work_dir = support::browser_env::work_dir(
        "production_complete_resource_catalogue_pwright_e2e",
        "artifacts/pwright/resource-catalogue/work",
    );
    let backend_url = format!("http://{public_host}:{}", server.ws_plain_addr.port());
    let ws_url = format!("ws://{public_host}:{}/ws", server.ws_plain_addr.port());

    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("python")
        .arg(browser_test_dir.join("resource-catalogue-pwright.py"))
        .arg("--base-url")
        .arg(review_url)
        .arg("--backend-url")
        .arg(backend_url)
        .arg("--ws-url")
        .arg(ws_url)
        .arg("--work-dir")
        .arg(work_dir)
        .arg("--out")
        .arg(output_dir)
        .output()
        .await?;

    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "complete resource catalogue Pwright E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr),
        ))
    };
    let shutdown_result = server.shutdown().await;
    browser_result?;
    shutdown_result
}

/// Six profession/sex player atlases execute all three source resource
/// actions while facing every source direction. Pwright proves both the
/// authoritative direction and the requested player frame URL for all 144
/// combinations.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the Mac Chrome CDP/Pwright browser harness"]
async fn production_resource_actor_direction_pwright_e2e() -> Result<()> {
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/resource-showcase.world.json");
    let password = "resource-actor-dir-password";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    server.pause_clock().await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let public_host = support::browser_env::require("XLQY_E2E_PUBLIC_HOST")?;
    anyhow::ensure!(
        !public_host.trim().is_empty()
            && !public_host.contains("localhost")
            && public_host != "127.0.0.1",
        "XLQY_E2E_PUBLIC_HOST must be a reachable Tailscale MagicDNS host"
    );
    let output_dir = support::browser_env::output_dir(
        "production_resource_actor_direction_pwright_e2e",
        "artifacts/resource-actor-direction-pwright/latest",
    );
    let work_dir = support::browser_env::work_dir(
        "production_resource_actor_direction_pwright_e2e",
        "artifacts/pwright/resource-actor-direction/work",
    );
    let backend_url = format!("http://{public_host}:{}", server.ws_plain_addr.port());
    let ws_url = format!("ws://{public_host}:{}/ws", server.ws_plain_addr.port());

    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("python")
        .arg(browser_test_dir.join("resource-actor-direction-pwright.py"))
        .arg("--base-url")
        .arg(review_url)
        .arg("--backend-url")
        .arg(backend_url)
        .arg("--ws-url")
        .arg(ws_url)
        .arg("--work-dir")
        .arg(work_dir)
        .arg("--out")
        .arg(output_dir)
        .output()
        .await?;

    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "resource actor/direction Pwright E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr),
        ))
    };
    let shutdown_result = server.shutdown().await;
    browser_result?;
    shutdown_result
}

/// One deterministic browser world presents all 18 mining nodes, 23 gathering
/// nodes, and 45 peelable corpses. Every row is driven through a real canvas
/// pointer click and its original five-second completion before GIF assembly.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the dedicated Mac Chrome CDP profile and ffmpeg"]
async fn production_complete_resource_showcase_browser_gifs() -> Result<()> {
    // Arrange
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/resource-showcase.world.json");
    let password = "resource-showcase-password";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    server.pause_clock().await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;

    // Act
    let process = Command::new(std::env::var("XLQY_PNPM").unwrap_or_else(|_| "pnpm".into()))
        .current_dir(&browser_test_dir)
        .arg("exec")
        .arg("node")
        .arg(browser_test_dir.join("resource-showcase-browser-e2e.mjs"))
        .env(
            "XLQY_REVIEW_URL",
            support::browser_env::require("XLQY_REVIEW_URL")?,
        )
        .env(
            "XLQY_SCENARIO_WS_URL",
            format!("ws://{}/ws", server.ws_plain_addr),
        )
        .env(
            "XLQY_SCENARIO_SERVER_HTTP_BASE",
            format!("http://{}", server.ws_plain_addr),
        )
        .env("XLQY_PASSWORD", password)
        .env(
            "XLQY_SHOWCASE_MODE",
            std::env::var("XLQY_SHOWCASE_MODE").unwrap_or_default(),
        )
        .env(
            "XLQY_BROWSER_OUTPUT",
            support::browser_env::output_dir(
                "production_complete_resource_showcase_browser_gifs",
                "artifacts/resources/complete-showcase/latest",
            ),
        )
        .output()
        .await?;

    // Assert
    if !process.status.success() {
        server.shutdown().await?;
        return Err(anyhow!(
            "complete resource showcase browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr),
        ));
    }
    server.shutdown().await
}

/// Six original profession/sex actor sheets each execute the same mining,
/// gathering, and peeling resource actions while the source five-second read
/// bar advances. Retained native PNGs are assembled into one GIF per action.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the dedicated Mac Chrome CDP profile and ffmpeg"]
async fn production_resource_action_six_actor_browser_gifs() -> Result<()> {
    // Arrange
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/resource-showcase.world.json");
    let password = "resource-variant-password";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    server.pause_clock().await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;

    // Act
    let process = Command::new(std::env::var("XLQY_PNPM").unwrap_or_else(|_| "pnpm".into()))
        .current_dir(&browser_test_dir)
        .arg("exec")
        .arg("node")
        .arg(browser_test_dir.join("resource-action-variants-browser-e2e.mjs"))
        .env(
            "XLQY_REVIEW_URL",
            support::browser_env::require("XLQY_REVIEW_URL")?,
        )
        .env(
            "XLQY_SCENARIO_WS_URL",
            format!("ws://{}/ws", server.ws_plain_addr),
        )
        .env(
            "XLQY_SCENARIO_SERVER_HTTP_BASE",
            format!("http://{}", server.ws_plain_addr),
        )
        .env("XLQY_PASSWORD", password)
        .env(
            "XLQY_BROWSER_OUTPUT",
            support::browser_env::output_dir(
                "production_resource_action_six_actor_browser_gifs",
                "artifacts/resources/complete-showcase/actor-variants",
            ),
        )
        .output()
        .await?;

    // Assert
    if !process.status.success() {
        server.shutdown().await?;
        return Err(anyhow!(
            "resource actor variant browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr),
        ));
    }
    server.shutdown().await
}

/// Every original profession/sex actor sheet executes mining, gathering, and
/// peeling while facing all eight source directions. The browser uses real
/// canvas clicks and retains one native 800x600 PNG for each of 144 cases.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the dedicated Mac Chrome CDP profile and ffmpeg"]
async fn production_resource_action_six_actor_eight_direction_browser_gifs() -> Result<()> {
    // Arrange
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/resource-showcase.world.json");
    let password = "resource-direction-password";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    server.pause_clock().await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;

    // Act
    let process = Command::new(std::env::var("XLQY_PNPM").unwrap_or_else(|_| "pnpm".into()))
        .current_dir(&browser_test_dir)
        .arg("exec")
        .arg("node")
        .arg(browser_test_dir.join("resource-action-directions-browser-e2e.mjs"))
        .env(
            "XLQY_REVIEW_URL",
            support::browser_env::require("XLQY_REVIEW_URL")?,
        )
        .env(
            "XLQY_SCENARIO_WS_URL",
            format!("ws://{}/ws", server.ws_plain_addr),
        )
        .env(
            "XLQY_SCENARIO_SERVER_HTTP_BASE",
            format!("http://{}", server.ws_plain_addr),
        )
        .env("XLQY_PASSWORD", password)
        .env(
            "XLQY_BROWSER_OUTPUT",
            support::browser_env::output_dir(
                "production_resource_action_six_actor_eight_direction_browser_gifs",
                "artifacts/resources/complete-showcase/directions",
            ),
        )
        .output()
        .await?;

    // Assert
    if !process.status.success() {
        server.shutdown().await?;
        return Err(anyhow!(
            "resource eight-direction browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr),
        ));
    }
    server.shutdown().await
}

/// The original server mutates both online ordinary-friend lists.  This test
/// proves that live owners adopt the same atomic result and that both the
/// accepted relationship and its later bilateral deletion survive restart.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_friend_relationship_is_bilateral_and_survives_restart() -> Result<()> {
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/social-two-nearby.world.json");
    let password = "friend-recovery-password";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    let mut alpha =
        login_and_select(&server, "browser-social-account-a", password, "社交甲").await?;
    let mut beta =
        login_and_select(&server, "browser-social-account-b", password, "社交乙").await?;

    alpha
        .send(C2sMsg::FriendAdd {
            name: "社交乙".into(),
        })
        .await?;
    beta.receive_until(|message| {
        matches!(message, S2cMsg::FriendInvitation { requester, active: true }
            if requester == "社交甲")
    })
    .await?;
    beta.send(C2sMsg::FriendDecision {
        requester: "社交甲".into(),
        accept: true,
    })
    .await?;
    expect_friend_presence(&mut alpha, "社交乙", true).await?;
    expect_friend_presence(&mut beta, "社交甲", true).await?;

    let server = server.restart().await?;
    let mut alpha =
        login_and_select(&server, "browser-social-account-a", password, "社交甲").await?;
    let mut beta =
        login_and_select(&server, "browser-social-account-b", password, "社交乙").await?;
    expect_friend_presence(&mut alpha, "社交乙", true).await?;
    expect_friend_presence(&mut beta, "社交甲", true).await?;

    alpha
        .send(C2sMsg::FriendRemove {
            name: "社交乙".into(),
        })
        .await?;
    expect_friend_presence(&mut alpha, "社交乙", false).await?;
    expect_friend_presence(&mut beta, "社交甲", false).await?;

    let server = server.restart().await?;
    let mut alpha =
        login_and_select(&server, "browser-social-account-a", password, "社交甲").await?;
    let mut beta =
        login_and_select(&server, "browser-social-account-b", password, "社交乙").await?;
    expect_friend_presence(&mut alpha, "社交乙", false).await?;
    expect_friend_presence(&mut beta, "社交甲", false).await?;
    server.shutdown().await
}

#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_blocked_player_cannot_prompt_friend_team_or_trade() -> Result<()> {
    use xlqy3_shared::models::{FriendRelationKind, TradeCommand};

    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/social-two-nearby.world.json");
    let password = "blocked-social-prompt-password";

    // Arrange
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    let mut alpha =
        login_and_select(&server, "browser-social-account-a", password, "社交甲").await?;
    let mut beta =
        login_and_select(&server, "browser-social-account-b", password, "社交乙").await?;
    alpha
        .send(C2sMsg::FriendRelationSet {
            name: "社交乙".into(),
            kind: FriendRelationKind::Blocked,
            present: true,
        })
        .await?;
    alpha
        .receive_until(|message| {
            matches!(message, S2cMsg::FriendRelations { blocked, .. }
                if blocked.iter().any(|name| name == "社交乙"))
        })
        .await?;

    // Act + Assert: each source request is accepted silently for the sender,
    // but the blocking target must receive no actionable prompt.
    beta.send(C2sMsg::FriendAdd {
        name: "社交甲".into(),
    })
    .await?;
    assert_no_social_prompt(&mut alpha, "friend invitation", |message| {
        matches!(message, S2cMsg::FriendInvitation { requester, active: true }
            if requester == "社交乙")
    })
    .await?;

    beta.send(C2sMsg::TeamControl {
        kind: xlqy3_shared::models::TeamControlKind::Create,
        target: String::new(),
        mode: 0,
    })
    .await?;
    beta.send(C2sMsg::TeamInvite {
        target: "社交甲".into(),
    })
    .await?;
    assert_no_social_prompt(&mut alpha, "team invitation", |message| {
        matches!(message, S2cMsg::TeamInvitation { leader, active: true }
            if leader == "社交乙")
    })
    .await?;

    beta.send(trade_command(TradeCommand::Request, "社交甲", 0, 0, 0))
        .await?;
    assert_no_social_prompt(&mut alpha, "trade invitation", |message| {
        matches!(message, S2cMsg::TradeInvitation { requester_name, .. }
            if requester_name == "社交乙")
    })
    .await?;

    server.shutdown().await
}

#[cfg(feature = "test-world-harness")]
async fn assert_no_social_prompt(
    client: &mut ProductionClient,
    description: &str,
    predicate: impl FnMut(&S2cMsg) -> bool,
) -> Result<()> {
    match client
        .receive_until_with_timeout(std::time::Duration::from_millis(500), predicate)
        .await
    {
        Ok(message) => Err(anyhow!(
            "blocked player produced {description}: {message:?}"
        )),
        Err(error) if error.to_string().contains("timed out waiting for matching") => Ok(()),
        Err(error) => Err(error).context(format!("checking absence of {description}")),
    }
}

#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_direct_trade_is_atomic_and_survives_storage_recovery() -> Result<()> {
    use xlqy3_shared::models::TradeCommand;

    const WORLD: &str = include_str!("../../test-world/tests/fixtures/trade-two-party.world.json");
    let password = "trade-e2e-password";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    let mut left = login_and_select(&server, "trade-account-a", password, "交易甲").await?;
    let mut right = login_and_select(&server, "trade-account-b", password, "交易乙").await?;
    let (left_initial, left_gold) = expect_inventory(&mut left).await?;
    let (right_initial, right_gold) = expect_inventory(&mut right).await?;
    assert_eq!(left_gold, 10_000);
    assert_eq!(right_gold, 10_000);
    assert_eq!(
        left_initial.bag[0].as_ref().map(|item| item.name.as_str()),
        Some("止血散")
    );
    assert_eq!(
        right_initial.bag[1].as_ref().map(|item| item.name.as_str()),
        Some("馒头")
    );

    // Invitation rejection is terminal for both participants and leaves no
    // active session behind, so the same pair can immediately try again.
    left.send(trade_command(TradeCommand::Request, "交易乙", 0, 0, 0))
        .await?;
    right
        .receive_until(|message| {
            matches!(message, S2cMsg::TradeInvitation { requester_name, .. } if requester_name == "交易甲")
        })
        .await?;
    right
        .send(trade_command(TradeCommand::Decline, "交易甲", 0, 0, 0))
        .await?;
    // c080da004 (SHOP-04/05): the requester is told "declined"
    // (「%s拒绝与你交易」) while the decliner's own window closes with the
    // silent "invitation-declined" echo.
    for (client, expected) in [(&mut left, "declined"), (&mut right, "invitation-declined")] {
        client
            .receive_until(|message| {
                matches!(message, S2cMsg::TradeState { active: false, completed: false, reason, .. } if reason == expected)
            })
            .await?;
    }

    left.send(trade_command(TradeCommand::Request, "交易乙", 0, 0, 0))
        .await?;
    right
        .receive_until(|message| matches!(message, S2cMsg::TradeInvitation { .. }))
        .await?;
    right
        .send(trade_command(TradeCommand::Accept, "交易甲", 0, 0, 0))
        .await?;
    for client in [&mut left, &mut right] {
        client
            .receive_until(|message| matches!(message, S2cMsg::TradeState { active: true, .. }))
            .await?;
    }

    // Slot identity is sparse and authoritative: bag slot 0 is offered in
    // trade slot 5. A partner-side mutation invalidates the other lock.
    left.send(trade_command(TradeCommand::AddItem, "", 0, 5, 0))
        .await?;
    left.receive_until(|message| {
        matches!(message, S2cMsg::TradeState { self_items, .. } if self_items.iter().any(|offer| offer.slot == 5 && offer.item.name == "止血散"))
    })
    .await?;
    right
        .receive_until(|message| {
            matches!(message, S2cMsg::TradeState { partner_items, .. } if partner_items.iter().any(|offer| offer.slot == 5 && offer.item.name == "止血散"))
        })
        .await?;
    right
        .send(trade_command(TradeCommand::AddItem, "", 1, 9, 0))
        .await?;
    right
        .receive_until(|message| {
            matches!(message, S2cMsg::TradeState { self_items, .. } if self_items.iter().any(|offer| offer.slot == 9 && offer.item.name == "馒头"))
        })
        .await?;
    left.receive_until(|message| {
        matches!(message, S2cMsg::TradeState { partner_items, .. } if partner_items.iter().any(|offer| offer.slot == 9 && offer.item.name == "馒头"))
    })
    .await?;
    left.send(trade_command(TradeCommand::Lock, "", 0, 0, 0))
        .await?;
    right
        .receive_until(|message| {
            matches!(
                message,
                S2cMsg::TradeState {
                    partner_locked: true,
                    ..
                }
            )
        })
        .await?;
    right
        .send(trade_command(TradeCommand::SetGold, "", 0, 0, 125))
        .await?;
    right
        .receive_until(|message| {
            matches!(
                message,
                S2cMsg::TradeState {
                    self_gold: 125,
                    partner_locked: false,
                    ..
                }
            )
        })
        .await?;
    left.receive_until(|message| {
        matches!(
            message,
            S2cMsg::TradeState {
                partner_gold: 125,
                self_locked: false,
                ..
            }
        )
    })
    .await?;

    // Cancellation returns both offers without touching durable inventory.
    left.send(trade_command(TradeCommand::Cancel, "交易乙", 0, 0, 0))
        .await?;
    for client in [&mut left, &mut right] {
        client
            .receive_until(|message| {
                matches!(message, S2cMsg::TradeState { active: false, completed: false, reason, .. } if reason == "cancelled")
            })
            .await?;
    }
    // Neither player sends another command: the canceller (direct reply) and
    // the partner (queued terminal state) both get their staged offer back in
    // an unsolicited inventory update, so an idle client never shows a bag
    // without it.
    let mut right_mantou_slot = 1;
    for (client, item) in [(&mut left, "止血散"), (&mut right, "馒头")] {
        let (inventory, gold) = expect_inventory(client).await?;
        let slot = inventory
            .bag
            .iter()
            .position(|slot| slot.as_ref().is_some_and(|slot| slot.name == item));
        assert!(slot.is_some(), "{item} returns to the bag after cancel: {inventory:?}");
        assert!(inventory.trade.iter().all(Option::is_none));
        assert_eq!(gold, 10_000);
        if item == "馒头" {
            right_mantou_slot = slot.expect("checked above") as u8;
        }
    }

    // Complete a fresh bidirectional exchange, with both item and currency
    // transfers, through the real production FlatBuffers boundary.
    left.send(trade_command(TradeCommand::Request, "交易乙", 0, 0, 0))
        .await?;
    right
        .receive_until(|message| matches!(message, S2cMsg::TradeInvitation { .. }))
        .await?;
    right
        .send(trade_command(TradeCommand::Accept, "交易甲", 0, 0, 0))
        .await?;
    for client in [&mut left, &mut right] {
        client
            .receive_until(|message| matches!(message, S2cMsg::TradeState { active: true, .. }))
            .await?;
    }
    left.send(trade_command(TradeCommand::AddItem, "", 0, 5, 0))
        .await?;
    left.receive_until(|message| {
        matches!(message, S2cMsg::TradeState { self_items, .. } if self_items.iter().any(|offer| offer.slot == 5))
    })
    .await?;
    right
        .receive_until(|message| {
            matches!(message, S2cMsg::TradeState { partner_items, .. } if partner_items.iter().any(|offer| offer.slot == 5))
        })
        .await?;
    right
        .send(trade_command(TradeCommand::AddItem, "", right_mantou_slot, 9, 0))
        .await?;
    right
        .receive_until(|message| {
            matches!(message, S2cMsg::TradeState { self_items, .. } if self_items.iter().any(|offer| offer.slot == 9))
        })
        .await?;
    left.receive_until(|message| {
        matches!(message, S2cMsg::TradeState { partner_items, .. } if partner_items.iter().any(|offer| offer.slot == 9))
    })
    .await?;
    left.send(trade_command(TradeCommand::SetGold, "", 0, 0, 400))
        .await?;
    left.receive_until(|message| matches!(message, S2cMsg::TradeState { self_gold: 400, .. }))
        .await?;
    right
        .receive_until(|message| {
            matches!(
                message,
                S2cMsg::TradeState {
                    partner_gold: 400,
                    ..
                }
            )
        })
        .await?;
    right
        .send(trade_command(TradeCommand::SetGold, "", 0, 0, 125))
        .await?;
    right
        .receive_until(|message| matches!(message, S2cMsg::TradeState { self_gold: 125, .. }))
        .await?;
    left.receive_until(|message| {
        matches!(
            message,
            S2cMsg::TradeState {
                partner_gold: 125,
                ..
            }
        )
    })
    .await?;
    left.send(trade_command(TradeCommand::Lock, "", 0, 0, 0))
        .await?;
    left.receive_until(|message| {
        matches!(
            message,
            S2cMsg::TradeState {
                self_locked: true,
                partner_locked: false,
                ..
            }
        )
    })
    .await?;
    right
        .receive_until(|message| {
            matches!(
                message,
                S2cMsg::TradeState {
                    self_locked: false,
                    partner_locked: true,
                    ..
                }
            )
        })
        .await?;
    right
        .send(trade_command(TradeCommand::Lock, "", 0, 0, 0))
        .await?;
    left.receive_until(|message| {
        matches!(
            message,
            S2cMsg::TradeState {
                self_locked: true,
                partner_locked: true,
                ..
            }
        )
    })
    .await?;
    right
        .receive_until(|message| {
            matches!(
                message,
                S2cMsg::TradeState {
                    self_locked: true,
                    partner_locked: true,
                    ..
                }
            )
        })
        .await?;
    left.send(trade_command(TradeCommand::Confirm, "", 0, 0, 0))
        .await?;
    right
        .send(trade_command(TradeCommand::Confirm, "", 0, 0, 0))
        .await?;
    for client in [&mut left, &mut right] {
        client
            .receive_until(|message| {
                matches!(message, S2cMsg::TradeState { active: false, completed: true, reason, .. } if reason == "completed")
            })
            .await?;
    }
    let (left_after, left_after_gold) = expect_inventory(&mut left).await?;
    let (right_after, right_after_gold) = expect_inventory(&mut right).await?;
    assert_eq!(left_after_gold, 9_725);
    assert_eq!(right_after_gold, 10_275);
    assert!(left_after
        .bag
        .iter()
        .flatten()
        .any(|item| item.name == "馒头"));
    assert!(right_after
        .bag
        .iter()
        .flatten()
        .any(|item| item.name == "止血散"));
    assert!(!left_after
        .bag
        .iter()
        .flatten()
        .any(|item| item.name == "止血散"));
    assert!(!right_after
        .bag
        .iter()
        .flatten()
        .any(|item| item.name == "馒头"));

    drop(left);
    drop(right);
    let server = server.restart().await?;
    let mut left = login_and_select(&server, "trade-account-a", password, "交易甲").await?;
    let mut right = login_and_select(&server, "trade-account-b", password, "交易乙").await?;
    let (left_recovered, left_recovered_gold) = expect_inventory(&mut left).await?;
    let (right_recovered, right_recovered_gold) = expect_inventory(&mut right).await?;
    assert_eq!(left_recovered_gold, 9_725);
    assert_eq!(right_recovered_gold, 10_275);
    assert!(left_recovered
        .bag
        .iter()
        .flatten()
        .any(|item| item.name == "馒头"));
    assert!(right_recovered
        .bag
        .iter()
        .flatten()
        .any(|item| item.name == "止血散"));
    server.shutdown().await
}

#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_direct_trade_negative_boundaries_and_disconnect_cleanup() -> Result<()> {
    use xlqy3_shared::models::TradeCommand;

    const WORLD: &str = include_str!("../../test-world/tests/fixtures/trade-negative.world.json");
    let password = "trade-negative-password";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    let mut left =
        login_and_select(&server, "trade-negative-account-a", password, "负测甲").await?;
    let mut right =
        login_and_select(&server, "trade-negative-account-b", password, "负测乙").await?;
    let (left_initial, left_gold) = expect_inventory(&mut left)
        .await
        .context("negative trade: read sender initial inventory")?;
    let (right_initial, right_gold) = expect_inventory(&mut right)
        .await
        .context("negative trade: read full receiver initial inventory")?;
    assert_eq!((left_gold, right_gold), (10, 100));
    assert_eq!(left_initial.bag.iter().flatten().count(), 1);
    assert_eq!(right_initial.bag.iter().flatten().count(), 200);
    assert!(left_initial
        .bag
        .iter()
        .flatten()
        .any(|item| item.name == "金鳞刀"));

    establish_named_trade(&mut left, &mut right, "负测甲", "负测乙").await?;
    // The server still fails closed on a raw over-carried amount, but since
    // c080da004 (SHOP-04/05) a refused trade command is the viewer's own
    // system line and is no longer echoed to the partner.
    left.send(trade_command(TradeCommand::SetGold, "", 0, 0, 11))
        .await?;
    left.receive_until(|message| {
        matches!(message, S2cMsg::TradeState {
            active: true,
            reason,
            self_gold: 0,
            partner_gold: 0,
            ..
        } if reason == "insufficient-trade-gold")
    })
    .await
    .context("negative trade: insufficient-gold rejection did not reach the sender")?;
    // c080da004 (SHOP-15, Trade.cpp OnInputGoldOk): the client turns an
    // over-carried amount into all of the carried gold, so the next command
    // carries 10. The partner sees that offer and never saw the refusal.
    left.send(trade_command(TradeCommand::SetGold, "", 0, 0, 10))
        .await?;
    left.receive_until(|message| {
        matches!(
            message,
            S2cMsg::TradeState {
                active: true,
                self_gold: 10,
                ..
            }
        )
    })
    .await
    .context("negative trade: all carried gold was not accepted")?;
    let mut partner_saw_refusal = false;
    right
        .receive_until(|message| {
            if matches!(message, S2cMsg::TradeState { reason, .. } if reason == "insufficient-trade-gold")
            {
                partner_saw_refusal = true;
            }
            matches!(
                message,
                S2cMsg::TradeState {
                    active: true,
                    partner_gold: 10,
                    ..
                }
            )
        })
        .await
        .context("negative trade: partner did not see the all-carried-gold offer")?;
    assert!(
        !partner_saw_refusal,
        "a refused trade command must not be echoed to the partner"
    );

    left.send(trade_command(TradeCommand::AddItem, "", 0, 0, 0))
        .await?;
    left.receive_until(|message| {
        matches!(message, S2cMsg::TradeState { self_items, .. }
            if self_items.iter().any(|offer| offer.item.name == "金鳞刀"))
    })
    .await?;
    right
        .receive_until(|message| {
            matches!(message, S2cMsg::TradeState { partner_items, .. }
                if partner_items.iter().any(|offer| offer.item.name == "金鳞刀"))
        })
        .await?;
    left.send(trade_command(TradeCommand::Lock, "", 0, 0, 0))
        .await?;
    right
        .receive_until(|message| {
            matches!(
                message,
                S2cMsg::TradeState {
                    partner_locked: true,
                    ..
                }
            )
        })
        .await?;
    right
        .send(trade_command(TradeCommand::Lock, "", 0, 0, 0))
        .await?;
    left.receive_until(|message| {
        matches!(
            message,
            S2cMsg::TradeState {
                partner_locked: true,
                ..
            }
        )
    })
    .await?;
    left.send(trade_command(TradeCommand::Confirm, "", 0, 0, 0))
        .await?;
    right
        .receive_until(|message| {
            matches!(
                message,
                S2cMsg::TradeState {
                    partner_confirmed: true,
                    ..
                }
            )
        })
        .await?;
    right
        .send(trade_command(TradeCommand::Confirm, "", 0, 0, 0))
        .await?;
    // Source RecvTradeOk (GameMain.cpp:4168-4199) has no receiver capacity
    // check: received items are appended to the receiver's m_TradeItem list,
    // so a full bag completes the trade and the item waits in the trade list.
    for client in [&mut left, &mut right] {
        client
            .receive_until(|message| {
                matches!(message, S2cMsg::TradeState {
                    active: false,
                    completed: true,
                    reason,
                    ..
                } if reason == "completed")
            })
            .await
            .context("negative trade: full receiver bag did not complete the trade")?;
    }

    establish_named_trade(&mut left, &mut right, "负测甲", "负测乙").await?;
    drop(left);
    right
        .receive_until(|message| {
            matches!(message, S2cMsg::TradeState {
                active: false,
                completed: false,
                reason,
                ..
            } if reason == "partner-disconnected")
        })
        .await
        .context("negative trade: partner disconnect did not terminate survivor")?;
    drop(right);

    let server = server.restart().await?;
    let mut left =
        login_and_select(&server, "trade-negative-account-a", password, "负测甲").await?;
    let mut right =
        login_and_select(&server, "trade-negative-account-b", password, "负测乙").await?;
    let (left_inventory, left_gold) = expect_inventory(&mut left).await?;
    let (right_inventory, right_gold) = expect_inventory(&mut right).await?;
    // The completed trade moved all 10 carried gold (SHOP-15 clamp above).
    assert_eq!((left_gold, right_gold), (0, 110));
    assert_eq!(left_inventory.bag.iter().flatten().count(), 0);
    assert!(left_inventory.trade.iter().all(Option::is_none));
    assert_eq!(right_inventory.bag.iter().flatten().count(), 200);
    assert!(right_inventory
        .trade
        .iter()
        .flatten()
        .any(|item| item.name == "金鳞刀"));
    server.shutdown().await
}

async fn expect_guild_presence(
    client: &mut ProductionClient,
    stage: &str,
    guild_name: &str,
    expected: &[(&str, bool)],
) -> Result<()> {
    let message = client
        .receive_until(|message| {
            let S2cMsg::GuildInfo { name, members, .. } = message else {
                return false;
            };
            name == guild_name
                && members.len() == expected.len()
                && expected.iter().all(|(expected_name, expected_online)| {
                    members.iter().any(|member| {
                        member.name == *expected_name && member.online == *expected_online
                    })
                })
        })
        .await
        .map_err(|error| {
            anyhow!("{stage}: guild {guild_name} did not reach presence {expected:?}: {error:#}")
        })?;
    match message {
        S2cMsg::GuildInfo { .. } => Ok(()),
        _ => unreachable!(),
    }
}

async fn expect_guild_command(
    client: &mut ProductionClient,
    request_id: u64,
    operation: xlqy3_shared::models::GuildOperation,
    expected_ok: bool,
) -> Result<u64> {
    match client
        .receive_until(|message| {
            matches!(
                message,
                S2cMsg::GuildCommandResult {
                    client_request_id,
                    operation: observed,
                    ..
                } if *client_request_id == request_id && *observed == operation
            )
        })
        .await?
    {
        S2cMsg::GuildCommandResult {
            ok,
            reason,
            guild_revision,
            ..
        } => {
            if ok != expected_ok {
                return Err(anyhow!(
                    "guild request {request_id} {operation:?}: expected ok={expected_ok}, got ok={ok}: {reason}"
                ));
            }
            Ok(guild_revision)
        }
        _ => unreachable!(),
    }
}

#[cfg(feature = "test-world-harness")]
async fn expect_guild_failure_reason(
    client: &mut ProductionClient,
    request_id: u64,
    operation: xlqy3_shared::models::GuildOperation,
) -> Result<(u64, String)> {
    match client
        .receive_until(|message| {
            matches!(
                message,
                S2cMsg::GuildCommandResult {
                    client_request_id,
                    operation: observed,
                    ..
                } if *client_request_id == request_id && *observed == operation
            )
        })
        .await?
    {
        S2cMsg::GuildCommandResult {
            ok: false,
            reason,
            guild_revision,
            ..
        } => Ok((guild_revision, reason)),
        other => Err(anyhow!(
            "guild request {request_id} {operation:?} did not fail: {other:?}"
        )),
    }
}

#[cfg(feature = "test-world-harness")]
#[tokio::test]
async fn production_declarative_world_handle_login_presence_and_restart() -> Result<()> {
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/guild-four-authorities.world.json");
    let server = ProductionServer::spawn_with_world(
        WORLD,
        TestWorldCredentials::new("declarative-world-password")
            .with_environment("XLQY_E2E_PASSWORD", "declarative-outsider-password"),
    )
    .await?;

    assert_eq!(
        server.fixture_handles()?,
        vec!["master", "member", "officer", "outsider"]
    );
    let provenance = server.provenance()?;
    assert_eq!(provenance.world_id, "guild/four-authorities");
    assert_eq!(provenance.declaration_sha256.len(), 64);
    assert_eq!(provenance.catalogue_sha256.len(), 3);
    assert_eq!(provenance.initial_player_revisions.len(), 4);
    assert_eq!(provenance.initial_guild_revision, 1);
    assert_eq!(provenance.resolved.character_count, 4);
    assert_eq!(
        provenance.clock,
        xlqy3_test_world::ClockSeed::Controlled {
            unix_ms: 1_787_356_800_000
        }
    );
    let provenance_json = serde_json::to_string(provenance)?;
    assert!(!provenance_json.contains("declarative-world-password"));
    assert!(!provenance_json.contains("declarative-outsider-password"));
    if let Ok(path) = std::env::var("XLQY_TEST_WORLD_REPORT") {
        server.write_provenance(std::path::Path::new(&path))?;
    }

    let guild_name = "测试帮派";
    let all_offline = &[
        ("测试掌门", false),
        ("测试副手", false),
        ("测试帮众", false),
    ];
    let mut master = server.login("master").await?;
    let server_time_epoch_seconds = match master
        .receive_until(|message| matches!(message, S2cMsg::TaskSnapshot { .. }))
        .await?
    {
        S2cMsg::TaskSnapshot {
            server_time_epoch_seconds,
            ..
        } => server_time_epoch_seconds,
        _ => unreachable!(),
    };
    assert!((1_787_356_800..=1_787_356_920).contains(&server_time_epoch_seconds));
    master
        .send(C2sMsg::GuildInspect {
            client_request_id: 10,
            target: String::new(),
        })
        .await?;
    expect_guild_presence(
        &mut master,
        "declarative-master-login",
        guild_name,
        &[("测试掌门", true), ("测试副手", false), ("测试帮众", false)],
    )
    .await?;
    let mut officer = server.login("officer").await?;
    let mut member = server.login("member").await?;
    let outsider = server.login("outsider").await?;
    let all_online = &[("测试掌门", true), ("测试副手", true), ("测试帮众", true)];
    master
        .send(C2sMsg::GuildInspect {
            client_request_id: 11,
            target: String::new(),
        })
        .await?;
    expect_guild_presence(
        &mut master,
        "declarative-three-members-online/master",
        guild_name,
        all_online,
    )
    .await?;
    officer
        .send(C2sMsg::GuildInspect {
            client_request_id: 12,
            target: String::new(),
        })
        .await?;
    expect_guild_presence(
        &mut officer,
        "declarative-three-members-online/officer",
        guild_name,
        all_online,
    )
    .await?;
    member
        .send(C2sMsg::GuildInspect {
            client_request_id: 13,
            target: String::new(),
        })
        .await?;
    expect_guild_presence(
        &mut member,
        "declarative-three-members-online/member",
        guild_name,
        all_online,
    )
    .await?;
    for name in ["测试掌门", "测试副手", "测试帮众"] {
        server
            .wait_for_guild_member_presence(guild_name, name, true)
            .await?;
    }

    let server = server.restart().await?;
    drop(master);
    drop(officer);
    drop(member);
    drop(outsider);
    for (name, _) in all_offline {
        server
            .wait_for_guild_member_presence(guild_name, name, false)
            .await?;
    }

    let mut officer = server.login("officer").await?;
    officer
        .send(C2sMsg::GuildInspect {
            client_request_id: 14,
            target: String::new(),
        })
        .await?;
    expect_guild_presence(
        &mut officer,
        "declarative-handle-after-restart",
        guild_name,
        &[("测试掌门", false), ("测试副手", true), ("测试帮众", false)],
    )
    .await?;
    officer.send(C2sMsg::Quit).await?;
    let storage_url = server.storage_url.clone();
    server.shutdown().await?;
    assert!(storage_namespace_is_empty(&storage_url)?);
    Ok(())
}

#[cfg(feature = "test-world-harness")]
#[tokio::test]
async fn production_declarative_guild_permission_matrix_and_lifecycle() -> Result<()> {
    use xlqy3_shared::models::{GuildDecision, GuildOperation};

    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/guild-four-authorities.world.json");
    let server = ProductionServer::spawn_with_world(
        WORLD,
        TestWorldCredentials::new("guild-matrix-password")
            .with_environment("XLQY_E2E_PASSWORD", "guild-matrix-outsider-password"),
    )
    .await?;
    let mut master = server.login("master").await?;
    let mut officer = server.login("officer").await?;
    let mut member = server.login("member").await?;
    let mut outsider = server.login("outsider").await?;

    master
        .send(C2sMsg::GuildInspect {
            client_request_id: 100,
            target: String::new(),
        })
        .await?;
    // Presence changes can leave older GuildInfo publications queued on the
    // socket. The command result is the authoritative revision paired with
    // this inspection request, so do not seed optimistic concurrency from a
    // stale earlier projection.
    let mut revision =
        expect_guild_command(&mut master, 100, GuildOperation::Inspect, true).await?;

    // Rejected commands from deputy/member/outsider preserve the exact guild
    // revision; domain tests additionally compare the full durable value.
    officer
        .send(C2sMsg::GuildPublishNotice {
            client_request_id: 101,
            expected_revision: revision,
            text: "权限矩阵公告".into(),
        })
        .await?;
    assert_eq!(
        expect_guild_command(&mut officer, 101, GuildOperation::PublishNotice, false).await?,
        revision
    );
    member
        .send(C2sMsg::GuildAssignTitle {
            client_request_id: 102,
            expected_revision: revision,
            target: "测试帮众".into(),
            title: "护法".into(),
        })
        .await?;
    assert_eq!(
        expect_guild_command(&mut member, 102, GuildOperation::AssignTitle, false).await?,
        revision
    );
    outsider
        .send(C2sMsg::GuildDonate {
            client_request_id: 103,
            expected_revision: revision,
            gold: 1,
        })
        .await?;
    assert_eq!(
        expect_guild_command(&mut outsider, 103, GuildOperation::Donate, false).await?,
        revision
    );

    master
        .send(C2sMsg::GuildPublishNotice {
            client_request_id: 104,
            expected_revision: revision,
            text: "权限矩阵公告".into(),
        })
        .await?;
    revision = expect_guild_command(&mut master, 104, GuildOperation::PublishNotice, true).await?;
    master
        .send(C2sMsg::GuildDeleteNotice {
            client_request_id: 105,
            expected_revision: revision,
            notice_id: 2,
        })
        .await?;
    revision = expect_guild_command(&mut master, 105, GuildOperation::DeleteNotice, true).await?;
    master
        .send(C2sMsg::GuildAssignRank {
            client_request_id: 106,
            expected_revision: revision,
            target: "测试帮众".into(),
            rank: "长老".into(),
        })
        .await?;
    revision = expect_guild_command(&mut master, 106, GuildOperation::AssignRank, true).await?;
    officer
        .send(C2sMsg::GuildAssignTitle {
            client_request_id: 107,
            expected_revision: revision,
            target: "测试帮众".into(),
            title: "护法".into(),
        })
        .await?;
    revision = expect_guild_command(&mut officer, 107, GuildOperation::AssignTitle, true).await?;

    // Invitation rejection and application creation are transient
    // capabilities, so neither advances the durable revision.
    master
        .send(C2sMsg::GuildInvite {
            client_request_id: 108,
            expected_revision: revision,
            target: "测试外人".into(),
        })
        .await?;
    assert_eq!(
        expect_guild_command(&mut master, 108, GuildOperation::Invite, true).await?,
        revision
    );
    outsider
        .receive_until(|message| {
            matches!(
                message,
                S2cMsg::GuildInvitation {
                    request_id: 108,
                    ..
                }
            )
        })
        .await?;
    outsider
        .send(C2sMsg::GuildInvitationDecision {
            client_request_id: 109,
            expected_revision: revision,
            guild_name: "测试帮派".into(),
            decision: GuildDecision::Reject,
        })
        .await?;
    assert_eq!(
        expect_guild_command(&mut outsider, 109, GuildOperation::DecideInvitation, true,).await?,
        revision
    );

    outsider
        .send(C2sMsg::GuildApply {
            client_request_id: 110,
            expected_revision: revision,
            officer: "测试副手".into(),
        })
        .await?;
    assert_eq!(
        expect_guild_command(&mut outsider, 110, GuildOperation::Apply, true).await?,
        revision
    );
    officer
        .receive_until(|message| {
            matches!(
                message,
                S2cMsg::GuildApplication {
                    request_id: 110,
                    ..
                }
            )
        })
        .await?;
    officer
        .send(C2sMsg::GuildApplicationDecision {
            client_request_id: 111,
            expected_revision: revision,
            applicant: "测试外人".into(),
            decision: GuildDecision::Accept,
        })
        .await?;
    revision =
        expect_guild_command(&mut officer, 111, GuildOperation::DecideApplication, true).await?;

    officer
        .send(C2sMsg::GuildKick {
            client_request_id: 112,
            expected_revision: revision,
            target: "测试外人".into(),
            reason: "测试开除理由".into(),
        })
        .await?;
    revision = expect_guild_command(&mut officer, 112, GuildOperation::Kick, true).await?;
    member
        .send(C2sMsg::GuildLeave {
            client_request_id: 113,
            expected_revision: revision,
            reason: "测试主动离帮".into(),
        })
        .await?;
    revision = expect_guild_command(&mut member, 113, GuildOperation::Leave, true).await?;
    master
        .send(C2sMsg::GuildTransferMaster {
            client_request_id: 114,
            expected_revision: revision,
            target: "测试副手".into(),
            reason: "测试传位".into(),
        })
        .await?;
    revision = expect_guild_command(&mut master, 114, GuildOperation::TransferMaster, true).await?;
    officer
        .send(C2sMsg::GuildDissolve {
            client_request_id: 115,
            expected_revision: revision,
            reason: "测试解散".into(),
        })
        .await?;
    let dissolved_revision =
        expect_guild_command(&mut officer, 115, GuildOperation::Dissolve, true).await?;
    assert_eq!(dissolved_revision, revision + 1);
    server.wait_for_guild_absent("测试帮派").await?;

    let server = server.restart().await?;
    drop(master);
    drop(officer);
    drop(member);
    drop(outsider);
    let mut recovered_master = server.login("master").await?;
    recovered_master
        .send(C2sMsg::GuildInspect {
            client_request_id: 116,
            target: String::new(),
        })
        .await?;
    expect_guild_command(&mut recovered_master, 116, GuildOperation::Inspect, false).await?;
    server.shutdown().await
}

#[cfg(feature = "test-world-harness")]
#[tokio::test]
async fn production_guild_capabilities_expire_on_the_controlled_server_clock() -> Result<()> {
    use xlqy3_shared::models::{GuildDecision, GuildOperation};

    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/guild-four-authorities.world.json");
    const TTL_MS: u64 = 60_000;
    let server = ProductionServer::spawn_with_world(
        WORLD,
        TestWorldCredentials::new("guild-matrix-password")
            .with_environment("XLQY_E2E_PASSWORD", "guild-matrix-outsider-password"),
    )
    .await?;
    server.pause_clock().await?;
    let mut master = server.login("master").await?;
    let mut officer = server.login("officer").await?;
    let mut outsider = server.login("outsider").await?;

    master
        .send(C2sMsg::GuildInspect {
            client_request_id: 200,
            target: String::new(),
        })
        .await?;
    let revision = expect_guild_command(&mut master, 200, GuildOperation::Inspect, true).await?;

    master
        .send(C2sMsg::GuildInvite {
            client_request_id: 201,
            expected_revision: revision,
            target: "测试外人".into(),
        })
        .await?;
    expect_guild_command(&mut master, 201, GuildOperation::Invite, true).await?;
    let invite_expiry = match outsider
        .receive_until(|message| matches!(message, S2cMsg::GuildInvitation { .. }))
        .await?
    {
        S2cMsg::GuildInvitation {
            expires_at_unix_ms, ..
        } => expires_at_unix_ms,
        _ => unreachable!(),
    };
    assert_ne!(invite_expiry, 0);
    server.advance_clock(TTL_MS).await?;
    outsider
        .send(C2sMsg::GuildInvitationDecision {
            client_request_id: 202,
            expected_revision: revision,
            guild_name: "测试帮派".into(),
            decision: GuildDecision::Accept,
        })
        .await?;
    let (observed_revision, reason) =
        expect_guild_failure_reason(&mut outsider, 202, GuildOperation::DecideInvitation).await?;
    assert_eq!(observed_revision, revision);
    assert_eq!(reason, "帮派邀请已过期");

    outsider
        .send(C2sMsg::GuildApply {
            client_request_id: 203,
            expected_revision: revision,
            officer: "测试副手".into(),
        })
        .await?;
    expect_guild_command(&mut outsider, 203, GuildOperation::Apply, true).await?;
    let application_expiry = match officer
        .receive_until(|message| matches!(message, S2cMsg::GuildApplication { .. }))
        .await?
    {
        S2cMsg::GuildApplication {
            expires_at_unix_ms, ..
        } => expires_at_unix_ms,
        _ => unreachable!(),
    };
    assert!(application_expiry > invite_expiry);
    server.advance_clock(TTL_MS).await?;
    officer
        .send(C2sMsg::GuildApplicationDecision {
            client_request_id: 204,
            expected_revision: revision,
            applicant: "测试外人".into(),
            decision: GuildDecision::Accept,
        })
        .await?;
    let (observed_revision, reason) =
        expect_guild_failure_reason(&mut officer, 204, GuildOperation::DecideApplication).await?;
    assert_eq!(observed_revision, revision);
    assert_eq!(reason, "入帮申请已过期");

    server.shutdown().await
}

/// A newer login of the same account takes the session over (stage 3a): the
/// old link is told why it closes, and the character, parked for the newer
/// login, continues where it stood when it is selected again.
#[tokio::test]
async fn production_websocket_takeover_continues_the_same_character() -> Result<()> {
    let server = ProductionServer::spawn().await?;
    let account = "takeover-harness-account";
    let password = "takeover-harness-password";
    let character = "顶号甲";
    let login = || C2sMsg::Login {
        account: account.into(),
        password: password.into(),
        version: xlqy3_shared::LOGIN_VERSION,
        client_kind: xlqy3_shared::models::ClientKind::Web,
        locale: Default::default(),
    };

    let mut first = server.connect().await?;
    first.send(login()).await?;
    match first.receive().await? {
        S2cMsg::LoginOk { chars } if chars.is_empty() => {}
        other => return Err(anyhow!("unexpected initial login response: {other:?}")),
    }
    first
        .send(C2sMsg::CreateChar {
            name: character.into(),
            gender: 0,
            portrait: 0,
            profession: 0,
        })
        .await?;
    let (start_x, start_y, start_map) = match first
        .receive_until(|message| matches!(message, S2cMsg::EnterMap { .. }))
        .await?
    {
        S2cMsg::EnterMap { x, y, map_id, .. } => (x, y, map_id),
        _ => unreachable!(),
    };

    // A newer login of the account.
    let mut second = server.connect().await?;
    second.send(login()).await?;
    let kicked = first
        .receive_until(|message| matches!(message, S2cMsg::Kick { .. }))
        .await?;
    match second
        .receive_until(|message| matches!(message, S2cMsg::LoginOk { .. }))
        .await?
    {
        S2cMsg::LoginOk { chars } if chars.iter().any(|entry| entry.name == character) => {}
        other => return Err(anyhow!("unexpected takeover login response: {other:?}")),
    }
    second
        .send(C2sMsg::SelectChar {
            name: character.into(),
        })
        .await?;
    let entered = second
        .receive_until(|message| matches!(message, S2cMsg::EnterMap { .. }))
        .await?;

    assert!(
        matches!(&kicked, S2cMsg::Kick { reason } if reason == "您的帐号已在别处登录"),
        "{kicked:?}"
    );
    match entered {
        S2cMsg::EnterMap { x, y, map_id, .. } => {
            assert_eq!((map_id, x, y), (start_map, start_x, start_y));
        }
        _ => unreachable!(),
    }
    server.shutdown().await
}

#[tokio::test]
async fn production_websocket_create_move_snapshot_and_reconnect() -> Result<()> {
    let server = ProductionServer::spawn().await?;
    let account = "production-harness-account";
    let password = "production-harness-password";
    let character = "真服甲";

    let mut client = server.connect().await?;
    client
        .send(C2sMsg::Login {
            account: account.into(),
            password: password.into(),
            version: xlqy3_shared::LOGIN_VERSION,
            client_kind: xlqy3_shared::models::ClientKind::Unspecified,
            locale: Default::default(),
        })
        .await?;
    match client.receive().await? {
        S2cMsg::LoginOk { chars } if chars.is_empty() => {}
        other => return Err(anyhow!("unexpected initial login response: {other:?}")),
    }

    client
        .send(C2sMsg::CreateChar {
            name: character.into(),
            gender: 0,
            portrait: 0,
            profession: 0,
        })
        .await?;
    match client.receive().await? {
        S2cMsg::CreateCharResult {
            ok: true,
            character: Some(created),
            ..
        } if created.name == character => {}
        other => return Err(anyhow!("unexpected create response: {other:?}")),
    }

    let (start_x, start_y) = match client
        .receive_until(|message| matches!(message, S2cMsg::EnterMap { .. }))
        .await?
    {
        S2cMsg::EnterMap { x, y, .. } => (x, y),
        _ => unreachable!(),
    };
    let speed = match client
        .receive_until(|message| matches!(message, S2cMsg::StateUpdate { .. }))
        .await?
    {
        S2cMsg::StateUpdate { speed, .. } => speed,
        _ => unreachable!(),
    };
    // Source RecvSpcPos only accepts position checkpoints after a valid Run.
    // Use the server-published speed rather than guessing the starter build.
    client
        .send(C2sMsg::Run {
            x: start_x,
            y: start_y,
            dest_x: start_x.saturating_add(32),
            dest_y: start_y,
            speed,
        })
        .await?;

    let mut accepted_position = None;
    let offsets = [1_i32, -1, 2, -2, 4, -4, 8, -8, 16, -16, 32, -32];
    for offset in offsets {
        let candidate_x = i32::from(start_x)
            .saturating_add(offset)
            .clamp(0, i32::from(u16::MAX)) as u16;
        if candidate_x == start_x {
            continue;
        }
        client
            .send(C2sMsg::Move {
                dest_x: candidate_x,
                dest_y: start_y,
            })
            .await?;
        let result = client
            .receive_until(|message| matches!(message, S2cMsg::MoveResult { .. }))
            .await?;
        if let S2cMsg::MoveResult {
            x,
            y,
            accepted: true,
        } = result
        {
            if (x, y) != (start_x, start_y) {
                accepted_position = Some((x, y));
                break;
            }
        }
    }
    let (moved_x, moved_y) = accepted_position
        .ok_or_else(|| anyhow!("no nearby production map position was accepted"))?;

    server
        .wait_for_player_field(account, character, "x", u64::from(moved_x))
        .await?;
    server
        .wait_for_player_field(account, character, "y", u64::from(moved_y))
        .await?;

    client.send(C2sMsg::Quit).await?;
    drop(client);

    let mut reconnected = server.connect().await?;
    reconnected
        .send(C2sMsg::Login {
            account: account.into(),
            password: password.into(),
            version: xlqy3_shared::LOGIN_VERSION,
            client_kind: xlqy3_shared::models::ClientKind::Unspecified,
            locale: Default::default(),
        })
        .await?;
    match reconnected.receive().await? {
        S2cMsg::LoginOk { chars } if chars.iter().any(|entry| entry.name == character) => {}
        other => return Err(anyhow!("character missing after reconnect: {other:?}")),
    }
    reconnected
        .send(C2sMsg::SelectChar {
            name: character.into(),
        })
        .await?;
    match reconnected
        .receive_until(|message| matches!(message, S2cMsg::EnterMap { .. }))
        .await?
    {
        S2cMsg::EnterMap { x, y, .. } if (x, y) == (moved_x, moved_y) => {}
        other => return Err(anyhow!("position was not recovered: {other:?}")),
    }

    reconnected.send(C2sMsg::Quit).await?;
    drop(reconnected);
    server.shutdown().await
}

/// Party topology is process/session state, not storage durability. The real
/// server must publish member removal on disconnect and must not resurrect a
/// party after a process restart, even though each character's durable row is
/// recovered normally.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
async fn production_team_disconnect_and_restart_clear_transient_topology() -> Result<()> {
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/social-two-nearby.world.json");
    let password = "team-transient-password";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    let mut alpha = server.login("social-a").await?;
    let mut beta = server.login("social-b").await?;

    // Source InviteJoinTeam needs an existing team; nothing is auto-created.
    alpha
        .send(C2sMsg::TeamControl {
            kind: xlqy3_shared::models::TeamControlKind::Create,
            target: String::new(),
            mode: 0,
        })
        .await?;
    alpha
        .send(C2sMsg::TeamInvite {
            target: "社交乙".into(),
        })
        .await?;
    beta.receive_until(|message| {
        matches!(
            message,
            S2cMsg::TeamInvitation {
                leader,
                active: true,
            } if leader == "社交甲"
        )
    })
    .await?;
    beta.send(C2sMsg::TeamAccept {
        leader: "社交甲".into(),
    })
    .await?;
    for client in [&mut alpha, &mut beta] {
        client
            .receive_until(|message| {
                matches!(
                    message,
                    S2cMsg::TeamUpdate { leader, members, .. }
                        if leader == "社交甲"
                            && members.len() == 2
                            && members.iter().any(|member| member.name == "社交甲")
                            && members.iter().any(|member| member.name == "社交乙")
                )
            })
            .await?;
    }

    beta.send(C2sMsg::Quit).await?;
    drop(beta);
    alpha
        .receive_until(|message| {
            matches!(
                message,
                S2cMsg::TeamUpdate { leader, members, .. }
                    if leader == "社交甲"
                        && members.len() == 1
                        && members[0].name == "社交甲"
            )
        })
        .await?;

    let mut beta = server.login("social-b").await?;
    beta.send(C2sMsg::TeamControl {
        kind: xlqy3_shared::models::TeamControlKind::Create,
        target: String::new(),
        mode: 0,
    })
    .await?;
    beta.receive_until(|message| {
        matches!(
            message,
            S2cMsg::TeamUpdate { leader, members, .. }
                if leader == "社交乙"
                    && members.len() == 1
                    && members[0].name == "社交乙"
        )
    })
    .await?;
    beta.send(C2sMsg::TeamControl {
        kind: xlqy3_shared::models::TeamControlKind::SetExpMode,
        target: String::new(),
        mode: 1,
    })
    .await?;
    beta.receive_until(|message| matches!(message, S2cMsg::TeamUpdate { exp_mode: 1, .. }))
        .await?;
    beta.send(C2sMsg::TeamControl {
        kind: xlqy3_shared::models::TeamControlKind::SetItemMode,
        target: String::new(),
        mode: 2,
    })
    .await?;
    beta.receive_until(|message| {
        matches!(
            message,
            S2cMsg::TeamUpdate {
                exp_mode: 1,
                item_mode: 2,
                ..
            }
        )
    })
    .await?;

    let server = server.restart().await?;
    drop(alpha);
    drop(beta);
    let mut alpha = server.login("social-a").await?;
    let mut beta = server.login("social-b").await?;
    for (client, name) in [(&mut alpha, "社交甲"), (&mut beta, "社交乙")] {
        client
            .send(C2sMsg::TeamControl {
                kind: xlqy3_shared::models::TeamControlKind::Create,
                target: String::new(),
                mode: 0,
            })
            .await?;
        client
            .receive_until(|message| {
                matches!(
                    message,
                    S2cMsg::TeamUpdate {
                        leader,
                        members,
                        exp_mode: 0,
                        item_mode: 0,
                        ..
                    }
                        if leader == name
                            && members.len() == 1
                            && members[0].name == name
                )
            })
            .await?;
    }
    server.shutdown().await
}

#[tokio::test]
async fn production_guild_presence_tracks_two_clients_disconnect_reconnect_and_restart(
) -> Result<()> {
    let server = ProductionServer::spawn().await?;
    let account_a = "production-guild-account-a";
    let account_b = "production-guild-account-b";
    let password = "production-guild-password";
    let character_a = "在线甲";
    let character_b = "在线乙";
    let guild_name = "在线青云帮";

    create_character(&server, account_a, password, character_a).await?;
    create_character(&server, account_b, password, character_b).await?;

    // Stop all initial character sessions before changing the durable fixture.
    // The replacement process subsequently loads the same isolated SQLite save.
    let server = server.restart().await?;
    // Guild creation is free (user decision 2026-11-17); the gold only funds
    // the donation exercised below.
    server.set_player_gold(account_a, character_a, 100)?;

    let mut client_a = login_and_select(&server, account_a, password, character_a).await?;
    let mut client_b = login_and_select(&server, account_b, password, character_b).await?;

    client_a
        .send(C2sMsg::GuildCreate {
            client_request_id: 1,
            expected_revision: 0,
            name: guild_name.into(),
        })
        .await?;
    expect_guild_presence(
        &mut client_a,
        "after-create/a",
        guild_name,
        &[(character_a, true)],
    )
    .await?;

    client_a
        .send(C2sMsg::GuildDonate {
            client_request_id: 90,
            expected_revision: 0,
            gold: 100,
        })
        .await?;
    expect_guild_command(
        &mut client_a,
        90,
        xlqy3_shared::models::GuildOperation::Donate,
        true,
    )
    .await?;

    client_a
        .send(C2sMsg::GuildInvite {
            client_request_id: 2,
            expected_revision: 0,
            target: character_b.into(),
        })
        .await?;
    let _ = client_a
        .receive_until(|message| {
            matches!(
                message,
                S2cMsg::GuildCommandResult {
                    client_request_id: 2,
                    operation: xlqy3_shared::models::GuildOperation::Invite,
                    ok: true,
                    ..
                }
            )
        })
        .await
        .map_err(|error| anyhow!("guild invitation was not committed: {error:#}"))?;
    client_b
        .send(C2sMsg::GuildInvitationDecision {
            client_request_id: 3,
            expected_revision: 0,
            guild_name: guild_name.into(),
            decision: xlqy3_shared::models::GuildDecision::Accept,
        })
        .await?;
    let both_online = &[(character_a, true), (character_b, true)];
    expect_guild_presence(&mut client_a, "after-join/a", guild_name, both_online).await?;
    expect_guild_presence(&mut client_b, "after-join/b", guild_name, both_online).await?;
    server
        .wait_for_guild_member_presence(guild_name, character_a, true)
        .await?;
    server
        .wait_for_guild_member_presence(guild_name, character_b, true)
        .await?;

    client_b.send(C2sMsg::Quit).await?;
    drop(client_b);
    expect_guild_presence(
        &mut client_a,
        "after-disconnect/a",
        guild_name,
        &[(character_a, true), (character_b, false)],
    )
    .await?;
    server
        .wait_for_guild_member_presence(guild_name, character_b, false)
        .await?;

    let mut client_b = login_and_select(&server, account_b, password, character_b).await?;
    expect_guild_presence(&mut client_a, "after-reconnect/a", guild_name, both_online).await?;
    expect_guild_presence(&mut client_b, "after-reconnect/b", guild_name, both_online).await?;
    server
        .wait_for_guild_member_presence(guild_name, character_b, true)
        .await?;

    // Kill the process while both users are still online. Recovery must not
    // trust the persisted process-local presence bits.
    let server = server.restart().await?;
    drop(client_a);
    drop(client_b);
    server
        .wait_for_guild_member_presence(guild_name, character_a, false)
        .await?;
    server
        .wait_for_guild_member_presence(guild_name, character_b, false)
        .await?;

    let mut client_a = login_and_select(&server, account_a, password, character_a).await?;
    expect_guild_presence(
        &mut client_a,
        "after-restart/a",
        guild_name,
        &[(character_a, true), (character_b, false)],
    )
    .await?;
    let mut client_b = login_and_select(&server, account_b, password, character_b).await?;
    expect_guild_presence(
        &mut client_a,
        "after-restart-b-login/a",
        guild_name,
        both_online,
    )
    .await?;
    expect_guild_presence(
        &mut client_b,
        "after-restart-b-login/b",
        guild_name,
        both_online,
    )
    .await?;

    server.shutdown().await
}

/// Full presentation-boundary proof. This remains ignored in the ordinary
/// server suite because it requires the Mac Playwright installation and a
/// Tailscale-served WASM build; the Mac browser harness runs it explicitly.
#[tokio::test]
#[ignore = "requires the Mac Playwright browser harness"]
async fn production_guild_two_browser_flatbuffers_e2e() -> Result<()> {
    let server = ProductionServer::spawn().await?;
    let account_a = "browser-guild-account-a";
    let account_b = "browser-guild-account-b";
    let password = "browser-guild-password";
    let character_a = "浏览甲";
    let character_b = "浏览乙";

    create_character(&server, account_a, password, character_a).await?;
    create_character(&server, account_b, password, character_b).await?;
    let server = server.restart().await?;
    // Guild creation is free (user decision 2026-11-17); the gold only funds
    // the donation exercised below.
    server.set_player_gold(account_a, character_a, 100)?;

    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("guild-browser-e2e.mjs");
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let output_dir = support::browser_env::output_dir(
        "production_guild_two_browser_flatbuffers_e2e",
        "artifacts/guild-browser-e2e/latest",
    );
    let pnpm = std::env::var("XLQY_PNPM").unwrap_or_else(|_| "pnpm".into());
    let process = Command::new(pnpm)
        .current_dir(browser_test_dir)
        .arg("exec")
        .arg("node")
        .arg(script)
        .env("XLQY_REVIEW_URL", review_url)
        .env(
            "XLQY_SCENARIO_WS_URL",
            format!("ws://{}/ws", server.ws_plain_addr),
        )
        .env(
            "XLQY_SCENARIO_SERVER_HTTP_BASE",
            format!("http://{}", server.ws_plain_addr),
        )
        .env("XLQY_BROWSER_OUTPUT", output_dir)
        .env("XLQY_ACCOUNT_A", account_a)
        .env("XLQY_ACCOUNT_B", account_b)
        .env("XLQY_PASSWORD", password)
        .env("XLQY_CHARACTER_A", character_a)
        .env("XLQY_CHARACTER_B", character_b)
        .output()
        .await?;

    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "guild browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ))
    };
    let shutdown_result = server.shutdown().await;
    browser_result?;
    shutdown_result
}

#[cfg(feature = "test-world-harness")]
async fn run_daily_loop_browser_scenario(scenario_id: &str) -> Result<ProductionServer> {
    run_daily_loop_browser_scenario_from_location(scenario_id, None).await
}

#[cfg(feature = "test-world-harness")]
async fn run_daily_loop_browser_scenario_from_location(
    scenario_id: &str,
    location: Option<(&str, u16, u16)>,
) -> Result<ProductionServer> {
    const WORLD: &str = include_str!("../../test-world/tests/fixtures/daily-loop.world.json");
    let world_json = if let Some((map, x, y)) = location {
        let mut world = serde_json::from_str::<serde_json::Value>(WORLD)?;
        world["accounts"][0]["characters"][0]["location"] =
            serde_json::json!({ "map": map, "x": x, "y": y });
        serde_json::to_string(&world)?
    } else {
        WORLD.to_string()
    };
    run_daily_loop_browser_scenario_with_world(scenario_id, &world_json).await
}

#[cfg(feature = "test-world-harness")]
async fn run_daily_loop_browser_scenario_with_world(
    scenario_id: &str,
    world_json: &str,
) -> Result<ProductionServer> {
    let server =
        ProductionServer::spawn_with_world(world_json, TestWorldCredentials::new("dev")).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("scenario-review/daily-loop.mjs");
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let cdp_url = support::browser_env::require("XLQY_CDP_URL")?;
    let output_dir = support::browser_env::output_dir(
        "run_daily_loop_browser_scenario_with_world",
        "artifacts/scenario-review/daily-loop/latest",
    );
    let pnpm = std::env::var("XLQY_PNPM").unwrap_or_else(|_| "pnpm".into());

    // Act
    let process = Command::new(pnpm)
        .current_dir(&browser_test_dir)
        .arg("exec")
        .arg("node")
        .arg(script)
        .env("XLQY_REVIEW_URL", review_url)
        .env("XLQY_CDP_URL", cdp_url)
        .env(
            "XLQY_SERVER_BASE",
            format!("http://{}", server.ws_plain_addr),
        )
        .env(
            "XLQY_SCENARIO_WS_URL",
            format!("ws://{}/ws", server.ws_plain_addr),
        )
        .env(
            "XLQY_SCENARIO_SERVER_HTTP_BASE",
            format!("http://{}", server.ws_plain_addr),
        )
        .env("XLQY_DAILY_LOOP_OUTPUT", output_dir)
        .env("XLQY_SCENARIO_ACCOUNT", "daily-loop-account")
        .env("XLQY_SCENARIO_CHAR", "循环任务甲")
        .env("XLQY_SCENARIO_PROFESSION", "2")
        .env("XLQY_DAILY_LOOP_SCENARIOS", scenario_id)
        .output()
        .await?;
    if !process.status.success() {
        server.shutdown().await?;
        return Err(anyhow!(
            "daily-loop browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ));
    }
    server.restart().await
}

/// Proves the first original daily loop task one user-visible step at a time:
/// source NPC/table acquisition, thirty real monster kills, source turn-in,
/// exact reward, shared daily counter, kill reset, and restart persistence.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the headless E2E Chrome CDP browser harness"]
async fn production_daily_loop_clear_blood_butterflies_browser_flatbuffers_e2e() -> Result<()> {
    // Arrange + Act
    let server = run_daily_loop_browser_scenario("daily-loop-01-clear-blood-butterflies").await?;

    let mut client = server.login("daily-loop-player").await?;
    let snapshot = loop {
        if let S2cMsg::TaskSnapshot {
            source_logs,
            source_kill_counts,
            ..
        } = client.receive().await?
        {
            break (source_logs, source_kill_counts);
        }
    };

    // Assert
    anyhow::ensure!(
        server.player_task_source_value("daily-loop-account", "循环任务甲", "Day", "循环活动",)?
            == Some(1),
        "the first completed loop task did not persist Day/循环活动=1",
    );
    anyhow::ensure!(
        !snapshot.0.iter().any(|(name, _)| name == "清除赤血蝶"),
        "completed repeatable task retained its selected-server source log: {:?}",
        snapshot.0,
    );
    anyhow::ensure!(
        !snapshot
            .1
            .iter()
            .any(|(name, count)| name == "赤血蝶" && *count > 0),
        "completed repeatable task retained its source kill count: {:?}",
        snapshot.1,
    );
    server.shutdown().await
}

/// Proves all four source flower species and their independent 10-kill gates
/// before accepting the original cl=3 reward and clearing every counter.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the headless E2E Chrome CDP browser harness"]
async fn production_daily_loop_clear_flower_demons_browser_flatbuffers_e2e() -> Result<()> {
    // Arrange + Act
    let server = run_daily_loop_browser_scenario("daily-loop-02-clear-flower-demons").await?;
    let mut client = server.login("daily-loop-player").await?;
    let snapshot = loop {
        if let S2cMsg::TaskSnapshot {
            source_logs,
            source_kill_counts,
            ..
        } = client.receive().await?
        {
            break (source_logs, source_kill_counts);
        }
    };

    // Assert
    anyhow::ensure!(
        server.player_task_source_value("daily-loop-account", "循环任务甲", "Day", "循环活动",)?
            == Some(1),
        "the second completed loop task did not persist Day/循环活动=1",
    );
    anyhow::ensure!(
        !snapshot.0.iter().any(|(name, _)| name == "清除花妖"),
        "completed flower loop retained its source log: {:?}",
        snapshot.0,
    );
    for target in ["食人草", "毒刺兰", "食人花", "血祭葵"] {
        anyhow::ensure!(
            !snapshot
                .1
                .iter()
                .any(|(name, count)| name == target && *count > 0),
            "completed flower loop retained {target} kill count: {:?}",
            snapshot.1,
        );
    }
    server.shutdown().await
}

/// Proves all three source bee species and their independent 17-kill gates
/// before accepting the original cl=3 reward and clearing every counter.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the headless E2E Chrome CDP browser harness"]
async fn production_daily_loop_eliminate_evil_bees_browser_flatbuffers_e2e() -> Result<()> {
    // Arrange + Act
    let server = run_daily_loop_browser_scenario("daily-loop-03-eliminate-evil-bees").await?;
    let mut client = server.login("daily-loop-player").await?;
    let snapshot = loop {
        if let S2cMsg::TaskSnapshot {
            source_logs,
            source_kill_counts,
            ..
        } = client.receive().await?
        {
            break (source_logs, source_kill_counts);
        }
    };

    // Assert
    anyhow::ensure!(
        server.player_task_source_value("daily-loop-account", "循环任务甲", "Day", "循环活动",)?
            == Some(1),
        "the third completed loop task did not persist Day/循环活动=1",
    );
    anyhow::ensure!(
        !snapshot.0.iter().any(|(name, _)| name == "消灭恶蜂"),
        "completed evil bee loop retained its source log: {:?}",
        snapshot.0,
    );
    for target in ["毒蜂", "剧毒蜂", "杀人蜂"] {
        anyhow::ensure!(
            !snapshot
                .1
                .iter()
                .any(|(name, count)| name == target && *count > 0),
            "completed evil bee loop retained {target} kill count: {:?}",
            snapshot.1,
        );
    }
    server.shutdown().await
}

/// Proves both original ant species and their independent 25-kill gates while
/// the unmodified Hangzhou provider dialogue VM is mirrored onto Tianmu.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the headless E2E Chrome CDP browser harness"]
async fn production_daily_loop_ant_infestation_browser_flatbuffers_e2e() -> Result<()> {
    // Arrange + Act
    let server = run_daily_loop_browser_scenario_from_location(
        "daily-loop-04-ant-infestation",
        Some(("天目山", 4_288, 4_960)),
    )
    .await?;
    let mut client = server.login("daily-loop-player").await?;
    let snapshot = loop {
        if let S2cMsg::TaskSnapshot {
            source_logs,
            source_kill_counts,
            ..
        } = client.receive().await?
        {
            break (source_logs, source_kill_counts);
        }
    };

    // Assert
    anyhow::ensure!(
        server.player_task_source_value("daily-loop-account", "循环任务甲", "Day", "循环活动",)?
            == Some(1),
        "the fourth completed loop task did not persist Day/循环活动=1",
    );
    anyhow::ensure!(
        !snapshot.0.iter().any(|(name, _)| name == "蚂蚁之祸"),
        "completed ant loop retained its source log: {:?}",
        snapshot.0,
    );
    for target in ["白蚂蚁", "黑蚂蚁"] {
        anyhow::ensure!(
            !snapshot
                .1
                .iter()
                .any(|(name, count)| name == target && *count > 0),
            "completed ant loop retained {target} kill count: {:?}",
            snapshot.1,
        );
    }
    server.shutdown().await
}

/// Proves all three original wolf gates and the source cl=3 ecological
/// balance reward on a deterministic connected Yandang population region.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the headless E2E Chrome CDP browser harness"]
async fn production_daily_loop_ecological_balance_browser_flatbuffers_e2e() -> Result<()> {
    // Arrange + Act
    let server = run_daily_loop_browser_scenario_from_location(
        "daily-loop-05-ecological-balance",
        Some(("雁荡山", 13_900, 3_312)),
    )
    .await?;
    let mut client = server.login("daily-loop-player").await?;
    let snapshot = loop {
        if let S2cMsg::TaskSnapshot {
            source_logs,
            source_kill_counts,
            ..
        } = client.receive().await?
        {
            break (source_logs, source_kill_counts);
        }
    };

    // Assert
    anyhow::ensure!(
        server.player_task_source_value("daily-loop-account", "循环任务甲", "Day", "循环活动",)?
            == Some(1),
        "the fifth completed loop task did not persist Day/循环活动=1",
    );
    anyhow::ensure!(
        !snapshot.0.iter().any(|(name, _)| name == "生态平衡"),
        "completed ecological balance loop retained its source log: {:?}",
        snapshot.0,
    );
    for target in ["土狼", "影狼", "白狼"] {
        anyhow::ensure!(
            !snapshot
                .1
                .iter()
                .any(|(name, count)| name == target && *count > 0),
            "completed ecological balance loop retained {target} kill count: {:?}",
            snapshot.1,
        );
    }
    server.shutdown().await
}

/// Proves all four original thief gates, including the 金匙 gate omitted by a
/// typo in the old client turn-in dialogue, before accepting the source reward.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the headless E2E Chrome CDP browser harness"]
async fn production_daily_loop_eliminate_thieves_browser_flatbuffers_e2e() -> Result<()> {
    // Arrange + Act
    let server = run_daily_loop_browser_scenario_from_location(
        "daily-loop-06-eliminate-thieves",
        Some(("仙霞岭秘道", 10_400, 16_400)),
    )
    .await?;
    let mut client = server.login("daily-loop-player").await?;
    let snapshot = loop {
        if let S2cMsg::TaskSnapshot {
            source_logs,
            source_kill_counts,
            ..
        } = client.receive().await?
        {
            break (source_logs, source_kill_counts);
        }
    };

    // Assert
    anyhow::ensure!(
        server.player_task_source_value("daily-loop-account", "循环任务甲", "Day", "循环活动",)?
            == Some(1),
        "the sixth completed loop task did not persist Day/循环活动=1",
    );
    anyhow::ensure!(
        !snapshot.0.iter().any(|(name, _)| name == "消灭盗贼"),
        "completed thief loop retained its source log: {:?}",
        snapshot.0,
    );
    for target in ["金匙盗贼", "独眼盗贼", "石锤盗贼", "金锤盗贼"] {
        anyhow::ensure!(
            !snapshot
                .1
                .iter()
                .any(|(name, count)| name == target && *count > 0),
            "completed thief loop retained {target} kill count: {:?}",
            snapshot.1,
        );
    }
    server.shutdown().await
}

/// Proves the four independent original bat gates and the source cl=3 reward
/// before clearing every selected-server counter across a process restart.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the headless E2E Chrome CDP browser harness"]
async fn production_daily_loop_bat_infestation_browser_flatbuffers_e2e() -> Result<()> {
    // Arrange + Act
    let server = run_daily_loop_browser_scenario_from_location(
        "daily-loop-07-bat-infestation",
        Some(("七星洞", 2_912, 5_296)),
    )
    .await?;
    let mut client = server.login("daily-loop-player").await?;
    let snapshot = loop {
        if let S2cMsg::TaskSnapshot {
            source_logs,
            source_kill_counts,
            ..
        } = client.receive().await?
        {
            break (source_logs, source_kill_counts);
        }
    };

    // Assert
    anyhow::ensure!(
        server.player_task_source_value("daily-loop-account", "循环任务甲", "Day", "循环活动",)?
            == Some(1),
        "the seventh completed loop task did not persist Day/循环活动=1",
    );
    anyhow::ensure!(
        !snapshot.0.iter().any(|(name, _)| name == "蝙蝠作祟"),
        "completed bat loop retained its source log: {:?}",
        snapshot.0,
    );
    for target in ["蝙蝠", "飞天蝙蝠", "吸血蝙蝠", "幻影蝙蝠"] {
        anyhow::ensure!(
            !snapshot
                .1
                .iter()
                .any(|(name, count)| name == target && *count > 0),
            "completed bat loop retained {target} kill count: {:?}",
            snapshot.1,
        );
    }
    server.shutdown().await
}

/// Proves every source 花雨洞 spider gate and the cl=3 reward before restart
/// persistence clears the selected task and all four kill counters.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the headless E2E Chrome CDP browser harness"]
async fn production_daily_loop_herbalists_request_browser_flatbuffers_e2e() -> Result<()> {
    // Arrange + Act
    let server = run_daily_loop_browser_scenario_from_location(
        "daily-loop-08-herbalists-request",
        Some(("花雨洞", 2_912, 12_112)),
    )
    .await?;
    let mut client = server.login("daily-loop-player").await?;
    let snapshot = loop {
        if let S2cMsg::TaskSnapshot {
            source_logs,
            source_kill_counts,
            ..
        } = client.receive().await?
        {
            break (source_logs, source_kill_counts);
        }
    };

    // Assert
    anyhow::ensure!(
        server.player_task_source_value("daily-loop-account", "循环任务甲", "Day", "循环活动",)?
            == Some(1),
        "the eighth completed loop task did not persist Day/循环活动=1",
    );
    anyhow::ensure!(
        !snapshot.0.iter().any(|(name, _)| name == "药农之请"),
        "completed herbalist loop retained its source log: {:?}",
        snapshot.0,
    );
    for target in ["黑寡妇", "多目狼蛛", "水蓝妖蛛", "金甲魔蛛"] {
        anyhow::ensure!(
            !snapshot
                .1
                .iter()
                .any(|(name, count)| name == target && *count > 0),
            "completed herbalist loop retained {target} kill count: {:?}",
            snapshot.1,
        );
    }
    server.shutdown().await
}

/// Proves every source 奇石洞 stone-monster gate and the cl=3 reward before
/// restart persistence clears the selected task and all four kill counters.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the headless E2E Chrome CDP browser harness"]
async fn production_daily_loop_stone_monsters_rampant_browser_flatbuffers_e2e() -> Result<()> {
    // Arrange + Act
    let server = run_daily_loop_browser_scenario_from_location(
        "daily-loop-09-stone-monsters-rampant",
        Some(("奇石洞", 1_088, 17_888)),
    )
    .await?;
    let mut client = server.login("daily-loop-player").await?;
    let snapshot = loop {
        if let S2cMsg::TaskSnapshot {
            source_logs,
            source_kill_counts,
            ..
        } = client.receive().await?
        {
            break (source_logs, source_kill_counts);
        }
    };

    // Assert
    anyhow::ensure!(
        server.player_task_source_value("daily-loop-account", "循环任务甲", "Day", "循环活动",)?
            == Some(1),
        "the ninth completed loop task did not persist Day/循环活动=1",
    );
    anyhow::ensure!(
        !snapshot.0.iter().any(|(name, _)| name == "石怪横行"),
        "completed stone-monster loop retained its source log: {:?}",
        snapshot.0,
    );
    for target in ["石藤怪", "山妖", "岩魔", "火岩精"] {
        anyhow::ensure!(
            !snapshot
                .1
                .iter()
                .any(|(name, count)| name == target && *count > 0),
            "completed stone-monster loop retained {target} kill count: {:?}",
            snapshot.1,
        );
    }
    server.shutdown().await
}

/// Proves both source 太湖 poison-frog gates and the cl=3 reward before
/// restart persistence clears the selected task and both kill counters.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the headless E2E Chrome CDP browser harness"]
async fn production_daily_loop_clear_poison_frogs_browser_flatbuffers_e2e() -> Result<()> {
    // Arrange + Act
    let server = run_daily_loop_browser_scenario_from_location(
        "daily-loop-10-clear-poison-frogs",
        Some(("太湖", 5_408, 16_752)),
    )
    .await?;
    let mut client = server.login("daily-loop-player").await?;
    let snapshot = loop {
        if let S2cMsg::TaskSnapshot {
            source_logs,
            source_kill_counts,
            ..
        } = client.receive().await?
        {
            break (source_logs, source_kill_counts);
        }
    };

    // Assert
    anyhow::ensure!(
        server.player_task_source_value("daily-loop-account", "循环任务甲", "Day", "循环活动",)?
            == Some(1),
        "the tenth completed loop task did not persist Day/循环活动=1",
    );
    anyhow::ensure!(
        !snapshot.0.iter().any(|(name, _)| name == "清理毒蛙"),
        "completed poison-frog loop retained its source log: {:?}",
        snapshot.0,
    );
    for target in ["绿毒蛙", "蓝毒蛙"] {
        anyhow::ensure!(
            !snapshot
                .1
                .iter()
                .any(|(name, count)| name == target && *count > 0),
            "completed poison-frog loop retained {target} kill count: {:?}",
            snapshot.1,
        );
    }
    server.shutdown().await
}

/// Proves the source 太湖湖底 water-grass gate and cl=3 reward before restart
/// persistence clears both the selected task and its kill counter.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the headless E2E Chrome CDP browser harness"]
async fn production_daily_loop_fishermens_hardship_browser_flatbuffers_e2e() -> Result<()> {
    // Arrange + Act
    let server = run_daily_loop_browser_scenario_from_location(
        "daily-loop-11-fishermens-hardship",
        Some(("太湖湖底", 9_568, 240)),
    )
    .await?;
    let mut client = server.login("daily-loop-player").await?;
    let snapshot = loop {
        if let S2cMsg::TaskSnapshot {
            source_logs,
            source_kill_counts,
            ..
        } = client.receive().await?
        {
            break (source_logs, source_kill_counts);
        }
    };

    // Assert
    anyhow::ensure!(
        server.player_task_source_value("daily-loop-account", "循环任务甲", "Day", "循环活动",)?
            == Some(1),
        "the eleventh completed loop task did not persist Day/循环活动=1",
    );
    anyhow::ensure!(
        !snapshot.0.iter().any(|(name, _)| name == "渔民之苦"),
        "completed fishermen loop retained its source log: {:?}",
        snapshot.0,
    );
    anyhow::ensure!(
        !snapshot
            .1
            .iter()
            .any(|(name, count)| name == "水草" && *count > 0),
        "completed fishermen loop retained 水草 kill count: {:?}",
        snapshot.1,
    );
    server.shutdown().await
}

/// Proves all four source 武夷山 snake gates and the cl=3 reward before
/// restart persistence clears the selected task and every kill counter.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the headless E2E Chrome CDP browser harness"]
async fn production_daily_loop_snake_calamity_browser_flatbuffers_e2e() -> Result<()> {
    // Arrange + Act
    let server = run_daily_loop_browser_scenario_from_location(
        "daily-loop-12-snake-calamity",
        Some(("武夷山", 7_584, 1_616)),
    )
    .await?;
    let mut client = server.login("daily-loop-player").await?;
    let snapshot = loop {
        if let S2cMsg::TaskSnapshot {
            source_logs,
            source_kill_counts,
            ..
        } = client.receive().await?
        {
            break (source_logs, source_kill_counts);
        }
    };

    // Assert
    anyhow::ensure!(
        server.player_task_source_value("daily-loop-account", "循环任务甲", "Day", "循环活动",)?
            == Some(1),
        "the twelfth completed loop task did not persist Day/循环活动=1",
    );
    anyhow::ensure!(
        !snapshot.0.iter().any(|(name, _)| name == "漫蛇之灾"),
        "completed snake loop retained its source log: {:?}",
        snapshot.0,
    );
    for target in ["眼镜蛇", "蝮蛇", "竹叶青", "蟒蛇王"] {
        anyhow::ensure!(
            !snapshot
                .1
                .iter()
                .any(|(name, count)| name == target && *count > 0),
            "completed snake loop retained {target} kill count: {:?}",
            snapshot.1,
        );
    }
    server.shutdown().await
}

/// Proves all four source 武夷山秘道 skeleton gates and the cl=3 reward before
/// restart persistence clears the selected task and every kill counter.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the headless E2E Chrome CDP browser harness"]
async fn production_daily_loop_haunted_ruins_browser_flatbuffers_e2e() -> Result<()> {
    // Arrange + Act
    let server = run_daily_loop_browser_scenario_from_location(
        "daily-loop-13-haunted-ruins",
        Some(("武夷山秘道", 7_968, 3_344)),
    )
    .await?;
    let mut client = server.login("daily-loop-player").await?;
    let snapshot = loop {
        if let S2cMsg::TaskSnapshot {
            source_logs,
            source_kill_counts,
            ..
        } = client.receive().await?
        {
            break (source_logs, source_kill_counts);
        }
    };

    // Assert
    anyhow::ensure!(
        server.player_task_source_value("daily-loop-account", "循环任务甲", "Day", "循环活动",)?
            == Some(1),
        "the thirteenth completed loop task did not persist Day/循环活动=1",
    );
    anyhow::ensure!(
        !snapshot.0.iter().any(|(name, _)| name == "古迹驱鬼"),
        "completed haunted-ruins loop retained its source log: {:?}",
        snapshot.0,
    );
    for target in ["拾骨骷髅", "流星骷髅", "鬼火骷髅", "暗灵恶骨"] {
        anyhow::ensure!(
            !snapshot
                .1
                .iter()
                .any(|(name, count)| name == target && *count > 0),
            "completed haunted-ruins loop retained {target} kill count: {:?}",
            snapshot.1,
        );
    }
    server.shutdown().await
}

/// Proves the source 江陵府 wolf-dog gate and cl=3 reward before restart
/// persistence clears the selected task and its kill counter.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the headless E2E Chrome CDP browser harness"]
async fn production_daily_loop_dog_demons_browser_flatbuffers_e2e() -> Result<()> {
    // Arrange + Act
    let server = run_daily_loop_browser_scenario_from_location(
        "daily-loop-14-dog-demons",
        Some(("江陵府", 18_983, 15_718)),
    )
    .await?;
    let mut client = server.login("daily-loop-player").await?;
    let snapshot = loop {
        if let S2cMsg::TaskSnapshot {
            source_logs,
            source_kill_counts,
            ..
        } = client.receive().await?
        {
            break (source_logs, source_kill_counts);
        }
    };

    // Assert
    anyhow::ensure!(
        server.player_task_source_value("daily-loop-account", "循环任务甲", "Day", "循环活动",)?
            == Some(1),
        "the fourteenth completed loop task did not persist Day/循环活动=1",
    );
    anyhow::ensure!(
        !snapshot.0.iter().any(|(name, _)| name == "犬妖为祸"),
        "completed dog-demon loop retained its source log: {:?}",
        snapshot.0,
    );
    anyhow::ensure!(
        !snapshot
            .1
            .iter()
            .any(|(name, count)| name == "狼犬妖" && *count > 0),
        "completed dog-demon loop retained 狼犬妖 kill count: {:?}",
        snapshot.1,
    );
    server.shutdown().await
}

/// Proves the source 武陵源 scorpion gate and cl=3 reward before restart
/// persistence clears the selected task and its kill counter.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the headless E2E Chrome CDP browser harness"]
async fn production_daily_loop_scorpion_trouble_browser_flatbuffers_e2e() -> Result<()> {
    // Arrange + Act
    let server = run_daily_loop_browser_scenario_from_location(
        "daily-loop-15-scorpion-trouble",
        Some(("武陵源", 13_664, 5_808)),
    )
    .await?;
    let mut client = server.login("daily-loop-player").await?;
    let snapshot = loop {
        if let S2cMsg::TaskSnapshot {
            source_logs,
            source_kill_counts,
            ..
        } = client.receive().await?
        {
            break (source_logs, source_kill_counts);
        }
    };

    // Assert
    anyhow::ensure!(
        server.player_task_source_value("daily-loop-account", "循环任务甲", "Day", "循环活动",)?
            == Some(1),
        "the fifteenth completed loop task did not persist Day/循环活动=1",
    );
    anyhow::ensure!(
        !snapshot.0.iter().any(|(name, _)| name == "蝎子祸人"),
        "completed scorpion loop retained its source log: {:?}",
        snapshot.0,
    );
    anyhow::ensure!(
        !snapshot
            .1
            .iter()
            .any(|(name, count)| name == "野蝎子" && *count > 0),
        "completed scorpion loop retained 野蝎子 kill count: {:?}",
        snapshot.1,
    );
    server.shutdown().await
}

/// Proves every source 桐柏山 leopard gate and the cl=3 reward before restart
/// persistence clears the selected task and all four kill counters.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the headless E2E Chrome CDP browser harness"]
async fn production_daily_loop_leopard_bandits_browser_flatbuffers_e2e() -> Result<()> {
    // Arrange + Act
    let server = run_daily_loop_browser_scenario_from_location(
        "daily-loop-16-leopard-bandits",
        Some(("桐柏山", 9_280, 14_928)),
    )
    .await?;
    let mut client = server.login("daily-loop-player").await?;
    let snapshot = loop {
        if let S2cMsg::TaskSnapshot {
            source_logs,
            source_kill_counts,
            ..
        } = client.receive().await?
        {
            break (source_logs, source_kill_counts);
        }
    };

    // Assert
    anyhow::ensure!(
        server.player_task_source_value("daily-loop-account", "循环任务甲", "Day", "循环活动",)?
            == Some(1),
        "the sixteenth completed loop task did not persist Day/循环活动=1",
    );
    anyhow::ensure!(
        !snapshot.0.iter().any(|(name, _)| name == "豹众为寇"),
        "completed leopard loop retained its source log: {:?}",
        snapshot.0,
    );
    for target in ["白豹", "黑豹", "影豹", "花斑豹"] {
        anyhow::ensure!(
            !snapshot
                .1
                .iter()
                .any(|(name, count)| name == target && *count > 0),
            "completed leopard loop retained {target} kill count: {:?}",
            snapshot.1,
        );
    }
    server.shutdown().await
}

/// Proves every source 巫山 bear gate and the cl=3 reward before restart
/// persistence clears the selected task and all three kill counters.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the headless E2E Chrome CDP browser harness"]
async fn production_daily_loop_bear_trouble_browser_flatbuffers_e2e() -> Result<()> {
    // Arrange + Act
    let server = run_daily_loop_browser_scenario_from_location(
        "daily-loop-17-bear-trouble",
        Some(("巫山", 15_136, 7_120)),
    )
    .await?;
    let mut client = server.login("daily-loop-player").await?;
    let snapshot = loop {
        if let S2cMsg::TaskSnapshot {
            source_logs,
            source_kill_counts,
            ..
        } = client.receive().await?
        {
            break (source_logs, source_kill_counts);
        }
    };

    // Assert
    anyhow::ensure!(
        server.player_task_source_value("daily-loop-account", "循环任务甲", "Day", "循环活动",)?
            == Some(1),
        "the seventeenth completed loop task did not persist Day/循环活动=1",
    );
    anyhow::ensure!(
        !snapshot.0.iter().any(|(name, _)| name == "熊患之忧"),
        "completed bear loop retained its source log: {:?}",
        snapshot.0,
    );
    for target in ["黑熊", "白熊", "灰熊"] {
        anyhow::ensure!(
            !snapshot
                .1
                .iter()
                .any(|(name, count)| name == target && *count > 0),
            "completed bear loop retained {target} kill count: {:?}",
            snapshot.1,
        );
    }
    server.shutdown().await
}

/// Proves every source 洞庭湖 crocodile gate and the cl=3 reward before
/// restart persistence clears the selected task and all four kill counters.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the headless E2E Chrome CDP browser harness"]
async fn production_daily_loop_crocodile_plague_browser_flatbuffers_e2e() -> Result<()> {
    // Arrange + Act
    let server = run_daily_loop_browser_scenario_from_location(
        "daily-loop-18-crocodile-plague",
        Some(("洞庭湖", 11_872, 9_424)),
    )
    .await?;
    let mut client = server.login("daily-loop-player").await?;
    let snapshot = loop {
        if let S2cMsg::TaskSnapshot {
            source_logs,
            source_kill_counts,
            ..
        } = client.receive().await?
        {
            break (source_logs, source_kill_counts);
        }
    };

    // Assert
    anyhow::ensure!(
        server.player_task_source_value("daily-loop-account", "循环任务甲", "Day", "循环活动",)?
            == Some(1),
        "the eighteenth completed loop task did not persist Day/循环活动=1",
    );
    anyhow::ensure!(
        !snapshot.0.iter().any(|(name, _)| name == "万鳄之覆"),
        "completed crocodile loop retained its source log: {:?}",
        snapshot.0,
    );
    for target in ["猛鳄", "食人鳄", "绿皮鳄", "独角妖鳄"] {
        anyhow::ensure!(
            !snapshot
                .1
                .iter()
                .any(|(name, count)| name == target && *count > 0),
            "completed crocodile loop retained {target} kill count: {:?}",
            snapshot.1,
        );
    }
    server.shutdown().await
}

/// Proves every source 武当山 plant gate and the cl=3 reward before restart
/// persistence clears the selected task and all four kill counters.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the headless E2E Chrome CDP browser harness"]
async fn production_daily_loop_wudang_weeding_browser_flatbuffers_e2e() -> Result<()> {
    // Arrange + Act
    let server = run_daily_loop_browser_scenario_from_location(
        "daily-loop-19-wudang-weeding",
        Some(("武当山", 12_064, 2_288)),
    )
    .await?;
    let mut client = server.login("daily-loop-player").await?;
    let snapshot = loop {
        if let S2cMsg::TaskSnapshot {
            source_logs,
            source_kill_counts,
            ..
        } = client.receive().await?
        {
            break (source_logs, source_kill_counts);
        }
    };

    // Assert
    anyhow::ensure!(
        server.player_task_source_value("daily-loop-account", "循环任务甲", "Day", "循环活动",)?
            == Some(1),
        "the nineteenth completed loop task did not persist Day/循环活动=1",
    );
    anyhow::ensure!(
        !snapshot.0.iter().any(|(name, _)| name == "武当除草"),
        "completed Wudang-weeding loop retained its source log: {:?}",
        snapshot.0,
    );
    for target in ["古木精", "走路草", "麦草精", "野菊精"] {
        anyhow::ensure!(
            !snapshot
                .1
                .iter()
                .any(|(name, count)| name == target && *count > 0),
            "completed Wudang-weeding loop retained {target} kill count: {:?}",
            snapshot.1,
        );
    }
    server.shutdown().await
}

/// Proves both source 衡山 kill gates and the cl=3 reward before restart
/// persistence clears the selected task and both kill counters.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the headless E2E Chrome CDP browser harness"]
async fn production_daily_loop_tiger_clan_confusion_browser_flatbuffers_e2e() -> Result<()> {
    // Arrange + Act
    let server = run_daily_loop_browser_scenario_from_location(
        "daily-loop-20-tiger-clan-confusion",
        Some(("衡山", 3_200, 11_392)),
    )
    .await?;
    let mut client = server.login("daily-loop-player").await?;
    let snapshot = loop {
        if let S2cMsg::TaskSnapshot {
            source_logs,
            source_kill_counts,
            ..
        } = client.receive().await?
        {
            break (source_logs, source_kill_counts);
        }
    };

    // Assert
    anyhow::ensure!(
        server.player_task_source_value("daily-loop-account", "循环任务甲", "Day", "循环活动",)?
            == Some(1),
        "the twentieth completed loop task did not persist Day/循环活动=1",
    );
    anyhow::ensure!(
        !snapshot.0.iter().any(|(name, _)| name == "惑虎一族"),
        "completed tiger-clan loop retained its source log: {:?}",
        snapshot.0,
    );
    for target in ["羊头妖人", "土匪"] {
        anyhow::ensure!(
            !snapshot
                .1
                .iter()
                .any(|(name, count)| name == target && *count > 0),
            "completed tiger-clan loop retained {target} kill count: {:?}",
            snapshot.1,
        );
    }
    server.shutdown().await
}

/// Proves all five source 桐柏山秘道 kill gates and the cl=3 reward before
/// restart persistence clears the selected task and every declared counter.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the headless E2E Chrome CDP browser harness"]
async fn production_daily_loop_traveller_path_browser_flatbuffers_e2e() -> Result<()> {
    // Arrange + Act
    let server = run_daily_loop_browser_scenario_from_location(
        "daily-loop-21-traveller-path",
        Some(("桐柏山秘道", 12_544, 10_048)),
    )
    .await?;
    let mut client = server.login("daily-loop-player").await?;
    let snapshot = loop {
        if let S2cMsg::TaskSnapshot {
            source_logs,
            source_kill_counts,
            ..
        } = client.receive().await?
        {
            break (source_logs, source_kill_counts);
        }
    };

    // Assert
    anyhow::ensure!(
        server.player_task_source_value("daily-loop-account", "循环任务甲", "Day", "循环活动",)?
            == Some(1),
        "the twenty-first completed loop task did not persist Day/循环活动=1",
    );
    anyhow::ensure!(
        !snapshot.0.iter().any(|(name, _)| name == "行者之路"),
        "completed traveller-path loop retained its source log: {:?}",
        snapshot.0,
    );
    for target in ["狼牙猪妖", "白猪妖", "黑猪妖", "黑狼妖", "双斧猪妖"] {
        anyhow::ensure!(
            !snapshot
                .1
                .iter()
                .any(|(name, count)| name == target && *count > 0),
            "completed traveller-path loop retained {target} kill count: {:?}",
            snapshot.1,
        );
    }
    server.shutdown().await
}

/// Proves both source 巫山秘道 elephant kill gates and the cl=3 reward before
/// restart persistence clears the selected task and both declared counters.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the headless E2E Chrome CDP browser harness"]
async fn production_daily_loop_wushan_elephant_extermination_browser_flatbuffers_e2e() -> Result<()>
{
    // Arrange + Act
    let server = run_daily_loop_browser_scenario_from_location(
        "daily-loop-22-wushan-elephant-extermination",
        Some(("巫山秘道", 12_301, 5_673)),
    )
    .await?;
    let mut client = server.login("daily-loop-player").await?;
    let snapshot = loop {
        if let S2cMsg::TaskSnapshot {
            source_logs,
            source_kill_counts,
            ..
        } = client.receive().await?
        {
            break (source_logs, source_kill_counts);
        }
    };

    // Assert
    anyhow::ensure!(
        server.player_task_source_value("daily-loop-account", "循环任务甲", "Day", "循环活动",)?
            == Some(1),
        "the twenty-second completed loop task did not persist Day/循环活动=1",
    );
    anyhow::ensure!(
        !snapshot.0.iter().any(|(name, _)| name == "巫山灭象"),
        "completed elephant-extermination loop retained its source log: {:?}",
        snapshot.0,
    );
    for target in ["石锤象魔", "大力象魔"] {
        anyhow::ensure!(
            !snapshot
                .1
                .iter()
                .any(|(name, count)| name == target && *count > 0),
            "completed elephant-extermination loop retained {target} kill count: {:?}",
            snapshot.1,
        );
    }
    server.shutdown().await
}

/// Proves all four source 洞庭湖底 kill gates and the cl=3 reward before
/// restart persistence clears the selected task and every declared counter.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the headless E2E Chrome CDP browser harness"]
async fn production_daily_loop_dongting_lake_monsters_browser_flatbuffers_e2e() -> Result<()> {
    // Arrange + Act
    let server = run_daily_loop_browser_scenario_from_location(
        "daily-loop-23-dongting-lake-monsters",
        Some(("洞庭湖底", 13_152, 9_712)),
    )
    .await?;
    let mut client = server.login("daily-loop-player").await?;
    let snapshot = loop {
        if let S2cMsg::TaskSnapshot {
            source_logs,
            source_kill_counts,
            ..
        } = client.receive().await?
        {
            break (source_logs, source_kill_counts);
        }
    };

    // Assert
    anyhow::ensure!(
        server.player_task_source_value("daily-loop-account", "循环任务甲", "Day", "循环活动",)?
            == Some(1),
        "the twenty-third completed loop task did not persist Day/循环活动=1",
    );
    anyhow::ensure!(
        !snapshot.0.iter().any(|(name, _)| name == "洞庭湖水怪"),
        "completed lake-monster loop retained its source log: {:?}",
        snapshot.0,
    );
    for target in ["金鱼妖", "青鱼妖", "巡湖虾兵", "绿毛水龟"] {
        anyhow::ensure!(
            !snapshot
                .1
                .iter()
                .any(|(name, count)| name == target && *count > 0),
            "completed lake-monster loop retained {target} kill count: {:?}",
            snapshot.1,
        );
    }
    server.shutdown().await
}

/// Proves all three source 武当山洞 kill gates and the cl=3 reward before
/// restart persistence clears the selected task and every declared counter.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the headless E2E Chrome CDP browser harness"]
async fn production_daily_loop_release_the_dead_browser_flatbuffers_e2e() -> Result<()> {
    // Arrange + Act
    let server = run_daily_loop_browser_scenario_from_location(
        "daily-loop-24-release-the-dead",
        Some(("武当山洞", 12_832, 9_616)),
    )
    .await?;
    let mut client = server.login("daily-loop-player").await?;
    let snapshot = loop {
        if let S2cMsg::TaskSnapshot {
            source_logs,
            source_kill_counts,
            ..
        } = client.receive().await?
        {
            break (source_logs, source_kill_counts);
        }
    };

    // Assert
    anyhow::ensure!(
        server.player_task_source_value("daily-loop-account", "循环任务甲", "Day", "循环活动",)?
            == Some(1),
        "the twenty-fourth completed loop task did not persist Day/循环活动=1",
    );
    anyhow::ensure!(
        !snapshot.0.iter().any(|(name, _)| name == "超度亡灵"),
        "completed release-the-dead loop retained its source log: {:?}",
        snapshot.0,
    );
    for target in ["游魂", "无头行尸", "石化僵尸"] {
        anyhow::ensure!(
            !snapshot
                .1
                .iter()
                .any(|(name, count)| name == target && *count > 0),
            "completed release-the-dead loop retained {target} kill count: {:?}",
            snapshot.1,
        );
    }
    server.shutdown().await
}

/// Proves all four source 衡山山洞 kill gates and the cl=3 reward before
/// restart persistence clears the selected task and every declared counter.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the headless E2E Chrome CDP browser harness"]
async fn production_daily_loop_temper_the_bones_browser_flatbuffers_e2e() -> Result<()> {
    // Arrange + Act
    let server = run_daily_loop_browser_scenario_from_location(
        "daily-loop-25-temper-the-bones",
        Some(("衡山山洞", 12_832, 9_616)),
    )
    .await?;
    let mut client = server.login("daily-loop-player").await?;
    let snapshot = loop {
        if let S2cMsg::TaskSnapshot {
            source_logs,
            source_kill_counts,
            ..
        } = client.receive().await?
        {
            break (source_logs, source_kill_counts);
        }
    };

    // Assert
    anyhow::ensure!(
        server.player_task_source_value("daily-loop-account", "循环任务甲", "Day", "循环活动",)?
            == Some(1),
        "the twenty-fifth completed loop task did not persist Day/循环活动=1",
    );
    anyhow::ensure!(
        !snapshot.0.iter().any(|(name, _)| name == "历精练骨"),
        "completed bone-tempering loop retained its source log: {:?}",
        snapshot.0,
    );
    for target in ["无头战甲魔", "白骨女妖", "石皮鬼煞", "凶鬼屠魔"] {
        anyhow::ensure!(
            !snapshot
                .1
                .iter()
                .any(|(name, count)| name == target && *count > 0),
            "completed bone-tempering loop retained {target} kill count: {:?}",
            snapshot.1,
        );
    }
    server.shutdown().await
}

/// Proves the original shared `Day/循环活动` contract as one browser flow:
/// earn completion ten, claim the separate cl=3 reward exactly once, reject an
/// eleventh task, cross a controlled local calendar day, and accept again.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the headless E2E Chrome CDP browser harness"]
async fn production_daily_loop_shared_limit_special_reward_and_reset_browser_e2e() -> Result<()> {
    // Arrange + Act
    const WORLD: &str = include_str!("../../test-world/tests/fixtures/daily-loop-limit.world.json");
    let server =
        run_daily_loop_browser_scenario_with_world("daily-loop-shared-limit-special-reset", WORLD)
            .await?;
    let mut client = server.login("daily-loop-player").await?;
    let mut task_snapshot = None;
    let mut inventory = None;
    while task_snapshot.is_none() || inventory.is_none() {
        match client.receive().await? {
            S2cMsg::TaskSnapshot {
                records,
                source_logs,
                source_kill_counts,
                ..
            } => task_snapshot = Some((records, source_logs, source_kill_counts)),
            S2cMsg::Inventory { inv, .. } => inventory = Some(inv),
            _ => {}
        }
    }

    // Assert
    let (records, source_logs, source_kill_counts) = task_snapshot.unwrap();
    anyhow::ensure!(
        records.iter().any(|record| {
            record.id == "犬妖为祸"
                && record.status == xlqy3_shared::models::TaskLifecycleStatus::Active
        }),
        "next-day daily-loop task did not survive production restart: {records:?}",
    );
    anyhow::ensure!(
        source_logs
            .iter()
            .any(|(name, step)| name == "犬妖为祸" && *step == 0),
        "next-day source task log did not persist its original AddTaskLog step zero: {source_logs:?}",
    );
    anyhow::ensure!(
        !source_kill_counts
            .iter()
            .any(|(name, count)| name == "狼犬妖" && *count > 0),
        "next-day task inherited the previous day's kills: {source_kill_counts:?}",
    );
    anyhow::ensure!(
        server
            .player_task_source_value("daily-loop-account", "循环任务甲", "Day", "循环活动",)?
            .is_none(),
        "cross-day reset did not erase the complete Day section",
    );
    let inventory = inventory.unwrap();
    let enhancement_gems = inventory
        .bag
        .iter()
        .flatten()
        .filter(|item| item.name == "强化宝石")
        .map(|item| u32::from(item.quantity))
        .sum::<u32>();
    anyhow::ensure!(
        enhancement_gems == 2,
        "cl=3 tenth-completion reward must persist exactly two 强化宝石, got {enhancement_gems}",
    );
    server.shutdown().await
}

/// Runs the deterministic per-HUD contract matrix against a real production
/// server process. The browser uses its declared debug fixture for presentation
/// state while authentication, map entry, clocks and typed network boundaries
/// stay on the production FlatBuffers path.
#[tokio::test]
#[ignore = "requires the Mac Playwright browser harness"]
async fn production_hud_timeline_flatbuffers_e2e() -> Result<()> {
    // Each case group needs its own declarative world (storage slots, cash
    // shop, assistant, quick bars, an NPC shop). XLQY_HUD_WORLD pins one group
    // as before; without it every group runs against a fresh server so a full
    // run covers the whole matrix instead of failing the fixture-bound cases.
    const GROUPS: [(&str, &[&str]); 6] = [
        ("storage", &["storage", "cursor-carried-item"]),
        ("shop", &["cash-shop"]),
        ("assistant", &["assistant-controls"]),
        ("quick-bars", &["base-hud-quick-bars"]),
        ("services", &["cursor-services"]),
        // Every other case runs against the default production world.
        ("", &[]),
    ];
    let pinned_world = std::env::var("XLQY_HUD_WORLD").ok();
    let selected: Vec<String> = std::env::var("XLQY_HUD_CASES")
        .unwrap_or_default()
        .split(',')
        .map(|case| case.trim().to_string())
        .filter(|case| !case.is_empty())
        .collect();
    let output_dir = PathBuf::from(support::browser_env::output_dir(
        "production_hud_timeline_flatbuffers_e2e",
        "artifacts/hud-timeline/latest",
    ));
    if let Some(world) = pinned_world {
        return run_hud_timeline_group(&world, &selected.join(","), &output_dir).await;
    }
    let grouped: Vec<&str> = GROUPS
        .iter()
        .flat_map(|(_, cases)| cases.iter().copied())
        .collect();
    let catalogue = hud_timeline_case_ids()?;
    let mut failures = Vec::new();
    for (world, cases) in GROUPS {
        let mut run: Vec<String> = if world.is_empty() {
            catalogue
                .iter()
                .filter(|case| !grouped.contains(&case.as_str()))
                .cloned()
                .collect()
        } else {
            cases.iter().map(|case| case.to_string()).collect()
        };
        if !selected.is_empty() {
            run.retain(|case| selected.contains(case));
        }
        if run.is_empty() {
            continue;
        }
        let label = if world.is_empty() { "default" } else { world };
        if let Err(error) =
            run_hud_timeline_group(world, &run.join(","), &output_dir.join(label)).await
        {
            failures.push(format!("{label}: {error:#}"));
        }
    }
    anyhow::ensure!(failures.is_empty(), "{}", failures.join("\n\n"));
    Ok(())
}

/// Case ids declared by client/test/hud-timeline/catalog.mjs.
fn hud_timeline_case_ids() -> Result<Vec<String>> {
    let catalog = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../client/test/hud-timeline/catalog.mjs"),
    )?;
    let ids: Vec<String> = catalog
        .lines()
        .filter_map(|line| line.trim_start().strip_prefix("id: '"))
        .filter_map(|rest| rest.split('\'').next())
        .map(str::to_string)
        .collect();
    anyhow::ensure!(!ids.is_empty(), "hud-timeline catalog declares no cases");
    Ok(ids)
}

async fn run_hud_timeline_group(
    world_fixture: &str,
    selected_cases: &str,
    output_dir: &std::path::Path,
) -> Result<()> {
    #[cfg(feature = "test-world-harness")]
    const TASK_WORLD: &str =
        include_str!("../../test-world/tests/fixtures/task-hud-active.world.json");
    #[cfg(feature = "test-world-harness")]
    const ASSISTANT_WORLD: &str =
        include_str!("../../test-world/tests/fixtures/assistant-hud.world.json");
    #[cfg(feature = "test-world-harness")]
    const STORAGE_WORLD: &str =
        include_str!("../../test-world/tests/fixtures/inventory-recovery.world.json");
    #[cfg(feature = "test-world-harness")]
    const SHOP_WORLD: &str =
        include_str!("../../test-world/tests/fixtures/shop-cash-menu.world.json");
    #[cfg(feature = "test-world-harness")]
    const QUICK_BARS_WORLD: &str =
        include_str!("../../test-world/tests/fixtures/hud-quick-bars.world.json");
    #[cfg(feature = "test-world-harness")]
    const SERVICES_WORLD: &str =
        include_str!("../../test-world/tests/fixtures/hud-shop-services.world.json");
    let server = if matches!(
        world_fixture,
        "tasks" | "assistant" | "storage" | "shop" | "quick-bars" | "services"
    ) {
        #[cfg(feature = "test-world-harness")]
        {
            let world = match world_fixture {
                "tasks" => TASK_WORLD,
                "assistant" => ASSISTANT_WORLD,
                "storage" => STORAGE_WORLD,
                "shop" => SHOP_WORLD,
                "quick-bars" => QUICK_BARS_WORLD,
                "services" => SERVICES_WORLD,
                _ => unreachable!(),
            };
            ProductionServer::spawn_with_world(world, TestWorldCredentials::new("dev")).await?
        }
        #[cfg(not(feature = "test-world-harness"))]
        {
            return Err(anyhow!("tasks HUD world requires test-world-harness"));
        }
    } else {
        ProductionServer::spawn().await?
    };
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let pnpm = std::env::var("XLQY_PNPM").unwrap_or_else(|_| "pnpm".into());
    let process = Command::new(pnpm)
        .current_dir(&browser_test_dir)
        .arg("hud-timeline")
        .env("XLQY_REVIEW_URL", review_url)
        .env(
            "XLQY_SERVER_BASE",
            format!("http://{}", server.ws_plain_addr),
        )
        .env(
            "XLQY_SCENARIO_WS_URL",
            format!("ws://{}/ws", server.ws_plain_addr),
        )
        .env(
            "XLQY_SCENARIO_SERVER_HTTP_BASE",
            format!("http://{}", server.ws_plain_addr),
        )
        .env("XLQY_HUD_CASES", selected_cases)
        .env("XLQY_REVIEW_OUTPUT", output_dir)
        .env(
            "XLQY_SCENARIO_ACCOUNT",
            match world_fixture {
                "tasks" => "browser-task-account",
                "storage" => "inventory-account",
                "shop" => "shop-account",
                _ => "browser-hud-account",
            },
        )
        .env(
            "XLQY_SCENARIO_CHAR",
            match world_fixture {
                "tasks" => "任务甲",
                "assistant" => "助手甲",
                "storage" => "背包甲",
                "shop" => "商店甲",
                _ => "界面甲",
            },
        )
        .output()
        .await?;

    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "HUD timeline browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ))
    };
    let shutdown_result = server.shutdown().await;
    browser_result?;
    shutdown_result
}

/// A dedicated Chrome/Pwright journey verifies the source shortcut and chat
/// contract against a real production server process and deterministic HUD
/// quick-bar world. The page itself is still served from the review URL; only
/// gameplay traffic uses this isolated FlatBuffers server.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the Mac Chrome CDP/Pwright browser harness"]
async fn production_hotkeys_chat_browser_flatbuffers_e2e() -> Result<()> {
    const WORLD: &str = include_str!("../../test-world/tests/fixtures/hud-quick-bars.world.json");
    let password = "browser-hotkeys-chat-password";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let public_host = support::browser_env::require("XLQY_E2E_PUBLIC_HOST")?;
    anyhow::ensure!(
        !public_host.trim().is_empty()
            && !public_host.contains("localhost")
            && public_host != "127.0.0.1",
        "XLQY_E2E_PUBLIC_HOST must be a reachable Tailscale MagicDNS host"
    );
    let server_base = format!("http://{public_host}:{}", server.ws_plain_addr.port());
    let ws_url = format!("ws://{public_host}:{}/ws", server.ws_plain_addr.port());
    let output_dir = support::browser_env::output_dir(
        "production_hotkeys_chat_browser_flatbuffers_e2e",
        "artifacts/hotkeys-chat/latest",
    );
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("hotkeys-chat-pwright.sh");
    let asset_base = support::browser_env::static_asset_base(&server_base);
    let game_url = format!(
        "{review_url}?account=browser-hud-account&password={password}&char=%E7%95%8C%E9%9D%A2%E7%94%B2&debug-simulation=1&locale=zh&asset-base={asset_base}&ws-url={ws_url}&server-http-base={server_base}",
    );

    let process = Command::new("zsh")
        .current_dir(&browser_test_dir)
        .arg(script)
        .arg(game_url)
        .arg(output_dir)
        .output()
        .await?;
    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "hotkeys/chat browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ))
    };
    let shutdown_result = server.shutdown().await;
    browser_result?;
    shutdown_result
}

/// A real-pointer browser journey proves that one usable bag stack can move
/// into the HUD quick-item bar, execute through the typed production path,
/// survive reconnect, and return to its original bag slot without loss or
/// duplication.  The declarative world owns the low-thew Arrange state; the
/// browser may not inject inventory or quick-bar state directly.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the Mac Chrome CDP/Pwright browser harness"]
async fn production_quickbar_consumable_browser_flatbuffers_e2e() -> Result<()> {
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/quickbar-consumable.world.json");
    let password = "quickbar-consumable-password";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let public_host = support::browser_env::require("XLQY_E2E_PUBLIC_HOST")?;
    let backend_authority = format!("{public_host}:{}", server.ws_plain_addr.port());
    let output_dir = PathBuf::from(support::browser_env::output_dir(
        "production_quickbar_consumable_browser_flatbuffers_e2e",
        "artifacts/quickbar-consumable/latest",
    ));
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let game_url = format!(
        "{review_url}?account=quickbar-consumable-account&password={password}&char=%E5%BF%AB%E6%8D%B7%E7%89%A9%E5%93%81%E7%94%B2&debug-simulation=1&locale=zh&asset-base={}&ws-url=ws%3A%2F%2F{}%2Fws&server-http-base=http%3A%2F%2F{}",
        support::browser_env::static_asset_base(&format!("http://{}", backend_authority)),
        backend_authority,
        backend_authority
    );
    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("python")
        .arg(browser_test_dir.join("quickbar-pwright.py"))
        .arg("--url")
        .arg(game_url)
        .arg("--account")
        .arg("quickbar-consumable-account")
        .arg("--character")
        .arg("快捷物品甲")
        .arg("--work-dir")
        .arg(output_dir.join("pwright-state"))
        .arg("--out")
        .arg(output_dir.join("report.json"))
        .output()
        .await?;

    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "quick-bar consumable browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ))
    };
    let shutdown_result = server.shutdown().await;
    browser_result?;
    shutdown_result
}

/// A fresh-account matrix proves that every source character choice can enter
/// the world and walk through the ordinary canvas pointer path.  This catches
/// the user-visible "cannot walk" regression at the boundary where it matters:
/// real Chrome input, the production FlatBuffers server, authoritative position
/// changes, and continuously rendered source run/mount frames.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the Mac Chrome CDP/Pwright browser harness"]
async fn production_starter_pointer_movement_browser_flatbuffers_e2e() -> Result<()> {
    let server = ProductionServer::spawn().await?;
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let public_host = support::browser_env::require("XLQY_E2E_PUBLIC_HOST")?;
    anyhow::ensure!(
        !public_host.trim().is_empty()
            && !public_host.contains("localhost")
            && public_host != "127.0.0.1",
        "XLQY_E2E_PUBLIC_HOST must be a reachable Tailscale MagicDNS host"
    );
    let server_base = format!("http://{public_host}:{}", server.ws_plain_addr.port());
    let ws_url = format!("ws://{public_host}:{}/ws", server.ws_plain_addr.port());
    let output_dir = PathBuf::from(support::browser_env::output_dir(
        "production_starter_pointer_movement_browser_flatbuffers_e2e",
        "artifacts/starter-pointer-movement/latest",
    ));
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let asset_base = support::browser_env::static_asset_base(&server_base);
    let game_url = format!(
        "{review_url}?debug-simulation=1&locale=zh&asset-base={asset_base}&ws-url={ws_url}&server-http-base={server_base}",
    );

    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("python")
        .arg(browser_test_dir.join("starter-pwright.py"))
        .arg("--url")
        .arg(game_url)
        .arg("--work-dir")
        .arg(output_dir.join("pwright-state"))
        .arg("--out")
        .arg(output_dir.join("report.json"))
        .output()
        .await?;

    let browser_result = if process.status.success() {
        let report: serde_json::Value =
            serde_json::from_slice(&std::fs::read(output_dir.join("report.json"))?)?;
        anyhow::ensure!(
            report["status"] == "passed",
            "starter browser report did not pass"
        );
        anyhow::ensure!(
            report["cases"]
                .as_array()
                .is_some_and(|cases| cases.len() == 6),
            "starter browser report did not cover all six character choices"
        );
        Ok(())
    } else {
        Err(anyhow!(
            "starter pointer movement browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ))
    };
    let shutdown_result = server.shutdown().await;
    browser_result?;
    shutdown_result
}

/// A declarative character with a source-compatible equipped mount proves the
/// visible Q toggle, HUD state and composed mount sprite, then exercises the
/// authoritative dismount/unequip/reload/reequip/toggle round trip.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the Mac Chrome CDP/Pwright browser harness"]
async fn production_mount_state_browser_flatbuffers_e2e() -> Result<()> {
    const WORLD: &str = include_str!("../../test-world/tests/fixtures/mount-state.world.json");
    let password = "mount-state-password";

    // Arrange
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let output_dir = PathBuf::from(support::browser_env::output_dir(
        "production_mount_state_browser_flatbuffers_e2e",
        "artifacts/mount-state/latest",
    ));
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let game_url = format!(
        "{review_url}?account=mount-state-account&password={password}&char=%E5%9D%90%E9%AA%91%E7%8A%B6%E6%80%81%E7%94%B2&debug-simulation=1&locale=zh&asset-base={}&ws-url=ws%3A%2F%2F{}%2Fws&server-http-base=http%3A%2F%2F{}",
        support::browser_env::static_asset_base(&format!("http://{}", server.ws_plain_addr)),
        server.ws_plain_addr,
        server.ws_plain_addr
    );

    // Act
    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("--with")
        .arg("pillow")
        .arg("python")
        .arg(browser_test_dir.join("mount-state-pwright.py"))
        .arg("--url")
        .arg(game_url)
        .arg("--account")
        .arg("mount-state-account")
        .arg("--character")
        .arg("坐骑状态甲")
        .arg("--work-dir")
        .arg(output_dir.join("pwright-state"))
        .arg("--out")
        .arg(output_dir.join("report.json"))
        .output()
        .await?;

    // Assert
    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "mount-state browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ))
    };
    let shutdown_result = server.shutdown().await;
    browser_result?;
    shutdown_result
}

/// A declarative character at the exact source proficiency boundary proves
/// that the visible life-skill right-click consumes one point, resets mastery,
/// advances the skill and survives a real Chrome reconnect.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the Mac Chrome CDP/Pwright browser harness"]
async fn production_life_skill_upgrade_browser_flatbuffers_e2e() -> Result<()> {
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/life-skill-upgrade.world.json");
    let password = "life-skill-upgrade-password";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let output_dir = PathBuf::from(support::browser_env::output_dir(
        "production_life_skill_upgrade_browser_flatbuffers_e2e",
        "artifacts/life-skill-upgrade/latest",
    ));
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let game_url = format!(
        "{review_url}?account=life-skill-upgrade-account&password={password}&char=%E6%8A%80%E8%83%BD%E7%94%B2&debug-simulation=1&locale=zh&asset-base={}&ws-url=ws%3A%2F%2F{}%2Fws&server-http-base=http%3A%2F%2F{}",
        support::browser_env::static_asset_base(&format!("http://{}", server.ws_plain_addr)),
        server.ws_plain_addr,
        server.ws_plain_addr
    );
    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("python")
        .arg(browser_test_dir.join("life-skill-upgrade-pwright.py"))
        .arg("--url")
        .arg(game_url)
        .arg("--account")
        .arg("life-skill-upgrade-account")
        .arg("--character")
        .arg("技能甲")
        .arg("--work-dir")
        .arg(output_dir.join("pwright-state"))
        .arg("--out")
        .arg(output_dir.join("report.json"))
        .output()
        .await?;

    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "life-skill upgrade browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ))
    };
    let shutdown_result = server.shutdown().await;
    browser_result?;
    shutdown_result
}

/// Two dedicated Chrome tabs prove the source ChatMenu actions and blocked
/// relationship semantics across real FlatBuffers sessions. Pwright owns each
/// tab through its own task-local state directory; no in-app browser or
/// Playwright-created browser is involved.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the Mac Chrome CDP/Pwright browser harness"]
async fn production_chat_social_menu_two_browser_flatbuffers_e2e() -> Result<()> {
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/social-two-nearby.world.json");
    let password = "chat-social-menu-password";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let public_host = support::browser_env::require("XLQY_E2E_PUBLIC_HOST")?;
    anyhow::ensure!(
        !public_host.trim().is_empty()
            && !public_host.contains("localhost")
            && public_host != "127.0.0.1",
        "XLQY_E2E_PUBLIC_HOST must be a reachable Tailscale MagicDNS host"
    );
    let server_base = format!("http://{public_host}:{}", server.ws_plain_addr.port());
    let ws_url = format!("ws://{public_host}:{}/ws", server.ws_plain_addr.port());
    let output_dir = support::browser_env::output_dir(
        "production_chat_social_menu_two_browser_flatbuffers_e2e",
        "artifacts/chat-social-menu/latest",
    );
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("chat-social-menu-pwright.sh");
    // The production server no longer serves static art; a verified serve-lib
    // origin may provide it instead.
    let asset_base = support::browser_env::static_asset_base(&server_base);
    let player_url = |account: &str, character: &str| {
        format!(
            "{review_url}?account={account}&password={password}&char={character}&debug-simulation=1&locale=zh&asset-base={asset_base}&ws-url={ws_url}&server-http-base={server_base}",
        )
    };

    let process = Command::new("zsh")
        .current_dir(&browser_test_dir)
        .arg(script)
        .arg(player_url(
            "browser-social-account-a",
            "%E7%A4%BE%E4%BA%A4%E7%94%B2",
        ))
        .arg(player_url(
            "browser-social-account-b",
            "%E7%A4%BE%E4%BA%A4%E4%B9%99",
        ))
        .arg(output_dir)
        .output()
        .await?;
    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "chat/social menu browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ))
    };
    let shutdown_result = server.shutdown().await;
    browser_result?;
    shutdown_result
}

/// One real browser drives the original TaskLog controls, then the production
/// process is restarted to prove the confirmed reset reached storage rather than
/// only disappearing from the local egui model.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the Mac Playwright browser harness"]
async fn production_task_hud_browser_flatbuffers_e2e() -> Result<()> {
    const WORLD: &str = include_str!("../../test-world/tests/fixtures/task-hud-active.world.json");
    const TASK: &str = "【启缘篇】消灭害虫";
    let password = "browser-task-password";

    // First isolate the production protocol/runtime from the browser renderer.
    // This makes a later browser failure actionable: either the authoritative
    // reset failed here, or the HUD failed to emit/apply the same typed command.
    let probe =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    let mut probe_client = probe.connect().await?;
    probe_client
        .send(C2sMsg::Login {
            account: "browser-task-account".into(),
            password: password.into(),
            version: xlqy3_shared::LOGIN_VERSION,
            client_kind: xlqy3_shared::models::ClientKind::Unspecified,
            locale: Default::default(),
        })
        .await?;
    match probe_client.receive().await? {
        S2cMsg::LoginOk { chars } if chars.iter().any(|entry| entry.name == "任务甲") => {}
        other => return Err(anyhow!("task protocol probe login failed: {other:?}")),
    }
    probe_client
        .send(C2sMsg::SelectChar {
            name: "任务甲".into(),
        })
        .await?;
    let mut entered_map = false;
    let mut revision = None;
    let mut initial_tail_received = false;
    while !entered_map || revision.is_none() || !initial_tail_received {
        match probe_client
            .receive()
            .await
            .map_err(|error| anyhow!("task protocol probe initial snapshot: {error:#}"))?
        {
            S2cMsg::EnterMap { .. } => entered_map = true,
            S2cMsg::TaskSnapshot { records, .. } => {
                revision = records
                    .iter()
                    .find(|record| record.id == TASK)
                    .map(|record| record.revision);
            }
            S2cMsg::FriendList { .. } => initial_tail_received = true,
            _ => {}
        }
    }
    let revision =
        revision.ok_or_else(|| anyhow!("declarative active task missing from protocol probe"))?;
    let reset_command = C2sMsg::TaskCommand {
        task_id: TASK.into(),
        kind: xlqy3_shared::models::TaskCommandKind::Reset,
        expected_revision: revision,
    };
    anyhow::ensure!(
        matches!(
            decode_c2s(&encode_c2s(&reset_command))?,
            C2sMsg::TaskCommand {
                task_id,
                kind: xlqy3_shared::models::TaskCommandKind::Reset,
                expected_revision,
            } if task_id == TASK && expected_revision == revision
        ),
        "task reset command did not survive the generated FlatBuffers round trip"
    );
    probe_client.send(reset_command).await?;
    let mut reset_reason = None;
    let reset_records = loop {
        match probe_client.receive().await.map_err(|error| {
            anyhow!(
                "task protocol probe reset response: {error:#}; observed reason {reset_reason:?}"
            )
        })? {
            S2cMsg::Chat { text, .. } => reset_reason = Some(text),
            S2cMsg::TaskSnapshot { records, .. } => break records,
            _ => {}
        }
    };
    anyhow::ensure!(
        reset_records.iter().any(|record| {
            record.id == TASK
                && record.status == xlqy3_shared::models::TaskLifecycleStatus::Abandoned
        }),
        "direct typed reset did not reach the audited Abandoned lifecycle state; expected revision {revision}, records {reset_records:?}, reason {reset_reason:?}"
    );
    probe.shutdown().await?;

    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("task-browser-e2e.mjs");
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let output_dir = support::browser_env::output_dir(
        "production_task_hud_browser_flatbuffers_e2e",
        "artifacts/task-browser-e2e/latest",
    );
    let pnpm = std::env::var("XLQY_PNPM").unwrap_or_else(|_| "pnpm".into());
    let process = Command::new(pnpm)
        .current_dir(browser_test_dir)
        .arg("exec")
        .arg("node")
        .arg(script)
        .env("XLQY_REVIEW_URL", review_url)
        .env(
            "XLQY_SCENARIO_WS_URL",
            format!("ws://{}/ws", server.ws_plain_addr),
        )
        .env(
            "XLQY_SCENARIO_SERVER_HTTP_BASE",
            format!("http://{}", server.ws_plain_addr),
        )
        .env("XLQY_BROWSER_OUTPUT", output_dir)
        .env("XLQY_ACCOUNT", "browser-task-account")
        .env("XLQY_PASSWORD", password)
        .env("XLQY_CHARACTER", "任务甲")
        .output()
        .await?;
    if !process.status.success() {
        server.shutdown().await?;
        return Err(anyhow!(
            "task browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ));
    }

    let server = server.restart().await?;
    let mut client = server.login("task-player").await?;
    let recovered = client
        .receive_until(|message| matches!(message, S2cMsg::TaskSnapshot { .. }))
        .await?;
    match recovered {
        S2cMsg::TaskSnapshot { records, .. } => {
            anyhow::ensure!(
                records.iter().any(|record| {
                    record.id == TASK
                        && record.status == xlqy3_shared::models::TaskLifecycleStatus::Abandoned
                }),
                "confirmed task reset audit state did not survive production restart"
            );
        }
        _ => unreachable!(),
    }
    server.shutdown().await
}

/// The complete source newbie task is deliberately separate from the TaskLog
/// reset matrix: it starts from an empty declarative character, accepts the
/// task through both NPC dialogue trees, kills the production population,
/// turns in once, rejects a duplicate turn-in, reconnects the browser, then
/// restarts the process to prove the completed lifecycle reached storage.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the Mac Playwright browser harness"]
async fn production_task_kill_lifecycle_browser_flatbuffers_e2e() -> Result<()> {
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/task-hud-lifecycle.world.json");
    const TASK: &str = "【启缘篇】消灭害虫";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("scenario-review/main.mjs");
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let output_dir = support::browser_env::output_dir(
        "production_task_kill_lifecycle_browser_flatbuffers_e2e",
        "artifacts/scenario-review/task-newbie-kill-complete",
    );
    let pnpm = std::env::var("XLQY_PNPM").unwrap_or_else(|_| "pnpm".into());
    let process = Command::new(pnpm)
        .current_dir(&browser_test_dir)
        .arg("exec")
        .arg("node")
        .arg(script)
        .env("XLQY_REVIEW_URL", review_url)
        .env(
            "XLQY_SERVER_BASE",
            format!("http://{}", server.ws_plain_addr),
        )
        .env(
            "XLQY_SCENARIO_WS_URL",
            format!("ws://{}/ws", server.ws_plain_addr),
        )
        .env(
            "XLQY_SCENARIO_SERVER_HTTP_BASE",
            format!("http://{}", server.ws_plain_addr),
        )
        .env("XLQY_SCENARIO_OUTPUT", output_dir)
        .env("XLQY_SCENARIOS", "task-newbie-kill-complete")
        .env("XLQY_SCENARIO_ACCOUNT", "browser-task-lifecycle-account")
        .env("XLQY_SCENARIO_CHAR", "任务闭环甲")
        .env("XLQY_SCENARIO_PROFESSION", "2")
        .output()
        .await?;
    if !process.status.success() {
        server.shutdown().await?;
        return Err(anyhow!(
            "complete task browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ));
    }

    let server = server.restart().await?;
    let mut client = server.login("task-lifecycle-player").await?;
    let recovered = client
        .receive_until(|message| matches!(message, S2cMsg::TaskSnapshot { .. }))
        .await?;
    match recovered {
        S2cMsg::TaskSnapshot { records, .. } => anyhow::ensure!(
            records.iter().any(|record| {
                record.id == TASK
                    && record.status == xlqy3_shared::models::TaskLifecycleStatus::Completed
            }),
            "completed task lifecycle did not survive production restart: {records:?}"
        ),
        _ => unreachable!(),
    }
    server.shutdown().await
}

/// Executes the first complete source Baxian slice: accept the eight-spirit
/// umbrella task, reconcile the Mo brothers through every audited dialogue
/// transition, and naturally unlock the Lan Jia lead. A browser reconnect and
/// production restart prove that none of those task states exist only in UI.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the headless E2E Chrome CDP browser harness"]
async fn production_baxian_first_slice_browser_flatbuffers_e2e() -> Result<()> {
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/main-story-complete.world.json");
    const UMBRELLA_TASK: &str = "【八仙】八仙元神";
    const BROTHERS_TASK: &str = "【八仙】手足情深";
    const LAN_JIA_TASK: &str = "【八仙】寻找蓝迦";
    let world = baxian_first_slice_world(WORLD)?;
    let server =
        ProductionServer::spawn_with_world(&world, TestWorldCredentials::new("dev")).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("scenario-review/baxian.mjs");
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let cdp_url = support::browser_env::require("XLQY_CDP_URL")?;
    let output_dir = support::browser_env::output_dir(
        "production_baxian_first_slice_browser_flatbuffers_e2e",
        "artifacts/scenario-review/baxian/latest",
    );
    let pnpm = std::env::var("XLQY_PNPM").unwrap_or_else(|_| "pnpm".into());
    let process = Command::new(pnpm)
        .current_dir(&browser_test_dir)
        .arg("exec")
        .arg("node")
        .arg(script)
        .env("XLQY_REVIEW_URL", review_url)
        .env("XLQY_CDP_URL", cdp_url)
        .env(
            "XLQY_SERVER_BASE",
            format!("http://{}", server.ws_plain_addr),
        )
        .env(
            "XLQY_SCENARIO_WS_URL",
            format!("ws://{}/ws", server.ws_plain_addr),
        )
        .env(
            "XLQY_SCENARIO_SERVER_HTTP_BASE",
            format!("http://{}", server.ws_plain_addr),
        )
        .env("XLQY_BAXIAN_OUTPUT", output_dir)
        .env("XLQY_SCENARIO_ACCOUNT", "main-story-immortal-account")
        .env("XLQY_SCENARIO_CHAR", "主线仙甲")
        .env("XLQY_SCENARIO_PROFESSION", "2")
        .output()
        .await?;
    if !process.status.success() {
        server.shutdown().await?;
        return Err(anyhow!(
            "Baxian first-slice browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ));
    }

    let server = server.restart().await?;
    let mut client = server.login("main-story-immortal-player").await?;
    let mut records = None;
    let mut inventory = None;
    while records.is_none() || inventory.is_none() {
        match client.receive().await? {
            S2cMsg::TaskSnapshot {
                records: snapshot, ..
            } => records = Some(snapshot),
            S2cMsg::Inventory { inv, .. } => inventory = Some(inv),
            _ => {}
        }
    }
    let records = records.expect("task snapshot captured");
    anyhow::ensure!(
        records.iter().any(|record| {
            record.id == UMBRELLA_TASK
                && record.status == xlqy3_shared::models::TaskLifecycleStatus::Active
        }),
        "active Baxian umbrella task did not survive production restart: {records:?}"
    );
    anyhow::ensure!(
        records.iter().any(|record| {
            record.id == BROTHERS_TASK
                && record.status == xlqy3_shared::models::TaskLifecycleStatus::Completed
        }),
        "completed Mo-brothers task did not survive production restart: {records:?}"
    );
    anyhow::ensure!(
        records.iter().any(|record| {
            record.id == LAN_JIA_TASK
                && record.status == xlqy3_shared::models::TaskLifecycleStatus::Active
        }),
        "active Lan Jia task did not survive production restart: {records:?}"
    );
    let inventory = inventory.expect("inventory snapshot captured");
    anyhow::ensure!(
        inventory
            .bag
            .iter()
            .flatten()
            .any(|item| item.name == "莫再提的信物" && item.quantity >= 1),
        "Lan Jia lead persisted without 莫再提的信物: {:?}",
        inventory.bag
    );
    server.shutdown().await
}

/// Continues from the separately proven first source slice and completes every
/// remaining Baxian branch in one durable browser session: all twenty task
/// records, all eight naturally produced spirit items, and the female source
/// reward `缘启之戒`. The final NPC exchange must consume every spirit, and a
/// production restart must preserve the completed graph and ring.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the headless E2E Chrome CDP browser harness"]
async fn production_baxian_complete_browser_flatbuffers_e2e() -> Result<()> {
    // Arrange
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/main-story-complete.world.json");
    const COMPLETED_TASKS: [&str; 20] = [
        "【八仙】八仙元神",
        "【八仙】手足情深",
        "【八仙】寻找蓝迦",
        "【八仙】罪魁木魈",
        "【八仙】寻找钟兴",
        "【八仙】断水流",
        "【八仙】杀死猪精",
        "【八仙】拜访无师通",
        "【八仙】无师自通",
        "【八仙】白牡丹",
        "【八仙】洞宾指剑",
        "【八仙】古岩精",
        "【八仙】少林叛僧",
        "【八仙】贪婪的叛僧",
        "【八仙】尚书大人",
        "【八仙】缉捕凶徒",
        "【八仙】帮助赵大妈",
        "【八仙】回复尚书",
        "【八仙】金仆一",
        "【八仙】采和归元",
    ];
    const SPIRITS: [&str; 8] = [
        "铁拐李元神",
        "汉钟离元神",
        "张果老元神",
        "吕洞宾元神",
        "何仙姑元神",
        "蓝采和元神",
        "韩湘子元神",
        "曹国舅元神",
    ];
    let world = baxian_after_first_slice_world(WORLD)?;
    let server =
        ProductionServer::spawn_with_world(&world, TestWorldCredentials::new("dev")).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("scenario-review/baxian-full.mjs");
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let cdp_url = support::browser_env::require("XLQY_CDP_URL")?;
    let output_dir = support::browser_env::output_dir(
        "production_baxian_complete_browser_flatbuffers_e2e",
        "artifacts/scenario-review/baxian-full/latest",
    );
    let pnpm = std::env::var("XLQY_PNPM").unwrap_or_else(|_| "pnpm".into());

    // Act
    let process = Command::new(pnpm)
        .current_dir(&browser_test_dir)
        .arg("exec")
        .arg("node")
        .arg(script)
        .env("XLQY_REVIEW_URL", review_url)
        .env("XLQY_CDP_URL", cdp_url)
        .env(
            "XLQY_SERVER_BASE",
            format!("http://{}", server.ws_plain_addr),
        )
        .env(
            "XLQY_SCENARIO_WS_URL",
            format!("ws://{}/ws", server.ws_plain_addr),
        )
        .env(
            "XLQY_SCENARIO_SERVER_HTTP_BASE",
            format!("http://{}", server.ws_plain_addr),
        )
        .env("XLQY_BAXIAN_FULL_OUTPUT", output_dir)
        .env("XLQY_SCENARIO_ACCOUNT", "main-story-immortal-account")
        .env("XLQY_SCENARIO_CHAR", "主线仙甲")
        .env("XLQY_SCENARIO_PROFESSION", "2")
        .output()
        .await?;
    if !process.status.success() {
        server.shutdown().await?;
        return Err(anyhow!(
            "complete Baxian browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ));
    }

    let server = server.restart().await?;
    let mut client = server.login("main-story-immortal-player").await?;
    let mut records = None;
    let mut inventory = None;
    while records.is_none() || inventory.is_none() {
        match client.receive().await? {
            S2cMsg::TaskSnapshot {
                records: snapshot, ..
            } => records = Some(snapshot),
            S2cMsg::Inventory { inv, .. } => inventory = Some(inv),
            _ => {}
        }
    }

    // Assert
    let records = records.expect("complete Baxian task snapshot captured");
    for task_id in COMPLETED_TASKS {
        anyhow::ensure!(
            records.iter().any(|record| {
                record.id == task_id
                    && record.status == xlqy3_shared::models::TaskLifecycleStatus::Completed
            }),
            "complete Baxian task {task_id} did not survive production restart: {records:?}"
        );
    }
    let inventory = inventory.expect("complete Baxian inventory snapshot captured");
    anyhow::ensure!(
        inventory
            .bag
            .iter()
            .flatten()
            .any(|item| item.name == "缘启之戒" && item.quantity >= 1),
        "female Baxian reward ring did not survive production restart: {:?}",
        inventory.bag
    );
    for spirit in SPIRITS {
        anyhow::ensure!(
            !inventory
                .bag
                .iter()
                .flatten()
                .any(|item| item.name == spirit && item.quantity > 0),
            "Baxian final exchange left unconsumed spirit {spirit}: {:?}",
            inventory.bag
        );
    }
    server.shutdown().await
}

/// Consecutive source interactions with the same NPC must remain independent:
/// finishing the pollen turn-in closes its capability, updates the durable
/// task variable, and the very next TalkToNpc must start the food-search
/// dialogue rather than silently accepting an interaction with no response.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_main_story_consecutive_npc_talks_reopen_source_dialogue() -> Result<()> {
    use xlqy3_shared::models::{DialogueNodeKind, DialogueResponseKind};

    // Arrange
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/main-story-subdue-flower.world.json");
    const NPC_ID: &str = "entity/npc-spawn/华东/仙霞岭/010";
    let mut world: serde_json::Value = serde_json::from_str(WORLD)?;
    world["accounts"][0]["characters"][0]["bag"]
        .as_array_mut()
        .context("main-story immortal bag must be an array")?
        .push(serde_json::json!({"slot": 1, "item": "粉红色花粉", "quantity": 1}));
    let world = serde_json::to_string(&world)?;
    let server =
        ProductionServer::spawn_with_world(&world, TestWorldCredentials::new("dev")).await?;
    let mut client = server.login("main-story-immortal-player").await?;

    // Act: deliver the pollen through the original first source line.
    client
        .send(C2sMsg::TalkToNpc {
            npc_id: NPC_ID.into(),
        })
        .await?;
    let (interaction_id, node_id) = match client
        .receive_until(|message| {
            matches!(
                message,
                S2cMsg::DialogueNode {
                    kind: DialogueNodeKind::Line,
                    text,
                    requires_response: true,
                    ..
                } if text == "这下太好了,终于可以除去这些妖怪了！"
            )
        })
        .await?
    {
        S2cMsg::DialogueNode {
            interaction_id,
            node_id,
            ..
        } => (interaction_id, node_id),
        _ => unreachable!(),
    };
    client
        .send(C2sMsg::DialogueResponse {
            interaction_id,
            node_id,
            kind: DialogueResponseKind::Continue,
            choice_id: String::new(),
            input_value: String::new(),
        })
        .await?;
    match client
        .receive_until(|message| {
            matches!(
                message,
                S2cMsg::TaskSnapshot { records, .. }
                    if records.iter().any(|record| record.id == "收服花魔" && record.step == 1)
            )
        })
        .await?
    {
        S2cMsg::TaskSnapshot { records, .. } => anyhow::ensure!(
            records.iter().any(|record| {
                record.id == "收服花魔"
                    && record.status == xlqy3_shared::models::TaskLifecycleStatus::Active
                    && record.step == 1
            }),
            "pollen delivery did not advance 收服花魔 to source step one: {records:?}"
        ),
        _ => unreachable!(),
    }

    // Act: talk again immediately after the committed task snapshot.
    client
        .send(C2sMsg::TalkToNpc {
            npc_id: NPC_ID.into(),
        })
        .await?;
    let reopened = client
        .receive_until_with_timeout(std::time::Duration::from_secs(5), |message| {
            matches!(message, S2cMsg::DialogueNode { .. })
        })
        .await?;

    // Assert
    match reopened {
        S2cMsg::DialogueNode {
            kind,
            speaker,
            text,
            requires_response,
            ..
        } => anyhow::ensure!(
            kind == DialogueNodeKind::Line
                && speaker == "主角"
                && text == "看你挺痛苦的样子！"
                && requires_response,
            "second 苦道人 talk returned the wrong source node: {kind:?}/{speaker}/{text}"
        ),
        _ => unreachable!(),
    }
    server.shutdown().await
}

/// One focused source-main-story slice uses the headless E2E Chrome CDP profile
/// and Pwright to kill both production monsters, pick up both real floor
/// drops, complete every 苦道人 dialogue, and unlock the next task. The
/// authoritative task lifecycle is then re-read through FlatBuffers after a
/// production process restart so a DOM-only or screenshot-only pass cannot
/// hide a persistence regression.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP and Pwright"]
async fn production_main_story_subdue_flower_pwright_flatbuffers_e2e() -> Result<()> {
    // Arrange
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/main-story-subdue-flower.world.json");
    let bind_ip = support::browser_env::require("XLQY_E2E_BIND_IP")?;
    let bind_ip: std::net::IpAddr = bind_ip
        .parse()
        .context("XLQY_E2E_BIND_IP must be an IP address")?;
    anyhow::ensure!(
        !bind_ip.is_loopback() && !bind_ip.is_unspecified(),
        "XLQY_E2E_BIND_IP must be a reachable Tailscale address, not {bind_ip}"
    );
    let world = main_story_profession_mount_world_with_power(WORLD, true)?;
    let server =
        ProductionServer::spawn_with_world(&world, TestWorldCredentials::new("dev")).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("main-story-kill-pwright.py");
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let public_host = support::browser_env::require("XLQY_E2E_PUBLIC_HOST")?;
    let output_dir = support::browser_env::output_dir(
        "production_main_story_subdue_flower_pwright_flatbuffers_e2e",
        "artifacts/pwright/main-story-subdue-flower/latest",
    );
    let work_dir = support::browser_env::work_dir(
        "production_main_story_subdue_flower_pwright_flatbuffers_e2e",
        "artifacts/pwright/main-story-subdue-flower/work",
    );
    let backend_url = format!("http://{public_host}:{}", server.ws_plain_addr.port());
    let ws_url = format!("ws://{public_host}:{}/ws", server.ws_plain_addr.port());

    // Act
    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("python")
        .arg(script)
        .arg("--base-url")
        .arg(review_url)
        .arg("--backend-url")
        .arg(backend_url)
        .arg("--ws-url")
        .arg(ws_url)
        .arg("--work-dir")
        .arg(work_dir)
        .arg("--out")
        .arg(output_dir)
        .output()
        .await?;
    if !process.status.success() {
        server.shutdown().await?;
        return Err(anyhow!(
            "main-story subdue-flower Pwright E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ));
    }

    // Assert
    let server = server.restart().await?;
    let mut client = server.login("main-story-immortal-player").await?;
    let recovered = client
        .receive_until(|message| matches!(message, S2cMsg::TaskSnapshot { .. }))
        .await?;
    match recovered {
        S2cMsg::TaskSnapshot { records, .. } => {
            anyhow::ensure!(
                records.iter().any(|record| {
                    record.id == "收服花魔"
                        && record.status == xlqy3_shared::models::TaskLifecycleStatus::Completed
                }),
                "completed 收服花魔 did not survive production restart: {records:?}"
            );
            anyhow::ensure!(
                records.iter().any(|record| {
                    record.id == "月光宝盒"
                        && record.status == xlqy3_shared::models::TaskLifecycleStatus::Active
                        && record.step == 0
                }),
                "active 月光宝盒 step zero did not survive production restart: {records:?}"
            );
        }
        _ => unreachable!(),
    }
    server.shutdown().await
}

/// Starts the complete-main-story harness through the original 韩闯 dialogue.
/// This first slice proves the dedicated controller/report boundary and the
/// two-persona world; later arc slices extend the same durable characters.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the Mac Playwright browser harness"]
async fn production_main_story_prologue_browser_flatbuffers_e2e() -> Result<()> {
    const FULL_WORLD: &str =
        include_str!("../../test-world/tests/fixtures/main-story-complete.world.json");
    const XIANXIA_LETTER_CHECKPOINT_WORLD: &str =
        include_str!("../../test-world/tests/fixtures/main-story-xianxia-letter.world.json");
    const SUBDUE_FLOWER_CHECKPOINT_WORLD: &str =
        include_str!("../../test-world/tests/fixtures/main-story-subdue-flower.world.json");
    const MOON_BOX_CHECKPOINT_WORLD: &str =
        include_str!("../../test-world/tests/fixtures/main-story-moon-box.world.json");
    const MOON_BOX_COMBAT_CHECKPOINT_WORLD: &str =
        include_str!("../../test-world/tests/fixtures/main-story-moon-box-combat.world.json");
    const XIANZHEN_CONCERN_CHECKPOINT_WORLD: &str =
        include_str!("../../test-world/tests/fixtures/main-story-xianzhen-concern.world.json");
    const WASH_HEART_CHECKPOINT_WORLD: &str =
        include_str!("../../test-world/tests/fixtures/main-story-wash-heart.world.json");
    const WASH_HEART_AFTER_EAST_SHI_CHECKPOINT_WORLD: &str = include_str!(
        "../../test-world/tests/fixtures/main-story-wash-heart-after-east-shi.world.json"
    );
    const WASH_HEART_AFTER_LOST_PACKAGE_CHECKPOINT_WORLD: &str = include_str!(
        "../../test-world/tests/fixtures/main-story-wash-heart-after-lost-package.world.json"
    );
    const WASH_HEART_GOAT_WOOL_CHECKPOINT_WORLD: &str =
        include_str!("../../test-world/tests/fixtures/main-story-wash-heart-goat-wool.world.json");
    const WASH_HEART_MANTIS_EGGS_CHECKPOINT_WORLD: &str = include_str!(
        "../../test-world/tests/fixtures/main-story-wash-heart-mantis-eggs.world.json"
    );
    const WASH_HEART_FLOWER_BUTTERFLIES_CHECKPOINT_WORLD: &str = include_str!(
        "../../test-world/tests/fixtures/main-story-wash-heart-flower-butterflies.world.json"
    );
    const WASH_HEART_BEAST_KING_CHECKPOINT_WORLD: &str =
        include_str!("../../test-world/tests/fixtures/main-story-wash-heart-beast-king.world.json");
    const WASH_HEART_READY_FOR_LIU_CHECKPOINT_WORLD: &str = include_str!(
        "../../test-world/tests/fixtures/main-story-wash-heart-ready-for-liu.world.json"
    );
    const LIU_COURTYARD_CHECKPOINT_WORLD: &str =
        include_str!("../../test-world/tests/fixtures/main-story-liu-courtyard.world.json");
    const LIU_COURTYARD_CANDLE_CHECKPOINT_WORLD: &str =
        include_str!("../../test-world/tests/fixtures/main-story-liu-courtyard-candle.world.json");
    const PAINTED_BOAT_TOKEN_CHECKPOINT_WORLD: &str =
        include_str!("../../test-world/tests/fixtures/main-story-painted-boat-token.world.json");
    const LINGYIN_MONK_CHECKPOINT_WORLD: &str =
        include_str!("../../test-world/tests/fixtures/main-story-lingyin-monk.world.json");
    let checkpoint = std::env::var("XLQY_MAIN_STORY_CHECKPOINT").unwrap_or_default();
    let wash_heart_butterfly_probe_checkpoint_world = (checkpoint == "10-butterfly-probe")
        .then(|| {
            let mut world: serde_json::Value =
                serde_json::from_str(WASH_HEART_MANTIS_EGGS_CHECKPOINT_WORLD)?;
            let accounts = world
                .get_mut("accounts")
                .and_then(serde_json::Value::as_array_mut)
                .ok_or_else(|| anyhow!("butterfly probe checkpoint has no accounts"))?;
            let character = accounts
                .iter_mut()
                .flat_map(|account| {
                    account
                        .get_mut("characters")
                        .and_then(serde_json::Value::as_array_mut)
                        .into_iter()
                        .flatten()
                })
                .find(|character| {
                    character.get("name").and_then(serde_json::Value::as_str) == Some("主线仙甲")
                })
                .ok_or_else(|| anyhow!("butterfly probe checkpoint is missing 主线仙甲"))?;
            character["location"] = serde_json::json!({
                "map": "杭州城",
                "x": 21_792,
                "y": 1_936
            });
            let bag = character
                .get_mut("bag")
                .and_then(serde_json::Value::as_array_mut)
                .ok_or_else(|| anyhow!("butterfly probe checkpoint bag is absent"))?;
            let powder = bag
                .iter_mut()
                .find(|entry| {
                    entry.get("item").and_then(serde_json::Value::as_str) == Some("蝴蝶粉末")
                })
                .ok_or_else(|| anyhow!("butterfly probe checkpoint has no 蝴蝶粉末"))?;
            powder["quantity"] = serde_json::json!(4);
            bag.retain(|entry| {
                entry.get("item").and_then(serde_json::Value::as_str) != Some("螳螂卵")
            });
            bag.push(serde_json::json!({
                "slot": 7,
                "item": "螳螂卵",
                "quantity": 4
            }));
            Ok::<String, anyhow::Error>(serde_json::to_string(&world)?)
        })
        .transpose()?;
    let taihu_monsters_checkpoint = checkpoint == "21-taihu-monsters";
    let autumn_letters_after_wang_checkpoint = checkpoint == "22-autumn-letters-after-wang";
    let autumn_letters_after_red_leaf_checkpoint = checkpoint == "22-autumn-letters-after-red-leaf";
    let autumn_letters_after_zhao_checkpoint = checkpoint == "22-autumn-letters-after-zhao";
    let autumn_letters_after_yuanyuan_checkpoint = checkpoint == "22-autumn-letters-after-yuanyuan";
    let autumn_letters_after_lang_checkpoint = checkpoint == "22-autumn-letters-after-lang";
    let autumn_letters_after_moyun_checkpoint = checkpoint == "22-autumn-letters-after-moyun";
    let autumn_letters_after_fang_zhu_checkpoint = checkpoint == "22-autumn-letters-after-fang-zhu";
    let autumn_letters_checkpoint = checkpoint == "22-autumn-letters"
        || autumn_letters_after_fang_zhu_checkpoint
        || autumn_letters_after_wang_checkpoint
        || autumn_letters_after_red_leaf_checkpoint
        || autumn_letters_after_zhao_checkpoint
        || autumn_letters_after_yuanyuan_checkpoint
        || autumn_letters_after_lang_checkpoint
        || autumn_letters_after_moyun_checkpoint;
    let ten_tombs_checkpoint = checkpoint == "24-ten-tombs";
    let taigong_fishing_checkpoint = checkpoint == "23-taigong-fishing" || ten_tombs_checkpoint;
    let post_autumn_checkpoint = autumn_letters_checkpoint || taigong_fishing_checkpoint;
    let post_taihu_checkpoint = taihu_monsters_checkpoint || post_autumn_checkpoint;
    let golden_checkpoint =
        matches!(checkpoint.as_str(), "20-golden-start" | "20-golden-box") || post_taihu_checkpoint;
    let wind_bandit_checkpoint_world = (checkpoint == "18-combat"
        || checkpoint == "18-route"
        || checkpoint == "18-chapter"
        || checkpoint == "18-post-wind"
        || checkpoint == "18-post-southern-ring"
        || checkpoint == "18-jade-route"
        || checkpoint == "18-jade-bat"
        || checkpoint == "18-jade-bat-dense"
        || checkpoint == "18-jade-fan"
        || checkpoint == "18-jade-fan-turn-in"
        || checkpoint == "19-demon-seed-start"
        || checkpoint == "19-demon-seed-item-use"
        || checkpoint == "19-demon-seed-gate"
        || checkpoint == "19-demon-seed-combat"
        || checkpoint == "19-demon-seed-crafting"
        || golden_checkpoint
        || checkpoint == "18-secret-nav"
        || checkpoint == "18-secret-drop")
        .then(|| {
            if taigong_fishing_checkpoint {
                main_story_taigong_fishing_checkpoint_world(LINGYIN_MONK_CHECKPOINT_WORLD)
            } else if autumn_letters_after_moyun_checkpoint {
                main_story_autumn_letters_after_moyun_checkpoint_world(
                    LINGYIN_MONK_CHECKPOINT_WORLD,
                )
            } else if autumn_letters_after_lang_checkpoint {
                main_story_autumn_letters_after_lang_checkpoint_world(LINGYIN_MONK_CHECKPOINT_WORLD)
            } else if autumn_letters_after_yuanyuan_checkpoint {
                main_story_autumn_letters_after_yuanyuan_checkpoint_world(
                    LINGYIN_MONK_CHECKPOINT_WORLD,
                )
            } else if autumn_letters_after_zhao_checkpoint {
                main_story_autumn_letters_after_zhao_checkpoint_world(LINGYIN_MONK_CHECKPOINT_WORLD)
            } else if autumn_letters_after_red_leaf_checkpoint {
                main_story_autumn_letters_after_red_leaf_checkpoint_world(
                    LINGYIN_MONK_CHECKPOINT_WORLD,
                )
            } else if autumn_letters_after_wang_checkpoint {
                main_story_autumn_letters_after_wang_checkpoint_world(LINGYIN_MONK_CHECKPOINT_WORLD)
            } else if autumn_letters_after_fang_zhu_checkpoint {
                main_story_autumn_letters_after_fang_zhu_checkpoint_world(
                    LINGYIN_MONK_CHECKPOINT_WORLD,
                )
            } else if autumn_letters_checkpoint {
                main_story_autumn_letters_checkpoint_world(LINGYIN_MONK_CHECKPOINT_WORLD)
            } else if taihu_monsters_checkpoint {
                main_story_taihu_monsters_checkpoint_world(LINGYIN_MONK_CHECKPOINT_WORLD)
            } else if checkpoint == "20-golden-box" {
                main_story_golden_box_checkpoint_world(LINGYIN_MONK_CHECKPOINT_WORLD)
            } else if checkpoint == "20-golden-start" {
                main_story_golden_start_checkpoint_world(LINGYIN_MONK_CHECKPOINT_WORLD)
            } else if checkpoint == "19-demon-seed-crafting" {
                main_story_demon_seed_crafting_checkpoint_world(LINGYIN_MONK_CHECKPOINT_WORLD)
            } else if checkpoint == "19-demon-seed-gate" || checkpoint == "19-demon-seed-combat" {
                main_story_demon_seed_gate_checkpoint_world(LINGYIN_MONK_CHECKPOINT_WORLD)
            } else if checkpoint == "19-demon-seed-item-use" {
                main_story_demon_seed_item_use_checkpoint_world(LINGYIN_MONK_CHECKPOINT_WORLD)
            } else if checkpoint == "19-demon-seed-start" {
                main_story_demon_seed_start_checkpoint_world(LINGYIN_MONK_CHECKPOINT_WORLD)
            } else if checkpoint == "18-jade-fan-turn-in" {
                main_story_jade_fan_turn_in_checkpoint_world(LINGYIN_MONK_CHECKPOINT_WORLD)
            } else if checkpoint == "18-jade-fan" {
                main_story_jade_fan_checkpoint_world(LINGYIN_MONK_CHECKPOINT_WORLD)
            } else if checkpoint == "18-jade-bat-dense" {
                main_story_jade_bat_dense_checkpoint_world(LINGYIN_MONK_CHECKPOINT_WORLD)
            } else if checkpoint == "18-jade-bat" {
                main_story_jade_bat_checkpoint_world(LINGYIN_MONK_CHECKPOINT_WORLD)
            } else if checkpoint == "18-jade-route" {
                main_story_jade_route_checkpoint_world(LINGYIN_MONK_CHECKPOINT_WORLD)
            } else if checkpoint == "18-post-southern-ring" {
                main_story_post_southern_ring_checkpoint_world(LINGYIN_MONK_CHECKPOINT_WORLD)
            } else if checkpoint == "18-secret-nav" {
                main_story_secret_navigation_checkpoint_world(LINGYIN_MONK_CHECKPOINT_WORLD)
            } else if checkpoint == "18-secret-drop" {
                main_story_secret_drop_checkpoint_world(LINGYIN_MONK_CHECKPOINT_WORLD)
            } else if checkpoint == "18-post-wind" {
                main_story_post_wind_checkpoint_world(LINGYIN_MONK_CHECKPOINT_WORLD)
            } else {
                main_story_wind_bandit_checkpoint_world(
                    LINGYIN_MONK_CHECKPOINT_WORLD,
                    checkpoint == "18-route",
                )
            }
        })
        .transpose()?;
    let world_source = match checkpoint.as_str() {
        "1" => XIANXIA_LETTER_CHECKPOINT_WORLD,
        "2" => SUBDUE_FLOWER_CHECKPOINT_WORLD,
        "3" => MOON_BOX_CHECKPOINT_WORLD,
        "4" => XIANZHEN_CONCERN_CHECKPOINT_WORLD,
        "5" => MOON_BOX_COMBAT_CHECKPOINT_WORLD,
        "6" => WASH_HEART_CHECKPOINT_WORLD,
        "7" => WASH_HEART_AFTER_EAST_SHI_CHECKPOINT_WORLD,
        "8" => WASH_HEART_AFTER_LOST_PACKAGE_CHECKPOINT_WORLD,
        "9" => WASH_HEART_GOAT_WOOL_CHECKPOINT_WORLD,
        "10" => WASH_HEART_MANTIS_EGGS_CHECKPOINT_WORLD,
        "10-butterfly-probe" => wash_heart_butterfly_probe_checkpoint_world
            .as_deref()
            .ok_or_else(|| anyhow!("missing butterfly probe checkpoint world"))?,
        "11" => WASH_HEART_FLOWER_BUTTERFLIES_CHECKPOINT_WORLD,
        "12" => WASH_HEART_BEAST_KING_CHECKPOINT_WORLD,
        "13" => WASH_HEART_READY_FOR_LIU_CHECKPOINT_WORLD,
        "14" => LIU_COURTYARD_CHECKPOINT_WORLD,
        "15" => LIU_COURTYARD_CANDLE_CHECKPOINT_WORLD,
        "16" => LIU_COURTYARD_CANDLE_CHECKPOINT_WORLD,
        "16-route" => PAINTED_BOAT_TOKEN_CHECKPOINT_WORLD,
        "17" => LINGYIN_MONK_CHECKPOINT_WORLD,
        // Checkpoint 18 intentionally starts from the last audited pre-Lingyin
        // state. The controller must complete 灵隐妖僧 through formal gameplay
        // before 释武尊 can offer 仁心之祸; no fixture-only task transition is
        // substituted for that chapter boundary.
        "18" => LINGYIN_MONK_CHECKPOINT_WORLD,
        "18-combat" => wind_bandit_checkpoint_world
            .as_deref()
            .ok_or_else(|| anyhow!("missing wind-bandit checkpoint world"))?,
        "18-route" => wind_bandit_checkpoint_world
            .as_deref()
            .ok_or_else(|| anyhow!("missing wind-bandit route checkpoint world"))?,
        "18-chapter" => wind_bandit_checkpoint_world
            .as_deref()
            .ok_or_else(|| anyhow!("missing wind-bandit chapter checkpoint world"))?,
        "18-post-wind" => wind_bandit_checkpoint_world
            .as_deref()
            .ok_or_else(|| anyhow!("missing post-wind checkpoint world"))?,
        "18-post-southern-ring" => wind_bandit_checkpoint_world
            .as_deref()
            .ok_or_else(|| anyhow!("missing post-southern-ring checkpoint world"))?,
        "18-jade-route" => wind_bandit_checkpoint_world
            .as_deref()
            .ok_or_else(|| anyhow!("missing jade-route checkpoint world"))?,
        "18-jade-bat" => wind_bandit_checkpoint_world
            .as_deref()
            .ok_or_else(|| anyhow!("missing jade-bat checkpoint world"))?,
        "18-jade-bat-dense" => wind_bandit_checkpoint_world
            .as_deref()
            .ok_or_else(|| anyhow!("missing dense jade-bat checkpoint world"))?,
        "18-jade-fan" => wind_bandit_checkpoint_world
            .as_deref()
            .ok_or_else(|| anyhow!("missing jade-fan checkpoint world"))?,
        "18-jade-fan-turn-in" => wind_bandit_checkpoint_world
            .as_deref()
            .ok_or_else(|| anyhow!("missing jade-fan turn-in checkpoint world"))?,
        "19-demon-seed-start" => wind_bandit_checkpoint_world
            .as_deref()
            .ok_or_else(|| anyhow!("missing demon-seed start checkpoint world"))?,
        "19-demon-seed-item-use" => wind_bandit_checkpoint_world
            .as_deref()
            .ok_or_else(|| anyhow!("missing demon-seed item-use checkpoint world"))?,
        "19-demon-seed-gate" => wind_bandit_checkpoint_world
            .as_deref()
            .ok_or_else(|| anyhow!("missing demon-seed gate checkpoint world"))?,
        "19-demon-seed-combat" => wind_bandit_checkpoint_world
            .as_deref()
            .ok_or_else(|| anyhow!("missing demon-seed combat checkpoint world"))?,
        "19-demon-seed-crafting" => wind_bandit_checkpoint_world
            .as_deref()
            .ok_or_else(|| anyhow!("missing demon-seed crafting checkpoint world"))?,
        "20-golden-start" => wind_bandit_checkpoint_world
            .as_deref()
            .ok_or_else(|| anyhow!("missing golden start checkpoint world"))?,
        "20-golden-box" => wind_bandit_checkpoint_world
            .as_deref()
            .ok_or_else(|| anyhow!("missing golden box checkpoint world"))?,
        "21-taihu-monsters" => wind_bandit_checkpoint_world
            .as_deref()
            .ok_or_else(|| anyhow!("missing Taihu-monsters checkpoint world"))?,
        "22-autumn-letters" => wind_bandit_checkpoint_world
            .as_deref()
            .ok_or_else(|| anyhow!("missing autumn-letters checkpoint world"))?,
        "22-autumn-letters-after-fang-zhu" => wind_bandit_checkpoint_world
            .as_deref()
            .ok_or_else(|| anyhow!("missing post-Fang-Zhu autumn-letters checkpoint world"))?,
        "22-autumn-letters-after-wang" => wind_bandit_checkpoint_world
            .as_deref()
            .ok_or_else(|| anyhow!("missing post-Wang autumn-letters checkpoint world"))?,
        "22-autumn-letters-after-red-leaf" => wind_bandit_checkpoint_world
            .as_deref()
            .ok_or_else(|| anyhow!("missing post-red-leaf autumn-letters checkpoint world"))?,
        "22-autumn-letters-after-zhao" => wind_bandit_checkpoint_world
            .as_deref()
            .ok_or_else(|| anyhow!("missing post-Zhao autumn-letters checkpoint world"))?,
        "22-autumn-letters-after-yuanyuan" => wind_bandit_checkpoint_world
            .as_deref()
            .ok_or_else(|| anyhow!("missing post-Yuanyuan autumn-letters checkpoint world"))?,
        "22-autumn-letters-after-lang" => wind_bandit_checkpoint_world
            .as_deref()
            .ok_or_else(|| anyhow!("missing post-Lang autumn-letters checkpoint world"))?,
        "22-autumn-letters-after-moyun" => wind_bandit_checkpoint_world
            .as_deref()
            .ok_or_else(|| anyhow!("missing post-Moyun autumn-letters checkpoint world"))?,
        "23-taigong-fishing" => wind_bandit_checkpoint_world
            .as_deref()
            .ok_or_else(|| anyhow!("missing Taigong-fishing checkpoint world"))?,
        "24-ten-tombs" => wind_bandit_checkpoint_world
            .as_deref()
            .ok_or_else(|| anyhow!("missing Ten-tombs checkpoint world"))?,
        "18-secret-nav" => wind_bandit_checkpoint_world
            .as_deref()
            .ok_or_else(|| anyhow!("missing secret-navigation checkpoint world"))?,
        "18-secret-drop" => wind_bandit_checkpoint_world
            .as_deref()
            .ok_or_else(|| anyhow!("missing secret-drop checkpoint world"))?,
        _ => FULL_WORLD,
    };
    let world_source = main_story_profession_mount_world_with_power(
        world_source,
        !matches!(checkpoint.as_str(), "" | "0"),
    )?;
    let world_source = if matches!(checkpoint.as_str(), "" | "0") {
        main_story_prologue_quiet_clock_world(&world_source)?
    } else {
        world_source
    };
    let server =
        ProductionServer::spawn_with_world(&world_source, TestWorldCredentials::new("dev")).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("scenario-review/main-story.mjs");
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let public_host = support::browser_env::require("XLQY_E2E_PUBLIC_HOST")?;
    anyhow::ensure!(
        !public_host.trim().is_empty()
            && !public_host.contains("localhost")
            && public_host != "127.0.0.1",
        "XLQY_E2E_PUBLIC_HOST must be a reachable Tailscale MagicDNS host"
    );
    let server_base = format!("http://{public_host}:{}", server.ws_plain_addr.port());
    let scenario_ws_url = format!("ws://{public_host}:{}/ws", server.ws_plain_addr.port());
    let output_dir = support::browser_env::output_dir(
        "production_main_story_prologue_browser_flatbuffers_e2e",
        "artifacts/scenario-review/main-story/prologue",
    );
    let pnpm = std::env::var("XLQY_PNPM").unwrap_or_else(|_| "pnpm".into());
    let process = Command::new(pnpm)
        .current_dir(&browser_test_dir)
        .arg("exec")
        .arg("node")
        .arg(script)
        .env("XLQY_REVIEW_URL", review_url)
        .env("XLQY_SERVER_BASE", &server_base)
        .env("XLQY_SCENARIO_ASSET_BASE", support::browser_env::static_asset_base(&server_base))
        .env("XLQY_SCENARIO_WS_URL", scenario_ws_url)
        .env("XLQY_SCENARIO_SERVER_HTTP_BASE", server_base)
        .env("XLQY_MAIN_STORY_OUTPUT", output_dir)
        .env(
            "XLQY_MAIN_STORY_SCENARIOS",
            match checkpoint.as_str() {
                "1" => "main-story-10-xianxia-letter-turn-in",
                "2" => "main-story-11-subdue-flower-demon",
                "3" => "main-story-12-moon-box",
                "4" => "main-story-13-xianzhen-concern",
                "5" => "main-story-12-moon-box",
                "6" => "main-story-14-wash-heart",
                "7" => "main-story-14-wash-heart",
                "8" => "main-story-14-wash-heart",
                "9" => "main-story-14-wash-heart",
                "10" => "main-story-14-wash-heart",
                "10-butterfly-probe" => "main-story-14-butterfly-dismount-probe",
                "11" => "main-story-14-wash-heart",
                "12" => "main-story-14-wash-heart",
                "13" => "main-story-14-wash-heart",
                "14" => "main-story-15-liu-courtyard",
                "15" => "main-story-15-liu-courtyard",
                "16" => "main-story-16-hangzhou-painted-boat",
                "16-route" => "main-story-16-hangzhou-painted-boat",
                "17" => "main-story-17-lingyin-evil-monk",
                "18" => "main-story-18-kindness-calamity",
                "18-combat" => "main-story-18-wind-bandit-combat",
                "18-route" => "main-story-18-wind-bandit-route",
                "18-chapter" => "main-story-18-kindness-calamity",
                "18-post-wind" => "main-story-18-kindness-calamity",
                "18-post-southern-ring" => "main-story-18-kindness-calamity",
                "18-jade-route" => "main-story-18-jade-fan",
                "18-jade-bat" => "main-story-18-jade-fan",
                "18-jade-bat-dense" => "main-story-18-jade-fan",
                "18-jade-fan" => "main-story-18-jade-fan",
                "18-jade-fan-turn-in" => "main-story-18-jade-fan",
                "19-demon-seed-start" => "main-story-19-demon-seed-start",
                "19-demon-seed-item-use" => "main-story-19-demon-seed-start",
                "19-demon-seed-gate" => "main-story-19-demon-seed-start",
                "19-demon-seed-combat" => "main-story-19-demon-seed-combat",
                "19-demon-seed-crafting" => "main-story-19-demon-seed-crafting",
                "20-golden-start" => "main-story-20-golden-start",
                "20-golden-box" => "main-story-20-golden-box",
                "21-taihu-monsters" => "main-story-21-taihu-monsters",
                "22-autumn-letters" => "main-story-22-autumn-letters",
                "22-autumn-letters-after-fang-zhu" => {
                    "main-story-22-autumn-letters-after-fang-zhu"
                }
                "22-autumn-letters-after-wang" => {
                    "main-story-22-autumn-letters-after-wang"
                }
                "22-autumn-letters-after-red-leaf" => {
                    "main-story-22-autumn-letters-after-red-leaf"
                }
                "22-autumn-letters-after-zhao" => {
                    "main-story-22-autumn-letters-after-zhao"
                }
                "22-autumn-letters-after-yuanyuan" => {
                    "main-story-22-autumn-letters-after-yuanyuan"
                }
                "22-autumn-letters-after-lang" => {
                    "main-story-22-autumn-letters-after-lang"
                }
                "22-autumn-letters-after-moyun" => {
                    "main-story-22-autumn-letters-after-moyun"
                }
                "23-taigong-fishing" => {
                    "main-story-22-demon-shared-catchup,main-story-23-taigong-wine,main-story-23-qinghuo-male,main-story-23-qinghuo-female,main-story-23-moon-male-ingredients,main-story-23-moon-female-ingredients,main-story-23-moon-male-blend,main-story-23-moon-female-blend,main-story-23-moon-male-turn-in,main-story-23-moon-female-turn-in"
                }
                "24-ten-tombs" => {
                    "main-story-22-demon-shared-catchup,main-story-23-taigong-wine,main-story-23-qinghuo-male,main-story-23-qinghuo-female,main-story-23-moon-male-ingredients,main-story-23-moon-female-ingredients,main-story-23-moon-male-blend,main-story-23-moon-female-blend,main-story-23-moon-male-turn-in,main-story-23-moon-female-turn-in,main-story-24-ten-tombs"
                }
                "18-secret-nav" => "main-story-28-southern-ring",
                "18-secret-drop" => "main-story-28-southern-ring",
                _ => "main-story-01-prologue-start,main-story-02-catch-pheasant,main-story-03-river-east-lion,main-story-04-zhu-ni-robbed-drops,main-story-05-zhu-ni-turn-in,main-story-06-healing-materials,main-story-07-trade-yunnan-medicine,main-story-08-deliver-yunnan-medicine,main-story-09-receive-xianxia-letter,main-story-10-xianxia-letter-turn-in,main-story-11-subdue-flower-demon,main-story-12-moon-box,main-story-13-xianzhen-concern",
            },
        )
        .env("XLQY_SCENARIO_ACCOUNT", "main-story-immortal-account")
        .env("XLQY_SCENARIO_CHAR", "主线仙甲")
        .env("XLQY_SCENARIO_PROFESSION", "2")
        .output()
        .await?;
    if !process.status.success() {
        server.shutdown().await?;
        return Err(anyhow!(
            "main-story prologue browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ));
    }

    let server = server.restart().await?;
    let mut client = server.login("main-story-immortal-player").await?;
    let recovered = client
        .receive_until(|message| matches!(message, S2cMsg::TaskSnapshot { .. }))
        .await?;
    match recovered {
        S2cMsg::TaskSnapshot {
            records,
            objectives,
            ..
        } => {
            anyhow::ensure!(
                records.iter().any(|record| {
                    record.id == "仙侣起程"
                        && record.status == xlqy3_shared::models::TaskLifecycleStatus::Completed
                }),
                "completed 仙侣起程 did not survive production restart: {records:?}"
            );
            anyhow::ensure!(
                records.iter().any(|record| {
                    record.id == "捕捉山鸡"
                        && record.status == xlqy3_shared::models::TaskLifecycleStatus::Completed
                }),
                "completed 捕捉山鸡 did not survive production restart: {records:?}"
            );
            anyhow::ensure!(
                records.iter().any(|record| {
                    record.id == "河东母狮"
                        && record.status == xlqy3_shared::models::TaskLifecycleStatus::Completed
                }),
                "completed 河东母狮 did not survive production restart: {records:?}"
            );
            anyhow::ensure!(
                records.iter().any(|record| {
                    record.id == "朱妮被劫"
                        && record.status == xlqy3_shared::models::TaskLifecycleStatus::Completed
                }),
                "completed 朱妮被劫 did not survive production restart: {records:?}"
            );
            anyhow::ensure!(
                records.iter().any(|record| {
                    record.id == "治伤白药"
                        && record.status == xlqy3_shared::models::TaskLifecycleStatus::Completed
                }),
                "completed 治伤白药 did not survive production restart: {records:?}"
            );
            if checkpoint == "1"
                || checkpoint == "2"
                || checkpoint == "3"
                || checkpoint == "4"
                || checkpoint == "5"
                || checkpoint == "6"
                || checkpoint == "7"
                || checkpoint == "8"
                || checkpoint == "9"
                || checkpoint == "10"
                || checkpoint == "11"
                || checkpoint == "12"
                || checkpoint == "13"
                || checkpoint == "14"
                || checkpoint == "15"
                || checkpoint == "16"
                || checkpoint == "16-route"
                || checkpoint == "17"
                || checkpoint == "18"
                || checkpoint == "18-chapter"
                || checkpoint == "18-post-wind"
                || checkpoint == "18-post-southern-ring"
                || checkpoint == "18-jade-route"
                || checkpoint == "18-jade-bat"
                || checkpoint == "18-jade-bat-dense"
                || checkpoint == "18-jade-fan"
                || checkpoint == "18-jade-fan-turn-in"
                || checkpoint == "19-demon-seed-start"
                || checkpoint == "19-demon-seed-item-use"
                || checkpoint == "19-demon-seed-gate"
                || checkpoint == "19-demon-seed-combat"
                || checkpoint == "19-demon-seed-crafting"
                || golden_checkpoint
                || checkpoint == "18-secret-nav"
                || checkpoint == "18-secret-drop"
            {
                anyhow::ensure!(
                    records.iter().any(|record| {
                        record.id == "仙霞接人"
                            && record.status == xlqy3_shared::models::TaskLifecycleStatus::Completed
                    }),
                    "completed 仙霞接人 did not survive production restart: {records:?}"
                );
                if checkpoint == "1" {
                    anyhow::ensure!(
                        records.iter().any(|record| {
                            record.id == "收服花魔"
                                && record.status
                                    == xlqy3_shared::models::TaskLifecycleStatus::Active
                                && record.step == 0
                        }),
                        "active 收服花魔 did not survive production restart: {records:?}"
                    );
                    anyhow::ensure!(
                        objectives.iter().any(|objective| {
                            objective.task_id == "收服花魔"
                                && objective.target == "粉红色花粉"
                                && objective.required == 1
                                && objective.progress == 0
                                && !objective.complete
                        }),
                        "收服花魔 objective did not survive production restart: {objectives:?}"
                    );
                } else if checkpoint == "2" {
                    anyhow::ensure!(
                        records.iter().any(|record| {
                            record.id == "收服花魔"
                                && record.status
                                    == xlqy3_shared::models::TaskLifecycleStatus::Completed
                        }),
                        "completed 收服花魔 did not survive production restart: {records:?}"
                    );
                    anyhow::ensure!(
                        records.iter().any(|record| {
                            record.id == "月光宝盒"
                                && record.status
                                    == xlqy3_shared::models::TaskLifecycleStatus::Active
                                && record.step == 0
                        }),
                        "active 月光宝盒 did not survive production restart: {records:?}"
                    );
                } else if checkpoint == "3" || checkpoint == "5" {
                    anyhow::ensure!(
                        records.iter().any(|record| {
                            record.id == "收服花魔"
                                && record.status
                                    == xlqy3_shared::models::TaskLifecycleStatus::Completed
                        }),
                        "completed 收服花魔 did not survive production restart: {records:?}"
                    );
                    anyhow::ensure!(
                        records.iter().any(|record| {
                            record.id == "月光宝盒"
                                && record.status
                                    == xlqy3_shared::models::TaskLifecycleStatus::Completed
                        }),
                        "completed 月光宝盒 did not survive production restart: {records:?}"
                    );
                    anyhow::ensure!(
                        records.iter().any(|record| {
                            record.id == "弦真之虑"
                                && record.status
                                    == xlqy3_shared::models::TaskLifecycleStatus::Active
                                && record.step == 0
                        }),
                        "active 弦真之虑 did not survive production restart: {records:?}"
                    );
                } else if checkpoint == "4" {
                    anyhow::ensure!(
                        records.iter().any(|record| {
                            record.id == "月光宝盒"
                                && record.status
                                    == xlqy3_shared::models::TaskLifecycleStatus::Completed
                        }),
                        "completed 月光宝盒 did not survive production restart: {records:?}"
                    );
                    anyhow::ensure!(
                        records.iter().any(|record| {
                            record.id == "弦真之虑"
                                && record.status
                                    == xlqy3_shared::models::TaskLifecycleStatus::Completed
                        }),
                        "completed 弦真之虑 did not survive production restart: {records:?}"
                    );
                    anyhow::ensure!(
                        records.iter().any(|record| {
                            record.id == "洗心先贤"
                                && record.status
                                    == xlqy3_shared::models::TaskLifecycleStatus::Active
                                && record.step == 1
                        }),
                        "active 洗心先贤 did not survive production restart: {records:?}"
                    );
                } else {
                    for task_id in [
                        "收服花魔",
                        "月光宝盒",
                        "弦真之虑",
                        "【启缘篇】东施借镜",
                        "【启缘篇】失而复得",
                        "【启缘篇】情定终生",
                        "【启缘篇】手足情深",
                        "【启缘篇】搜集羊毛",
                        "【启缘篇】救死扶伤",
                        "【启缘篇】消灭害虫",
                        "【启缘篇】清除隐患",
                        "【启缘篇】红蚂蚁粉",
                        "【启缘篇】行侠仗义",
                        "【启缘篇】送桂花糕",
                        "洗心先贤",
                    ] {
                        anyhow::ensure!(
                            records.iter().any(|record| {
                                record.id == task_id
                                    && record.status
                                        == xlqy3_shared::models::TaskLifecycleStatus::Completed
                            }),
                            "completed {task_id} did not survive production restart: {records:?}"
                        );
                    }
                    if checkpoint == "14"
                        || checkpoint == "15"
                        || checkpoint == "16"
                        || checkpoint == "16-route"
                        || checkpoint == "17"
                        || checkpoint == "18"
                        || checkpoint == "18-combat"
                        || checkpoint == "18-route"
                        || checkpoint == "18-chapter"
                        || checkpoint == "18-post-wind"
                        || checkpoint == "18-post-southern-ring"
                        || checkpoint == "18-jade-route"
                        || checkpoint == "18-jade-bat"
                        || checkpoint == "18-jade-bat-dense"
                        || checkpoint == "18-jade-fan"
                        || checkpoint == "18-jade-fan-turn-in"
                        || checkpoint == "19-demon-seed-start"
                        || checkpoint == "19-demon-seed-item-use"
                        || checkpoint == "19-demon-seed-gate"
                        || checkpoint == "19-demon-seed-combat"
                        || checkpoint == "19-demon-seed-crafting"
                        || golden_checkpoint
                        || checkpoint == "18-secret-nav"
                        || checkpoint == "18-secret-drop"
                    {
                        anyhow::ensure!(
                            records.iter().any(|record| {
                                record.id == "柳家大院"
                                    && record.status
                                        == xlqy3_shared::models::TaskLifecycleStatus::Completed
                            }),
                            "completed 柳家大院 did not survive production restart: {records:?}"
                        );
                        if checkpoint == "16"
                            || checkpoint == "16-route"
                            || checkpoint == "17"
                            || checkpoint == "18"
                            || checkpoint == "18-combat"
                            || checkpoint == "18-route"
                            || checkpoint == "18-chapter"
                            || checkpoint == "18-post-wind"
                            || checkpoint == "18-post-southern-ring"
                            || checkpoint == "18-jade-route"
                            || checkpoint == "18-jade-bat"
                            || checkpoint == "18-jade-bat-dense"
                            || checkpoint == "18-jade-fan"
                            || checkpoint == "18-jade-fan-turn-in"
                            || checkpoint == "19-demon-seed-start"
                            || checkpoint == "19-demon-seed-item-use"
                            || checkpoint == "19-demon-seed-gate"
                            || checkpoint == "19-demon-seed-combat"
                            || checkpoint == "19-demon-seed-crafting"
                            || golden_checkpoint
                            || checkpoint == "18-secret-nav"
                            || checkpoint == "18-secret-drop"
                        {
                            anyhow::ensure!(
                                records.iter().any(|record| {
                                    record.id == "杭州画舫"
                                        && record.status
                                            == xlqy3_shared::models::TaskLifecycleStatus::Completed
                                }),
                                "completed 杭州画舫 did not survive production restart: {records:?}"
                            );
                            if checkpoint == "17"
                                || checkpoint == "18"
                                || checkpoint == "18-combat"
                                || checkpoint == "18-route"
                                || checkpoint == "18-chapter"
                                || checkpoint == "18-post-wind"
                                || checkpoint == "18-post-southern-ring"
                                || checkpoint == "18-jade-route"
                                || checkpoint == "18-jade-bat"
                                || checkpoint == "18-jade-bat-dense"
                                || checkpoint == "18-jade-fan"
                                || checkpoint == "18-jade-fan-turn-in"
                                || checkpoint == "19-demon-seed-start"
                                || checkpoint == "19-demon-seed-item-use"
                                || checkpoint == "19-demon-seed-gate"
                                || checkpoint == "19-demon-seed-combat"
                                || checkpoint == "19-demon-seed-crafting"
                                || golden_checkpoint
                                || checkpoint == "18-secret-nav"
                                || checkpoint == "18-secret-drop"
                            {
                                anyhow::ensure!(
                                    records.iter().any(|record| {
                                        record.id == "灵隐妖僧"
                                            && record.status
                                                == xlqy3_shared::models::TaskLifecycleStatus::Completed
                                    }),
                                    "completed 灵隐妖僧 did not survive production restart: {records:?}"
                                );
                                if checkpoint == "18"
                                    || checkpoint == "18-chapter"
                                    || checkpoint == "18-post-wind"
                                    || checkpoint == "18-post-southern-ring"
                                    || checkpoint == "18-jade-route"
                                    || checkpoint == "18-jade-bat"
                                    || checkpoint == "18-jade-bat-dense"
                                    || checkpoint == "18-jade-fan"
                                    || checkpoint == "18-jade-fan-turn-in"
                                    || checkpoint == "19-demon-seed-start"
                                    || checkpoint == "19-demon-seed-item-use"
                                    || checkpoint == "19-demon-seed-gate"
                                    || checkpoint == "19-demon-seed-combat"
                                    || checkpoint == "19-demon-seed-crafting"
                                    || golden_checkpoint
                                {
                                    for task_id in ["元元师太", "红叶剑客", "奇人丑丑", "仁心之祸"]
                                    {
                                        anyhow::ensure!(
                                            records.iter().any(|record| {
                                                record.id == task_id
                                                    && record.status
                                                        == xlqy3_shared::models::TaskLifecycleStatus::Completed
                                            }),
                                            "completed {task_id} did not survive production restart: {records:?}"
                                        );
                                    }
                                    if checkpoint == "18-post-southern-ring"
                                        || checkpoint == "18-jade-route"
                                        || checkpoint == "18-jade-bat"
                                        || checkpoint == "18-jade-bat-dense"
                                        || checkpoint == "18-jade-fan"
                                        || checkpoint == "18-jade-fan-turn-in"
                                        || checkpoint == "19-demon-seed-start"
                                        || checkpoint == "19-demon-seed-item-use"
                                        || checkpoint == "19-demon-seed-gate"
                                        || checkpoint == "19-demon-seed-combat"
                                        || checkpoint == "19-demon-seed-crafting"
                                        || golden_checkpoint
                                    {
                                        anyhow::ensure!(
                                            records.iter().any(|record| {
                                                record.id == "南湘之戒"
                                                    && record.status
                                                        == xlqy3_shared::models::TaskLifecycleStatus::Completed
                                            }),
                                            "completed 南湘之戒 did not survive production restart: {records:?}"
                                        );
                                    }
                                    if checkpoint == "18-jade-route"
                                        || checkpoint == "18-jade-bat"
                                        || checkpoint == "18-jade-bat-dense"
                                        || checkpoint == "18-jade-fan"
                                        || checkpoint == "18-jade-fan-turn-in"
                                        || checkpoint == "19-demon-seed-start"
                                        || checkpoint == "19-demon-seed-item-use"
                                        || checkpoint == "19-demon-seed-gate"
                                        || checkpoint == "19-demon-seed-combat"
                                        || checkpoint == "19-demon-seed-crafting"
                                        || golden_checkpoint
                                    {
                                        anyhow::ensure!(
                                            records.iter().any(|record| {
                                                record.id == "玉剑青桐"
                                                    && record.status
                                                        == xlqy3_shared::models::TaskLifecycleStatus::Completed
                                            }),
                                            "completed 玉剑青桐 did not survive production restart: {records:?}"
                                        );
                                        if checkpoint == "19-demon-seed-start"
                                            || checkpoint == "19-demon-seed-item-use"
                                            || checkpoint == "19-demon-seed-gate"
                                        {
                                            anyhow::ensure!(
                                                records.iter().any(|record| {
                                                    record.id == "魔种初踪"
                                                        && record.status
                                                            == xlqy3_shared::models::TaskLifecycleStatus::Active
                                                        && record.step == 2
                                                }),
                                                "active 魔种初踪 step two did not survive production restart: {records:?}"
                                            );
                                            anyhow::ensure!(
                                                objectives.iter().any(|objective| {
                                                    objective.task_id == "魔种初踪"
                                                        && objective.target == "魔界守门犬"
                                                        && objective.required == 2
                                                        && objective.progress == 0
                                                        && !objective.complete
                                                }),
                                                "魔种初踪守门犬 objective did not survive production restart: {objectives:?}"
                                            );
                                        } else if checkpoint == "19-demon-seed-combat" {
                                            anyhow::ensure!(
                                                records.iter().any(|record| {
                                                    record.id == "魔种初踪"
                                                        && record.status
                                                            == xlqy3_shared::models::TaskLifecycleStatus::Active
                                                        && record.step == 4
                                                }),
                                                "active 魔种初踪 step four did not survive production restart: {records:?}"
                                            );
                                            anyhow::ensure!(
                                                objectives.iter().any(|objective| {
                                                    objective.task_id == "魔种初踪"
                                                        && objective.target == "香皂"
                                                        && objective.required == 1
                                                        && objective.progress == 0
                                                        && !objective.complete
                                                }),
                                                "魔种初踪香皂 objective did not survive production restart: {objectives:?}"
                                            );
                                        } else if checkpoint == "19-demon-seed-crafting"
                                            || golden_checkpoint
                                        {
                                            anyhow::ensure!(
                                                records.iter().any(|record| {
                                                    record.id == "魔种初踪"
                                                        && record.status
                                                            == xlqy3_shared::models::TaskLifecycleStatus::Completed
                                                }),
                                                "completed 魔种初踪 did not survive production restart: {records:?}"
                                            );
                                            anyhow::ensure!(
                                                !objectives.iter().any(|objective| {
                                                    objective.task_id == "魔种初踪"
                                                }),
                                                "completed 魔种初踪 retained active objectives after production restart: {objectives:?}"
                                            );
                                            if checkpoint == "20-golden-start" {
                                                anyhow::ensure!(
                                                    records.iter().any(|record| {
                                                        record.id == "黄金玲珑"
                                                            && record.status
                                                                == xlqy3_shared::models::TaskLifecycleStatus::Active
                                                            && record.step == 1
                                                    }),
                                                    "active 黄金玲珑 step one did not survive production restart: {records:?}"
                                                );
                                            } else if checkpoint == "20-golden-box"
                                                || post_taihu_checkpoint
                                            {
                                                anyhow::ensure!(
                                                    records.iter().any(|record| {
                                                        record.id == "黄金玲珑"
                                                            && record.status
                                                                == xlqy3_shared::models::TaskLifecycleStatus::Completed
                                                            && record.step == 4
                                                    }),
                                                    "completed 黄金玲珑 step four did not survive production restart: {records:?}"
                                                );
                                                anyhow::ensure!(
                                                    !objectives.iter().any(|objective| {
                                                        objective.task_id == "黄金玲珑"
                                                    }),
                                                    "黄金玲珑 step four retained active objectives after production restart: {objectives:?}"
                                                );
                                                if post_taihu_checkpoint {
                                                    anyhow::ensure!(
                                                        records.iter().any(|record| {
                                                            record.id == "太湖妖怪"
                                                                && record.status
                                                                    == xlqy3_shared::models::TaskLifecycleStatus::Completed
                                                                && record.step == 2
                                                        }),
                                                        "completed 太湖妖怪 step two did not survive production restart: {records:?}"
                                                    );
                                                    anyhow::ensure!(
                                                        !objectives.iter().any(|objective| {
                                                            objective.task_id == "太湖妖怪"
                                                        }),
                                                        "completed 太湖妖怪 retained active objectives after production restart: {objectives:?}"
                                                    );
                                                    if post_autumn_checkpoint {
                                                        anyhow::ensure!(
                                                            records.iter().any(|record| {
                                                                record.id == "秋风鸿雁"
                                                                    && record.status
                                                                        == xlqy3_shared::models::TaskLifecycleStatus::Completed
                                                                    && record.step == 14
                                                            }),
                                                            "completed 秋风鸿雁 step fourteen did not survive production restart: {records:?}"
                                                        );
                                                        anyhow::ensure!(
                                                            !objectives.iter().any(|objective| {
                                                                objective.task_id == "秋风鸿雁"
                                                            }),
                                                            "completed 秋风鸿雁 retained active objectives after production restart: {objectives:?}"
                                                        );
                                                        if taigong_fishing_checkpoint {
                                                            anyhow::ensure!(
                                                                records.iter().any(|record| {
                                                                    record.id == "太公垂钓"
                                                                        && record.status
                                                                            == xlqy3_shared::models::TaskLifecycleStatus::Completed
                                                                        && record.step == 3
                                                                }),
                                                                "completed 太公垂钓 step three did not survive production restart: {records:?}"
                                                            );
                                                            anyhow::ensure!(
                                                                !objectives.iter().any(|objective| {
                                                                    objective.task_id == "太公垂钓"
                                                                }),
                                                                "completed 太公垂钓 retained active objectives after production restart: {objectives:?}"
                                                            );
                                                            for task_id in ["青炔火玉", "风花雪月"]
                                                            {
                                                                anyhow::ensure!(
                                                                    records.iter().any(|record| {
                                                                        record.id == task_id
                                                                            && record.status
                                                                                == xlqy3_shared::models::TaskLifecycleStatus::Completed
                                                                    }),
                                                                    "completed {task_id} did not survive production restart: {records:?}"
                                                                );
                                                            }
                                                            anyhow::ensure!(
                                                                records.iter().any(|record| {
                                                                    record.id == "月色五香"
                                                                        && record.status
                                                                            == xlqy3_shared::models::TaskLifecycleStatus::Completed
                                                                        && record.step == 3
                                                                }),
                                                                "completed 月色五香 step three did not survive production restart: {records:?}"
                                                            );
                                                            anyhow::ensure!(
                                                                !objectives.iter().any(|objective| {
                                                                    objective.task_id == "月色五香"
                                                                }),
                                                                "completed 月色五香 retained active objectives after production restart: {objectives:?}"
                                                            );
                                                            if ten_tombs_checkpoint {
                                                                for (task_id, step) in [
                                                                    ("天香毛囊", 1),
                                                                    ("断龙之石", 2),
                                                                    ("采集仙芝", 2),
                                                                    ("十方之墓", 2),
                                                                ] {
                                                                    anyhow::ensure!(
                                                                        records.iter().any(|record| {
                                                                            record.id == task_id
                                                                                && record.status
                                                                                    == xlqy3_shared::models::TaskLifecycleStatus::Completed
                                                                                && record.step == step
                                                                        }),
                                                                        "completed {task_id} step {step} did not survive production restart: {records:?}"
                                                                    );
                                                                    anyhow::ensure!(
                                                                        !objectives.iter().any(|objective| {
                                                                            objective.task_id == task_id
                                                                        }),
                                                                        "completed {task_id} retained active objectives after production restart: {objectives:?}"
                                                                    );
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                } else if checkpoint == "18-secret-nav"
                                    || checkpoint == "18-secret-drop"
                                {
                                    anyhow::ensure!(
                                        records.iter().any(|record| {
                                            record.id == "南湘之戒"
                                                && record.status
                                                    == xlqy3_shared::models::TaskLifecycleStatus::Completed
                                        }),
                                        "completed 南湘之戒 did not survive production restart: {records:?}"
                                    );
                                } else if checkpoint == "18-combat" || checkpoint == "18-route" {
                                    anyhow::ensure!(
                                        records.iter().any(|record| {
                                            record.id == "风波无定"
                                                && record.status
                                                    == xlqy3_shared::models::TaskLifecycleStatus::Active
                                                && record.step == 0
                                        }),
                                        "active 风波无定 did not survive production restart: {records:?}"
                                    );
                                    if checkpoint == "18-combat" {
                                        for target in ["伏魔铃", "灭魔塔"] {
                                            anyhow::ensure!(
                                                objectives.iter().any(|objective| {
                                                    objective.task_id == "风波无定"
                                                        && objective.target == target
                                                        && objective.progress >= 1
                                                }),
                                                "completed 风波无定/{target} objective did not survive production restart: {objectives:?}"
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    } else {
                        anyhow::ensure!(
                            records.iter().any(|record| {
                                record.id == "柳家大院"
                                    && record.status
                                        == xlqy3_shared::models::TaskLifecycleStatus::Active
                            }),
                            "active 柳家大院 did not survive production restart: {records:?}"
                        );
                    }
                }
            }
        }
        _ => unreachable!(),
    }
    server.shutdown().await
}

/// One browser exercises the source InputValue surface through a real item:
/// cancel must retain 奇门遁甲符, submit must consume it and perform GotoNpc,
/// and the durable inventory result must survive a process restart.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the Mac Playwright browser harness"]
async fn production_dialogue_input_browser_flatbuffers_e2e() -> Result<()> {
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/dialogue-item-input.world.json");
    let password = "browser-dialogue-password";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("dialogue-input-browser-e2e.mjs");
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let output_dir = support::browser_env::output_dir(
        "production_dialogue_input_browser_flatbuffers_e2e",
        "artifacts/dialogue-input-browser-e2e/latest",
    );
    let pnpm = std::env::var("XLQY_PNPM").unwrap_or_else(|_| "pnpm".into());
    let process = Command::new(pnpm)
        .current_dir(browser_test_dir)
        .arg("exec")
        .arg("node")
        .arg(script)
        .env("XLQY_REVIEW_URL", review_url)
        .env(
            "XLQY_SCENARIO_WS_URL",
            format!("ws://{}/ws", server.ws_plain_addr),
        )
        .env(
            "XLQY_SCENARIO_SERVER_HTTP_BASE",
            format!("http://{}", server.ws_plain_addr),
        )
        .env("XLQY_BROWSER_OUTPUT", output_dir)
        .env("XLQY_ACCOUNT", "dialogue-account")
        .env("XLQY_PASSWORD", password)
        .env("XLQY_CHARACTER", "对话甲")
        .output()
        .await?;
    if !process.status.success() {
        server.shutdown().await?;
        return Err(anyhow!(
            "dialogue input browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ));
    }

    let server = server.restart().await?;
    let mut client = server.login("dialogue-player").await?;
    let (inventory, _) = expect_inventory(&mut client).await?;
    anyhow::ensure!(
        !inventory
            .bag
            .iter()
            .flatten()
            .any(|item| item.name == "奇门遁甲符"),
        "confirmed source input result did not survive production restart"
    );
    server.shutdown().await
}

/// Two source NPCs prove both halves of the original dialogue controls: long
/// lines paginate locally and emit no server response before the final page,
/// while a four-row source choice table executes two distinct branches.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the Mac Chrome CDP/Pwright browser harness"]
async fn production_dialogue_pages_branches_browser_flatbuffers_e2e() -> Result<()> {
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/dialogue-pages-branches.world.json");
    let password = "dialogue-branches-password";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let public_host = support::browser_env::require("XLQY_E2E_PUBLIC_HOST")?;
    anyhow::ensure!(
        !public_host.trim().is_empty()
            && !public_host.contains("localhost")
            && public_host != "127.0.0.1",
        "XLQY_E2E_PUBLIC_HOST must be a reachable Tailscale MagicDNS host"
    );
    let server_base = format!("http://{public_host}:{}", server.ws_plain_addr.port());
    let ws_url = format!("ws://{public_host}:{}/ws", server.ws_plain_addr.port());
    let output_dir = PathBuf::from(support::browser_env::output_dir(
        "production_dialogue_pages_branches_browser_flatbuffers_e2e",
        "artifacts/dialogue-pages-branches/latest",
    ));
    let asset_base = support::browser_env::static_asset_base(&server_base);
    let common = format!(
        "password={password}&debug-simulation=1&locale=zh&asset-base={asset_base}&ws-url={ws_url}&server-http-base={server_base}",
    );
    let pages_url = format!(
        "{review_url}?account=dialogue-pages-account&char=%E7%BF%BB%E9%A1%B5%E7%94%B2&{common}"
    );
    let branches_url = format!(
        "{review_url}?account=dialogue-branches-account&char=%E5%88%86%E6%94%AF%E4%B9%99&{common}"
    );
    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("python")
        .arg(browser_test_dir.join("dialogue-pages-branches-pwright.py"))
        .arg("--pages-url")
        .arg(pages_url)
        .arg("--branches-url")
        .arg(branches_url)
        .arg("--work-dir")
        .arg(output_dir.join("pwright-state"))
        .arg("--out")
        .arg(output_dir.join("report.json"))
        .output()
        .await?;
    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "dialogue pages/branches E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ))
    };
    // The browser itself closes an interrupted source dialogue, reconnects
    // the same declared character, proves no dialogue is resurrected, then
    // talks to the source NPC again and asserts a fresh interaction id. Keep
    // this HUD test scoped to that real browser lifecycle instead of driving
    // an unrelated cash-menu/direct-client dialogue after Playwright exits.
    let verification_result = browser_result;
    let shutdown_result = server.shutdown().await;
    verification_result?;
    shutdown_result
}

/// Two independent browser contexts prove that Nearby identities feed the
/// original social controls through the real binary protocol. The scenario
/// covers invitation rejection and acceptance, leader transfer, the new
/// leader exercising kick authority, and the current authoritative friend
/// projection. It intentionally does not claim original passive friend-request
/// parity; that remains a red ledger row until its server capability exists.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the Mac Playwright browser harness"]
async fn production_social_two_browser_flatbuffers_e2e() -> Result<()> {
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/social-two-nearby.world.json");
    let account_a = "browser-social-account-a";
    let account_b = "browser-social-account-b";
    let password = "browser-social-password";
    let character_a = "社交甲";
    let character_b = "社交乙";

    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;

    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let browser_script = std::env::var("XLQY_SOCIAL_BROWSER_SCRIPT")
        .unwrap_or_else(|_| "social-browser-e2e.mjs".into());
    let script = browser_test_dir.join(browser_script);
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let output_dir = support::browser_env::output_dir(
        "production_social_two_browser_flatbuffers_e2e",
        "artifacts/social-browser-e2e/latest",
    );
    let pnpm = std::env::var("XLQY_PNPM").unwrap_or_else(|_| "pnpm".into());
    let process = Command::new(pnpm)
        .current_dir(browser_test_dir)
        .arg("exec")
        .arg("node")
        .arg(script)
        .env("XLQY_REVIEW_URL", review_url)
        .env(
            "XLQY_SCENARIO_WS_URL",
            format!("ws://{}/ws", server.ws_plain_addr),
        )
        .env(
            "XLQY_SCENARIO_SERVER_HTTP_BASE",
            format!("http://{}", server.ws_plain_addr),
        )
        .env("XLQY_BROWSER_OUTPUT", output_dir)
        .env("XLQY_ACCOUNT_A", account_a)
        .env("XLQY_ACCOUNT_B", account_b)
        .env("XLQY_PASSWORD", password)
        .env("XLQY_CHARACTER_A", character_a)
        .env("XLQY_CHARACTER_B", character_b)
        .output()
        .await?;

    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "social browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ))
    };
    let shutdown_result = server.shutdown().await;
    browser_result?;
    shutdown_result
}

/// Two independent authenticated browser sockets form a source party, both
/// damage the same full-health ancient beast with ordinary attacks and class
/// skills, then execute the original team branch of 远古神兽.txt. The leader
/// owns the killer-only bundle while the online same-map teammate receives the
/// source AddExpToTeam award. Both clients must converge on the npc6.big death
/// presentation and the world message before the proof passes.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the Mac Chrome CDP/Pwright browser harness"]
async fn production_afk_multiplayer_ancient_beast_browser_e2e() -> Result<()> {
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/afk-multiplayer-ancient-beast.world.json");
    let password = "afk-multiplayer-password";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;

    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let process = Command::new(std::env::var("XLQY_PNPM").unwrap_or_else(|_| "pnpm".into()))
        .current_dir(&browser_test_dir)
        .arg("exec")
        .arg("node")
        .arg(browser_test_dir.join("afk-e2e/multiplayer-reward-browser-e2e.mjs"))
        .env(
            "XLQY_REVIEW_URL",
            support::browser_env::require("XLQY_REVIEW_URL")?,
        )
        .env(
            "XLQY_CDP_URL",
            support::browser_env::require("XLQY_CDP_URL")?,
        )
        .env(
            "XLQY_SCENARIO_WS_URL",
            format!("ws://{}/ws", server.ws_plain_addr),
        )
        .env(
            "XLQY_SCENARIO_SERVER_HTTP_BASE",
            format!("http://{}", server.ws_plain_addr),
        )
        .env(
            "XLQY_BROWSER_OUTPUT",
            support::browser_env::output_dir(
                "production_afk_multiplayer_ancient_beast_browser_e2e",
                "artifacts/afk-multiplayer/latest",
            ),
        )
        .env("XLQY_ACCOUNT_A", "afk-party-leader-account")
        .env("XLQY_ACCOUNT_B", "afk-party-member-account")
        .env("XLQY_CHARACTER_A", "试炼队长")
        .env("XLQY_CHARACTER_B", "试炼队友")
        .env("XLQY_PASSWORD", password)
        .output()
        .await?;
    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "AFK multiplayer ancient-beast browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr),
        ))
    };
    let shutdown_result = server.shutdown().await;
    browser_result?;
    shutdown_result
}

#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the Mac Playwright browser harness"]
async fn production_chat_two_browser_flatbuffers_e2e() -> Result<()> {
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/social-two-nearby.world.json");
    let password = "browser-social-password";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let output_dir = support::browser_env::output_dir(
        "production_chat_two_browser_flatbuffers_e2e",
        "artifacts/chat-browser-e2e/latest",
    );
    let pnpm = std::env::var("XLQY_PNPM").unwrap_or_else(|_| "pnpm".into());
    let process = Command::new(pnpm)
        .current_dir(&browser_test_dir)
        .arg("exec")
        .arg("node")
        .arg(browser_test_dir.join("chat-browser-e2e.mjs"))
        .env("XLQY_REVIEW_URL", review_url)
        .env(
            "XLQY_SCENARIO_WS_URL",
            format!("ws://{}/ws", server.ws_plain_addr),
        )
        .env(
            "XLQY_SCENARIO_SERVER_HTTP_BASE",
            format!("http://{}", server.ws_plain_addr),
        )
        .env("XLQY_BROWSER_OUTPUT", output_dir)
        .env("XLQY_ACCOUNT_A", "browser-social-account-a")
        .env("XLQY_ACCOUNT_B", "browser-social-account-b")
        .env("XLQY_PASSWORD", password)
        .env("XLQY_CHARACTER_A", "社交甲")
        .env("XLQY_CHARACTER_B", "社交乙")
        .output()
        .await?;
    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "chat browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ))
    };
    let shutdown_result = server.shutdown().await;
    browser_result?;
    shutdown_result
}

/// Two independent Pwright task directories drive the original direct-trade
/// controls through real Chrome input and the production binary FlatBuffers
/// protocol. Durable restart recovery remains covered by the adjacent protocol
/// E2E so this presentation proof can preserve its screenshots and report.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the Mac Chrome CDP/Pwright browser harness"]
async fn production_trade_two_browser_flatbuffers_e2e() -> Result<()> {
    const WORLD: &str = include_str!("../../test-world/tests/fixtures/trade-two-party.world.json");
    let password = "browser-trade-password";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;

    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("trade-pwright.py");
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let public_host = support::browser_env::require("XLQY_E2E_PUBLIC_HOST")?;
    anyhow::ensure!(
        !public_host.trim().is_empty()
            && !public_host.contains("localhost")
            && public_host != "127.0.0.1",
        "XLQY_E2E_PUBLIC_HOST must be a reachable Tailscale MagicDNS host"
    );
    let output_dir = PathBuf::from(support::browser_env::output_dir(
        "production_trade_two_browser_flatbuffers_e2e",
        "artifacts/trade-pwright/latest",
    ));
    let work_dir = output_dir.with_extension("pwright-state");
    let server_base = format!("http://{public_host}:{}", server.ws_plain_addr.port());
    let ws_url = format!("ws://{public_host}:{}/ws", server.ws_plain_addr.port());
    let asset_base = support::browser_env::static_asset_base(&server_base);
    let player_url = |account: &str, character: &str| {
        format!(
            "{review_url}?account={account}&password={password}&char={character}&debug-simulation=1&locale=zh&asset-base={asset_base}&ws-url={ws_url}&server-http-base={server_base}",
        )
    };
    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("python")
        .arg(script)
        .arg("--alpha-url")
        .arg(player_url("trade-account-a", "%E4%BA%A4%E6%98%93%E7%94%B2"))
        .arg("--beta-url")
        .arg(player_url("trade-account-b", "%E4%BA%A4%E6%98%93%E4%B9%99"))
        .arg("--work-dir")
        .arg(work_dir)
        .arg("--out")
        .arg(output_dir)
        .output()
        .await?;

    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "trade browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ))
    };
    let shutdown_result = server.shutdown().await;
    browser_result?;
    shutdown_result
}

/// Two independent Pwright task directories exercise the original seller and
/// buyer vending panels through headless E2E Chrome CDP and the production binary
/// FlatBuffers boundary.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_vending_start_publishes_the_public_stall_projection() -> Result<()> {
    use xlqy3_shared::models::{ItemContainer, VendingCommand};

    // Arrange
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/vending-two-party.world.json");
    let password = "browser-vending-password";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    let mut seller = server.login("vending-seller").await?;
    let mut buyer = server.login("vending-buyer").await?;
    let _ = expect_inventory(&mut seller).await?;

    for (from_slot, to_slot) in [(0, 0), (1, 5)] {
        seller
            .send(C2sMsg::MoveItem {
                from_container: ItemContainer::Bag,
                from_slot,
                to_container: ItemContainer::Sale,
                to_slot,
            })
            .await?;
        seller
            .receive_until(|message| matches!(message, S2cMsg::Inventory { .. }))
            .await?;
    }
    for (slot, unit_price) in [(0, 5_000), (5, 120_000)] {
        seller
            .send(C2sMsg::VendingCommand {
                command: VendingCommand::SetPrice,
                target_id: String::new(),
                slot,
                unit_price,
                advertisement: String::new(),
            })
            .await?;
        seller
            .receive_until(|message| {
                matches!(
                    message,
                    S2cMsg::VendingResult {
                        command: VendingCommand::SetPrice,
                        ok: true,
                        ..
                    }
                )
            })
            .await?;
    }
    seller
        .send(C2sMsg::VendingCommand {
            command: VendingCommand::SetAdvertisement,
            target_id: String::new(),
            slot: 0,
            unit_price: 0,
            advertisement: "HAOHUO".into(),
        })
        .await?;
    seller
        .receive_until(|message| {
            matches!(
                message,
                S2cMsg::VendingResult {
                    command: VendingCommand::SetAdvertisement,
                    ok: true,
                    ..
                }
            )
        })
        .await?;

    // Act
    seller
        .send(C2sMsg::VendingCommand {
            command: VendingCommand::Start,
            target_id: String::new(),
            slot: 0,
            unit_price: 0,
            advertisement: String::new(),
        })
        .await?;
    seller
        .receive_until(|message| {
            matches!(
                message,
                S2cMsg::VendingResult {
                    command: VendingCommand::Start,
                    ok: true,
                    ..
                }
            )
        })
        .await?;
    let observed = buyer
        .receive_until(|message| {
            matches!(message, S2cMsg::NpcChanged { npc }
                if npc.name == "摊主甲" && npc.on_sale && npc.sale_ad == "HAOHUO")
        })
        .await?;

    // Assert
    anyhow::ensure!(matches!(observed, S2cMsg::NpcChanged { npc }
        if npc.name == "摊主甲" && npc.on_sale && npc.sale_ad == "HAOHUO"));
    server.shutdown().await
}

#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the Mac Chrome CDP/Pwright browser harness"]
async fn production_vending_two_browser_flatbuffers_e2e() -> Result<()> {
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/vending-two-party.world.json");
    let password = "browser-vending-password";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let public_host = support::browser_env::require("XLQY_E2E_PUBLIC_HOST")?;
    anyhow::ensure!(
        !public_host.trim().is_empty()
            && !public_host.contains("localhost")
            && public_host != "127.0.0.1",
        "XLQY_E2E_PUBLIC_HOST must be a reachable Tailscale MagicDNS host"
    );
    let server_base = format!("http://{public_host}:{}", server.ws_plain_addr.port());
    let ws_url = format!("ws://{public_host}:{}/ws", server.ws_plain_addr.port());
    let output_dir = PathBuf::from(support::browser_env::output_dir(
        "production_vending_two_browser_flatbuffers_e2e",
        "artifacts/vending-pwright/latest",
    ));
    let asset_base = support::browser_env::static_asset_base(&server_base);
    let player_url = |account: &str, character: &str| {
        format!(
            "{review_url}?account={account}&password={password}&char={character}&debug-simulation=1&locale=zh&asset-base={asset_base}&ws-url={ws_url}&server-http-base={server_base}",
        )
    };
    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("python")
        .arg(browser_test_dir.join("vending-pwright.py"))
        .arg("--seller-url")
        .arg(player_url(
            "vending-account-seller",
            "%E6%91%8A%E4%B8%BB%E7%94%B2",
        ))
        .arg("--buyer-url")
        .arg(player_url(
            "vending-account-buyer",
            "%E4%B9%B0%E5%AE%B6%E4%B9%99",
        ))
        .arg("--work-dir")
        .arg(output_dir.join("pwright-state"))
        .arg("--out")
        .arg(output_dir.join("report.json"))
        .output()
        .await?;
    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "vending browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr),
        ))
    };
    let shutdown_result = server.shutdown().await;
    browser_result?;
    shutdown_result
}

/// Two independent Pwright task directories exercise the direct-trade failure
/// boundaries through the same original controls as the successful flow.
/// The receiver starts with all 200 bag slots occupied, allowing the browser
/// proof to observe the authoritative rejection and atomic rollback instead
/// of substituting a client-side capacity check.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the Mac Chrome CDP/Pwright browser harness"]
async fn production_trade_negative_two_browser_flatbuffers_e2e() -> Result<()> {
    const WORLD: &str = include_str!("../../test-world/tests/fixtures/trade-negative.world.json");
    let password = "trade-negative-password";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;

    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("trade-pwright.py");
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let public_host = support::browser_env::require("XLQY_E2E_PUBLIC_HOST")?;
    anyhow::ensure!(
        !public_host.trim().is_empty()
            && !public_host.contains("localhost")
            && public_host != "127.0.0.1",
        "XLQY_E2E_PUBLIC_HOST must be a reachable Tailscale MagicDNS host"
    );
    let output_dir = PathBuf::from(support::browser_env::output_dir(
        "production_trade_negative_two_browser_flatbuffers_e2e",
        "artifacts/trade-pwright/negative-latest",
    ));
    let work_dir = output_dir.with_extension("pwright-state");
    let server_base = format!("http://{public_host}:{}", server.ws_plain_addr.port());
    let ws_url = format!("ws://{public_host}:{}/ws", server.ws_plain_addr.port());
    let asset_base = support::browser_env::static_asset_base(&server_base);
    let player_url = |account: &str, character: &str| {
        format!(
            "{review_url}?account={account}&password={password}&char={character}&debug-simulation=1&locale=zh&asset-base={asset_base}&ws-url={ws_url}&server-http-base={server_base}",
        )
    };
    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("python")
        .arg(script)
        .arg("--mode")
        .arg("negative")
        .arg("--alpha-character")
        .arg("负测甲")
        .arg("--beta-character")
        .arg("负测乙")
        .arg("--alpha-url")
        .arg(player_url(
            "trade-negative-account-a",
            "%E8%B4%9F%E6%B5%8B%E7%94%B2",
        ))
        .arg("--beta-url")
        .arg(player_url(
            "trade-negative-account-b",
            "%E8%B4%9F%E6%B5%8B%E4%B9%99",
        ))
        .arg("--work-dir")
        .arg(work_dir)
        .arg("--out")
        .arg(output_dir)
        .output()
        .await?;

    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "negative trade browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ))
    };
    let shutdown_result = server.shutdown().await;
    browser_result?;
    shutdown_result
}

/// Real-pointer proof that Character does not install a full-screen input
/// blocker and that Character/LifeSkill atomically replace the source left dock.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the Mac Chrome CDP/Pwright browser harness"]
async fn production_character_browser_flatbuffers_e2e() -> Result<()> {
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/character-inventory-browser.world.json");
    let password = "character-browser-password";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let public_host = support::browser_env::require("XLQY_E2E_PUBLIC_HOST")?;
    anyhow::ensure!(
        !public_host.trim().is_empty()
            && !public_host.contains("localhost")
            && public_host != "127.0.0.1",
        "XLQY_E2E_PUBLIC_HOST must be a reachable Tailscale MagicDNS host"
    );
    let output_dir = PathBuf::from(support::browser_env::output_dir(
        "production_character_browser_flatbuffers_e2e",
        "artifacts/character-pwright/latest",
    ));
    let work_dir = output_dir.with_extension("pwright-state");
    let server_base = format!("http://{public_host}:{}", server.ws_plain_addr.port());
    let ws_url = format!("ws://{public_host}:{}/ws", server.ws_plain_addr.port());
    let asset_base = support::browser_env::static_asset_base(&server_base);
    let player_url = format!(
        "{review_url}?account=character-inventory-account&password={password}&char=%E4%BA%BA%E7%89%A9%E8%83%8C%E5%8C%85%E7%94%B2&debug-simulation=1&locale=zh&asset-base={asset_base}&ws-url={ws_url}&server-http-base={server_base}",
    );
    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("python")
        .arg(browser_test_dir.join("character-pwright.py"))
        .arg("--url")
        .arg(player_url)
        .arg("--character")
        .arg("人物背包甲")
        .arg("--work-dir")
        .arg(work_dir)
        .arg("--out")
        .arg(output_dir)
        .output()
        .await?;
    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "character browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr),
        ))
    };
    let shutdown_result = server.shutdown().await;
    browser_result?;
    shutdown_result
}

/// Real-pointer proof that the in-game language switch (`C2sSetLocale`,
/// 系统设置 中文 / English) leaves no text of the previous language in
/// 人物属性, 任务, 背包, the weapon hint and 系统设置 itself, switching
/// zh → en → zh → en with the windows open (user report 2026-11-19).
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the Mac Chrome CDP/Pwright browser harness"]
async fn production_locale_switch_browser_flatbuffers_e2e() -> Result<()> {
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/character-inventory-browser.world.json");
    let password = "locale-switch-browser-password";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let public_host = support::browser_env::require("XLQY_E2E_PUBLIC_HOST")?;
    anyhow::ensure!(
        !public_host.trim().is_empty()
            && !public_host.contains("localhost")
            && public_host != "127.0.0.1",
        "XLQY_E2E_PUBLIC_HOST must be a reachable Tailscale MagicDNS host"
    );
    let output_dir = PathBuf::from(support::browser_env::output_dir(
        "production_locale_switch_browser_flatbuffers_e2e",
        "artifacts/locale-switch-pwright/latest",
    ));
    let work_dir = output_dir.with_extension("pwright-state");
    let server_base = format!("http://{public_host}:{}", server.ws_plain_addr.port());
    let ws_url = format!("ws://{public_host}:{}/ws", server.ws_plain_addr.port());
    // The production server serves no art: a static asset origin may be
    // given (the review page's own `assets/` route), else the server base.
    let asset_base = support::browser_env::static_asset_base(&server_base);
    let player_url = format!(
        "{review_url}?account=character-inventory-account&password={password}&char=%E4%BA%BA%E7%89%A9%E8%83%8C%E5%8C%85%E7%94%B2&debug-simulation=1&locale=zh&asset-base={asset_base}&ws-url={ws_url}&server-http-base={server_base}",
    );
    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("python")
        .arg(browser_test_dir.join("locale-switch-pwright.py"))
        .arg("--url")
        .arg(player_url)
        .arg("--character")
        .arg("人物背包甲")
        .arg("--work-dir")
        .arg(work_dir)
        .arg("--out")
        .arg(output_dir)
        .output()
        .await?;
    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "locale switch browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr),
        ))
    };
    let shutdown_result = server.shutdown().await;
    browser_result?;
    shutdown_result
}

/// Real-pointer proof for the complete Option.cpp surface and the presentation
/// effects that must be observable in the production HUD/world renderer.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the Mac Chrome CDP/Pwright browser harness"]
async fn production_system_hud_browser_flatbuffers_e2e() -> Result<()> {
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/character-inventory-browser.world.json");
    let password = "system-browser-password";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let public_host = support::browser_env::require("XLQY_E2E_PUBLIC_HOST")?;
    anyhow::ensure!(
        !public_host.trim().is_empty()
            && !public_host.contains("localhost")
            && public_host != "127.0.0.1",
        "XLQY_E2E_PUBLIC_HOST must be a reachable Tailscale MagicDNS host"
    );
    let output_dir = PathBuf::from(support::browser_env::output_dir(
        "production_system_hud_browser_flatbuffers_e2e",
        "artifacts/system-pwright/latest",
    ));
    let work_dir = output_dir.with_extension("pwright-state");
    let server_base = format!("http://{public_host}:{}", server.ws_plain_addr.port());
    let ws_url = format!("ws://{public_host}:{}/ws", server.ws_plain_addr.port());
    // A serve-lib asset origin when given; otherwise the server's own base.
    let asset_base = support::browser_env::static_asset_base(&server_base);
    let player_url = format!(
        "{review_url}?account=character-inventory-account&password={password}&char=%E4%BA%BA%E7%89%A9%E8%83%8C%E5%8C%85%E7%94%B2&debug-simulation=1&locale=zh&asset-base={asset_base}&ws-url={ws_url}&server-http-base={server_base}",
    );
    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("python")
        .arg(browser_test_dir.join("system-pwright.py"))
        .arg("--url")
        .arg(player_url)
        .arg("--character")
        .arg("人物背包甲")
        .arg("--work-dir")
        .arg(work_dir)
        .arg("--out")
        .arg(output_dir)
        .output()
        .await?;
    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "system browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr),
        ))
    };
    let shutdown_result = server.shutdown().await;
    browser_result?;
    shutdown_result
}

/// The same 系统设置 journey through `client/test/system-browser-e2e.mjs`:
/// Playwright attached to the dedicated Chrome over CDP, real pointer clicks on
/// every tab of the redesigned sheet.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the Mac Chrome CDP browser harness"]
async fn production_system_hud_cdp_playwright_flatbuffers_e2e() -> Result<()> {
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/character-inventory-browser.world.json");
    let password = "system-browser-password";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let public_host = support::browser_env::require("XLQY_E2E_PUBLIC_HOST")?;
    let server_base = format!("http://{public_host}:{}", server.ws_plain_addr.port());
    let process = Command::new(std::env::var("XLQY_PNPM").unwrap_or_else(|_| "pnpm".into()))
        .current_dir(&browser_test_dir)
        .arg("exec")
        .arg("node")
        .arg(browser_test_dir.join("system-browser-e2e.mjs"))
        .env("XLQY_REVIEW_URL", review_url)
        .env(
            "XLQY_SCENARIO_WS_URL",
            format!("ws://{public_host}:{}/ws", server.ws_plain_addr.port()),
        )
        .env("XLQY_SCENARIO_SERVER_HTTP_BASE", &server_base)
        .env(
            "XLQY_STATIC_ASSET_BASE",
            support::browser_env::static_asset_base(&server_base),
        )
        .env("XLQY_ACCOUNT", "character-inventory-account")
        .env("XLQY_PASSWORD", password)
        .env("XLQY_CHARACTER", "人物背包甲")
        .env(
            "XLQY_BROWSER_OUTPUT",
            support::browser_env::output_dir(
                "production_system_hud_cdp_playwright_flatbuffers_e2e",
                "artifacts/hud/system/latest",
            ),
        )
        .output()
        .await?;
    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "system CDP browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr),
        ))
    };
    let shutdown_result = server.shutdown().await;
    browser_result?;
    shutdown_result
}

/// The HUD/inventory suite drives only the inventory and equipment surface
/// through a real browser, reconnects to the same production process, and is
/// then loaded again after a full storage-backed restart.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the Mac Playwright browser harness"]
async fn production_character_inventory_browser_flatbuffers_e2e() -> Result<()> {
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/character-inventory-browser.world.json");
    let password = "character-inventory-password";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let process = Command::new(std::env::var("XLQY_PNPM").unwrap_or_else(|_| "pnpm".into()))
        .current_dir(&browser_test_dir)
        .arg("exec")
        .arg("node")
        .arg(browser_test_dir.join("character-inventory-browser-e2e.mjs"))
        .env(
            "XLQY_REVIEW_URL",
            support::browser_env::require("XLQY_REVIEW_URL")?,
        )
        .env(
            "XLQY_SCENARIO_WS_URL",
            format!("ws://{}/ws", server.ws_plain_addr),
        )
        .env(
            "XLQY_SCENARIO_SERVER_HTTP_BASE",
            format!("http://{}", server.ws_plain_addr),
        )
        .env("XLQY_ACCOUNT", "character-inventory-account")
        .env("XLQY_PASSWORD", password)
        .env("XLQY_CHARACTER", "人物背包甲")
        .env("XLQY_HUD_E2E_SUITE", "inventory")
        .env(
            "XLQY_BROWSER_OUTPUT",
            support::browser_env::output_dir(
                "production_character_inventory_browser_flatbuffers_e2e",
                "artifacts/character-inventory-browser-e2e/latest",
            ),
        )
        .output()
        .await?;
    if !process.status.success() {
        server.shutdown().await?;
        return Err(anyhow!(
            "character/inventory browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr),
        ));
    }

    let server = server.restart().await?;
    let mut recovered = server.connect().await?;
    recovered
        .send(C2sMsg::Login {
            account: "character-inventory-account".into(),
            password: password.into(),
            version: xlqy3_shared::LOGIN_VERSION,
            client_kind: xlqy3_shared::models::ClientKind::Unspecified,
            locale: Default::default(),
        })
        .await?;
    match recovered.receive().await? {
        S2cMsg::LoginOk { chars } if chars.iter().any(|entry| entry.name == "人物背包甲") => {}
        other => {
            return Err(anyhow!(
                "restarted inventory character did not recover: {other:?}"
            ))
        }
    }
    recovered
        .send(C2sMsg::SelectChar {
            name: "人物背包甲".into(),
        })
        .await?;
    recovered
        .receive_until(|message| matches!(message, S2cMsg::EnterMap { .. }))
        .await?;
    let inventory = expect_inventory(&mut recovered).await?.0;
    let equipped_set = [
        (0, "迎风头盔"),
        (1, "运和三才"),
        (2, "乌金戒指"),
        (3, "玛瑙戒指"),
        (4, "暗光护腕"),
        (5, "古铜甲"),
        (6, "急速靴"),
        (7, "金鳞刀"),
        (9, "蜗牛"),
    ];
    anyhow::ensure!(
        equipped_set
            .iter()
            .all(|(slot, name)| inventory.equip[*slot]
                .as_ref()
                .is_some_and(|item| item.name == *name))
            && inventory
                .bag
                .iter()
                .flatten()
                // 批量使用 ate two of the three.
                .any(|item| item.name == "馒头" && item.quantity == 1)
            && inventory
                .bag
                .iter()
                .flatten()
                // The opened 新手大礼包 now grants the starter pack
                // (crate::starter_pack), whose 经验丹 stack survives restart.
                .any(|item| item.name == "经验丹" && item.quantity == 3)
            && !inventory
                .bag
                .iter()
                .flatten()
                .any(|item| item.name == "新手大礼包"),
        "restarted equipment/inventory did not recover: {inventory:?}"
    );
    server.shutdown().await
}

/// Focused world/player-action suite: the production attack command must drive
/// the local composite actor through 攻击 and back to 站立. This deliberately
/// stays out of the inventory HUD report.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the Mac Playwright browser harness"]
async fn production_player_action_browser_flatbuffers_e2e() -> Result<()> {
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/character-inventory-browser.world.json");
    let password = "player-action-password";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let process = Command::new(std::env::var("XLQY_PNPM").unwrap_or_else(|_| "pnpm".into()))
        .current_dir(&browser_test_dir)
        .arg("exec")
        .arg("node")
        .arg(browser_test_dir.join("player-action-browser-e2e.mjs"))
        .env(
            "XLQY_REVIEW_URL",
            support::browser_env::require("XLQY_REVIEW_URL")?,
        )
        .env(
            "XLQY_SCENARIO_WS_URL",
            format!("ws://{}/ws", server.ws_plain_addr),
        )
        .env(
            "XLQY_SCENARIO_SERVER_HTTP_BASE",
            format!("http://{}", server.ws_plain_addr),
        )
        .env("XLQY_ACCOUNT", "character-inventory-account")
        .env("XLQY_PASSWORD", password)
        .env("XLQY_CHARACTER", "人物背包甲")
        .env(
            "XLQY_BROWSER_OUTPUT",
            support::browser_env::output_dir(
                "production_player_action_browser_flatbuffers_e2e",
                "artifacts/world/player-action/latest",
            ),
        )
        .output()
        .await?;
    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "player-action browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr),
        ))
    };
    let shutdown_result = server.shutdown().await;
    browser_result?;
    shutdown_result
}

/// Drive the original Skill.cpp egui surface through upgrade rejection,
/// accepted upgrade and a controlled self-buff cast. A fresh browser proves
/// cast presentation is connection-local, while storage and a full process
/// restart prove learned levels and point consumption are durable.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the Mac Chrome CDP/Pwright browser harness"]
async fn production_skill_browser_flatbuffers_e2e() -> Result<()> {
    const WORLD: &str = include_str!("../../test-world/tests/fixtures/skill-browser.world.json");
    let password = "skill-browser-password";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let public_host = support::browser_env::require("XLQY_E2E_PUBLIC_HOST")?;
    let output_dir = support::browser_env::output_dir(
        "production_skill_browser_flatbuffers_e2e",
        "artifacts/skill-browser-e2e/latest",
    );
    let work_dir = support::browser_env::work_dir(
        "production_skill_browser_flatbuffers_e2e",
        "artifacts/pwright/skill-browser/work",
    );
    let backend_url = format!("http://{public_host}:{}", server.ws_plain_addr.port());
    let ws_url = format!("ws://{public_host}:{}/ws", server.ws_plain_addr.port());
    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("python")
        .arg(browser_test_dir.join("skill-pwright.py"))
        .arg("--base-url")
        .arg(review_url)
        .arg("--asset-base")
        .arg(support::browser_env::static_asset_base(&backend_url))
        .arg("--backend-url")
        .arg(backend_url)
        .arg("--ws-url")
        .arg(ws_url)
        .arg("--work-dir")
        .arg(work_dir)
        .arg("--out")
        .arg(output_dir)
        .output()
        .await?;
    if !process.status.success() {
        server.shutdown().await?;
        return Err(anyhow!(
            "skill Pwright E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr),
        ));
    }

    server
        .wait_for_player_field("skill-browser-account", "技能甲", "fight_pts", 9)
        .await?;
    let server = server.restart().await?;
    let mut recovered = server.login("skill-browser-player").await?;

    for (skill_id, expected_reason) in [
        ("道家/剑术/005", "Already max level"),
        ("道家/剑术/004", "Skill not learned"),
    ] {
        recovered
            .send(C2sMsg::SkillCommand {
                kind: xlqy3_shared::models::SkillCommandKind::Upgrade,
                skill_id: skill_id.into(),
                slot: 0,
            })
            .await?;
        let rejection = recovered
            .receive_until(|message| {
                matches!(
                    message,
                    S2cMsg::ActionResult {
                        kind: xlqy3_shared::models::ActionKind::Skill,
                        result: xlqy3_shared::models::ActionResultKind::Rejected,
                        skill_id: observed,
                        ..
                    } if observed == skill_id
                )
            })
            .await?;
        anyhow::ensure!(
            matches!(rejection, S2cMsg::ActionResult { ref reason, .. } if reason == expected_reason),
            "unexpected restarted skill rejection: {rejection:?}"
        );
    }

    recovered
        .send(C2sMsg::SkillCommand {
            kind: xlqy3_shared::models::SkillCommandKind::AssignQuick,
            skill_id: "道家/剑术/003".into(),
            slot: 2,
        })
        .await?;
    recovered
        .receive_until(|message| {
            matches!(
                message,
                S2cMsg::ActionResult {
                    kind: xlqy3_shared::models::ActionKind::Skill,
                    result: xlqy3_shared::models::ActionResultKind::Accepted,
                    skill_id,
                    ..
                } if skill_id == "道家/剑术/003"
            )
        })
        .await?;
    let skills = recovered
        .receive_until(|message| matches!(message, S2cMsg::SkillList { .. }))
        .await?;
    anyhow::ensure!(
        matches!(
            skills,
            S2cMsg::SkillList {
                ref skills,
                ref quick_skill_ids,
            } if skills.iter().any(|skill| skill.skill_id == "道家/剑术/001" && skill.level == 2)
                && quick_skill_ids.get(2).is_some_and(|skill| skill == "道家/剑术/003")
        ),
        "restarted skill level/loadout did not recover: {skills:?}"
    );
    server.shutdown().await
}

/// Two sequential task-owned Pwright tabs first drive the complete 仙侣助手
/// lifecycle and then audit every source page control against its DFM geometry.
/// The real server owns configuration, target selection, motion, rejection
/// results and manual takeover; a process restart then proves the acknowledged
/// configuration was materialized to storage.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the Mac Chrome CDP/Pwright browser harness"]
async fn production_assistant_browser_flatbuffers_e2e() -> Result<()> {
    const WORLD: &str = include_str!("../../test-world/tests/fixtures/assistant-hud.world.json");
    let password = "dev";
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new(password)).await?;

    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("assistant-complete-pwright.py");
    let page_matrix_script = browser_test_dir.join("assistant-page-matrix-pwright.py");
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let public_host = support::browser_env::require("XLQY_E2E_PUBLIC_HOST")?;
    let output_dir = support::browser_env::output_dir(
        "production_assistant_browser_flatbuffers_e2e",
        "artifacts/assistant-browser-e2e/latest",
    );
    let work_dir = support::browser_env::work_dir(
        "production_assistant_browser_flatbuffers_e2e",
        "artifacts/pwright/assistant-complete/work",
    );
    let page_matrix_output_dir = format!("{output_dir}-page-matrix");
    let page_matrix_work_dir = format!("{work_dir}-page-matrix");
    let backend_url = format!("http://{public_host}:{}", server.ws_plain_addr.port());
    let ws_url = format!("ws://{public_host}:{}/ws", server.ws_plain_addr.port());
    let process = Command::new("uv")
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("python")
        .arg(script)
        .arg("--base-url")
        .arg(&review_url)
        .arg("--backend-url")
        .arg(&backend_url)
        .arg("--ws-url")
        .arg(&ws_url)
        .arg("--work-dir")
        .arg(&work_dir)
        .arg("--out")
        .arg(&output_dir)
        .output()
        .await?;

    if !process.status.success() {
        server.shutdown().await?;
        return Err(anyhow!(
            "assistant Pwright E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ));
    }

    let page_matrix = Command::new("uv")
        .current_dir(&browser_test_dir)
        .arg("run")
        .arg("python")
        .arg(page_matrix_script)
        .arg("--base-url")
        .arg(&review_url)
        .arg("--backend-url")
        .arg(&backend_url)
        .arg("--ws-url")
        .arg(&ws_url)
        .arg("--auto-account")
        .arg("browser-hud-account")
        .arg("--auto-password")
        .arg(password)
        .arg("--auto-character")
        .arg("助手甲")
        .arg("--work-dir")
        .arg(page_matrix_work_dir)
        .arg("--out")
        .arg(page_matrix_output_dir)
        .output()
        .await?;
    if !page_matrix.status.success() {
        server.shutdown().await?;
        return Err(anyhow!(
            "assistant source page matrix failed with {}\nstdout:\n{}\nstderr:\n{}",
            page_matrix.status,
            String::from_utf8_lossy(&page_matrix.stdout),
            String::from_utf8_lossy(&page_matrix.stderr)
        ));
    }

    let server = server.restart().await?;
    let mut client = server.login("assistant-hud-player").await?;
    let recovered = client
        .receive_until(|message| matches!(message, S2cMsg::AssistantSnapshot { .. }))
        .await?;
    let S2cMsg::AssistantSnapshot {
        config_revision,
        config_version,
        validated_config,
        ..
    } = recovered
    else {
        unreachable!()
    };
    anyhow::ensure!(config_revision == 3, "assistant revision was not recovered");
    anyhow::ensure!(
        config_version == xlqy3_shared::models::ASSISTANT_CONFIG_SCHEMA_VERSION,
        "assistant schema version changed during recovery"
    );
    anyhow::ensure!(
        validated_config.activities.len() == 5,
        "assistant activity matrix was not recovered: {:?}",
        validated_config.activities
    );
    let enabled = validated_config
        .activities
        .iter()
        .filter(|activity| activity.enabled)
        .map(|activity| activity.kind)
        .collect::<Vec<_>>();
    let expected_enabled = [
        xlqy3_shared::models::StoredAssistantActivityKind::Pickup,
        xlqy3_shared::models::StoredAssistantActivityKind::Skin,
        xlqy3_shared::models::StoredAssistantActivityKind::Gather,
        xlqy3_shared::models::StoredAssistantActivityKind::Combat,
    ];
    anyhow::ensure!(
        enabled.len() == expected_enabled.len()
            && expected_enabled.iter().all(|kind| enabled.contains(kind)),
        "assistant independent activity choices changed: {enabled:?}"
    );
    for (kind, enabled, expected_names) in [
        (
            xlqy3_shared::models::StoredAssistantActivityKind::Pickup,
            Some(true),
            vec!["铜钱", "红升散"],
        ),
        (
            xlqy3_shared::models::StoredAssistantActivityKind::Skin,
            None,
            vec![],
        ),
        (
            xlqy3_shared::models::StoredAssistantActivityKind::Gather,
            Some(true),
            vec!["药草"],
        ),
        (
            xlqy3_shared::models::StoredAssistantActivityKind::Mine,
            Some(true),
            vec!["铁矿"],
        ),
        (
            xlqy3_shared::models::StoredAssistantActivityKind::Combat,
            Some(true),
            vec!["花蝴蝶"],
        ),
    ] {
        let activity = validated_config
            .activities
            .iter()
            .find(|activity| activity.kind == kind)
            .expect("validated source activity");
        anyhow::ensure!(
            activity.filter.name_filter_enabled == enabled
                && activity.filter.include_exact_names == expected_names
                && activity.filter.include_template_ids.is_empty()
                && activity.filter.exclude_template_ids.is_empty()
                && activity.filter.exclude_exact_names.is_empty()
                && activity.filter.excluded_monster_grades.is_empty()
                && activity.filter.boss_policy
                    == xlqy3_shared::models::StoredAssistantBossPolicy::Any
                && activity.filter.preferences.is_empty(),
            "assistant source filter changed during storage recovery for {kind:?}: {:?}",
            activity.filter
        );
    }
    assistant_recovery::verify(
        validated_config.attack_skills.iter().map(|slot| {
            (
                slot.quick_slot,
                slot.skill_id.as_str(),
                slot.min_interval_ms,
                slot.disabled,
            )
        }),
        validated_config.support_skills.iter().map(|slot| {
            (
                slot.quick_slot,
                slot.skill_id.as_str(),
                slot.min_interval_ms,
                slot.disabled,
            )
        }),
    )
    .map_err(anyhow::Error::msg)?;
    server.shutdown().await
}

/// Four independent Bevy/WASM browser contexts consume the declarative Guild
/// world and exercise the presentation adapter for every authority class.
/// This remains opt-in because Chromium and the Tailscale-served Mac build are
/// external to the ordinary server test process.
#[cfg(feature = "test-world-harness")]
#[tokio::test]
#[ignore = "requires the Mac Playwright browser harness"]
async fn production_guild_four_browser_permission_matrix_e2e() -> Result<()> {
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/guild-four-authorities.world.json");
    let server = ProductionServer::spawn_with_world(
        WORLD,
        TestWorldCredentials::new("guild-matrix-password")
            .with_environment("XLQY_E2E_PASSWORD", "guild-matrix-outsider-password"),
    )
    .await?;

    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("guild-browser-matrix-e2e.mjs");
    let review_url = support::browser_env::require("XLQY_REVIEW_URL")?;
    let output_dir = support::browser_env::output_dir(
        "production_guild_four_browser_permission_matrix_e2e",
        "artifacts/guild-browser-matrix/latest",
    );
    let pnpm = std::env::var("XLQY_PNPM").unwrap_or_else(|_| "pnpm".into());
    let process = Command::new(pnpm)
        .current_dir(browser_test_dir)
        .arg("exec")
        .arg("node")
        .arg(script)
        .env("XLQY_REVIEW_URL", review_url)
        .env(
            "XLQY_SCENARIO_WS_URL",
            format!("ws://{}/ws", server.ws_plain_addr),
        )
        .env(
            "XLQY_SCENARIO_SERVER_HTTP_BASE",
            format!("http://{}", server.ws_plain_addr),
        )
        .env("XLQY_BROWSER_OUTPUT", output_dir)
        .env("XLQY_MASTER_ACCOUNT", "founder-account")
        .env("XLQY_MASTER_PASSWORD", "guild-matrix-password")
        .env("XLQY_MASTER_CHARACTER", "测试掌门")
        .env("XLQY_DEPUTY_ACCOUNT", "officer-account")
        .env("XLQY_DEPUTY_PASSWORD", "guild-matrix-password")
        .env("XLQY_DEPUTY_CHARACTER", "测试副手")
        .env("XLQY_MEMBER_ACCOUNT", "member-account")
        .env("XLQY_MEMBER_PASSWORD", "guild-matrix-password")
        .env("XLQY_MEMBER_CHARACTER", "测试帮众")
        .env("XLQY_OUTSIDER_ACCOUNT", "outsider-account")
        .env("XLQY_OUTSIDER_PASSWORD", "guild-matrix-outsider-password")
        .env("XLQY_OUTSIDER_CHARACTER", "测试外人")
        .output()
        .await?;

    let browser_result = if process.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "guild matrix browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ))
    };
    if browser_result.is_ok() {
        server.wait_for_guild_absent("测试帮派").await?;
    }
    let shutdown_result = server.shutdown().await;
    browser_result?;
    shutdown_result
}
