use super::{Command, Observation, Outcome, Pose, Resource, State, Vitals};
use xlqy3_shared::assistant_meditation::{Config, Rule};

fn below(rule: &Rule, pool: Vitals, living_required: bool) -> bool {
    rule.enabled
        && (!living_required || pool.current > 0)
        && i64::from(pool.current)
            < i64::from(pool.maximum) * i64::from(rule.threshold_percent) / 100
}

fn trigger(config: &Config, actor: &Observation) -> Option<Resource> {
    if !config.enabled {
        return None;
    }
    [
        (Resource::Life, &config.life, actor.life, true),
        (Resource::Thew, &config.thew, actor.thew, false),
        (Resource::Mana, &config.mana, actor.mana, false),
        (Resource::PetLife, &config.pet_life, actor.pet_life, true),
    ]
    .into_iter()
    .find_map(|(resource, rule, pool, alive)| below(rule, pool, alive).then_some(resource))
}

/// One admitted original MainLoop callback, not every 100 ms session tick.
/// Commands must later go through the existing action arbiter and confirmations.
pub(crate) fn step(state: State, config: &Config, actor: &Observation) -> Outcome {
    let mut result = Outcome {
        state,
        triggered_by: None,
        commands: Vec::new(),
    };
    if !actor.running {
        result.state = State::Normal;
        return result;
    }
    if actor.dead {
        return result;
    }
    if state == State::Normal {
        if actor.casting_or_gathering || actor.escape_selected {
            return result;
        }
        if let Some(resource) = trigger(config, actor) {
            result.state = State::Sitting;
            result.triggered_by = Some(resource);
        }
        // AutoSit changes m_State only; OnSiting runs on the next callback.
        return result;
    }
    if actor.chaser_within_800 {
        result.commands.push(Command::RandomMove {
            reuse_destination: actor.pose == Pose::Run,
        });
        return result;
    }
    if actor.pose != Pose::Sit {
        if actor.pose != Pose::Stand {
            result.commands.push(Command::Stand);
        }
        if actor.mounted {
            result.commands.push(Command::Dismount);
            // Original GetDownMount has not received confirmation yet. After
            // DoStand its RandomMove takes the fresh-destination branch.
            result.commands.push(Command::RandomMove {
                reuse_destination: false,
            });
            return result;
        }
        result.commands.push(Command::Sit);
    }
    if [actor.life, actor.thew, actor.mana]
        .into_iter()
        .all(|p| p.current == p.maximum)
        && (actor.pet_life.current == 0 || actor.pet_life.current >= actor.pet_life.maximum)
    {
        result.state = State::Normal;
    }
    // Do not force Stand on completion. Do not recheck trigger percentages here.
    result
}
