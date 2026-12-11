use crate::{
    items::ItemCatalogue,
    world::{SessionVisibility, SharedWorld, World},
};
use std::{collections::HashMap, path::Path, sync::OnceLock, time::Duration};
use xlqy3_shared::models::*;

pub(super) fn items() -> &'static ItemCatalogue {
    static ITEMS: OnceLock<ItemCatalogue> = OnceLock::new();
    ITEMS.get_or_init(|| {
        ItemCatalogue::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")).unwrap()
    })
}

pub(super) struct Fixture {
    pub player: PlayerState,
    pub world: SharedWorld,
    pub revision: i64,
    pub token: String,
}

impl Fixture {
    pub async fn new() -> Self {
        let mut player = PlayerState {
            name: "自动吃药测试".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "测试地图".into(),
                x: 100,
                y: 100,
                ..Default::default()
            },
            pools: xlqy3_shared::models::PlayerPools {
                life: 1,
                thew: 1,
                mana: 1,
                ..Default::default()
            },
            derived: xlqy3_shared::models::DerivedStats {
                life_max: 10_000,
                thew_max: 10_000,
                mana_max: 10_000,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        player.assistant_profile.config.medicine.enabled = true;
        player.assistant_profile.config.medicine.life.enabled = true;
        player.assistant_profile.config.medicine.life.item_name = "小还丹".into();
        player.inventory.bag[0] = Some(items().new_slot("小还丹", 2).unwrap());
        player.inventory.normalize_source_item_order();
        let mut passability = crate::passability::PassabilityMap::new();
        passability.insert_test_map(&player.location.map, 64, 64, vec![0; 64 * 64]);
        let mut world = World::new(
            HashMap::new(),
            crate::skills::SkillCatalogue::default(),
            passability,
            crate::mounts::MountCatalogue::default(),
        );
        world.data_mut().items =
            ItemCatalogue::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data"))
                .unwrap();
        world.maps.insert(
            player.location.map.clone(),
            crate::world::MapInstance::new(player.location.map.clone()),
        );
        world.simulation_clock = engine_clock::controlled_clock_at(1_000_000);
        world.simulation_clock.pause().unwrap();
        let world = crate::world::share(world);
        let token = crate::session::register_online_player(&world, "medicine-test", &player)
            .await
            .unwrap();
        Self {
            player,
            world,
            revision: 0,
            token,
        }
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
        let mut visibility = SessionVisibility::new(
            &self.player.name,
            &self.player.location.map,
            self.player.location.x,
            self.player.location.y,
            &[],
        );
        crate::session::handle_assistant_tick(
            "medicine-test",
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
        let messages = crate::session::outgoing::game_messages(&bytes);
        messages
    }
}
