//! New character → open 新手大礼包 → 经验丹 → 一次…三次飞升丹 over the
//! production FlatBuffers WebSocket (user decisions 2026-11-18 and
//! 2026-11-22, docs/new-character-starter-pack.md): the pack's 3 经验丹 are
//! the only ones, and its sect mount is the maxed level-60 神器 base of the
//! 坐骑升级 line. The pack holds only the 一次飞升丹; each pill grants the
//! next (user decision 2026-11-23, POST-06).

use super::support::{ProductionClient, ProductionServer};
use anyhow::{anyhow, ensure, Result};
use std::time::Duration;
use xlqy3_shared::equipment_progression::RefineTier;
use xlqy3_shared::models::{
    ActionKind, ActionResultKind, AscClass, C2sMsg, DialogueNodeKind, DialogueResponseKind,
    Inventory, ItemContainer, S2cMsg,
};

const ACCOUNT: &str = "starter-pack-account";
const PASSWORD: &str = "starter-pack-password";
const CHARACTER: &str = "礼包新人";
/// What the 释家 男 pack holds (every piece tier 50, user 2026-11-19; the
/// maxed level-60 神器 灵风, decision 2026-11-22; only the 一次飞升丹,
/// decision 2026-11-23).
const PACK: [&str; 17] = [
    "幽冥头盔",
    "苍山点翠",
    "启缘银戒",
    "启缘银戒",
    "金刚护腕",
    "龙麟圣铠",
    "战神之靴",
    "闪电刀",
    "灵风",
    "雪刃虎",
    "一次飞升丹",
    "土地卷轴",
    "试炼卷轴",
    "七星符",
    "七宝卷轴",
    "五行卷轴",
    "经验丹",
];

struct Session {
    client: ProductionClient,
    inventory: Inventory,
    level: u8,
    asc_class: AscClass,
}

impl Session {
    fn observe(&mut self, message: &S2cMsg) {
        match message {
            S2cMsg::Inventory { inv, .. } => self.inventory = inv.clone(),
            S2cMsg::StateUpdate {
                level, asc_class, ..
            } => (self.level, self.asc_class) = (*level, *asc_class),
            _ => {}
        }
    }

    fn bag_slot(&self, name: &str) -> Result<u8> {
        self.inventory
            .bag
            .iter()
            .position(|item| item.as_ref().is_some_and(|item| item.name == name))
            .map(|slot| slot as u8)
            .ok_or_else(|| anyhow!("{name} is not in the bag: {:?}", self.names()))
    }

    fn names(&self) -> Vec<String> {
        self.inventory
            .bag
            .iter()
            .flatten()
            .map(|item| format!("{}x{}", item.name, item.quantity))
            .collect()
    }

    /// Use one bag item, answering its source dialogue with `choice`, until
    /// the character reaches `level`/`class`.
    async fn use_until(
        &mut self,
        name: &str,
        choice: Option<&str>,
        level: u8,
        class: AscClass,
    ) -> Result<()> {
        let mut accepted = false;
        for _ in 0..50 {
            let slot = self.bag_slot(name)?;
            self.client
                .send(C2sMsg::UseItem {
                    container: ItemContainer::Bag,
                    slot,
                })
                .await?;
            let result = self.receive_action_result().await?;
            match result {
                (ActionResultKind::Accepted, _) => {
                    accepted = true;
                    break;
                }
                (_, reason) if reason == "item-cooldown" => {
                    tokio::time::sleep(Duration::from_millis(200)).await;
                }
                (kind, reason) => return Err(anyhow!("{name} use {kind:?}: {reason}")),
            }
        }
        ensure!(accepted, "{name} stayed on item cooldown");
        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        while (self.level, self.asc_class) != (level, class) {
            ensure!(
                tokio::time::Instant::now() < deadline,
                "{name}: expected L{level} {class:?}, at L{} {:?}",
                self.level,
                self.asc_class
            );
            let message = self.client.receive().await?;
            self.observe(&message);
            if let S2cMsg::DialogueNode {
                interaction_id,
                node_id,
                kind,
                choices,
                requires_response: true,
                ..
            } = message
            {
                let (kind, choice_id) = match kind {
                    DialogueNodeKind::Choice => {
                        let label = choice.ok_or_else(|| anyhow!("{name} asked a choice"))?;
                        let picked = choices
                            .iter()
                            .find(|option| option.label == label)
                            .ok_or_else(|| anyhow!("{name} has no choice {label}"))?;
                        (DialogueResponseKind::Choose, picked.id.clone())
                    }
                    _ => (DialogueResponseKind::Continue, String::new()),
                };
                self.client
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
        Ok(())
    }

    fn quantity(&self, name: &str) -> u32 {
        self.inventory
            .bag
            .iter()
            .flatten()
            .filter(|item| item.name == name)
            .map(|item| u32::from(item.quantity))
            .sum()
    }

    /// Read frames until the bag holds `quantity` of `name` (the inventory
    /// frame can follow the state update that ends `use_until`).
    async fn wait_for_quantity(&mut self, name: &str, quantity: u32) -> Result<()> {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        while self.quantity(name) != quantity {
            ensure!(
                tokio::time::Instant::now() < deadline,
                "expected {quantity} {name}, bag: {:?}",
                self.names()
            );
            let message = self.client.receive().await?;
            self.observe(&message);
        }
        Ok(())
    }

    /// Use `name` at the stage cap: refused with `level-cap`, nothing spent.
    async fn refused_at_cap(&mut self, name: &str) -> Result<()> {
        let before = (self.quantity(name), self.level);
        for _ in 0..50 {
            let slot = self.bag_slot(name)?;
            self.client
                .send(C2sMsg::UseItem {
                    container: ItemContainer::Bag,
                    slot,
                })
                .await?;
            match self.receive_action_result().await? {
                (_, reason) if reason == "item-cooldown" => {
                    tokio::time::sleep(Duration::from_millis(200)).await;
                }
                (ActionResultKind::Rejected, reason) if reason == "level-cap" => {
                    ensure!(
                        (self.quantity(name), self.level) == before,
                        "{name} at the cap changed the character"
                    );
                    return Ok(());
                }
                other => return Err(anyhow!("{name} at the cap: {other:?}")),
            }
        }
        Err(anyhow!("{name} stayed on item cooldown"))
    }

    async fn receive_action_result(&mut self) -> Result<(ActionResultKind, String)> {
        loop {
            let message = self.client.receive().await?;
            self.observe(&message);
            if let S2cMsg::ActionResult {
                kind: ActionKind::ItemUse,
                result,
                reason,
                ..
            } = message
            {
                return Ok((result, reason));
            }
        }
    }
}

async fn created_session(server: &ProductionServer) -> Result<Session> {
    let mut client = server.connect().await?;
    client
        .send(C2sMsg::Login {
            account: ACCOUNT.into(),
            password: PASSWORD.into(),
            version: xlqy3_shared::LOGIN_VERSION,
            client_kind: xlqy3_shared::models::ClientKind::Unspecified,
            locale: Default::default(),
        })
        .await?;
    match client.receive().await? {
        S2cMsg::LoginOk { chars } if chars.is_empty() => {}
        other => return Err(anyhow!("unexpected login: {other:?}")),
    }
    client
        .send(C2sMsg::CreateChar {
            name: CHARACTER.into(),
            gender: 0,
            portrait: 0,
            profession: 0,
        })
        .await?;
    match client.receive().await? {
        S2cMsg::CreateCharResult { ok: true, .. } => {}
        other => return Err(anyhow!("unexpected create: {other:?}")),
    }
    let mut session = Session {
        client,
        inventory: Inventory::default(),
        level: 0,
        asc_class: AscClass::Mortal,
    };
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    while session.level == 0 || session.inventory.bag.iter().all(Option::is_none) {
        ensure!(tokio::time::Instant::now() < deadline, "no initial state");
        let message = session.client.receive().await?;
        session.observe(&message);
    }
    Ok(session)
}

#[tokio::test]
async fn production_new_character_opens_pack_levels_with_three_pills_and_ascends_in_order(
) -> Result<()> {
    // Arrange
    let server = ProductionServer::spawn().await?;
    let mut session = created_session(&server).await?;
    ensure!(
        (session.level, session.asc_class) == (1, AscClass::Mortal),
        "new character is not a level-1 白名"
    );
    let mut bag = session.names();
    bag.sort();
    ensure!(
        bag == ["尺素仙笺x1", "新手大礼包x1"],
        "new character bag: {bag:?}"
    );

    // Act: open the pack.
    let pack = session.bag_slot("新手大礼包")?;
    session
        .client
        .send(C2sMsg::UseItem {
            container: ItemContainer::Bag,
            slot: pack,
        })
        .await?;
    let opened = session.receive_action_result().await?;
    while session.bag_slot("经验丹").is_err() {
        let message = session.client.receive().await?;
        session.observe(&message);
    }

    // Assert: the pack is gone and every item arrived.
    ensure!(
        opened.0 == ActionResultKind::Accepted,
        "pack open: {opened:?}"
    );
    ensure!(
        session.bag_slot("新手大礼包").is_err(),
        "pack was not consumed"
    );
    for name in PACK {
        session.bag_slot(name)?;
    }
    for later in ["二次飞升丹", "三次飞升丹", "四次飞升丹"] {
        ensure!(session.quantity(later) == 0, "{later} came in the pack");
    }
    let pills = session
        .inventory
        .bag
        .iter()
        .flatten()
        .find(|item| item.name == "经验丹")
        .map(|item| item.quantity);
    ensure!(pills == Some(3), "经验丹 count {pills:?}");
    let mount = session
        .inventory
        .bag
        .iter()
        .flatten()
        .find(|item| item.name == "灵风")
        .cloned()
        .ok_or_else(|| anyhow!("no 灵风"))?;
    ensure!(
        (
            mount.item_class,
            mount.quality,
            mount.mount_tier,
            mount.bound
        ) == (4, 4, 10, true)
            && mount.appearance_flags & 0x77_777F == 0x77_777F
            && mount.refine_lines.len() == 3
            && mount
                .refine_lines
                .iter()
                .all(|line| line.tier == RefineTier::Gold && line.value == 12),
        "starter mount is not the maxed 神器: {mount:?}"
    );
    ensure!(
        session.quantity("七星符") == 10_000,
        "七星符 count {}",
        session.quantity("七星符")
    );

    // Act / Assert: one 经验丹 per stage reaches each stage cap, and the
    // 飞升丹 grant no more (user decision 2026-11-22). Levelling stops at the
    // cap and a pill used at the cap is refused and kept.
    session
        .use_until("经验丹", None, 60, AscClass::Mortal)
        .await?;
    session.refused_at_cap("经验丹").await?;
    ensure!(
        session.quantity("经验丹") == 2,
        "a pill was lost at the cap"
    );
    session
        .use_until("一次飞升丹", Some("飞升成仙"), 1, AscClass::First)
        .await?;
    // Each 飞升丹 grants the next one, so exactly one is ever in the bag.
    session.wait_for_quantity("二次飞升丹", 1).await?;
    session
        .use_until("经验丹", None, 70, AscClass::First)
        .await?;
    session
        .use_until("二次飞升丹", None, 1, AscClass::Second)
        .await?;
    session.wait_for_quantity("三次飞升丹", 1).await?;
    ensure!(
        session.quantity("二次飞升丹") == 0,
        "a spare 二次飞升丹 is left"
    );
    ensure!(
        session.quantity("经验丹") == 1,
        "the 飞升丹 granted 经验丹: {:?}",
        session.names()
    );
    session
        .use_until("经验丹", None, 80, AscClass::Second)
        .await?;
    // 三次飞升丹's own AddExp(96938888) lands exactly on level 60.
    session
        .use_until("三次飞升丹", None, 60, AscClass::Third)
        .await?;
    // 三次飞升丹 grants the 四次飞升丹, which waits for level 90.
    session.wait_for_quantity("四次飞升丹", 1).await?;
    ensure!(
        session.quantity("三次飞升丹") == 0,
        "a spare 三次飞升丹 is left"
    );
    ensure!(
        session.quantity("经验丹") == 0,
        "3 pills reach 三飞 and none are left: {:?}",
        session.names()
    );
    server
        .wait_for_player_field(ACCOUNT, CHARACTER, "level", 60)
        .await?;

    session.client.send(C2sMsg::Quit).await?;
    drop(session);
    server.shutdown().await
}
