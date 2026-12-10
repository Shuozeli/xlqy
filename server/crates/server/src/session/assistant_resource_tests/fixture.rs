use crate::{
    assistant::{ActivityConfig, ActivityKind, Config, Runtime},
    world::{SessionVisibility, SharedWorld, World},
};
use std::{collections::HashMap, path::Path, time::Duration};
use xlqy3_shared::models::*;

pub(super) const ACCOUNT: &str = "assistant-resource-native";
pub(super) const START: u64 = 1_000_000;

pub(super) struct Fixture {
    pub player: PlayerState,
    pub world: SharedWorld,
    visibility: SessionVisibility,
    pub revision: i64,
    pub corpse_id: String,
}

impl Fixture {
    pub async fn new() -> Self {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let templates = crate::world::load_npc_templates(&data).unwrap();
        let mounts = crate::mounts::MountCatalogue::load(&data).unwrap();
        let matches: Vec<_> = templates.iter().filter(|(_, t)| t.name == "雪貂").collect();
        assert_eq!(matches.len(), 1);
        let (id, template) = matches[0];
        let player = PlayerState {
            name: xlqy3_shared::tr!("真实剥取助手").into(),
            skills: vec![SkillEntry {
                skill_id: "生活/剥取".into(),
                name: "剥取".into(),
                level: 3,
                ..Default::default()
            }],
            location: xlqy3_shared::models::PlayerLocation {
                map: xlqy3_shared::tr!("剥取助手测试").into(),
                x: 1_000,
                y: 1_000,
                ..Default::default()
            },
            progress: xlqy3_shared::models::PlayerProgress {
                level: 80,
                ..Default::default()
            },
            pools: xlqy3_shared::models::PlayerPools {
                life: 1_000,
                mana: 1_000,
                thew: 1_000,
                ..Default::default()
            },
            derived: xlqy3_shared::models::DerivedStats {
                life_max: 1_000,
                mana_max: 1_000,
                thew_max: 1_000,
                ..Default::default()
            },
            actor: xlqy3_shared::models::ActorState {
                entity_state: EntityState::Stand,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut passability = crate::passability::PassabilityMap::new();
        passability.insert_test_map(&player.location.map, 128, 128, vec![0; 128 * 128]);
        let mut world = World::new(
            HashMap::from([(id.clone(), template.clone())]),
            crate::skills::SkillCatalogue::default(),
            passability,
            mounts,
        );
        world.data_mut().items = crate::items::ItemCatalogue::load(&data).unwrap();
        world.source_gathering =
            crate::gathering::SourceGatheringCatalogue::load(&data, &world.data.items).unwrap();
        world.spawn_map(&player.location.map, &[(id.clone(), 1, 1_020, 1_000)]);
        let npc = &mut world.maps.get_mut(&player.location.map).unwrap().npcs[0];
        // Fixture arranges death only; template, interaction, source action and name stay original.
        npc.hp = 0;
        npc.state = EntityState::Dead;
        npc.relive_timer = 60;
        let corpse_id = npc.id.clone();
        let visible_npcs = world.maps[&player.location.map].visible_npcs_in(
            &crate::world::ClientView::player_centred(player.location.x, player.location.y),
        );
        let visibility = SessionVisibility::new(
            &player.name,
            &player.location.map,
            player.location.x,
            player.location.y,
            &visible_npcs,
        );
        world.simulation_clock = engine_clock::controlled_clock_at(START);
        world.simulation_clock.pause().unwrap();
        let mut runtime = Runtime::default();
        runtime
            .start_at(
                7,
                0,
                Config {
                    activities: vec![ActivityConfig {
                        kind: ActivityKind::Skin,
                        enabled: true,
                        filter: Default::default(),
                    }],
                    attack_skills: vec![],
                    support_skills: vec![],
                },
                START,
            )
            .unwrap();
        let world = crate::world::share(world);
        crate::session::register_online_player(&world, ACCOUNT, &player)
            .await
            .unwrap();
        // Admission restores an idle runtime; arrange the resource run afterward.
        {
            let mut w = world.lease().await;
            w.assistant_runtimes.insert(player.name.clone(), runtime);
            let arranged = &w.assistant_runtimes[&player.name];
            assert_eq!(arranged.phase, crate::assistant::Phase::Searching);
            assert_eq!(arranged.run_id, 7);
        }
        Self {
            player,
            world,
            visibility,
            revision: 0,
            corpse_id,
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
        self.world
            .lease()
            .await
            .simulation_clock
            .advance(Duration::from_millis(millis))
            .unwrap();
        let mut output = crate::session::Out::new();
        crate::session::handle_assistant_tick(
            ACCOUNT,
            &mut self.revision,
            &mut self.player,
            &self.world,
            "invalid://native-world-without-storage",
            &mut output,
            &mut None,
            &mut self.visibility,
        )
        .await
        .unwrap();
        decode(&output)
    }

    pub async fn effect_second(&mut self) -> Vec<S2cMsg> {
        self.world
            .lease()
            .await
            .simulation_clock
            .advance(Duration::from_secs(1))
            .unwrap();
        let mut output = crate::session::Out::new();
        crate::session::advance_effect_tick(
            ACCOUNT,
            &mut self.revision,
            &mut self.player,
            &self.world,
            "invalid://native-world-without-storage",
            &mut output,
            &mut None,
            &mut self.visibility,
        )
        .await
        .unwrap();
        decode(&output)
    }
}

pub(super) fn decode(bytes: &crate::session::Out) -> Vec<S2cMsg> {
    crate::session::outgoing::game_messages(bytes)
}
