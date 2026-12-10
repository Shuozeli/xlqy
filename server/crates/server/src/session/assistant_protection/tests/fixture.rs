use crate::{
    assistant::{Config, Runtime},
    world::{SessionVisibility, SharedWorld, World},
};
use std::{collections::HashMap, time::Duration};
use xlqy3_shared::models::*;

pub(super) struct Fixture {
    pub player: PlayerState,
    pub world: SharedWorld,
    visibility: SessionVisibility,
    revision: i64,
}

impl Fixture {
    pub async fn new() -> Self {
        let mut player = PlayerState {
            name: "保护全链路".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "保护测试地图".into(),
                x: 100,
                y: 100,
                ..Default::default()
            },
            derived: xlqy3_shared::models::DerivedStats {
                speed: 5,
                life_max: 100,
                thew_max: 100,
                mana_max: 100,
                ..Default::default()
            },
            pools: xlqy3_shared::models::PlayerPools {
                life: 10,
                thew: 100,
                mana: 100,
                ..Default::default()
            },
            progress: xlqy3_shared::models::PlayerProgress {
                body: 50,
                strength: 50,
                soul: 50,
                ..Default::default()
            },
            actor: xlqy3_shared::models::ActorState {
                entity_state: EntityState::Stand,
                ..Default::default()
            },
            ..Default::default()
        };
        player.assistant_profile.config.meditation.enabled = true;
        player.assistant_profile.config.meditation.life.enabled = true;
        player
            .assistant_profile
            .config
            .meditation
            .life
            .threshold_percent = 20;
        let mut passability = crate::passability::PassabilityMap::new();
        passability.insert_test_map(&player.location.map, 64, 64, vec![0; 4096]);
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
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
        world.debug_random_seed = Some(7);
        let world = crate::world::share(world);
        crate::session::register_online_player(&world, "protection-test", &player)
            .await
            .unwrap();
        let mut runtime = Runtime::default();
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
        world
            .lease()
            .await
            .assistant_runtimes
            .insert(player.name.clone(), runtime);
        let visibility = SessionVisibility::new(
            &player.name,
            &player.location.map,
            player.location.x,
            player.location.y,
            &[],
        );
        Self {
            player,
            world,
            visibility,
            revision: 0,
        }
    }

    pub(super) fn introduce_npc(&mut self, npc: NpcView) {
        assert!(matches!(
            self.visibility.filter_map_event(
                S2cMsg::NpcSpawned { npc },
                &self.player.location.map,
                self.player.location.x,
                self.player.location.y,
            ),
            Some(S2cMsg::NpcSpawned { .. })
        ));
    }

    pub async fn step(&mut self, millis: u64) -> Vec<S2cMsg> {
        crate::session::world_job::publish(&self.world, &self.player).await;
        self.world
            .lease()
            .await
            .simulation_clock
            .advance(Duration::from_millis(millis))
            .unwrap();
        let mut bytes = crate::session::Out::new();
        crate::session::handle_assistant_tick(
            "protection-test",
            &mut self.revision,
            &mut self.player,
            &self.world,
            "invalid://native-world-without-storage",
            &mut bytes,
            &mut None,
            &mut self.visibility,
        )
        .await
        .unwrap();
        crate::session::outgoing::game_messages(&bytes)
    }
}
