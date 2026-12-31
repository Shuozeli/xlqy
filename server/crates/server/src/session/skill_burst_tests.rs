//! What a cast with many magic objects costs the game thread.
//!
//! A skill such as 移动 4 sends 32 objects off, and every object is checked
//! in every 40 ms frame of its flight: 800 checks a cast.
//! They all run in the caster's turns, and every player waits for a turn.

use super::multi_wave_projectile_tests::{add_monster, fixture, Fixture, CASTER_X, CASTER_Y, MAP};
use super::*;
use std::time::Instant as WallInstant;
use xlqy3_shared::models::{C2sMsg, Profession};

/// What one turn did.
#[derive(Debug, Default, Clone, Copy)]
struct Turn {
    works: u64,
    took: Duration,
    /// Magic objects' checks still waiting after it.
    waiting: usize,
}

async fn works_since(f: &Fixture) -> u64 {
    f.world.lease().await.work_stats.take().works
}

/// Cast `skill_id` at `target` and run it to its end; one entry per turn:
/// the request, then every 40 ms.
async fn cast_turns(
    f: &mut Fixture,
    skill_id: &str,
    target: &str,
    x: u16,
    y: u16,
) -> (Vec<Turn>, Vec<S2cMsg>) {
    let mut visibility =
        SessionVisibility::new(&f.player.name, &f.player.map, f.player.x, f.player.y, &[]);
    let mut response = crate::session::Out::new();
    let mut publications = Vec::new();
    works_since(f).await;
    let started = WallInstant::now();
    handle_msg_inner(
        C2sMsg::UseSkill {
            skill_id: skill_id.into(),
            skill_name: String::new(),
            target_type: 0,
            target_id: target.into(),
            target_x: x,
            target_y: y,
            client_action_id: 9,
        },
        CommandOrigin::Client,
        &mut f.player,
        &f.world,
        &mut response,
        &mut None,
        &mut visibility,
        &mut publications,
        &mut Vec::new(),
        &mut Vec::new(),
        &mut Vec::new(),
        &mut Vec::new(),
        &mut Vec::new(),
        &mut Vec::new(),
        &HashMap::new(),
        &HashSet::new(),
        &mut Vec::new(),
    )
    .await
    .expect("UseSkill handler");
    for publication in publications {
        publication.publish(&f.world).await;
    }
    let mut turns = vec![Turn {
        took: started.elapsed(),
        works: works_since(f).await,
        waiting: 0,
    }];
    // The longest preparation is a few seconds, the longest flight about 50
    // frames, a firewall burns longer.
    for _ in 0..1_500 {
        if next_skill_deadline(&f.player).is_none() {
            break;
        }
        f.world
            .lease()
            .await
            .simulation_clock
            .advance(Duration::from_millis(40))
            .unwrap();
        works_since(f).await;
        let started = WallInstant::now();
        advance_skill_deadline(
            "burst-account",
            &mut 0,
            &mut f.player,
            &f.world,
            "",
            &mut response,
            &mut None,
            &mut visibility,
        )
        .await
        .expect("skill deadline");
        turns.push(Turn {
            took: started.elapsed(),
            works: works_since(f).await,
            waiting: f.player.pending_skill_impacts.len(),
        });
    }
    (turns, crate::session::outgoing::game_messages(&response))
}

/// How many messages, and a number that is the same only when every object
/// was shown at the same place in the same order and struck the same targets.
fn what_was_shown(messages: &[S2cMsg]) -> String {
    use std::hash::{Hash, Hasher};
    let mut hash = std::hash::DefaultHasher::new();
    let mut strikes = 0;
    for message in messages {
        match message {
            S2cMsg::SkillPresentation { .. } => format!("{message:?}").hash(&mut hash),
            S2cMsg::ActionResult { target_id, .. } => {
                strikes += 1;
                target_id.hash(&mut hash);
            }
            _ => {}
        }
    }
    format!(
        "{} messages, {strikes} results, {:016x}",
        messages.len(),
        hash.finish()
    )
}

/// What a large field map holds out of the caster's sight.
const FAR_MONSTERS: u16 = 600;

/// A field with `monsters` around the caster, who carries a full bag.
async fn busy_field(skill_id: &str, profession: Profession, monsters: u16) -> (Fixture, String) {
    let mut f = fixture(skill_id, profession);
    f.player.level = 80;
    f.player.life = 20_000;
    f.player.life_max = 20_000;
    f.player.mana = 50_000;
    f.player.mana_max = 50_000;
    {
        let mut world = f.world.lease().await;
        world.online.insert(f.player.name.clone(), f.player.clone());
    }
    let mut target = String::new();
    for number in 0..monsters {
        let (column, row) = (number % 12, number / 12);
        let id = add_monster(
            &f,
            &format!("burst-{number}"),
            CASTER_X + 64 + column * 48,
            CASTER_Y.saturating_sub(120) + row * 40,
            1_000_000,
        )
        .await;
        if number == 0 {
            target = id;
        }
    }
    // The rest of the map is far away, but it is searched as well.
    {
        let mut world = f.world.lease().await;
        let map = world.maps.get_mut(MAP).unwrap();
        let mut everyone = map.npcs.clone();
        for number in 0..FAR_MONSTERS {
            let mut far = everyone[0].clone();
            far.id = format!("entity/npc/far-{number}");
            (far.x, far.y) = (200 + number % 100 * 70, 2_000 + number / 100 * 200);
            everyone.push(far);
        }
        map.set_npcs(everyone);
    }
    (f, target)
}

/// A table of every player skill with more than one object:
/// `cargo test --release -p xlqy3-server --lib -- skill_burst_tests::measure
/// --ignored --nocapture`.
#[tokio::test]
#[ignore = "a measurement, not a check"]
async fn measure_every_player_skill_with_many_objects() {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills = crate::skills::SkillCatalogue::load_required(&data).unwrap();
    let mut wanted: Vec<_> = skills
        .by_id
        .values()
        .filter(|skill| {
            ["道家/", "儒家/", "释家/"]
                .iter()
                .any(|school| skill.id.starts_with(school))
                && skill.damage_cap > 0
                && !matches!(skill.move_code, 0)
        })
        .map(|skill| (skill.move_code, skill.id.clone(), skill.name.clone()))
        .collect();
    wanted.sort();
    println!(
        "move | skill | checks | longest turn ms | its works | all turns ms | all works | shown"
    );
    for (move_code, id, name) in wanted {
        let profession = match id.split('/').next() {
            Some("道家") => Profession::Taoist,
            Some("儒家") => Profession::Scholar,
            _ => Profession::Buddhist,
        };
        let (mut f, target) = busy_field(&id, profession, 60).await;
        let (turns, shown) = cast_turns(&mut f, &id, &target, CASTER_X + 64, CASTER_Y - 120).await;
        let longest = turns.iter().max_by_key(|turn| turn.took).unwrap();
        println!(
            "{move_code} | {id} {name} | {} | {:.1} | {} | {:.1} | {} | {}",
            turns.iter().map(|turn| turn.waiting).max().unwrap(),
            longest.took.as_secs_f64() * 1e3,
            longest.works,
            turns
                .iter()
                .map(|turn| turn.took)
                .sum::<Duration>()
                .as_secs_f64()
                * 1e3,
            turns.iter().map(|turn| turn.works).sum::<u64>(),
            what_was_shown(&shown),
        );
    }
}

/// 天默人间 (移动 4): 32 objects, each checked in every frame of its flight.
const RING_SKILL: &str = "儒家/火系/015";

#[tokio::test]
async fn a_turn_of_a_cast_does_not_grow_with_its_objects() {
    // Arrange: nobody near, so all 32 objects fly to their end
    let (mut f, target) = busy_field(RING_SKILL, Profession::Scholar, 1).await;

    // Act
    let (turns, _) = cast_turns(&mut f, RING_SKILL, &target, CASTER_X + 64, CASTER_Y - 120).await;

    // Assert: before 2026-12-28 the release alone was a job for every check
    // of every object, each with three copies of the character
    let checks = turns.iter().map(|turn| turn.waiting).max().unwrap();
    let most = turns.iter().map(|turn| turn.works).max().unwrap();
    assert!(checks > 300, "{checks} checks");
    assert!(most <= 60, "{most} pieces of work in one turn");
    assert!(f.player.pending_skill_impacts.is_empty());
    assert!(f.player.pending_skill_impact_budgets.is_empty());
}
