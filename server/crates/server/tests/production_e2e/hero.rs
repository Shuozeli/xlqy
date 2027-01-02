//! Someone who plays over the production WebSocket: talks to the people that
//! the debug-only routes place next to it, kills, picks up and uses things.

use super::support::{ProductionClient, ProductionServer};
use anyhow::{anyhow, ensure, Context, Result};
use std::collections::HashMap;
use std::time::Duration;
use xlqy3_shared::models::{
    C2sMsg, DialogueNodeKind, DialogueResponseKind, Inventory, ItemContainer, S2cMsg,
    TaskLifecycleStatus, TaskObjectiveRecord,
};

/// One session and the last task and bag state the server sent it.
pub(super) struct Hero {
    pub(super) name: &'static str,
    pub(super) client: ProductionClient,
    pub(super) variables: HashMap<String, i32>,
    pub(super) logs: HashMap<String, i32>,
    pub(super) statuses: HashMap<String, TaskLifecycleStatus>,
    pub(super) objectives: Vec<TaskObjectiveRecord>,
    pub(super) bag: Inventory,
    pub(super) gold: u64,
    /// What came to lie on the ground, not picked up yet: name and id.
    floor: Vec<(String, String)>,
    /// 系统 chat lines, quoted when a step fails.
    pub(super) notices: Vec<String>,
    pub(super) last_action: String,
}

impl Hero {
    /// `name` is the handle of the character in its world too.
    pub(super) async fn login(server: &ProductionServer, name: &'static str) -> Result<Self> {
        Ok(Self {
            name,
            client: server.login(name).await?,
            variables: HashMap::new(),
            logs: HashMap::new(),
            statuses: HashMap::new(),
            objectives: Vec::new(),
            bag: Inventory::default(),
            gold: 0,
            floor: Vec::new(),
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
            S2cMsg::Inventory { inv, gold, .. } => {
                self.bag.clone_from(inv);
                self.gold = *gold;
            }
            S2cMsg::GoldUpdate { gold, .. } => self.gold = *gold,
            S2cMsg::FloorItem {
                item,
                appeared: true,
            } => self.floor.push((item.name.clone(), item.id.clone())),
            S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. } => {
                self.notices.push(text.clone())
            }
            S2cMsg::ActionResult { actor_id, .. } if actor_id.ends_with(self.name) => {
                self.last_action = format!("{message:?}");
            }
            _ => {}
        }
    }

    /// The next message `wanted` accepts; every message before it is observed.
    pub(super) async fn next(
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
    pub(super) async fn settle(&mut self, what: &str, ready: impl Fn(&Self) -> bool) -> Result<()> {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(8);
        while !ready(self) {
            ensure!(
                tokio::time::Instant::now() < deadline,
                "{} never reached {what}: 变量 {:?}, 记录 {:?}, 状态 {:?}, 目标 {:?}, 日志 {:?}",
                self.name,
                self.variables,
                self.logs,
                self.statuses,
                self.objectives,
                self.notices,
            );
            let _ = self.next(1, |_| true).await;
        }
        Ok(())
    }

    pub(super) fn variable(&self, name: &str) -> i32 {
        self.variables.get(name).copied().unwrap_or(0)
    }

    pub(super) fn log(&self, name: &str) -> i32 {
        self.logs.get(name).copied().unwrap_or(0)
    }

    /// The quest variable and 任务记录 both at `value`.
    pub(super) fn at(&self, quest: &str, value: i32) -> bool {
        self.variable(quest) == value && self.log(quest) == value
    }

    pub(super) fn count(&self, item: &str) -> u32 {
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
    pub(super) async fn talk(&mut self, npc: &str) -> Result<String> {
        self.talk_choosing(npc, &[]).await
    }

    /// As [`Self::talk`], with the first of `answers` that is left at every
    /// prompt that offers it.
    pub(super) async fn talk_choosing(&mut self, npc: &str, answers: &[&str]) -> Result<String> {
        let npc_id = format!("entity/npc-spawn/debug-dialogue-showcase/{npc}");
        self.client.send(C2sMsg::TalkToNpc { npc_id }).await?;
        self.answer(npc, answers).await
    }

    /// Uses `item`, which asks something. A question for a text gets the next
    /// of `answers` whatever it is.
    pub(super) async fn use_item_choosing(
        &mut self,
        item: &str,
        answers: &[&str],
    ) -> Result<String> {
        self.use_item(item).await?;
        self.answer(item, answers).await
    }

    async fn answer(&mut self, npc: &str, answers: &[&str]) -> Result<String> {
        let mut lines = String::new();
        let mut answered = String::new();
        let mut answers = answers.iter().peekable();
        loop {
            let node = self
                .next(8, |message| {
                    matches!(
                        message,
                        S2cMsg::DialogueNode { .. }
                            | S2cMsg::ScreenFade {
                                requires_completion: true,
                                ..
                            }
                    )
                })
                .await
                .with_context(|| format!("{npc} stopped after {lines:?}"))?;
            let (interaction_id, node_id, wanted, text, choices, requires_response) = match node {
                S2cMsg::DialogueNode {
                    interaction_id,
                    node_id,
                    kind,
                    text,
                    choices,
                    requires_response,
                    ..
                } => (
                    interaction_id,
                    node_id,
                    kind,
                    text,
                    choices,
                    requires_response,
                ),
                S2cMsg::ScreenFade {
                    interaction_id,
                    fade_id,
                    ..
                } => {
                    let faded = C2sMsg::ScreenFadeComplete {
                        interaction_id,
                        fade_id,
                    };
                    self.client.send(faded).await?;
                    continue;
                }
                _ => unreachable!(),
            };
            lines.push_str(&text);
            if !requires_response {
                if choices.is_empty() {
                    return Ok(lines);
                }
                // A choice table is shown first, and asks when it comes again.
                continue;
            }
            // A script step the server cannot run re-issues the same node.
            ensure!(
                node_id != answered,
                "{npc} is stuck at {text:?}: {:?}",
                self.notices
            );
            answered.clone_from(&node_id);
            if wanted == DialogueNodeKind::Input {
                let input = answers.next().context("nothing to write")?;
                self.client
                    .send(C2sMsg::DialogueResponse {
                        interaction_id,
                        node_id,
                        kind: DialogueResponseKind::SubmitInput,
                        choice_id: String::new(),
                        input_value: (*input).to_owned(),
                    })
                    .await?;
                continue;
            }
            let choice = (choices.iter())
                .find(|choice| {
                    (answers.peek()).is_some_and(|answer| choice.label.contains(**answer))
                })
                .inspect(|_| {
                    answers.next();
                })
                .or(choices.first());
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

    pub(super) async fn use_item(&mut self, item: &str) -> Result<()> {
        let slot = self
            .bag
            .bag
            .iter()
            .position(|slot| slot.as_ref().is_some_and(|slot| slot.name == item))
            .with_context(|| format!("{} has no {item}", self.name))?;
        self.client
            .send(C2sMsg::UseItem {
                container: ItemContainer::Bag,
                slot: u16::try_from(slot)?,
            })
            .await
    }

    /// Observes what has come in, until nothing comes for a moment.
    pub(super) async fn catch_up(&mut self) {
        for _ in 0..2_000 {
            let quiet = Duration::from_millis(300);
            let message = self.client.receive_until_with_timeout(quiet, |_| true);
            let Ok(message) = message.await else {
                return;
            };
            self.observe(&message);
        }
    }

    /// Picks up those of `items` that came to lie on the ground, and forgets
    /// the rest.
    pub(super) async fn pick_up(&mut self, items: &[&str]) -> Result<()> {
        let _ = self
            .next(1, |message| {
                matches!(message, S2cMsg::FloorItem { item: fell, appeared: true }
                    if items.contains(&fell.name.as_str()))
            })
            .await;
        for (name, drop_id) in std::mem::take(&mut self.floor) {
            if !items.contains(&name.as_str()) {
                continue;
            }
            let had = self.count(&name);
            self.client.send(C2sMsg::Pickup { drop_id }).await?;
            self.settle(&name, |hero| hero.count(&name) > had).await?;
        }
        Ok(())
    }

    /// Hit `target` until it dies. One command keeps swinging; asking again
    /// within a second only postpones the next accepted hit.
    pub(super) async fn kill(&mut self, target: &str) -> Result<()> {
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
