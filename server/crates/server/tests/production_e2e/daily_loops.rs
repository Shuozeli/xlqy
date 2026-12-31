//! 循环任务: every kill task of 钟步庭 (杭州城) and 钟步修 (江陵府) over the
//! production FlatBuffers WebSocket. The browser plays three of them
//! (`client/test/scenario-review/daily-loop-catalog.mjs`); here all of them
//! are taken and handed in: the right monsters, the exact pay, one step of
//! the shared daily count, and nothing for a hunt that is one monster short.

use super::support::{ProductionClient, ProductionServer, TestWorldCredentials};
use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Value};
use xlqy3_shared::models::{C2sMsg, DialogueNodeKind, DialogueResponseKind, S2cMsg};

/// Giver, his map and a place beside him.
type Giver = (&'static str, &'static str, (u16, u16));
const BUTING: Giver = ("钟步庭", "杭州城", (16_605, 6_309));
const BUXIU: Giver = ("钟步修", "江陵府", (18_983, 15_718));
const GOLD: u64 = 10_000;

struct Loop {
    giver: Giver,
    task: &'static str,
    monsters: &'static [&'static str],
    count: u32,
    /// Pay of a character of the third ascension.
    gold: u64,
    exp: u64,
}

const fn row(
    giver: Giver,
    task: &'static str,
    (monsters, count): (&'static [&'static str], u32),
    (gold, exp): (u64, u64),
) -> Loop {
    Loop { giver, task, monsters, count, gold, exp }
}

const LOOPS: [Loop; 25] = [
    row(BUTING, "清除赤血蝶", (&["赤血蝶"], 30), (40, 450)),
    row(BUTING, "清除花妖", (&["食人草", "毒刺兰", "食人花", "血祭葵"], 10), (40, 900)),
    row(BUTING, "消灭恶蜂", (&["毒蜂", "剧毒蜂", "杀人蜂"], 17), (50, 1_350)),
    row(BUTING, "蚂蚁之祸", (&["白蚂蚁", "黑蚂蚁"], 25), (50, 1_800)),
    row(BUTING, "生态平衡", (&["土狼", "影狼", "白狼"], 18), (60, 2_250)),
    row(BUTING, "消灭盗贼", (&["金匙盗贼", "独眼盗贼", "石锤盗贼", "金锤盗贼"], 15), (60, 4_500)),
    row(BUTING, "蝙蝠作祟", (&["蝙蝠", "飞天蝙蝠", "吸血蝙蝠", "幻影蝙蝠"], 17), (70, 6_525)),
    row(BUTING, "药农之请", (&["黑寡妇", "多目狼蛛", "水蓝妖蛛", "金甲魔蛛"], 18), (70, 8_550)),
    row(BUTING, "石怪横行", (&["石藤怪", "山妖", "岩魔", "火岩精"], 20), (80, 12_375)),
    row(BUTING, "清理毒蛙", (&["绿毒蛙", "蓝毒蛙"], 35), (80, 17_100)),
    row(BUTING, "渔民之苦", (&["水草"], 50), (90, 22_500)),
    row(BUTING, "漫蛇之灾", (&["眼镜蛇", "蝮蛇", "竹叶青", "蟒蛇王"], 23), (90, 29_250)),
    row(BUTING, "古迹驱鬼", (&["拾骨骷髅", "流星骷髅", "鬼火骷髅", "暗灵恶骨"], 25), (100, 36_900)),
    row(BUXIU, "犬妖为祸", (&["狼犬妖"], 13), (620, 41_850)),
    row(BUXIU, "蝎子祸人", (&["野蝎子"], 14), (650, 43_550)),
    row(BUXIU, "豹众为寇", (&["白豹", "黑豹", "影豹", "花斑豹"], 4), (700, 47_250)),
    row(BUXIU, "熊患之忧", (&["黑熊", "白熊", "灰熊"], 5), (730, 49_500)),
    row(BUXIU, "万鳄之覆", (&["猛鳄", "食人鳄", "绿皮鳄", "独角妖鳄"], 4), (840, 65_250)),
    row(BUXIU, "武当除草", (&["古木精", "走路草", "麦草精", "野菊精"], 4), (810, 61_650)),
    row(BUXIU, "惑虎一族", (&["羊头妖人", "土匪"], 8), (800, 59_850)),
    row(BUXIU, "行者之路", (&["狼牙猪妖", "白猪妖", "黑猪妖", "黑狼妖", "双斧猪妖"], 3), (860, 68_400)),
    row(BUXIU, "巫山灭象", (&["石锤象魔", "大力象魔"], 7), (810, 61_650)),
    row(BUXIU, "洞庭湖水怪", (&["金鱼妖", "青鱼妖", "巡湖虾兵", "绿毛水龟"], 4), (790, 60_300)),
    row(BUXIU, "超度亡灵", (&["游魂", "无头行尸", "石化僵尸"], 5), (810, 61_650)),
    row(BUXIU, "历精练骨", (&["无头战甲魔", "白骨女妖", "石皮鬼煞", "凶鬼屠魔"], 4), (860, 68_400)),
];

/// One character beside the giver of each task; `beaten(kind, count)` is how
/// many of each monster it has, `None` for a character without the task.
fn world(beaten: Option<fn(usize, u32) -> u32>) -> Result<String> {
    let accounts: Vec<Value> = LOOPS
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            let tasks = beaten.map_or(json!({}), |beaten| {
                let objectives: Vec<Value> = entry
                    .monsters
                    .iter()
                    .enumerate()
                    .map(|(kind, target)| {
                        json!({
                            "id": format!("{}/{target}", entry.task),
                            "target": target,
                            "required": entry.count,
                            "initial": beaten(kind, entry.count),
                        })
                    })
                    .collect();
                json!({
                    "variables": { entry.task: 1 },
                    "active": [{
                        "id": entry.task,
                        "title": entry.task,
                        "repeatable": true,
                        "kill_objectives": objectives,
                    }],
                })
            });
            let (_, map, (x, y)) = entry.giver;
            json!({
                "id": account(index),
                "password": { "kind": "test-default" },
                "characters": [{
                    "id": entry.task,
                    "name": entry.task,
                    "archetype": "fresh-character",
                    "profession": "taoist",
                    "gender": "female",
                    "level": 80,
                    "ascension": 3,
                    "ascension_path": "immortal",
                    "currencies": { "gold": GOLD },
                    "location": { "map": map, "x": x, "y": y },
                    "tasks": tasks,
                }],
            })
        })
        .collect();
    Ok(serde_json::to_string(&json!({
        "format": "xlqy-test-world",
        "id": "tasks/daily-loops",
        "random_seed": 261228,
        "clock": { "kind": "controlled", "unix_ms": 1_788_364_800_000_u64 },
        "accounts": accounts,
        "guilds": [],
    }))?)
}

fn account(index: usize) -> String {
    format!("loops-{index:02}")
}

/// The ids and names of everything the login snapshot shows.
fn shown(frame: &[u8]) -> Option<Vec<(String, String)>> {
    use xlqy3_shared::proto::wrapper::xlqy3::proto::S2cWrapper;
    let wrapper = flatbuffers::size_prefixed_root::<S2cWrapper>(frame).ok()?;
    let entities = wrapper.msg_as_s2c_world_snapshot()?.entities()?;
    let row = |text: Option<&str>| text.unwrap_or_default().to_owned();
    Some(entities.iter().map(|one| (row(one.id()), row(one.name()))).collect())
}

/// Talk to the giver and answer with `choices` in turn, to the end.
async fn talk(client: &mut ProductionClient, giver: &str, choices: &[&str]) -> Result<()> {
    let everyone = client.receive_frame(shown).await?;
    let (npc_id, _) = everyone
        .into_iter()
        .find(|(_, name)| name == giver)
        .with_context(|| format!("{giver} is not there"))?;
    client.send(C2sMsg::TalkToNpc { npc_id }).await?;
    let mut answers = choices.iter();
    loop {
        let node = client
            .receive_until(|message| matches!(message, S2cMsg::DialogueNode { .. }))
            .await
            .with_context(|| format!("{giver}, left to say: {:?}", answers.as_slice()))?;
        let S2cMsg::DialogueNode { interaction_id, node_id, kind, text, choices, requires_response, .. } = node
        else {
            unreachable!()
        };
        if kind == DialogueNodeKind::End {
            ensure!(answers.as_slice().is_empty(), "{giver} ended before {:?}", answers.as_slice());
            return Ok(());
        }
        ensure!(kind != DialogueNodeKind::Error, "{giver}: {text}");
        if !requires_response {
            continue;
        }
        let (kind, choice_id) = if choices.is_empty() {
            (DialogueResponseKind::Continue, String::new())
        } else {
            let answer = answers.next().with_context(|| format!("one more question: {text} {choices:?}"))?;
            let choice = choices
                .iter()
                .find(|choice| choice.label == *answer || choice.columns.first().is_some_and(|name| name == answer));
            let Some(choice) = choice else {
                bail!("{giver} does not offer {answer}: {choices:?}");
            };
            (DialogueResponseKind::Choose, choice.id.clone())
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
}

/// Gold, experience and hand-ins of the day in the save of each character.
fn saved(server: &ProductionServer) -> Result<Vec<(u64, u64, Option<i64>)>> {
    LOOPS
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            let save = server
                .stored_player_envelope(&account(index), entry.task)?
                .with_context(|| format!("no save of {}", entry.task))?;
            let number = |field: &str| save["player"][field].as_u64().unwrap_or_default();
            let day = server.player_task_source_value(&account(index), entry.task, "Day", "循环活动")?;
            Ok((number("gold"), number("exp"), day))
        })
        .collect()
}

/// Everybody hands in; the saves after a clean end of the server.
async fn hand_in(beaten: fn(usize, u32) -> u32) -> Result<Vec<(u64, u64, Option<i64>)>> {
    let server =
        ProductionServer::spawn_with_world(&world(Some(beaten))?, TestWorldCredentials::new("dev")).await?;
    for entry in &LOOPS {
        let mut client = server.login(entry.task).await?;
        talk(&mut client, entry.giver.0, &["开始下一步", "提交."])
            .await
            .with_context(|| entry.task)?;
    }
    let (server, _) = server.graceful_restart().await?;
    let saves = saved(&server)?;
    server.shutdown().await?;
    Ok(saves)
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_daily_loops_name_the_monsters_they_want() -> Result<()> {
    // Arrange
    let server = ProductionServer::spawn_with_world(&world(None)?, TestWorldCredentials::new("dev")).await?;

    for entry in &LOOPS {
        let accept = if matches!(entry.task, "清除赤血蝶" | "犬妖为祸") { "愿意." } else { "接受" };

        // Act
        let mut client = server.login(entry.task).await?;
        talk(&mut client, entry.giver.0, &["开始下一步", "需要.", entry.task, accept])
            .await
            .with_context(|| entry.task)?;
        drop(client);
        let mut client = server.login(entry.task).await?;
        let taken = client
            .receive_until(|message| matches!(message, S2cMsg::TaskSnapshot { .. }))
            .await?;

        // Assert
        let S2cMsg::TaskSnapshot { objectives, .. } = taken else { unreachable!() };
        let mut wanted: Vec<_> = objectives
            .iter()
            .filter(|one| one.task_id == entry.task)
            .map(|one| (one.target.as_str(), one.required, one.progress))
            .collect();
        let mut expected: Vec<_> = entry.monsters.iter().map(|name| (*name, entry.count, 0)).collect();
        wanted.sort_unstable();
        expected.sort_unstable();
        ensure!(wanted == expected, "{}: {wanted:?}, not {expected:?}", entry.task);
    }
    server.shutdown().await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_daily_loops_pay_exactly_and_count_once() -> Result<()> {
    // Act
    let saves = hand_in(|_, count| count).await?;

    // Assert
    for (entry, save) in LOOPS.iter().zip(saves) {
        let expected = (GOLD + entry.gold, entry.exp, Some(1));
        ensure!(save == expected, "{}: {save:?}, not {expected:?}", entry.task);
    }
    Ok(())
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_daily_loops_pay_nothing_one_monster_short() -> Result<()> {
    // Act: the first kind of each task lacks one.
    let saves = hand_in(|kind, count| if kind == 0 { count - 1 } else { count }).await?;

    // Assert
    for (entry, save) in LOOPS.iter().zip(saves) {
        ensure!(save == (GOLD, 0, None), "{}: {save:?}", entry.task);
    }
    Ok(())
}
