use crate::{
    assistant::{Config, Runtime},
    world::{SessionVisibility, SharedWorld, World},
};
use std::{collections::HashMap, sync::Arc};
use xlqy3_shared::{encode::decode_s2c, models::*};

pub(super) struct Fixture {
    pub player: PlayerState,
    pub world: SharedWorld,
    pub revision: i64,
}

impl Fixture {
    pub async fn new(running: bool) -> Self {
        let player = PlayerState {
            name: "启停原版动作".into(),
            map: "启停测试".into(),
            x: 100,
            y: 100,
            life: 100,
            life_max: 100,
            mana: 100,
            mana_max: 100,
            thew: 100,
            thew_max: 100,
            speed: 5,
            entity_state: EntityState::Stand,
            ..Default::default()
        };
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let mut passability = crate::passability::PassabilityMap::new();
        passability.insert_test_map(&player.map, 64, 64, vec![0; 4096]);
        let mut world = World::new(
            HashMap::new(),
            crate::skills::SkillCatalogue::default(),
            passability,
            crate::mounts::MountCatalogue::load(&data).unwrap(),
        );
        world.items = crate::items::ItemCatalogue::load(&data).unwrap();
        world.maps.insert(
            player.map.clone(),
            crate::world::MapInstance::new(player.map.clone()),
        );
        world.simulation_clock = crate::simulation_clock::controlled_clock_at(1_000_000);
        world.simulation_clock.pause().unwrap();
        let mut runtime = Runtime::default();
        if running {
            runtime
                .start_at(
                    7,
                    0,
                    Config {
                        activities: vec![],
                        attack_skills: vec![],
                        support_skills: vec![],
                    },
                    1_000_000,
                )
                .unwrap();
        }
        let world = Arc::new(tokio::sync::Mutex::new(world));
        crate::session::register_online_player(&world, "control-test", &player)
            .await
            .unwrap();
        // Admission restores an idle runtime; arrange the requested run after admission.
        {
            let mut w = world.lock().await;
            w.assistant_runtimes.insert(player.name.clone(), runtime);
            let arranged = &w.assistant_runtimes[&player.name];
            assert_eq!(
                arranged.phase,
                if running {
                    crate::assistant::Phase::Searching
                } else {
                    crate::assistant::Phase::Idle
                }
            );
            assert_eq!(arranged.run_id, if running { 7 } else { 0 });
        }
        Self {
            player,
            world,
            revision: 0,
        }
    }

    pub async fn mounted(&mut self) {
        let w = self.world.lock().await;
        self.player.inventory.equip[8] = Some(w.items.new_slot("浮云", 1).unwrap());
        self.player.mount_active = true;
        w.mounts.synchronize_player(&mut self.player);
        assert!(self.player.is_mounted());
    }

    pub async fn toggle(&self, running: bool) -> C2sMsg {
        let w = self.world.lock().await;
        let r = &w.assistant_runtimes[&self.player.name];
        if running {
            C2sMsg::AssistantStop {
                client_request_id: 42,
                run_id: r.run_id,
                expected_runtime_revision: r.revision,
            }
        } else {
            C2sMsg::AssistantStart {
                client_request_id: 42,
                expected_runtime_revision: r.revision,
                expected_config_revision: self.player.assistant_profile.config_revision,
            }
        }
    }

    pub async fn send(&mut self, msg: C2sMsg) -> Vec<S2cMsg> {
        self.world
            .lock()
            .await
            .online
            .insert(self.player.name.clone(), self.player.clone());
        let mut visibility = SessionVisibility::new(
            &self.player.name,
            &self.player.map,
            self.player.x,
            self.player.y,
            &[],
        );
        let mut bytes = Vec::new();
        crate::session::handle_authenticated_msg(
            msg,
            "control-test",
            &mut self.revision,
            &mut self.player,
            &self.world,
            "invalid://native-world-without-storage",
            &mut bytes,
            &mut None,
            &mut visibility,
        )
        .await
        .unwrap();
        let mut cursor = 0;
        let mut out = Vec::new();
        while cursor < bytes.len() {
            let len =
                u32::from_le_bytes(bytes[cursor..cursor + 4].try_into().unwrap()) as usize + 4;
            out.push(decode_s2c(&bytes[cursor..cursor + len]).unwrap());
            cursor += len;
        }
        out
    }
}
