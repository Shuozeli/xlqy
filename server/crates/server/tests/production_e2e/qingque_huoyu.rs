//! 青炔火玉 (第一章 月落西陲) over the production FlatBuffers WebSocket: the
//! two-player quest between 太公垂钓 and 月色五香, played by two real sessions
//! from the first talk to 渔翁's next quest, for both accept orders.
//!
//! The woman's side (文清奖励.txt:14-20) writes the 火精 kill row before it
//! starts the task, and `AddTeamLog` gives the task only to the partner.
//! When she accepts first she has no task record yet; when the man accepted
//! first she has one. Both orders used to fail.
//!
//! The actors are placed next to the players through the debug-only routes;
//! every talk, gather, kill, drop, pickup and item use is a client command.

use super::support::{ProductionClient, ProductionServer, TestWorldCredentials};
use anyhow::{anyhow, ensure, Context, Result};
use std::collections::HashMap;
use std::time::Duration;
use xlqy3_shared::models::{
    ActionKind, ActionResultKind, C2sMsg, DialogueResponseKind, EntityInteraction, Inventory,
    ItemContainer, S2cMsg, TaskLifecycleStatus, TaskObjectiveKind, TaskObjectiveRecord,
    TeamControlKind,
};

const PASSWORD: &str = "qingque-password";
const QUEST: &str = "青炔火玉";
const NEXT_QUEST: &str = "月色五香";
const MAN: &str = "青炔男";
const WOMAN: &str = "青炔女";
const MAP: &str = "杭州城";
/// 青炔玉.txt:6 spawns 火精 at (27277, 2144), 文清's home in 杭州城.
const MAN_AT: (u16, u16) = (27_341, 2_176);
const WOMAN_AT: (u16, u16) = (27_213, 2_176);
/// 初级药草 in the gathering catalogue, the node 葛根 comes from.
const HERB_NODE: usize = 4;

fn world() -> Result<String> {
    let character = |name: &str, gender: &str, (x, y): (u16, u16)| {
        serde_json::json!({
            "id": format!("qingque-{gender}"),
            "password": { "kind": "test-default" },
            "characters": [{
                "id": name,
                "name": name,
                "archetype": "fresh-character",
                "profession": "taoist",
                "gender": gender,
                "level": 60,
                "ascension": 0,
                "ascension_path": "none",
                "attributes": {
                    "strength": 10000, "celerity": 10000, "body": 10000, "soul": 100,
                    "base_points": 0, "fight_points": 0, "life_skill_points": 0
                },
                "location": { "map": MAP, "x": x, "y": y },
                "skills": [{ "skill": "生活/采集", "level": 5 }],
                // 渔翁 has sent the pair to his son (太公垂钓奖励.txt:32-35).
                "tasks": {
                    "variables": { "风花雪月": 1, "太公垂钓": 2 },
                    "active": [{ "id": "太公垂钓", "title": "太公垂钓", "step": 2 }]
                }
            }]
        })
    };
    Ok(serde_json::to_string(&serde_json::json!({
        "format": "xlqy-test-world",
        "id": "main-story/qingque-huoyu",
        "random_seed": 261213,
        "clock": { "kind": "controlled", "unix_ms": 1_797_120_000_000_u64 },
        "accounts": [
            character(MAN, "male", MAN_AT),
            character(WOMAN, "female", WOMAN_AT)
        ],
        "guilds": []
    }))?)
}

/// One session and the last task and bag state the server sent it.
struct Hero {
    name: &'static str,
    client: ProductionClient,
    variables: HashMap<String, i32>,
    logs: HashMap<String, i32>,
    statuses: HashMap<String, TaskLifecycleStatus>,
    objectives: Vec<TaskObjectiveRecord>,
    bag: Inventory,
    /// 黄柏 lying on the ground, not picked up yet.
    cork: Vec<String>,
    /// 系统 chat lines, quoted when a step fails.
    notices: Vec<String>,
    last_action: String,
}

impl Hero {
    async fn login(server: &ProductionServer, name: &'static str) -> Result<Self> {
        Ok(Self {
            name,
            client: server.login(name).await?,
            variables: HashMap::new(),
            logs: HashMap::new(),
            statuses: HashMap::new(),
            objectives: Vec::new(),
            bag: Inventory::default(),
            cork: Vec::new(),
            notices: Vec::new(),
            last_action: String::new(),
        })
    }

    fn observe(&mut self, message: &S2cMsg) {
        match message {
            S2cMsg::TaskSnapshot {
                records,
                objectives,
                variables,
                source_logs,
                ..
            } => {
                self.variables = variables.iter().cloned().collect();
                self.logs = source_logs.iter().cloned().collect();
                self.statuses = records
                    .iter()
                    .map(|record| (record.id.clone(), record.status))
                    .collect();
                self.objectives.clone_from(objectives);
            }
            S2cMsg::Inventory { inv, .. } => self.bag.clone_from(inv),
            S2cMsg::FloorItem {
                item,
                appeared: true,
            } if item.name == "黄柏" => {
                self.cork.push(item.id.clone());
            }
            S2cMsg::Chat { text, .. } => self.notices.push(text.clone()),
            S2cMsg::ActionResult { actor_id, .. } if actor_id.ends_with(self.name) => {
                self.last_action = format!("{message:?}");
            }
            _ => {}
        }
    }

    /// The next message `wanted` accepts; every message before it is observed.
    async fn next(
        &mut self,
        seconds: u64,
        mut wanted: impl FnMut(&S2cMsg) -> bool,
    ) -> Result<S2cMsg> {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(seconds);
        loop {
            let left = deadline.saturating_duration_since(tokio::time::Instant::now());
            let message = self
                .client
                .receive_until_with_timeout(left, |_| true)
                .await
                .with_context(|| format!("{}: {:?}", self.name, self.notices))?;
            self.observe(&message);
            if wanted(&message) {
                return Ok(message);
            }
        }
    }

    /// Wait until the observed state satisfies `ready`.
    async fn settle(&mut self, what: &str, ready: impl Fn(&Self) -> bool) -> Result<()> {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(8);
        while !ready(self) {
            ensure!(
                tokio::time::Instant::now() < deadline,
                "{} never reached {what}: {QUEST} var {} log {} {:?}, 日志 {:?}, 目标 {:?}",
                self.name,
                self.variable(QUEST),
                self.log(QUEST),
                self.statuses.get(QUEST),
                self.notices,
                self.objectives,
            );
            let _ = self.next(1, |_| true).await;
        }
        Ok(())
    }

    fn variable(&self, name: &str) -> i32 {
        self.variables.get(name).copied().unwrap_or(0)
    }

    fn log(&self, name: &str) -> i32 {
        self.logs.get(name).copied().unwrap_or(0)
    }

    /// The quest variable and 任务记录 both at `value`.
    fn at(&self, quest: &str, value: i32) -> bool {
        self.variable(quest) == value && self.log(quest) == value
    }

    fn count(&self, item: &str) -> u32 {
        let stacks = self
            .bag
            .bag
            .iter()
            .flatten()
            .filter(|slot| slot.name == item);
        stacks.map(|slot| u32::from(slot.quantity)).sum()
    }

    /// Talk to the placed `npc` until its script ends, taking the first
    /// choice of every prompt. Returns the spoken lines.
    async fn talk(&mut self, npc: &str) -> Result<String> {
        let npc_id = format!("entity/npc-spawn/debug-dialogue-showcase/{npc}");
        self.client.send(C2sMsg::TalkToNpc { npc_id }).await?;
        let mut lines = String::new();
        let mut answered = String::new();
        loop {
            let node = self
                .next(5, |message| matches!(message, S2cMsg::DialogueNode { .. }))
                .await
                .with_context(|| format!("{npc} stopped after {lines:?}"))?;
            let S2cMsg::DialogueNode {
                interaction_id,
                node_id,
                text,
                choices,
                requires_response,
                ..
            } = node
            else {
                unreachable!()
            };
            lines.push_str(&text);
            if !requires_response {
                return Ok(lines);
            }
            // A script step the server cannot run re-issues the same node.
            ensure!(
                node_id != answered,
                "{npc} is stuck at {text:?}: {:?}",
                self.notices
            );
            answered.clone_from(&node_id);
            let choice = choices.first();
            self.client
                .send(C2sMsg::DialogueResponse {
                    interaction_id,
                    node_id,
                    kind: choice.map_or(DialogueResponseKind::Continue, |_| {
                        DialogueResponseKind::Choose
                    }),
                    choice_id: choice.map(|choice| choice.id.clone()).unwrap_or_default(),
                    input_value: String::new(),
                })
                .await?;
        }
    }

    async fn use_item(&mut self, item: &str) -> Result<()> {
        let slot = self
            .bag
            .bag
            .iter()
            .position(|slot| slot.as_ref().is_some_and(|slot| slot.name == item))
            .with_context(|| format!("{} has no {item}", self.name))?;
        self.client
            .send(C2sMsg::UseItem {
                container: ItemContainer::Bag,
                slot: u8::try_from(slot)?,
            })
            .await
    }

    /// Hit `target` until it dies. One command keeps swinging; asking again
    /// within a second only postpones the next accepted hit.
    async fn kill(&mut self, target: &str) -> Result<()> {
        for _ in 0..8 {
            self.client
                .send(C2sMsg::Attack {
                    target_id: target.into(),
                })
                .await?;
            let hit = self
                .next(
                    6,
                    |message| matches!(message, S2cMsg::NpcDied { id, .. } if id == target),
                )
                .await;
            if hit.is_ok() {
                return Ok(());
            }
        }
        Err(anyhow!(
            "{} never killed {target}: {}",
            self.name,
            self.last_action
        ))
    }
}

struct Pair {
    server: ProductionServer,
    man: Hero,
    woman: Hero,
}

impl Pair {
    /// Both online next to each other in 杭州城, in one two-person team.
    async fn start() -> Result<Self> {
        let server =
            ProductionServer::spawn_with_world(&world()?, TestWorldCredentials::new(PASSWORD))
                .await?;
        let man = Hero::login(&server, MAN).await?;
        let woman = Hero::login(&server, WOMAN).await?;
        let mut pair = Self { server, man, woman };
        pair.team().await?;
        Ok(pair)
    }

    async fn team(&mut self) -> Result<()> {
        let create = C2sMsg::TeamControl {
            kind: TeamControlKind::Create,
            target: String::new(),
            mode: 0,
        };
        self.man.client.send(create).await?;
        self.man
            .client
            .send(C2sMsg::TeamInvite {
                target: WOMAN.into(),
            })
            .await?;
        self.woman
            .next(5, |message| {
                matches!(message, S2cMsg::TeamInvitation { active: true, .. })
            })
            .await?;
        self.woman
            .client
            .send(C2sMsg::TeamAccept { leader: MAN.into() })
            .await?;
        for hero in [&mut self.man, &mut self.woman] {
            hero.next(5, |message| {
                matches!(message, S2cMsg::TeamUpdate { members, .. } if members.len() == 2)
            })
            .await?;
        }
        Ok(())
    }

    /// Bring the three quest NPCs, with their own scripts, next to the pair.
    async fn place_npcs(&self) -> Result<()> {
        for (name, x) in [("太公佑", 27_245), ("文清", 27_277), ("渔翁", 27_309)] {
            self.server
                .debug_dialogue_showcase(MAP, MAP, name, x, 2_208)
                .await?;
        }
        Ok(())
    }

    /// The woman accepts from 文清 and gets 青炔玉.
    async fn woman_accepts(&mut self) -> Result<()> {
        self.woman.talk("文清").await?;
        self.woman
            .settle("step 1 with 青炔玉", |hero| {
                hero.at(QUEST, 1) && hero.count("青炔玉") == 1
            })
            .await
    }

    /// The man accepts from 太公佑.
    async fn man_accepts(&mut self) -> Result<()> {
        self.man.talk("太公佑").await?;
        self.man.settle("step 1", |hero| hero.at(QUEST, 1)).await
    }

    /// 葛根×5 from a real 初级药草 node.
    async fn man_gathers_herbs(&mut self) -> Result<()> {
        self.server.pause_clock().await?;
        let node = format!("entity/npc-spawn/debug-resource-showcase/gather/{HERB_NODE:03}");
        for _ in 0..200 {
            if self.man.count("葛根") >= 5 {
                break;
            }
            self.server
                .debug_resource_showcase(MAP, MAN_AT, "gather", HERB_NODE)
                .await?;
            let action = C2sMsg::ResourceAction {
                npc_id: node.clone(),
                interaction: EntityInteraction::Gather,
            };
            self.man.client.send(action).await?;
            for finished in [false, true] {
                if finished {
                    self.server.advance_clock(5_000).await?;
                }
                let result = self
                    .man
                    .next(5, |message| {
                        matches!(message, S2cMsg::ActionResult {
                            kind: ActionKind::Interact, target_id, ..
                        } if *target_id == node)
                    })
                    .await?;
                ensure!(
                    finished
                        || matches!(
                            result,
                            S2cMsg::ActionResult {
                                result: ActionResultKind::Accepted,
                                ..
                            }
                        ),
                    "gathering refused: {result:?}"
                );
            }
        }
        self.server.resume_clock().await?;
        self.man
            .settle("葛根×5", |hero| hero.count("葛根") >= 5)
            .await
    }

    /// 黄柏×5 from the task drop of 蝙蝠, the 七星洞 bat.
    async fn man_hunts_bats(&mut self) -> Result<()> {
        let bat = "entity/npc-spawn/debug-combat-showcase/蝙蝠/000";
        for _ in 0..80 {
            if self.man.count("黄柏") >= 5 {
                return Ok(());
            }
            // The showcase grid starts 392 px left of its origin.
            self.server
                .debug_combat_showcase(MAP, "蝙蝠", MAN_AT.0 + 392 + 32, MAN_AT.1)
                .await?;
            self.man.kill(bat).await?;
            let _ = self
                .man
                .next(1, |message| matches!(message, S2cMsg::FloorItem { .. }))
                .await;
            for drop_id in std::mem::take(&mut self.man.cork) {
                let had = self.man.count("黄柏");
                self.man.client.send(C2sMsg::Pickup { drop_id }).await?;
                self.man
                    .settle("a picked 黄柏", |hero| hero.count("黄柏") > had)
                    .await?;
            }
        }
        Err(anyhow!("80 bats left {} 黄柏", self.man.count("黄柏")))
    }

    /// The woman uses 青炔玉, kills the 火精 it releases and reports to 文清.
    async fn woman_frees_the_jade(&mut self) -> Result<()> {
        self.woman.use_item("青炔玉").await?;
        let spawned = self
            .woman
            .next(
                8,
                |message| matches!(message, S2cMsg::NpcSpawned { npc } if npc.name == "火精"),
            )
            .await
            .context("青炔玉 released no 火精")?;
        let S2cMsg::NpcSpawned { npc } = spawned else {
            unreachable!()
        };
        self.woman.kill(&npc.id).await?;
        self.woman
            .settle("a counted 火精", |hero| {
                hero.objectives.iter().any(|objective| {
                    objective.task_id == QUEST
                        && objective.kind == TaskObjectiveKind::Kill
                        && objective.target == "火精"
                        && objective.complete
                })
            })
            .await?;
        self.woman.talk("文清").await?;
        self.woman.settle("step 2", |hero| hero.at(QUEST, 2)).await
    }

    /// Everything after both accepted, up to 渔翁's next quest.
    async fn finish(&mut self) -> Result<()> {
        self.man_gathers_herbs().await?;
        self.man_hunts_bats().await?;
        self.place_npcs().await?;
        let left = ["葛根", "黄柏"].map(|item| self.man.count(item) - 5);
        self.man.talk("太公佑").await?;
        self.man
            .settle("step 2 with five of each handed in", |hero| {
                hero.at(QUEST, 2) && ["葛根", "黄柏"].map(|item| hero.count(item)) == left
            })
            .await?;
        self.woman_frees_the_jade().await?;
        // 太公佑奖励.txt:43-58: the woman closes the quest for both.
        self.woman.talk("太公佑").await?;
        for hero in [&mut self.man, &mut self.woman] {
            hero.settle("the finished quest", |hero| {
                hero.at(QUEST, 3)
                    && hero.statuses.get(QUEST) == Some(&TaskLifecycleStatus::Completed)
            })
            .await?;
        }
        Ok(())
    }

    /// Both hear 渔翁 move on; one accepts 月色五香 for the pair.
    async fn fisherman_offers_the_next_quest(&mut self) -> Result<()> {
        let lines = self.man.talk("渔翁").await?;
        ensure!(
            lines.contains("原来是青炔火玉在作怪"),
            "渔翁 said {lines:?}"
        );
        for hero in [&mut self.man, &mut self.woman] {
            hero.settle(NEXT_QUEST, |hero| hero.at(NEXT_QUEST, 1))
                .await?;
        }
        Ok(())
    }
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_qingque_huoyu_completes_when_the_woman_accepts_first() -> Result<()> {
    // Arrange
    let mut pair = Pair::start().await?;
    pair.place_npcs().await?;

    // Act
    pair.woman_accepts().await?;
    pair.man_accepts().await?;
    pair.finish().await?;

    // Assert
    pair.fisherman_offers_the_next_quest().await?;
    pair.server.shutdown().await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_qingque_huoyu_completes_when_the_man_accepts_first() -> Result<()> {
    // Arrange
    let mut pair = Pair::start().await?;
    pair.place_npcs().await?;

    // Act
    pair.man_accepts().await?;
    pair.woman
        .settle("the partner's task log", |hero| {
            hero.statuses.contains_key(QUEST)
        })
        .await?;
    pair.woman_accepts().await?;
    pair.finish().await?;

    // Assert
    pair.fisherman_offers_the_next_quest().await?;
    pair.server.shutdown().await
}
