//! 活动大使 → 通天塔 through the session: menu, entry, a real basic-attack
//! kill of the floor boss, the world tick's floor clear, the portal, and the
//! reward ledger / 活跃度 afterwards.

use super::*;
use crate::dungeon::tests as fixture;
use crate::world::ActiveCharacterSession;
use std::sync::Arc;
use xlqy3_shared::models::{DialogueChoice, DialogueNodeKind, DialogueResponseKind, NpcTemplate};

const MAP: &str = "杭州城";
const ACCOUNT: &str = "toweraccount";
const NAME: &str = "甲";

fn messages(bytes: &crate::session::Out) -> Vec<S2cMsg> {
    crate::session::outgoing::game_messages(bytes)
}

fn nodes(
    messages: &[S2cMsg],
) -> Vec<(
    String,
    String,
    DialogueNodeKind,
    String,
    Vec<DialogueChoice>,
)> {
    messages
        .iter()
        .filter_map(|message| match message {
            S2cMsg::DialogueNode {
                interaction_id,
                node_id,
                kind,
                text,
                choices,
                ..
            } => Some((
                interaction_id.clone(),
                node_id.clone(),
                *kind,
                text.clone(),
                choices.clone(),
            )),
            _ => None,
        })
        .collect()
}

fn choose(interaction_id: &str, node_id: &str, choice_id: &str) -> C2sMsg {
    C2sMsg::DialogueResponse {
        interaction_id: interaction_id.into(),
        node_id: node_id.into(),
        kind: DialogueResponseKind::Choose,
        choice_id: choice_id.into(),
        input_value: String::new(),
    }
}

struct Scene {
    world: SharedWorld,
    clock: engine_clock::SharedSimulationClock,
    player: PlayerState,
    inbox: fixture::Inbox,
    ambassador: String,
    revision: i64,
    map_rx: Option<crate::world::MapSubscription>,
    visibility: SessionVisibility,
}

impl Scene {
    async fn new() -> Self {
        let mut world = fixture::world();
        let clock = engine_clock::controlled_clock_start_paused(None);
        world.simulation_clock = clock.clone();
        let template = NpcTemplate {
            template_id: crate::world::template_id_for_name("活动大使"),
            name: "活动大使".into(),
            entity_kind: EntityKind::FriendlyNpc,
            interaction: EntityInteraction::Talk,
            chr_file: "/char/test.chr".into(),
            life_max: 100,
            ..NpcTemplate::default()
        };
        let template_id = template.template_id.clone();
        world
            .data_mut()
            .npc_templates
            .insert(template_id.clone(), Arc::new(template));
        world.spawn_map(MAP, &[(template_id, 1, 1_300, 1_400)]);
        let ambassador = world.maps[MAP].npcs[0].id.clone();
        world.data_mut().items = crate::items::ItemCatalogue::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data"),
        )
        .expect("items");
        let inbox = fixture::join(&mut world, NAME, MAP);
        let mut player = world.online[NAME].clone();
        player.location.x = 1_340;
        player.location.y = 1_420;
        player.actor.entity_state = EntityState::Stand;
        let today = crate::rewards::session::today(&world);
        player.welfare.day = today;
        player.welfare.week = crate::rewards::week_of(today);
        world.online.insert(NAME.into(), player.clone());
        world.owners.linked.insert(
            NAME.into(),
            engine_session::online::Linked {
                account: ACCOUNT.into(),
                token: "tower-token".into(),
                link: ActiveCharacterSession {
                    screen_fade: crate::task_ir::SourceScreenFadeState::default(),
                    dialogue_selection: 0,
                    takeover: Default::default(),
                    locale: Default::default(),
                },
            },
        );
        let visibility =
            SessionVisibility::new(&player.name, MAP, player.location.x, player.location.y, &[]);
        Self {
            world: crate::world::share(world),
            clock,
            player,
            inbox,
            ambassador,
            revision: 1,
            map_rx: None,
            visibility,
        }
    }

    async fn send(&mut self, message: C2sMsg) -> Vec<S2cMsg> {
        crate::session::world_job::publish(&self.world, &self.player).await;
        let mut bytes = crate::session::Out::new();
        handle_msg(
            message,
            &mut self.player,
            &self.world,
            "invalid://no-storage",
            &mut bytes,
            &mut self.map_rx,
            &mut self.visibility,
        )
        .await
        .expect("handled");
        messages(&bytes)
    }

    /// Deliver every queued dungeon event like the session loop does.
    async fn deliver(&mut self) -> Vec<S2cMsg> {
        let mut bytes = crate::session::Out::new();
        for event in fixture::drain(&mut self.inbox) {
            instance::deliver_dungeon_event(
                ACCOUNT,
                &mut self.revision,
                &mut self.player,
                &self.world,
                &mut bytes,
                &mut self.map_rx,
                &mut self.visibility,
                event,
            )
            .await
            .expect("dungeon event");
        }
        messages(&bytes)
    }

    /// Open the menu and pick `tower` → the tower page.
    async fn open_tower_page(&mut self) -> (String, Vec<String>) {
        let npc_id = self.ambassador.clone();
        let opened = self.send(C2sMsg::TalkToNpc { npc_id }).await;
        let interaction = nodes(&opened)[0].0.clone();
        let page = self
            .send(choose(&interaction, "ambassador/main", "tower"))
            .await;
        let choices = nodes(&page)[0]
            .4
            .iter()
            .map(|choice| choice.id.clone())
            .collect();
        (interaction, choices)
    }

    fn tower_run(&self, world: &crate::world::World) -> crate::dungeon::TowerRun {
        world.dungeons.instances[&self.player.location.map]
            .tower
            .clone()
            .expect("tower run")
    }

    /// Stand next to `npc_id` on the current map.
    async fn step_next_to(&mut self, npc_id: &str) {
        let (x, y) = {
            let world = self.world.lease().await;
            let npc = world.maps[&self.player.location.map]
                .find_npc(npc_id)
                .expect("npc");
            (npc.x, npc.y)
        };
        self.player.location.x = x;
        self.player.location.y = y.saturating_add(32);
        self.player.actor.entity_state = EntityState::Stand;
        self.world
            .lease()
            .await
            .online
            .insert(self.player.name.clone(), self.player.clone());
    }
}

#[tokio::test]
async fn ambassador_entry_boss_kill_and_portal_write_the_ledger_and_activity() {
    // Arrange: 活动大使 → 进入通天塔 moves the character into floor 1.
    let mut scene = Scene::new().await;
    let (interaction, choices) = scene.open_tower_page().await;
    assert_eq!(choices, ["enter", "back"]);
    let answer = scene
        .send(choose(&interaction, "ambassador/tower", "enter"))
        .await;
    assert_eq!(nodes(&answer)[0].2, DialogueNodeKind::End);
    scene.deliver().await;
    assert!(xlqy3_shared::map_key::is_instance_key(
        &scene.player.location.map
    ));
    let boss = {
        let world = scene.world.lease().await;
        scene.tower_run(&world).boss_id
    };
    scene.step_next_to(&boss).await;
    {
        let mut world = scene.world.lease().await;
        let map = scene.player.location.map.clone();
        world
            .maps
            .get_mut(&map)
            .and_then(|map| map.find_npc_mut(&boss))
            .expect("boss")
            .hp = 1;
    }

    // Act: basic attacks until the boss falls, the instance tick clears the
    // floor, the session applies it, and the portal starts floor 2.
    for _ in 0..60 {
        let alive = {
            let world = scene.world.lease().await;
            world.maps[&scene.player.location.map]
                .find_npc(&boss)
                .is_some_and(xlqy3_shared::models::NpcInstance::is_alive)
        };
        if !alive {
            break;
        }
        if scene.player.attack.basic_attack_deadline.is_none() {
            scene
                .send(C2sMsg::Attack {
                    target_id: boss.clone(),
                })
                .await;
        }
        scene.clock.advance(Duration::from_millis(500)).unwrap();
        let mut sink = crate::session::Out::new();
        advance_basic_attack(
            ACCOUNT,
            &mut scene.revision,
            &mut scene.player,
            &scene.world,
            "invalid://no-storage",
            &mut sink,
        )
        .await
        .expect("basic attack");
    }
    {
        let mut world = scene.world.lease().await;
        let now = scene.clock.now();
        crate::dungeon::tick(&mut world, now);
    }
    let cleared = scene.deliver().await;
    let portal = {
        let world = scene.world.lease().await;
        scene.tower_run(&world).portal_id
    };
    scene.step_next_to(&portal).await;
    scene.send(C2sMsg::TalkToNpc { npc_id: portal }).await;
    // 邮箱: the floor rewards wait in the mailbox until claimed.
    let mailed = scene.player.mailbox.unclaimed();
    scene
        .send(C2sMsg::MailboxRequest {
            action: xlqy3_shared::mailbox::MailboxAction::ClaimAll,
            mail_id: 0,
        })
        .await;
    crate::rewards::session::flush_pending_grants(&mut scene.player, &scene.world).await;

    // Assert
    assert!(cleared.iter().any(|message| matches!(
        message,
        S2cMsg::Chat { text, .. } if text.contains("通天塔第1层通关")
    )));
    assert_eq!(scene.player.tower.week.best_floor, 1);
    assert_eq!(scene.player.welfare.tower_points, 10);
    assert_eq!(scene.player.welfare.points, 10);
    let world = scene.world.lease().await;
    assert_eq!(
        scene.tower_run(&world).floor,
        2,
        "the portal started floor 2"
    );
    let rows: Vec<_> = world
        .reward_ledger_recent
        .iter()
        .map(|row| {
            (
                row.account.as_str(),
                row.source.as_str(),
                row.numen,
                row.item_gold,
            )
        })
        .collect();
    assert!(cleared.iter().any(|message| matches!(
        message,
        S2cMsg::StageCleared { activity: xlqy3_shared::stage_clear::TOWER, stage: 1, finished: false, title, .. }
            if title == "通天塔第1层通关"
    )), "floor fireworks");
    assert_eq!(mailed, 2, "first clear and all-time first, one mail each");
    assert_eq!(scene.player.mailbox.unclaimed(), 0);
    let first_clear = rows
        .iter()
        .find(|(_, source, _, _)| source.starts_with("mail:tower.first_clear:"))
        .expect("first-clear ledger row");
    assert_eq!((first_clear.0, first_clear.2), (ACCOUNT, 100));
    assert!(first_clear.1.ends_with("floor=1"), "{}", first_clear.1);
    assert!(rows.iter().any(|(_, source, _, item_gold)| *source
        == "mail:tower.all_time_first:floor=1"
        && *item_gold == 2));
}

#[tokio::test]
async fn a_refused_tower_entry_is_answered_as_dialogue_text() {
    // Arrange
    let mut scene = Scene::new().await;
    let (interaction, _) = scene.open_tower_page().await;
    scene.player.vending.on_sale = true;

    // Act
    let answer = scene
        .send(choose(&interaction, "ambassador/tower", "enter"))
        .await;

    // Assert
    let answer = nodes(&answer);
    assert_eq!(answer.len(), 1);
    let (_, node_id, kind, text, _) = &answer[0];
    assert_eq!(node_id, "ambassador/info");
    assert_eq!(*kind, DialogueNodeKind::Line);
    assert!(text.contains("摆摊时不能进入通天塔"), "{text}");
    assert_eq!(scene.player.location.map, MAP);
    assert!(fixture::drain(&mut scene.inbox).is_empty());
}
