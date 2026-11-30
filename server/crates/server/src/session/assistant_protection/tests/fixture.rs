use crate::{
    assistant::{Config, Runtime},
    world::{SessionVisibility, SharedWorld, World},
};
use std::{collections::HashMap, sync::Arc, time::Duration};
use xlqy3_shared::{encode::decode_s2c, models::*};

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
            map: "保护测试地图".into(),
            x: 100,
            y: 100,
            speed: 5,
            life: 10,
            life_max: 100,
            thew: 100,
            thew_max: 100,
            mana: 100,
            mana_max: 100,
            body: 50,
            strength: 50,
            soul: 50,
            entity_state: EntityState::Stand,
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
        passability.insert_test_map(&player.map, 64, 64, vec![0; 4096]);
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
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
        world.debug_random_seed = Some(7);
        let world = Arc::new(tokio::sync::Mutex::new(world));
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
            .lock()
            .await
            .assistant_runtimes
            .insert(player.name.clone(), runtime);
        let visibility = SessionVisibility::new(&player.name, &player.map, player.x, player.y, &[]);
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
                &self.player.map,
                self.player.x,
                self.player.y,
            ),
            Some(S2cMsg::NpcSpawned { .. })
        ));
    }

    pub async fn step(&mut self, millis: u64) -> Vec<S2cMsg> {
        self.world
            .lock()
            .await
            .simulation_clock
            .advance(Duration::from_millis(millis))
            .unwrap();
        let mut bytes = Vec::new();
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
        let mut cursor = 0;
        let mut messages = vec![];
        while cursor < bytes.len() {
            let len =
                u32::from_le_bytes(bytes[cursor..cursor + 4].try_into().unwrap()) as usize + 4;
            messages.push(decode_s2c(&bytes[cursor..cursor + len]).unwrap());
            cursor += len;
        }
        messages
    }
}
