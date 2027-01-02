//! Fixed-clock combat trials. Exercise the assistant, cooldowns, projectile
//! deadlines and the target's actual HP rather than extrapolating tooltip damage.
use super::multi_wave_projectile_tests::{add_monster, fixture, CASTER_X, CASTER_Y, MAP};
use super::*;
use crate::{assistant, effects};
use xlqy3_shared::models::{
    AscClass, Profession, StoredAssistantActivityConfig, StoredAssistantActivityKind,
    StoredAssistantConfig, StoredAssistantSkillSlot,
};
use xlqy3_shared::wu_xing::WuXing;

const HP: i32 = 5_000_000;
const SECONDS: u64 = 60;
const SPELLS: [(&str, Profession); 4] = [
    ("儒家/冰系/017", Profession::Scholar),
    ("儒家/火系/017", Profession::Scholar),
    ("儒家/电系/017", Profession::Scholar),
    ("道家/咒术/017", Profession::Taoist),
];

async fn trial(id: &str, profession: Profession, targets: usize, replenish: bool) -> (i32, u32) {
    let mut f = fixture(id, profession);
    for (i, dy) in [0, 32, -32].into_iter().take(targets).enumerate() {
        add_monster(
            &f,
            &format!("木桩{i}"),
            CASTER_X + 96,
            CASTER_Y.wrapping_add_signed(dy),
            HP,
        )
        .await;
    }
    let mut w = f.world.lease().await;
    for npc in w.maps.get_mut(MAP).unwrap().npcs.iter_mut() {
        let template = std::sync::Arc::make_mut(&mut npc.template);
        template.level = 100;
        template.life_max = HP;
        template.phys_def = 0;
        template.magic_def = 0;
        template.source_class = 0;
        npc.source_action = 1;
        npc.element = WuXing::None;
    }
    let p = &mut f.player;
    p.asc_class = AscClass::Fourth;
    p.speed = 4;
    let weapon = if profession == Profession::Scholar {
        "灭世杖"
    } else {
        "天煞魔剑"
    };
    p.inventory.equip[7] = Some(
        w.data
            .items
            .new_task_reward_slot(weapon, 3, 4, 9999999, false, 0)
            .unwrap(),
    );
    p.magic_atk = 1000;
    p.accuracy = 0;
    p.mana_max = 5000;
    p.dander_max = 5000;
    let config = StoredAssistantConfig {
        activities: vec![StoredAssistantActivityConfig {
            kind: StoredAssistantActivityKind::Combat,
            enabled: true,
            filter: Default::default(),
        }],
        attack_skills: vec![StoredAssistantSkillSlot {
            quick_slot: Some(1),
            min_interval_ms: 3000,
            ..Default::default()
        }],
        ..Default::default()
    };
    let clock = w.simulation_clock.clone();
    let mut runtime = assistant::Runtime::default();
    runtime
        .start_at(
            7,
            0,
            assistant::Config::try_from(&config).unwrap(),
            1_000_000,
        )
        .unwrap();
    p.assistant_profile.config = config;
    w.assistant_runtimes.insert(p.name.clone(), runtime);
    let stats = effects::effective_player_stats(p, &w.data.skills);
    assert_eq!(stats.attack.magical, 1000);
    p.mana = stats.mana_max;
    p.dander = stats.dander_max / 2;
    w.online.insert(p.name.clone(), p.clone());
    let npcs = w.visible_entities_at(MAP, p.x, p.y, &p.name);
    assert_eq!(npcs.len(), targets);
    drop(w);
    let mut vis = SessionVisibility::new(&p.name, &p.map, p.x, p.y, &npcs);
    let mut rev = 0;
    let mut rx = None;
    let mut casts = 0;
    for step in (20..=SECONDS * 1000).step_by(20) {
        clock.advance(Duration::from_millis(20)).unwrap();
        let mut bytes = Out::new();
        if next_skill_deadline(p).is_some_and(|due| due <= clock.now()) {
            advance_skill_deadline(
                "trial", &mut rev, p, &f.world, "", &mut bytes, &mut rx, &mut vis,
            )
            .await
            .unwrap();
        }
        if step % 100 == 0 {
            if replenish {
                p.mana = stats.mana_max;
                p.dander = stats.dander_max / 2;
                world_job::publish(&f.world, p).await;
            }
            // Each of these four spells consumes mana once, on release.
            let before = p.mana;
            handle_assistant_tick(
                "trial", &mut rev, p, &f.world, "", &mut bytes, &mut rx, &mut vis,
            )
            .await
            .unwrap();
            casts += u32::from(p.mana < before);
        }
        if step % 1000 == 0 {
            let mut w = f.world.lease().await;
            p.skill_cast_attempts_this_second = 0;
            p.source_magic_window_secs = (p.source_magic_window_secs - 1).max(0);
            effects::tick_player_effects_with_item_catalogue(p, &w.data.skills, &w.data.items, 1);
            w.online.insert(p.name.clone(), p.clone());
            for npc in w.maps.get_mut(MAP).unwrap().npcs.iter_mut() {
                effects::tick_npc_effects(npc, 10);
            }
        }
    }
    let w = f.world.lease().await;
    let damage = w.maps[MAP]
        .npcs
        .iter()
        .map(|npc| {
            assert!(npc.hp > 0);
            HP - npc.hp
        })
        .sum::<i32>();
    println!(
        "{id} targets={targets} replenish={replenish} casts={casts} damage={damage} dps={:.1}",
        f64::from(damage) / SECONDS as f64
    );
    (damage, casts)
}

#[tokio::test]
async fn late_spells_damage_stationary_targets_and_respect_resource_costs() {
    for (id, profession) in SPELLS {
        let (limited, limited_casts) = trial(id, profession, 1, false).await;
        let (single, casts) = trial(id, profession, 1, true).await;
        let (group, _) = trial(id, profession, 3, true).await;
        assert!(limited > 0 && limited_casts > 0, "{id}");
        assert!(casts > limited_casts && single > limited, "{id}");
        assert!(group > 0, "{id}");
    }
}
