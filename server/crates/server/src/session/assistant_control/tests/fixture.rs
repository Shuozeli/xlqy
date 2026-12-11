use crate::{
    assistant::{Config, Runtime},
    world::{SessionVisibility, SharedWorld, World},
};
use std::collections::HashMap;
use xlqy3_shared::models::*;

pub(super) struct Fixture {
    pub player: PlayerState,
    pub world: SharedWorld,
    pub revision: i64,
}

impl Fixture {
    pub async fn new(running: bool) -> Self {
        let player = PlayerState {
            name: "启停原版动作".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "启停测试".into(),
                x: 100,
                y: 100,
                ..Default::default()
            },
            pools: xlqy3_shared::models::PlayerPools {
                life: 100,
                mana: 100,
                thew: 100,
                ..Default::default()
            },
            derived: xlqy3_shared::models::DerivedStats {
                life_max: 100,
                mana_max: 100,
                thew_max: 100,
                speed: 5,
                ..Default::default()
            },
            actor: xlqy3_shared::models::ActorState {
                entity_state: EntityState::Stand,
                ..Default::default()
            },
            ..Default::default()
        };
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let mut passability = crate::passability::PassabilityMap::new();
        passability.insert_test_map(&player.location.map, 64, 64, vec![0; 4096]);
        let mut world = World::new(
            HashMap::new(),
            crate::skills::SkillCatalogue::default(),
            passability,
            crate::mounts::MountCatalogue::load(&data).unwrap(),
        );
        world.data_mut().items = crate::items::ItemCatalogue::load(&data).unwrap();
        world.maps.insert(
            player.location.map.clone(),
            crate::world::MapInstance::new(player.location.map.clone()),
        );
        world.simulation_clock = engine_clock::controlled_clock_at(1_000_000);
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
        let world = crate::world::share(world);
        crate::session::register_online_player(&world, "control-test", &player)
            .await
            .unwrap();
        // Admission restores an idle runtime; arrange the requested run after admission.
        {
            let mut w = world.lease().await;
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
        let w = self.world.lease().await;
        self.player.inventory.equip[8] = Some(w.data.items.new_slot("浮云", 1).unwrap());
        self.player.mount_active = true;
        w.data.mounts.synchronize_player(&mut self.player);
        assert!(self.player.is_mounted());
    }

    pub async fn toggle(&self, running: bool) -> C2sMsg {
        let w = self.world.lease().await;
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
            .lease()
            .await
            .online
            .insert(self.player.name.clone(), self.player.clone());
        let mut visibility = SessionVisibility::new(
            &self.player.name,
            &self.player.location.map,
            self.player.location.x,
            self.player.location.y,
            &[],
        );
        let mut bytes = crate::session::Out::new();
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
        let out = crate::session::outgoing::game_messages(&bytes);
        out
    }
}
