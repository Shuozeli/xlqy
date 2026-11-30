use crate::{
    items::ItemCatalogue,
    world::{SessionVisibility, SharedWorld, World},
};
use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, OnceLock},
    time::Duration,
};
use xlqy3_shared::{encode::decode_s2c, models::*};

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
            map: "测试地图".into(),
            x: 100,
            y: 100,
            life: 1,
            life_max: 10_000,
            thew: 1,
            thew_max: 10_000,
            mana: 1,
            mana_max: 10_000,
            ..PlayerState::default()
        };
        player.assistant_profile.config.medicine.enabled = true;
        player.assistant_profile.config.medicine.life.enabled = true;
        player.assistant_profile.config.medicine.life.item_name = "小还丹".into();
        player.inventory.bag[0] = Some(items().new_slot("小还丹", 2).unwrap());
        player.inventory.normalize_source_item_order();
        let mut passability = crate::passability::PassabilityMap::new();
        passability.insert_test_map(&player.map, 64, 64, vec![0; 64 * 64]);
        let mut world = World::new(
            HashMap::new(),
            crate::skills::SkillCatalogue::default(),
            passability,
            crate::mounts::MountCatalogue::default(),
        );
        world.items =
            ItemCatalogue::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data"))
                .unwrap();
        world.maps.insert(
            player.map.clone(),
            crate::world::MapInstance::new(player.map.clone()),
        );
        world.simulation_clock = crate::simulation_clock::controlled_clock_at(1_000_000);
        world.simulation_clock.pause().unwrap();
        let world = Arc::new(tokio::sync::Mutex::new(world));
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
        self.world
            .lock()
            .await
            .simulation_clock
            .advance(Duration::from_millis(millis))
            .unwrap();
        let mut bytes = Vec::new();
        let mut visibility = SessionVisibility::new(
            &self.player.name,
            &self.player.map,
            self.player.x,
            self.player.y,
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
        let mut cursor = 0;
        let mut messages = Vec::new();
        while cursor < bytes.len() {
            let len =
                u32::from_le_bytes(bytes[cursor..cursor + 4].try_into().unwrap()) as usize + 4;
            messages.push(decode_s2c(&bytes[cursor..cursor + len]).unwrap());
            cursor += len;
        }
        messages
    }
}
