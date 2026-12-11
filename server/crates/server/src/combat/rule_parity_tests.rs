//! Player-versus-monster settlement order against the selected Windows server
//! (`RecvNpcBeMagic` → `NpcBeAttackBySpc` → `SetNpcStateEffect`).

use super::*;
use std::path::Path;
use std::sync::Arc;
use xlqy3_shared::models::{EntityInteraction, NpcTemplate, SkillEntry};

const MAP: &str = "战斗顺序测试图";
const TARGET: &str = "npc/rule-parity-target";

fn monster(life: i32) -> NpcInstance {
    NpcInstance {
        id: TARGET.into(),
        spawn_id: format!("spawn/{TARGET}"),
        owner_name: String::new(),
        entity_kind: EntityKind::Enemy,
        chr_file: "/char/test.chr".into(),
        direction: 0,
        state: EntityState::Stand,
        interaction: EntityInteraction::PassiveAttack,
        source_action: 1,
        anchor_x: 1_040,
        anchor_y: 1_000,
        has_anchor: true,
        home_x: 1_040,
        home_y: 1_000,
        provenance: Default::default(),
        template: Arc::new(NpcTemplate {
            name: "顺序测试怪".into(),
            level: 1,
            life_max: life,
            ..NpcTemplate::default()
        }),
        element: xlqy3_shared::wu_xing::WuXing::None,
        hp: life,
        x: 1_040,
        y: 1_000,
        relive_timer: 0,
        temporary_lifetime_secs: 0,
        ai_timer: 0,
        death_effect_cleanup_pending: false,
        kill_settlement_pending: false,
        effects: Default::default(),
        target_player: String::new(),
        target_kind: NpcTargetKind::Player,
        owned_target_id: String::new(),
        active_ai: false,
        contributions: Vec::new(),
    }
}

fn fixture(
    skills: crate::skills::SkillCatalogue,
    npc: NpcInstance,
) -> (PlayerState, crate::world::SharedWorld) {
    let player = PlayerState {
        name: "顺序测试者".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: MAP.into(),
            x: 1_000,
            y: 1_000,
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: 80,
            ..Default::default()
        },
        pools: xlqy3_shared::models::PlayerPools {
            life: 10_000,
            ..Default::default()
        },
        derived: xlqy3_shared::models::DerivedStats {
            life_max: 10_000,
            phys_atk: 300,
            ..Default::default()
        },
        ..PlayerState::default()
    };
    let mut passability = crate::passability::PassabilityMap::new();
    passability.insert_test_map(MAP, 64, 64, vec![0; 64 * 64]);
    let mut world = World::new(
        HashMap::new(),
        skills,
        passability,
        crate::mounts::MountCatalogue::default(),
    );
    let mut map = crate::world::MapInstance::new(MAP.into());
    map.pk_mode = 1;
    map.npcs.push(npc);
    world.maps.insert(MAP.into(), map);
    (player, crate::world::share(world))
}

#[tokio::test]
async fn a_stun_skill_restuns_a_surviving_monster_after_clearing_the_old_stun() {
    // Arrange: a selected learnable attack skill whose first level stuns.
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let (skill, faint) = skills
        .by_id
        .values()
        .filter(|template| template.func == "3" && template.appendable != 1)
        .filter_map(|template| {
            let faint = *template.levels.first()?.effects.get("faint")?;
            (faint > 0 && matches!(template.profession.as_str(), "释家" | "道家" | "儒家"))
                .then(|| (template.clone(), faint))
        })
        .min_by(|left, right| left.0.id.cmp(&right.0.id))
        .expect("a selected stunning attack skill");
    let mut npc = monster(1_000_000);
    npc.effects.timers[effects::TIMER_FAINT] = 1;
    let (mut player, world) = fixture(skills, npc);
    player.skills.push(SkillEntry {
        skill_id: skill.id.clone(),
        name: skill.name.clone(),
        level: 1,
        exp: 0,
        cooldown_ticks: 0,
    });

    // Act.
    let result = process_attack(TARGET, &mut player, &world, ActionKind::Skill, &skill.name)
        .await
        .unwrap();

    // Assert: NpcBeAttackBySpc clears the old 眩晕 (GameMain.cpp:4560-4564),
    // then SetNpcStateEffect stores the new one (4460-4462, 2447-2449).
    assert!(result.is_some());
    let world = world.lease().await;
    let npc = world.maps[MAP].find_npc(TARGET).unwrap();
    assert!(npc.hp > 0);
    assert_eq!(npc.effects.timers[effects::TIMER_FAINT], faint);
}

#[tokio::test]
async fn a_killing_blow_reports_the_life_the_monster_held_before_it() {
    // Arrange: a 7-life monster struck for 50 (rebound damage is exact).
    let (mut player, world) = fixture(crate::skills::SkillCatalogue::default(), monster(7));

    // Act.
    let result = process_reflected_npc_damage(TARGET, &mut player, &world, 50)
        .await
        .unwrap()
        .expect("accepted killing blow");

    // Assert: the hit is capped to the remaining life (GameMain.cpp:4537-4539)
    // and NM_NPC_DIE carries it for RecvNpcDie's final hurt number
    // (GameClient GameMain.cpp:1513-1514).
    assert!(result.killed);
    let publication = result.publication.expect("public kill events");
    let life_before_death = publication
        .public_events
        .iter()
        .find_map(|event| match event {
            S2cMsg::NpcDied {
                id,
                life_before_death,
                ..
            } if id == TARGET => Some(*life_before_death),
            _ => None,
        })
        .expect("NpcDied");
    assert_eq!(life_before_death, 7);
}

#[tokio::test]
async fn a_zero_experience_kill_still_awards_the_source_minimum_of_one() {
    // Arrange: a same-level monster whose source EXP share is 0.
    let (mut player, world) = fixture(crate::skills::SkillCatalogue::default(), monster(7));
    player.progress.level = 1;
    player.progress.exp = 0;

    // Act.
    process_reflected_npc_damage(TARGET, &mut player, &world, 50)
        .await
        .unwrap()
        .expect("accepted killing blow");

    // Assert: each AddSpcFightExp call raises its award to at least 1
    // (GameMain.cpp:14362-14364) before any character EXP flag.
    assert_eq!(player.progress.exp, 1);
}
