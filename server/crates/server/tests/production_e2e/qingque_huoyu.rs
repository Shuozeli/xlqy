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

use super::hero::Hero;
use super::support::{ProductionServer, TestWorldCredentials};
use anyhow::{anyhow, ensure, Context, Result};
use xlqy3_shared::models::{
    ActionKind, ActionResultKind, C2sMsg, EntityInteraction, S2cMsg, TaskLifecycleStatus,
    TaskObjectiveKind, TeamControlKind,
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
            self.man.pick_up(&["黄柏"]).await?;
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
