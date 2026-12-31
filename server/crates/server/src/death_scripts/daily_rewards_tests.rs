//! The monsters of the events in 杭州城, through their own death scripts.

use super::daily_rewards::PAID;
use super::*;
use rand::SeedableRng;
use std::collections::BTreeSet;

const HERO: &str = "守城人";

struct City {
    scripts: SourceDeathScriptCatalogue,
    items: crate::items::ItemCatalogue,
    players: HashMap<String, PlayerState>,
    rng: rand::rngs::SmallRng,
}

impl City {
    /// One 三飞 in 杭州城, with `had` rewards under `key` today.
    fn with(key: &str, had: i32) -> Self {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let mut player = PlayerState {
            name: HERO.into(),
            map: "杭州城".into(),
            level: 75,
            asc_class: xlqy3_shared::models::AscClass::Third,
            ..PlayerState::default()
        };
        crate::task_state::set_source_value(&mut player, "Day", key, had).unwrap();
        Self {
            scripts: SourceDeathScriptCatalogue::load(&data).unwrap(),
            items: crate::items::ItemCatalogue::load(&data).unwrap(),
            players: HashMap::from([(HERO.into(), player)]),
            rng: rand::rngs::SmallRng::seed_from_u64(3),
        }
    }

    /// The player kills one `monster` at 15:30.
    fn kill(&mut self, script: &str, monster: &str) -> SourceDeathOutcome {
        let environment = SourceScriptEnvironment {
            online_names: vec![HERO.into()],
            clock: Some(SourceScriptClock {
                weekday: 1,
                seconds_since_midnight: 15 * 3600 + 1800,
            }),
            ..SourceScriptEnvironment::default()
        };
        let outcome = self.scripts.execute(
            script,
            monster,
            HERO,
            &mut self.players,
            &environment,
            &self.items,
            20_000,
            &mut self.rng,
        );
        assert!(
            outcome.runtime_errors.is_empty(),
            "{:?}",
            outcome.runtime_errors
        );
        outcome
    }

    fn hero(&self) -> &PlayerState {
        &self.players[HERO]
    }
}

#[test]
fn the_last_reward_of_the_day_is_paid_and_counted() {
    for (script, monster, daily) in PAID {
        // Arrange
        let mut city = City::with(daily.key(), daily.limit() - 1);

        // Act
        city.kill(script, monster);

        // Assert
        assert!(city.hero().exp >= 100_000, "{monster}");
        assert_eq!(daily.had(city.hero()), daily.limit(), "{monster}");
    }
}

#[test]
fn whoever_had_todays_rewards_gets_no_more_and_is_told_the_number() {
    for (script, monster, daily) in PAID {
        // Arrange
        let mut city = City::with(daily.key(), daily.limit());

        // Act
        let outcome = city.kill(script, monster);

        // Assert
        let hero = city.hero();
        assert_eq!((hero.exp, hero.numen), (0, 0), "{monster}");
        assert!(outcome.operations.is_empty(), "{monster}");
        assert!(outcome.world_messages.is_empty(), "{monster}");
        let [ScriptLine::System(text)] = outcome.direct_messages[HERO].as_slice() else {
            panic!("{monster} says {:?}", outcome.direct_messages);
        };
        assert!(text.contains(&format!("{}次", daily.limit())), "{text}");
    }
}

/// Every monster of an event pays by a script that counts.
#[test]
fn the_monsters_of_the_three_events_all_count() {
    // Arrange
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let tasks = crate::task_ir::TaskIrCatalogue::load(&data).unwrap();
    let scripts = SourceDeathScriptCatalogue::load(&data).unwrap();
    let let_out = [
        r"task\活动\元旦怪人放怪.txt",
        r"task\活动\可疑的放火人.txt",
        r"task\活动\护田出怪.txt",
    ];

    // Act
    let monsters: BTreeSet<&str> = let_out
        .iter()
        .flat_map(|id| &tasks.script(id).unwrap().instructions)
        .filter(|line| line.host_name == "AddNpc")
        .filter_map(|line| line.arguments[0].string())
        .collect();
    let counted: BTreeSet<&str> = PAID
        .iter()
        .flat_map(|(id, ..)| &scripts.scripts[*id].instructions)
        .filter_map(|line| match &line.kind {
            SourceInstructionKind::If { left, .. } => left.value.as_str(),
            _ => None,
        })
        .collect();

    // Assert
    assert_eq!(monsters.len(), 16);
    let missing: Vec<_> = monsters.difference(&counted).collect();
    assert!(missing.is_empty(), "{missing:?}");
}
