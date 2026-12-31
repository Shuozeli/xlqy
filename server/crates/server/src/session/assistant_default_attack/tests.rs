//! What the connection of the player who presses 开始 receives, as bytes.
use crate::session::assistant_scenarios::{schema::FreshCharacter, setup};
use crate::session::outgoing::wire_bytes;
use crate::world::{SessionVisibility, SharedWorld};
use xlqy3_shared::encode::decode_s2c;
use xlqy3_shared::models::*;

const ACCOUNT: &str = "default-attack-test";
const MAP: &str = "杭州城";

struct Connection {
    player: PlayerState,
    world: SharedWorld,
    revision: i64,
}

impl Connection {
    /// A trained 道家 whose F1–F10 bar is empty.
    async fn new() -> Self {
        let mut world = setup::build_world(&[MAP.to_owned()]).expect("world");
        let fresh = FreshCharacter {
            profession: "道家".into(),
            female: false,
            trained_to_level: Some(80),
            change_class_to: None,
        };
        let mut player = setup::fresh_character(&mut world, &fresh, "默认攻击").expect("character");
        (player.map, player.x, player.y) = (MAP.into(), 26_912, 13_712);
        player.quick_skill_ids.iter_mut().for_each(String::clear);
        let world = crate::world::share(world);
        crate::session::register_online_player(&world, ACCOUNT, &player)
            .await
            .expect("online");
        Self {
            player,
            world,
            revision: 0,
        }
    }

    /// Send one command and decode every frame of the answer.
    async fn send(&mut self, msg: C2sMsg) -> Vec<S2cMsg> {
        let mut out = crate::session::Out::new();
        let mut visibility = SessionVisibility::new(
            &self.player.name,
            &self.player.map,
            self.player.x,
            self.player.y,
            &[],
        );
        crate::session::handle_authenticated_msg(
            msg,
            ACCOUNT,
            &mut self.revision,
            &mut self.player,
            &self.world,
            "invalid://native-world-without-storage",
            &mut out,
            &mut None,
            &mut visibility,
        )
        .await
        .expect("command");
        let bytes = wire_bytes(&out);
        let mut messages = Vec::new();
        let mut rest = bytes.as_slice();
        while !rest.is_empty() {
            let size = u32::from_le_bytes(rest[..4].try_into().unwrap()) as usize + 4;
            let (frame, tail) = rest.split_at(size);
            messages.push(decode_s2c(frame).expect("a decodable frame"));
            rest = tail;
        }
        messages
    }

    fn start(&self, config_revision: u64) -> C2sMsg {
        C2sMsg::AssistantStart {
            client_request_id: 42,
            expected_runtime_revision: 0,
            expected_config_revision: config_revision,
        }
    }
}

#[tokio::test]
async fn the_client_that_starts_receives_the_filled_configuration() {
    // Arrange
    let mut connection = Connection::new().await;
    let before = connection.player.assistant_profile.config_revision;

    // Act
    let messages = connection.send(connection.start(before)).await;

    // Assert: bar, settings, one line, then the accepted start on the new
    // revision.
    let at = |wanted: &dyn Fn(&S2cMsg) -> bool| messages.iter().position(wanted);
    let bar = at(&|message| {
        matches!(message, S2cMsg::SkillList { quick_skill_ids, .. }
            if *quick_skill_ids == connection.player.quick_skill_ids.to_vec()
                && quick_skill_ids.iter().all(|id| !id.is_empty()))
    });
    let config = at(&|message| {
        matches!(message, S2cMsg::AssistantConfigChanged {
            config_revision,
            config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
            validated_config,
            ..
        } if *config_revision == before + 1
            && validated_config
                .attack_skills
                .iter()
                .map(|row| (row.disabled, row.quick_slot))
                .eq([3, 4, 5, 0, 1, 2].map(|key| (false, Some(key)))))
    });
    let accepted = at(&|message| {
        matches!(message, S2cMsg::AssistantControlResult {
            client_request_id: 42,
            kind: AssistantControlResultKind::Accepted,
            config_revision,
            ..
        } if *config_revision == before + 1)
    });
    let lines = messages
        .iter()
        .filter_map(|message| match message {
            S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. }
                if text.contains("自动加载") =>
            {
                Some(text.as_str())
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(bar.is_some() && bar < config && config < accepted);
    assert_eq!(
        lines,
        ["仙侣助手没有可用的攻击技能，已自动加载：飞剑追魂、索命一剑、乾坤符、万仞穿心、灭魔神雷、天降怒雷"]
    );
}

#[tokio::test]
async fn a_start_that_is_refused_loads_nothing() {
    // Arrange
    let mut connection = Connection::new().await;
    let before = connection.player.assistant_profile.clone();

    // Act
    let messages = connection
        .send(connection.start(before.config_revision + 7))
        .await;

    // Assert
    assert!(messages.iter().any(|message| matches!(
        message,
        S2cMsg::AssistantControlResult {
            kind: AssistantControlResultKind::StaleRevision,
            ..
        }
    )));
    assert!(!messages
        .iter()
        .any(|message| matches!(message, S2cMsg::AssistantConfigChanged { .. })));
    assert_eq!(connection.player.assistant_profile, before);
    assert!(connection
        .player
        .quick_skill_ids
        .iter()
        .all(String::is_empty));
}

#[tokio::test]
async fn a_second_start_changes_nothing_more() {
    // Arrange
    let mut connection = Connection::new().await;
    let before = connection.player.assistant_profile.config_revision;
    connection.send(connection.start(before)).await;
    let runtime =
        connection.world.lease().await.assistant_runtimes[&connection.player.name].clone();
    connection
        .send(C2sMsg::AssistantStop {
            client_request_id: 43,
            run_id: runtime.run_id,
            expected_runtime_revision: runtime.revision,
        })
        .await;
    let revision =
        connection.world.lease().await.assistant_runtimes[&connection.player.name].revision;

    // Act
    let messages = connection
        .send(C2sMsg::AssistantStart {
            client_request_id: 44,
            expected_runtime_revision: revision,
            expected_config_revision: before + 1,
        })
        .await;

    // Assert
    assert!(messages.iter().any(|message| matches!(
        message,
        S2cMsg::AssistantControlResult {
            client_request_id: 44,
            kind: AssistantControlResultKind::Accepted,
            ..
        }
    )));
    assert!(!messages.iter().any(|message| matches!(
        message,
        S2cMsg::AssistantConfigChanged { .. } | S2cMsg::Chat { .. } | S2cMsg::SystemLine { .. }
    )));
}
